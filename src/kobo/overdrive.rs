// OverDrive capture. With OVERDRIVE_CAPTURE=1 the Kobo is told to reach
// OverDrive through kOpen, which passes every request on unchanged and
// writes a log to DATA_DIR/capture. It is for learning how the Kobo's
// built-in OverDrive talks, so openDrive can stand in for it later.
//
// Only *.overdrive.com is reachable this way. Sign-in values are masked in
// the log; the log stays on this server.

use std::{io::Write, time::Duration};

use axum::{
    body::{to_bytes, Body},
    extract::{Path, Request},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{json, Value};

use crate::{accounts, auth::public_base};

fn on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1" || v == "true")
}

/// kOpen stands between the Kobo and OverDrive, either way round.
pub fn enabled() -> bool {
    capturing() || answering()
}

/// Pass every request on to OverDrive and write down what went by.
pub fn capturing() -> bool {
    on("OVERDRIVE_CAPTURE")
}

/// Answer the Kobo's library screens here instead of OverDrive.
pub fn answering() -> bool {
    on("OVERDRIVE_ANSWER")
}

/// Point the Kobo's OverDrive addresses at this server.
pub fn patch(resources: &mut serde_json::Map<String, Value>, key: &str) {
    if !enabled() {
        return;
    }
    let base = public_base();
    for name in ["overdrive_account", "overdrive_library", "overdrive_library_finder_host", "overdrive_thunder_host"] {
        if let Some(url) = resources.get(name).and_then(Value::as_str) {
            if let Some(rest) = url.strip_prefix("https://") {
                let new = format!("{base}/{key}/od/{rest}");
                resources.insert(name.to_string(), Value::String(new));
            }
        }
    }
}

fn allowed(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    // Libraries that sign in through OCLC (Montréal does) bounce via *.idm.oclc.org.
    (host == "overdrive.com" || host.ends_with(".overdrive.com") || host.ends_with(".idm.oclc.org"))
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

fn masked(name: &str, value: &str) -> String {
    if name == "set-cookie" || name == "cookie" {
        // Keep cookie names and flags, never values.
        return value.split(';').map(|part| {
            let part = part.trim();
            match part.split_once('=') {
                Some((k, _)) if !["path", "domain", "expires", "max-age", "samesite"].contains(&k.to_ascii_lowercase().as_str()) => format!("{k}=***"),
                _ => part.to_string(),
            }
        }).collect::<Vec<_>>().join("; ");
    }
    let secret = ["authorization", "x-kobo-apitoken"].contains(&name);
    if secret {
        format!("<{} chars>", value.len())
    } else {
        value.to_string()
    }
}

pub(crate) fn header_log(headers: &HeaderMap) -> Value {
    let map: serde_json::Map<String, Value> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), Value::String(masked(k.as_str(), v.to_str().unwrap_or("<binary>")))))
        .collect();
    Value::Object(map)
}

pub(crate) fn body_log(bytes: &[u8]) -> Value {
    let cut = &bytes[..bytes.len().min(64 * 1024)];
    match std::str::from_utf8(cut) {
        Ok(text) => Value::String(mask_tokens(text)),
        Err(_) => Value::String(format!("<{} bytes binary>", bytes.len())),
    }
}

/// Mask values of fields that look like credentials in JSON or form bodies.
fn mask_tokens(text: &str) -> String {
    let mut out = text.to_string();
    for field in ["libraryCardPin", "libraryCardNumber", "username", "barcode", "access_token", "refresh_token", "password", "pin", "id_token", "client_secret", "code"] {
        for quote in ["\"", ""] {
            let pat = format!("{quote}{field}{quote}");
            let mut from = 0;
            while let Some(at) = out[from..].find(&pat) {
                let start = from + at + pat.len();
                let rest = &out[start..];
                let skip = rest.len() - rest.trim_start_matches([':', '=', ' ', '"']).len();
                let value_start = start + skip;
                let end = out[value_start..]
                    .find(['"', '&', ',', '}', '\n'])
                    .map(|e| value_start + e)
                    .unwrap_or(out.len());
                if end > value_start {
                    out.replace_range(value_start..end, "***");
                }
                from = (value_start + 3).min(out.len());
            }
        }
    }
    out
}

fn write_log(entry: Value) {
    let dir = accounts::data_dir().join("capture");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(format!("overdrive-{}.jsonl", chrono::Local::now().format("%Y-%m-%d")));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{entry}");
    }
}

fn client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default()
    })
}

/// Turn https://x.overdrive.com/... back into this server's capture address.
fn rewrite(text: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("https://") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 8..];
        let host_end = after.find(['/', '"', '\'', '?', ' ', '<', '\\']).unwrap_or(after.len());
        let host = &after[..host_end];
        // Form values and url= parameters are return addresses the site checks; leave them.
        let before = out.trim_end_matches(['"', '\'']);
        let kept = before.ends_with("value=") || before.ends_with("url=");
        if allowed(host) && !kept {
            out.push_str(&format!("{prefix}/{host}"));
        } else {
            out.push_str("https://");
            out.push_str(host);
        }
        rest = &after[host_end..];
    }
    out.push_str(rest);
    out
}

/// Page-relative addresses ("/Content/x.css") must also come back through kOpen.
fn rewrite_root(text: &str, prefix: &str, host: &str) -> String {
    let mut out = text.to_string();
    // Any quoted path under OverDrive's own roots, wherever a script builds it.
    for root in ["account/", "v2/", "Content/", "connect/"] {
        for quote in ["\"", "'", "&quot;"] {
            out = out.replace(&format!("{quote}/{root}"), &format!("{quote}{prefix}/{host}/{root}"));
        }
    }
    // Script strings too, like url: '/v2/device/...'.
    for attr in ["href=", "src=", "action=", "url(", "url: ", "redirect = ", "href = "] {
        for quote in ["\"", "'", ""] {
            let from = format!("{attr}{quote}/");
            let to = format!("{attr}{quote}{prefix}/{host}/");
            let mut done = String::with_capacity(out.len());
            let mut rest = out.as_str();
            while let Some(at) = rest.find(&from) {
                done.push_str(&rest[..at]);
                let after = &rest[at + from.len()..];
                if after.starts_with('/') {
                    done.push_str(&from);
                } else {
                    done.push_str(&to);
                }
                rest = after;
            }
            done.push_str(rest);
            out = done;
        }
    }
    out
}

// What the Kobo is told openDrive's library is. The ids are openDrive's own
// and do not belong to any OverDrive library.
const KEY: &str = "opendrive";
const WEBSITE_ID: u32 = 90001;
const ACCESS_ID: u32 = 90001;
const BRANCH_ID: u32 = 90001;

fn library_name() -> String {
    std::env::var("OVERDRIVE_LIBRARY_NAME").unwrap_or_else(|_| "openDrive".to_string())
}

/// The library as the Kobo's library finder and its store expect it.
fn library() -> Value {
    let base = public_base();
    json!({
        "id": KEY,
        "preferredKey": KEY,
        "visitorKey": format!("{KEY}-visitor"),
        "fulfillmentId": KEY,
        "websiteId": WEBSITE_ID,
        "accessId": ACCESS_ID,
        "name": library_name(),
        "status": "Live",
        "type": "Library",
        "isConsortium": false,
        "accounts": [-1],
        "settings": {
            "primaryColor": { "hex": "#3b5b7a", "rgb": { "red": 59, "green": 91, "blue": 122 } },
            "secondaryColor": { "hex": "#2c4242", "rgb": { "red": 44, "green": 66, "blue": 66 } },
            "cookieSetting": "Never"
        },
        "links": { "libraryHome": { "href": base } },
        "messages": [],
        "recommendToLibraryEnabled": false,
        "allowRecommendToLibrary": false,
        "isAutocompleteEnabled": false,
        "hasAdvantageAccounts": false,
        "defaultLanguage": {
            "languageCodes": ["fr-CA", "fr"],
            "displayName": "French (Canadian)",
            "nativeDisplayName": "Français (Canada)",
            "defaultLanguageCode": "fr-CA"
        }
    })
}

/// The same library as a branch, which is what the finder's search returns.
fn branch() -> Value {
    let base = public_base();
    json!({
        "id": BRANCH_ID,
        "name": library_name(),
        "city": "Montréal",
        "regionCode": "QC",
        "region": "Quebec",
        "countryCode": "CA",
        "country": "Canada",
        "latitude": 45.5089,
        "longitude": -73.5617,
        "links": [{ "name": "BranchLibraryUrl", "url": base }],
        "isMemberInstantAccessSystem": false,
        "videoAccountIdByWebsiteId": {},
        "systemIds": [ACCESS_ID],
        "systems": [{
            "id": ACCESS_ID,
            "websiteId": WEBSITE_ID,
            "type": "Public Library",
            "name": library_name(),
            "preferredKey": KEY
        }]
    })
}

fn as_json(body: Value) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    (headers, body.to_string()).into_response()
}

/// Requests openDrive has no answer for yet. They are written down so the
/// next pass can answer them, and refused rather than guessed at.
fn unanswered(method: &str, host: &str, path: &str, query: &str) -> Response {
    write_log(json!({
        "answered": false,
        "method": method,
        "url": format!("https://{host}/{path}{query}"),
        "time": chrono::Utc::now().timestamp(),
    }));
    StatusCode::NOT_FOUND.into_response()
}

/// Answer the Kobo's own library screens as openDrive, in place of OverDrive.
async fn answer(Path((host, path)): Path<(String, String)>, request: Request) -> Response {
    if !allowed(&host) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let query = request.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    let method = request.method().as_str().to_string();
    let path = path.trim_start_matches('/');

    match (host.as_str(), path) {
        ("libraryfinder.api.overdrive.com", "v2/branches/search") => {
            as_json(json!({ "branches": [branch()] }))
        }
        ("thunder.api.overdrive.com", "v2/libraries") => {
            as_json(json!({ "items": [library()], "totalItems": 1 }))
        }
        _ => unanswered(&method, &host, path, &query),
    }
}

/// Everything the Kobo sends to an OverDrive address arrives here.
pub async fn serve(path: Path<(String, String)>, request: Request) -> Response {
    if answering() {
        answer(path, request).await
    } else {
        forward(path, request).await
    }
}

async fn forward(Path((host, path)): Path<(String, String)>, request: Request) -> Response {
    if !capturing() || !allowed(&host) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let prefix = format!("{}/{}/od", public_base(), accounts::token());
    let query = request.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    let url = format!("https://{host}/{path}{query}");
    let method = request.method().clone();
    let in_headers = request.headers().clone();
    let Ok(body) = to_bytes(request.into_body(), 16 * 1024 * 1024).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };

    let mut out = client().request(method.clone(), &url);
    for (k, v) in &in_headers {
        if ["referer", "origin"].contains(&k.as_str()) {
            // Sites check these; give back the real address, not this server's.
            let s = v.to_str().unwrap_or("");
            let real = s.strip_prefix(&format!("{prefix}/")).map(|r| format!("https://{r}"));
            if let Some(real) = real {
                let real = if k == "origin" { real.split('/').take(3).collect::<Vec<_>>().join("/") } else { real };
                out = out.header(k, real);
            } else if k == "origin" {
                out = out.header(k, format!("https://{host}"));
            }
            continue;
        }
        if !["host", "content-length", "accept-encoding", "connection"].contains(&k.as_str()) {
            out = out.header(k, v);
        }
    }
    let sent = match out.body(body.clone()).send().await {
        Ok(r) => r,
        Err(e) => {
            write_log(json!({ "time": accounts::now(), "method": method.as_str(), "url": url, "error": e.to_string() }));
            return StatusCode::BAD_GATEWAY.into_response();
        }
    };
    let status = sent.status();
    let headers = sent.headers().clone();
    let bytes = sent.bytes().await.unwrap_or_default();

    write_log(json!({
        "time": accounts::now(), "method": method.as_str(), "url": mask_tokens(&url),
        "request_headers": header_log(&in_headers),
        "request_body": if (host.contains("auth.") || host.ends_with(".oclc.org")) && !body.is_empty() { json!(format!("<{} bytes, sign-in, not kept>", body.len())) } else { body_log(&body) },
        "status": status.as_u16(), "response_headers": header_log(&headers), "response_body": body_log(&bytes),
    }));

    let kind = headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
    let textual = kind.contains("json") || kind.contains("html") || kind.contains("css") || kind.contains("javascript") || kind.contains("xml");
    let body = if textual {
        let text = rewrite(&String::from_utf8_lossy(&bytes), &prefix);
        let text = if kind.contains("html") || kind.contains("css") || kind.contains("javascript") { rewrite_root(&text, &prefix, &host) } else { text };
        Body::from(text)
    } else {
        Body::from(bytes)
    };
    let mut response = Response::builder().status(status.as_u16());
    for (k, v) in &headers {
        let name = k.as_str();
        if ["content-length", "content-encoding", "transfer-encoding", "connection", "strict-transport-security"].contains(&name) {
            continue;
        }
        let value = match name {
            "location" => {
                let l = v.to_str().unwrap_or("");
                // Only the address itself; URLs inside its query must stay as the site sent them.
                let l = if l.starts_with('/') && !l.starts_with("//") {
                    format!("{prefix}/{host}{l}")
                } else {
                    let end = l.find('?').unwrap_or(l.len());
                    format!("{}{}", rewrite(&l[..end], &prefix), &l[end..])
                };
                HeaderValue::from_str(&l).unwrap_or(v.clone())
            }
            "set-cookie" => {
                let kept: Vec<_> = v.to_str().unwrap_or("").split(';')
                    .filter(|p| {
                        let p = p.trim().to_ascii_lowercase();
                        !p.starts_with("domain=") && p != "secure" && p != "samesite=none"
                    })
                    // The cookie path must sit under the proxy path or the Kobo never sends it back.
                    .map(|p| match p.trim().split_once('=') {
                        Some((k, path)) if k.eq_ignore_ascii_case("path") => {
                            format!(" path=/{}/od/{host}{path}", accounts::token())
                        }
                        _ => p.to_string(),
                    })
                    .collect();
                HeaderValue::from_str(&kept.join(";")).unwrap_or(v.clone())
            }
            _ => v.clone(),
        };
        response = response.header(k, value);
    }
    response.body(body).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_overdrive_hosts() {
        assert!(allowed("thunder.api.overdrive.com"));
        assert!(!allowed("overdrive.com.evil.net"));
        assert!(!allowed("127.0.0.1"));
    }

    #[test]
    fn masks_and_rewrites() {
        assert_eq!(rewrite_root(r#"<link href="/C/a.css"><a href="//x.org">"#, "P", "h.overdrive.com"), r#"<link href="P/h.overdrive.com/C/a.css"><a href="//x.org">"#);
        assert_eq!(mask_tokens(r#"{"access_token":"abc","x":1}"#), r#"{"access_token":"***","x":1}"#);
        assert_eq!(mask_tokens("pin=1234&a=b"), "pin=***&a=b");
        assert_eq!(rewrite("go https://a.overdrive.com/x and https://example.org", "P"), "go P/a.overdrive.com/x and https://example.org");
    }
}
