// openDrive: loans from libraries that sign people in (Prêt numérique /
// Cantook, Palace, any OPDS catalog that lends Readium LCP books).
//
// A card may hold the person's login for its library. It is kept in its own
// file, readable by the server only, and is never sent back by the API.
// Borrowing fetches the library's LCP licence, downloads the book the
// licence points to and puts the licence inside it (META-INF/license.lcpl),
// which is how the library expects the file to travel. Nothing is decrypted:
// the reader opens the book with the person's own passphrase.

use std::{
    collections::HashMap,
    fs,
    io::{Cursor, Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{catalogs, lending, models::LibraryState};
use crate::accounts::{self, data_dir, events};

type Lib = Arc<Mutex<LibraryState>>;

const LICENCE: &str = "application/vnd.readium.lcp.license.v1.0+json";
const MAX_BOOK: usize = 200 * 1024 * 1024;

pub fn router() -> Router<Lib> {
    Router::new()
        .route("/api/lending/cards/{id}/login", put(set_login).delete(clear_login))
        .route("/api/lending/cards/{id}/signin", get(sign_in_page))
        .route("/api/lending/cards/{id}/adobe-sync", post(adobe_sync))
        .route("/api/lending/remote/borrow", post(borrow))
        .route("/api/lending/remote/{id}/return", post(give_back))
        .merge(super::adobe::router())
}

#[derive(Clone, Serialize, Deserialize)]
struct Login {
    user: String,
    card: String,
    pin: String,
    /// From a library that signs people in on its own page.
    #[serde(default)]
    token: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RemoteLoan {
    pub id: String,
    pub user: String,
    pub card: String,
    pub title: String,
    pub start: u64,
    /// 0 when the licence gives no end.
    pub due: u64,
    /// The licence's status document, where the loan is returned.
    #[serde(default)]
    pub status: String,
    /// The library's own id for the loan, when known.
    #[serde(default)]
    pub loan: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Secrets {
    /// card id -> login
    #[serde(default)]
    logins: HashMap<String, Login>,
}

#[derive(Default, Serialize, Deserialize)]
struct Loans {
    #[serde(default)]
    loans: Vec<RemoteLoan>,
}

fn secrets_file() -> PathBuf {
    data_dir().join("lending-logins.json")
}

fn loans_file() -> PathBuf {
    data_dir().join("lending-remote.json")
}

fn secrets() -> MutexGuard<'static, Secrets> {
    static S: OnceLock<Mutex<Secrets>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(fs::read(secrets_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn loans() -> MutexGuard<'static, Loans> {
    static L: OnceLock<Mutex<Loans>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(fs::read(loans_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn write_private(path: &PathBuf, bytes: &[u8]) {
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, bytes).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        let _ = fs::rename(&tmp, path);
    }
}

fn save_secrets(s: &Secrets) {
    if let Ok(b) = serde_json::to_vec(s) {
        write_private(&secrets_file(), &b);
    }
}

fn save_loans(l: &Loans) {
    if let Ok(b) = serde_json::to_vec_pretty(l) {
        write_private(&loans_file(), &b);
    }
}

/// Whether a card has a login stored (for the card list).
pub fn signed_in(card: &str) -> bool {
    secrets().logins.contains_key(card)
}

/// The login for one of this person's cards.
/// A library token goes out as ("", token), a card as (number, PIN).
pub fn login_for(card: &str, user: &str) -> Option<(String, String)> {
    secrets().logins.get(card).filter(|l| l.user == user).map(|l| {
        if l.token.is_empty() { (l.card.clone(), l.pin.clone()) } else { (String::new(), l.token.clone()) }
    })
}

/// A web client that only talks to the public internet.
async fn client_for(url: &Url) -> Result<reqwest::Client, String> {
    let host = url.host_str().ok_or("No host.")?.to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    let addr = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| "Could not find that site.")?
        .find(|a| catalogs::public_ip(a.ip()))
        .ok_or("That address is not on the public internet.")?;
    reqwest::Client::builder()
        .resolve(&host, addr)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (kOpen)")
        .build()
        .map_err(|_| "Client error.".to_string())
}

/// Cookies kept across one sign-in: (domain, name, value).
type Jar = Vec<(String, String, String)>;

fn keep_cookies(jar: &mut Jar, host: &str, headers: &reqwest::header::HeaderMap) {
    for v in headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()) {
        let mut parts = v.split(';');
        let Some((name, value)) = parts.next().and_then(|p| p.trim().split_once('=')) else { continue };
        let domain = parts
            .filter_map(|p| p.trim().split_once('='))
            .find(|(k, _)| k.eq_ignore_ascii_case("domain"))
            .map(|(_, d)| d.trim_start_matches('.').to_lowercase())
            .unwrap_or_else(|| host.to_string());
        jar.retain(|(d, n, _)| !(d == &domain && n == name));
        jar.push((domain, name.to_string(), value.to_string()));
    }
}

fn cookies_for(jar: &Jar, host: &str) -> String {
    jar.iter()
        .filter(|(d, _, _)| host == d || host.ends_with(&format!(".{d}")))
        .map(|(_, n, v)| format!("{n}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The value of one attribute in an HTML tag.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(&format!("{name}=")) {
        let at = from + i;
        from = at + name.len() + 1;
        if at > 0 && !lower.as_bytes()[at - 1].is_ascii_whitespace() {
            continue;
        }
        let rest = &tag[from..];
        let (q, rest) = match rest.chars().next() {
            Some(c @ ('"' | '\'')) => (Some(c), &rest[1..]),
            _ => (None, rest),
        };
        let end = match q {
            Some(c) => rest.find(c),
            None => rest.find(|c: char| c.is_whitespace() || c == '>'),
        }
        .unwrap_or(rest.len());
        return Some(rest[..end].replace("&amp;", "&"));
    }
    None
}

/// A sign-in form: where it posts and its fields, with the card number and
/// PIN filled in. None when the page has no password field.
fn fill_form(html: &str, card: &str, pin: &str) -> Option<(String, Vec<(String, String)>)> {
    let lower = html.to_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<form") {
        let start = at + i;
        let end = lower[start..].find("</form>").map(|e| start + e).unwrap_or(lower.len());
        at = end;
        let form = &html[start..end];
        if !form.to_lowercase().contains("type=\"password\"") && !form.to_lowercase().contains("type=password") {
            continue;
        }
        let head = &form[..form.find('>').unwrap_or(form.len())];
        let action = attr(head, "action").unwrap_or_default();
        let mut fields = Vec::new();
        let mut card_done = false;
        for tag in form.split('<').filter(|t| t.to_lowercase().starts_with("input")) {
            let Some(name) = attr(tag, "name") else { continue };
            let kind = attr(tag, "type").unwrap_or_else(|| "text".into()).to_lowercase();
            let value = match kind.as_str() {
                "password" => pin.to_string(),
                "text" | "email" | "tel" | "number" if !card_done => { card_done = true; card.to_string() }
                "checkbox" | "radio" | "submit" | "button" | "image" => continue,
                _ => attr(tag, "value").unwrap_or_default(),
            };
            fields.push((name, value));
        }
        return card_done.then_some((action, fields));
    }
    None
}

/// Where a walk through a library's sign-in ended.
enum End {
    /// The app-style sign-in handed back a token.
    Token(String),
    /// A page past the sign-in form: its address and HTML.
    Page(Url, String),
}

/// Go to `start` the way a browser would, signing in on the library's form
/// with the card number and PIN if one turns up on the way.
async fn walk(start: &Url, card: &str, pin: &str, jar: &mut Jar) -> Result<End, String> {
    let mut url = start.clone();
    let mut post: Option<Vec<(String, String)>> = None;
    let mut sent = false;
    for _ in 0..20 {
        if !matches!(url.scheme(), "https" | "http") {
            return Err("The library's sign-in went somewhere unexpected.".into());
        }
        let host = url.host_str().unwrap_or("").to_lowercase();
        let client = client_for(&url).await?;
        let mut req = match post.take() {
            Some(form) => client.post(url.clone()).form(&form),
            None => client.get(url.clone()),
        };
        let cookies = cookies_for(jar, &host);
        if !cookies.is_empty() {
            req = req.header("cookie", cookies);
        }
        let resp = req.send().await.map_err(|_| "The library did not answer.")?;
        keep_cookies(jar, &host, resp.headers());
        if let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok()) {
            if loc.contains("access_token=") {
                return Ok(End::Token(token_of(loc)));
            }
            url = url.join(loc).map_err(|_| "The library's sign-in went somewhere unexpected.")?;
            continue;
        }
        let html = resp.text().await.unwrap_or_default();
        if html.contains("access_token=") {
            return Ok(End::Token(token_of(&html[html.find("access_token=").unwrap_or(0)..])));
        }
        match fill_form(&html, card, pin) {
            Some(_) if sent => return Err("The library did not accept that card number and PIN.".into()),
            Some((action, fields)) => {
                url = url.join(&action).map_err(|_| "The library's sign-in form is broken.")?;
                post = Some(fields);
                sent = true;
            }
            None => return Ok(End::Page(url, html)),
        }
    }
    Err("The library's sign-in went round in circles.".into())
}

/// Sign in on a library's own page with the card number and PIN, the way
/// the person would in a browser, and keep the token it ends with.
async fn oauth_with_card(start: &Url, card: &str, pin: &str) -> Result<String, String> {
    match walk(start, card, pin, &mut Jar::new()).await? {
        End::Token(t) => Ok(t),
        End::Page(..) => Err("The library did not accept that card number and PIN.".into()),
    }
}

/// The card number and PIN kept for one of this person's cards.
fn card_and_pin(card: &str, user: &str) -> Option<(String, String)> {
    secrets().logins.get(card).filter(|l| l.user == user && !l.card.is_empty() && !l.pin.is_empty()).map(|l| (l.card.clone(), l.pin.clone()))
}

/// The website's "read on an e-reader" (Adobe) links, by loan id, from a
/// Cantook loans page.
fn adobe_links(html: &str, base: &Url) -> Vec<(String, Url)> {
    let mut out = Vec::new();
    for tag in html.split("<a").skip(1) {
        let Some(href) = attr(&format!(" {}", tag.split('>').next().unwrap_or("")), "href") else { continue };
        if !href.contains("drm=acs4") {
            continue;
        }
        let Some(id) = href.split("/loans/").nth(1).and_then(|s| s.split(['?', '/', '.']).next()) else { continue };
        if let Ok(u) = base.join(&href) {
            if !out.iter().any(|(i, _): &(String, Url)| i == id) {
                out.push((id.to_string(), u));
            }
        }
    }
    out
}

/// Sign in on the library's website and list the Adobe links of all loans.
async fn web_loans(home: &Url, card: &str, pin: &str) -> Result<(Jar, Vec<(String, Url)>), String> {
    let mut jar = Jar::new();
    let start = home.join("/my_profile/activity").map_err(|_| "The library's address is broken.")?;
    let End::Page(at, html) = walk(&start, card, pin, &mut jar).await? else {
        return Err("The library's website did not show your loans.".into());
    };
    Ok((jar, adobe_links(&html, &at)))
}

/// The Adobe ticket (.acsm) for one loan, from the library's website.
/// `loan` is the loan's id, or None for the newest loan. Gives back the
/// loan id with the ticket.
async fn adobe_ticket(home: &Url, card: &str, pin: &str, loan: Option<&str>) -> Result<(String, Vec<u8>), String> {
    let (jar, links) = web_loans(home, card, pin).await?;
    // Loan ids start with their creation time, so the largest is the newest.
    let pick = match loan {
        Some(id) => links.into_iter().find(|(i, _)| i == id),
        None => links.into_iter().max_by(|a, b| a.0.cmp(&b.0)),
    };
    let Some((id, url)) = pick else { return Err("The library's website has no Adobe copy of this loan.".into()) };
    Ok((id, fetch_acsm(home, &jar, &url).await?))
}

async fn fetch_acsm(home: &Url, jar: &Jar, url: &Url) -> Result<Vec<u8>, String> {
    let url = url.clone();
    if url.domain().map(root) != home.domain().map(root) {
        return Err("The library's Adobe link points elsewhere.".into());
    }
    let host = url.host_str().unwrap_or("").to_lowercase();
    let resp = client_for(&url).await?
        .get(url.clone())
        .header("cookie", cookies_for(jar, &host))
        .send()
        .await
        .map_err(|_| "The library did not answer.")?;
    let adept = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|t| t.contains("adobe.adept"));
    let body = resp.bytes().await.map_err(|_| "The library did not answer.")?;
    if !adept || body.len() > 256 * 1024 {
        return Err("The library did not send an Adobe ticket.".into());
    }
    Ok(body.to_vec())
}

/// Where a card's library signs people in: None for card and PIN sent
/// with each request, Some(address) for its own sign-in page.
async fn oauth_page(lib: &lending::Library) -> Option<Url> {
    let home = Url::parse(&lib.url).ok()?;
    let mut docs = vec![home.join("/v1/sign_in.opds2").ok()];
    if let Ok((_, body, at)) = catalogs::get_public(&home, 4 * 1024 * 1024).await {
        let v: Value = serde_json::from_slice(&body).unwrap_or_default();
        let auth = v["links"].as_array().into_iter().flatten()
            .find(|l| l["type"].as_str().is_some_and(|t| t.contains("opds-authentication")))
            .and_then(|l| l["href"].as_str()).and_then(|h| at.join(h).ok());
        docs.insert(0, auth);
    }
    for doc in docs.into_iter().flatten() {
        let Ok((_, body, at)) = catalogs::get_public(&doc, 256 * 1024).await else { continue };
        let Ok(v) = serde_json::from_slice::<Value>(&body) else { continue };
        for a in v["authentication"].as_array().into_iter().flatten() {
            if a["type"].as_str().unwrap_or("").ends_with("/basic") {
                return None;
            }
            if let Some(h) = a["links"].as_array().into_iter().flatten()
                .find(|l| l["rel"] == "authenticate").and_then(|l| l["href"].as_str()).and_then(|h| at.join(h).ok())
            {
                return Some(h);
            }
        }
    }
    None
}

/// Sign in again with the stored card number and PIN, for when the
/// library's token has run out.
async fn refresh(card: &str, user: &str) -> Option<(String, String)> {
    let l = secrets().logins.get(card).filter(|l| l.user == user && !l.token.is_empty() && !l.pin.is_empty()).cloned()?;
    let lib = own_card(card, user)?;
    let page = oauth_page(&lib).await?;
    let token = oauth_with_card(&page, &l.card, &l.pin).await.ok()?;
    let mut s = secrets();
    if let Some(x) = s.logins.get_mut(card) {
        x.token = token.clone();
    }
    save_secrets(&s);
    Some((String::new(), token))
}

/// Forget the login when its card goes.
pub fn forget(card: &str) {
    let mut s = secrets();
    if s.logins.remove(card).is_some() {
        save_secrets(&s);
    }
}

/// This person's loans from libraries elsewhere.
pub fn of(user: &str) -> Vec<RemoteLoan> {
    loans().loans.iter().filter(|l| l.user == user).cloned().collect()
}

fn bad(code: StatusCode, text: &str) -> Response {
    (code, text.to_string()).into_response()
}

fn own_card(card: &str, user: &str) -> Option<lending::Library> {
    let s = lending::card(card)?;
    (s.user == user).then(|| lending::library(&s.library)).flatten()
}

#[derive(Deserialize)]
struct LoginForm {
    #[serde(default)]
    card: String,
    #[serde(default)]
    pin: String,
    /// From a library that signs people in on its own page (OAuth): the
    /// token, or the whole address the sign-in ended on.
    #[serde(default)]
    token: String,
}

/// The token out of "opds://authorize/?access_token=…&state=…" or similar.
fn token_of(s: &str) -> String {
    let s = s.trim();
    let t = match s.find("access_token=") {
        Some(i) => &s[i + "access_token=".len()..],
        None => s,
    };
    t.split(['&', '#', ' ']).next().unwrap_or("").to_string()
}

/// Where this card's library signs people in, from its OPDS
/// authentication document.
async fn sign_in_page(Path(id): Path<String>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let Some(lib) = own_card(&id, &me.id) else { return StatusCode::NOT_FOUND.into_response() };
    match oauth_page(&lib).await {
        Some(u) => Json(json!({ "kind": "oauth", "url": u.to_string() })).into_response(),
        None => Json(json!({ "kind": "basic" })).into_response(),
    }
}

async fn set_login(Path(id): Path<String>, Json(form): Json<LoginForm>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let Some(lib) = own_card(&id, &me.id) else { return StatusCode::NOT_FOUND.into_response() };
    let (card, pin, token) = (form.card.trim().to_string(), form.pin.trim().to_string(), token_of(&form.token));
    if card.len() > 64 || pin.len() > 64 || token.len() > 8192 {
        return bad(StatusCode::BAD_REQUEST, "Check the card number and PIN.");
    }
    let login = if !token.is_empty() {
        Login { user: me.id, card: String::new(), pin: String::new(), token }
    } else if card.is_empty() || pin.is_empty() {
        return bad(StatusCode::BAD_REQUEST, "Check the card number and PIN.");
    } else if let Some(page) = oauth_page(&lib).await {
        // The library signs people in on its own page: do that here.
        match oauth_with_card(&page, &card, &pin).await {
            Ok(token) => Login { user: me.id, card, pin, token },
            Err(e) => return bad(StatusCode::BAD_REQUEST, &e),
        }
    } else {
        Login { user: me.id, card, pin, token: String::new() }
    };
    let mut s = secrets();
    s.logins.insert(id, login);
    save_secrets(&s);
    StatusCode::NO_CONTENT.into_response()
}

async fn clear_login(Path(id): Path<String>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    if own_card(&id, &me.id).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    forget(&id);
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct BorrowForm {
    card: String,
    /// The catalog entry's borrow link.
    url: String,
    #[serde(default)]
    title: String,
}

/// Find the licence in whatever the borrow link answered: the licence
/// itself, or an OPDS entry (Atom or JSON) that links to it.
fn licence_link(kind: &str, body: &[u8], base: &Url) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    if kind.contains("json") {
        let v: Value = serde_json::from_str(&text).ok()?;
        let links = v["links"].as_array()?;
        let l = links.iter().find(|l| l["type"] == LICENCE)?;
        return base.join(l["href"].as_str()?).ok().map(|u| u.to_string());
    }
    let doc = roxmltree::Document::parse(&text).ok()?;
    let link = doc.descendants().find(|n| n.tag_name().name() == "link" && n.attribute("type") == Some(LICENCE))?;
    base.join(link.attribute("href")?).ok().map(|u| u.to_string())
}

/// Put the licence into the book as META-INF/license.lcpl.
fn with_licence(book: &[u8], licence: &[u8]) -> Result<Vec<u8>, String> {
    let mut src = zip::ZipArchive::new(Cursor::new(book)).map_err(|_| "The library sent a broken book.")?;
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..src.len() {
        let mut f = src.by_index(i).map_err(|_| "The library sent a broken book.")?;
        let name = f.name().map_err(|_| "The library sent a broken book.")?.to_string();
        if name == "META-INF/license.lcpl" {
            continue;
        }
        let opts = zip::write::SimpleFileOptions::default().compression_method(f.compression());
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|_| "The library sent a broken book.")?;
        out.start_file(name, opts).map_err(|_| "Could not rebuild the book.")?;
        out.write_all(&data).map_err(|_| "Could not rebuild the book.")?;
    }
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    out.start_file("META-INF/license.lcpl", opts).map_err(|_| "Could not rebuild the book.")?;
    out.write_all(licence).map_err(|_| "Could not rebuild the book.")?;
    Ok(out.finish().map_err(|_| "Could not rebuild the book.")?.into_inner())
}

fn when(iso: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(iso).map(|d| d.timestamp().max(0) as u64).unwrap_or(0)
}

async fn borrow(State(state): State<Lib>, Json(form): Json<BorrowForm>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let Some(lib) = own_card(&form.card, &me.id) else { return bad(StatusCode::NOT_FOUND, "That card is not yours.") };
    let Some(login) = login_for(&form.card, &me.id) else {
        return bad(StatusCode::BAD_REQUEST, "Sign this card in first.");
    };
    let (Ok(url), Ok(home)) = (Url::parse(&form.url), Url::parse(&lib.url)) else {
        return bad(StatusCode::BAD_REQUEST, "Bad link.");
    };
    if url.domain().map(root) != home.domain().map(root) {
        return bad(StatusCode::BAD_REQUEST, "That link is not part of this library.");
    }
    let mut login = login;
    let first = match catalogs::get_public_as(&url, 4 * 1024 * 1024, Some(&login)).await {
        Ok(r) => Ok(r),
        // The library's token may have run out: sign in again once.
        Err(e) => match refresh(&form.card, &me.id).await {
            Some(fresh) => {
                login = fresh;
                catalogs::get_public_as(&url, 4 * 1024 * 1024, Some(&login)).await
            }
            None => Err(e),
        },
    };
    let (kind, body, at) = match first {
        Ok(r) => r,
        Err(e) => return bad(StatusCode::BAD_GATEWAY, &e),
    };
    let licence = if kind.contains("lcp.license") {
        body
    } else {
        let Some(l) = licence_link(&kind, &body, &at).and_then(|l| Url::parse(&l).ok()) else {
            return bad(StatusCode::BAD_GATEWAY, "The library did not send a loan for this book.");
        };
        match catalogs::get_public_as(&l, 1024 * 1024, Some(&login)).await {
            Ok((_, b, _)) => b,
            Err(e) => return bad(StatusCode::BAD_GATEWAY, &e),
        }
    };
    let Ok(lic) = serde_json::from_slice::<Value>(&licence) else {
        return bad(StatusCode::BAD_GATEWAY, "The library's loan was unreadable.");
    };
    let link = |rel: &str| lic["links"].as_array().into_iter().flatten()
        .find(|l| l["rel"] == rel).and_then(|l| l["href"].as_str()).map(str::to_string);
    // A Kobo opens Adobe books, not LCP ones: when kOpen is registered with
    // Adobe and knows the card, take the library's Adobe copy instead.
    let mut adobe_error = String::new();
    let mut book = None;
    let mut loan_id = url.path().split("/loans/").nth(1).and_then(|s| s.split(['.', '/']).next()).map(str::to_string);
    if let (true, Some((card, pin))) = (super::adobe::ready(&me.id), card_and_pin(&form.card, &me.id)) {
        let got = match adobe_ticket(&home, &card, &pin, loan_id.as_deref()).await {
            Ok((id, acsm)) => {
                loan_id = Some(id);
                super::adobe::fulfil(&me.id, &acsm).await
            }
            Err(e) => Err(e),
        };
        match got {
            Ok(b) => book = Some(b),
            Err(e) => adobe_error = e,
        }
    } else if !super::adobe::ready(&me.id) {
        adobe_error = "Sign in with your Adobe ID on the openDrive page first.".into();
    }
    let adobe = book.is_some();
    let book = match book {
        Some(b) => b,
        None => {
            let Some(file) = link("publication").and_then(|p| Url::parse(&p).ok()) else {
                return bad(StatusCode::BAD_GATEWAY, "The loan has no book in it.");
            };
            let book = match catalogs::get_public(&file, MAX_BOOK).await {
                Ok((_, b, _)) => b,
                Err(e) => return bad(StatusCode::BAD_GATEWAY, &e),
            };
            match tokio::task::spawn_blocking(move || with_licence(&book, &licence)).await {
                Ok(Ok(b)) => b,
                Ok(Err(e)) => return bad(StatusCode::BAD_GATEWAY, &e),
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }
    };
    let title: String = if form.title.trim().is_empty() { "Library loan".into() } else { form.title.trim().chars().take(100).collect() };
    let code = crate::drop::add_file(state, book, &format!("{title}.epub")).await;
    let loan = RemoteLoan {
        id: uuid::Uuid::new_v4().simple().to_string()[..10].to_string(),
        user: me.id,
        card: form.card,
        title: title.clone(),
        start: accounts::now(),
        due: lic["rights"]["end"].as_str().map(when).unwrap_or(0),
        status: link("status").unwrap_or_default(),
        loan: loan_id.unwrap_or_default(),
    };
    let due = loan.due;
    let mut l = loans();
    l.loans.push(loan);
    save_loans(&l);
    events::audit("borrowed from library", &title);
    Json(json!({ "status": code, "due": due, "adobe": adobe, "adobe_error": adobe_error })).into_response()
}


/// The title an Adobe ticket names (<dc:title>).
fn acsm_title(acsm: &[u8]) -> Option<String> {
    let t = String::from_utf8_lossy(acsm);
    let start = t.find("<dc:title")?;
    let rest = &t[start..];
    let body = &rest[rest.find('>')? + 1..];
    let title = body[..body.find("</dc:title>")?].trim();
    (!title.is_empty()).then(|| title.replace("&amp;", "&").replace("&apos;", "'").replace("&quot;", "\"").chars().take(100).collect())
}

/// Bring every current loan on the library's website to the Kobo as an
/// Adobe copy, skipping the ones already here.
async fn adobe_sync(State(state): State<Lib>, Path(id): Path<String>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let Some(lib) = own_card(&id, &me.id) else { return bad(StatusCode::NOT_FOUND, "That card is not yours.") };
    if !super::adobe::ready(&me.id) {
        return bad(StatusCode::BAD_REQUEST, "Sign in with your Adobe ID on the openDrive page first.");
    }
    let Some((card, pin)) = card_and_pin(&id, &me.id) else { return bad(StatusCode::BAD_REQUEST, "Sign this card in with its number and PIN first.") };
    let Ok(home) = Url::parse(&lib.url) else { return bad(StatusCode::BAD_REQUEST, "The library's address is broken.") };
    let (jar, links) = match web_loans(&home, &card, &pin).await {
        Ok(r) => r,
        Err(e) => return bad(StatusCode::BAD_GATEWAY, &e),
    };
    let have: Vec<String> = of(&me.id).into_iter().filter(|l| l.card == id && !l.loan.is_empty()).map(|l| l.loan).collect();
    let mut added = vec![];
    let mut failed = vec![];
    for (loan_id, url) in links {
        if have.contains(&loan_id) {
            continue;
        }
        let got = match fetch_acsm(&home, &jar, &url).await {
            Ok(acsm) => super::adobe::fulfil(&me.id, &acsm).await.map(|b| (acsm_title(&acsm), b)),
            Err(e) => Err(e),
        };
        match got {
            Ok((title, book)) => {
                let title = title.unwrap_or_else(|| "Library loan".into());
                crate::drop::add_file(state.clone(), book, &format!("{title}.epub")).await;
                let mut l = loans();
                l.loans.push(RemoteLoan {
                    id: uuid::Uuid::new_v4().simple().to_string()[..10].to_string(),
                    user: me.id.clone(),
                    card: id.clone(),
                    title: title.clone(),
                    start: accounts::now(),
                    due: 0,
                    status: String::new(),
                    loan: loan_id,
                });
                save_loans(&l);
                events::audit("brought library loan", &title);
                added.push(title);
            }
            Err(e) => failed.push(json!({ "loan": loan_id, "error": e })),
        }
    }
    Json(json!({ "added": added, "failed": failed })).into_response()
}
fn root(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    parts[parts.len().saturating_sub(2)..].join(".")
}

/// Return a loan early through the licence's status document. The device
/// stops opening the book once the library marks it returned.
async fn give_back(Path(id): Path<String>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let Some(loan) = loans().loans.iter().find(|l| l.id == id && l.user == me.id).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !loan.status.is_empty() {
        let Ok(url) = Url::parse(&loan.status) else { return bad(StatusCode::BAD_GATEWAY, "The loan's status link is broken.") };
        let doc = match catalogs::get_public(&url, 256 * 1024).await {
            Ok((_, b, _)) => serde_json::from_slice::<Value>(&b).unwrap_or_default(),
            Err(e) => return bad(StatusCode::BAD_GATEWAY, &e),
        };
        let ret = doc["links"].as_array().into_iter().flatten().find(|l| l["rel"] == "return")
            .and_then(|l| l["href"].as_str())
            .map(|h| h.split('{').next().unwrap_or(h).to_string());
        let Some(ret) = ret.and_then(|r| Url::parse(&r).ok()) else {
            return bad(StatusCode::BAD_REQUEST, "This library does not take early returns.");
        };
        if let Err(e) = catalogs::put_public(&ret).await {
            return bad(StatusCode::BAD_GATEWAY, &e);
        }
    }
    let mut l = loans();
    l.loans.retain(|x| x.id != id);
    save_loans(&l);
    events::audit("returned to library", &loan.title);
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests {

    #[test]
    fn reads_acsm_title() {
        let a = r#"<fulfillmentToken><metadata><dc:title xmlns:dc="x">L&apos;Elfe de Noël</dc:title></metadata></fulfillmentToken>"#.as_bytes();
        assert_eq!(acsm_title(a).as_deref(), Some("L'Elfe de Noël"));
        assert_eq!(acsm_title(b"<x/>"), None);
    }
    use super::*;

    #[test]
    fn licence_goes_in() {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file("mimetype", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"application/epub+zip").unwrap();
        let book = z.finish().unwrap().into_inner();
        let out = with_licence(&book, b"{}").unwrap();
        let mut a = zip::ZipArchive::new(Cursor::new(out)).unwrap();
        assert_eq!(a.by_index(0).unwrap().name().unwrap(), "mimetype");
        let mut s = String::new();
        a.by_name("META-INF/license.lcpl").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "{}");
    }

    #[test]
    fn finds_licence_link() {
        let base = Url::parse("https://example.org/feed").unwrap();
        let atom = format!(r#"<entry xmlns="http://www.w3.org/2005/Atom"><link rel="http://opds-spec.org/acquisition" type="{LICENCE}" href="/lic/1"/></entry>"#);
        assert_eq!(licence_link("application/atom+xml", atom.as_bytes(), &base).as_deref(), Some("https://example.org/lic/1"));
        assert_eq!(root("www.pretnumerique.ca"), "pretnumerique.ca");
        assert_eq!(token_of("opds://authorize/?access_token=abc.def&state=x"), "abc.def");
        assert_eq!(token_of(" abc "), "abc");
        let page = r#"<a class="x" href="https://m.pretnumerique.ca/loans/6b15aa?device_type=computer&amp;drm=lcp">PC</a>
            <a href="/loans/6b15aa?device_type=reader&amp;drm=acs4&amp;token=1">Liseuse</a>
            <a href="/loans/6b16bb?device_type=reader&amp;drm=acs4&amp;token=2">Liseuse</a>"#;
        let links = adobe_links(page, &Url::parse("https://m.pretnumerique.ca/my_profile/activity").unwrap());
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].0, "6b15aa");
        assert_eq!(links[1].1.as_str(), "https://m.pretnumerique.ca/loans/6b16bb?device_type=reader&drm=acs4&token=2");
    }
}
