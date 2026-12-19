// openDrive: Adobe-protected library loans (.acsm).
//
// kOpen registers itself as a reading device on the person's Adobe ID
// (now called a ByteBooks ID) with libgourou's adept_activate, then turns
// each loan's .acsm ticket into the protected EPUB with acsmdownloader. The
// book stays encrypted: the Kobo opens it once it is authorized with the
// same ID in Adobe Digital Editions. The password is used once and not kept.

use std::{path::PathBuf, time::Duration};

use axum::{
    extract::Multipart,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::put,
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use tokio::process::Command;

use crate::accounts::{self, data_dir, events};

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/lending/adobe", put(register).get(status).delete(forget))
        .route("/api/lending/adobe/kobo", put(import_kobo))
}

fn bin(name: &str) -> PathBuf {
    std::env::var("ADEPT_BIN").map(PathBuf::from).unwrap_or_else(|_| "/usr/local/bin".into()).join(name)
}

fn dir(user: &str) -> PathBuf {
    let safe: String = user.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    data_dir().join("adept").join(safe)
}

/// Whether this person's kOpen is registered with Adobe.
pub fn ready(user: &str) -> bool {
    dir(user).join("activation.xml").exists()
}

/// The Adobe ID this person registered with, read from the activation.
fn who(user: &str) -> String {
    let xml = std::fs::read_to_string(dir(user).join("activation.xml")).unwrap_or_default();
    xml.split("<adept:username").nth(1)
        .and_then(|s| s.split('>').nth(1))
        .and_then(|s| s.split('<').next())
        .unwrap_or("")
        .to_string()
}

async fn status() -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let source = if dir(&me.id).join("from-reader").exists() { "kobo" } else { "adobe" };
    Json(json!({ "ready": ready(&me.id), "id": who(&me.id), "source": source })).into_response()
}

#[derive(Deserialize)]
struct Register {
    username: String,
    password: String,
}

fn last_line(out: &[u8]) -> String {
    String::from_utf8_lossy(out).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(200).collect()
}

async fn register(Json(form): Json<Register>) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let (user, pass) = (form.username.trim(), form.password.as_str());
    if user.is_empty() || pass.is_empty() || user.len() > 200 || pass.len() > 200 {
        return (StatusCode::BAD_REQUEST, "Enter your Adobe ID email and password.").into_response();
    }
    let d = dir(&me.id);
    let _ = std::fs::remove_dir_all(&d);
    if let Some(p) = d.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    // adept_activate makes the folder itself; -r gives kOpen its own device
    // serial instead of one taken from this machine.
    let run = Command::new(bin("adept_activate"))
        .args(["-u", user, "-p", pass, "-r", "-O"])
        .arg(&d)
        .kill_on_drop(true)
        .output();
    let out = match tokio::time::timeout(Duration::from_secs(90), run).await {
        Ok(Ok(o)) => o,
        Ok(Err(_)) => return (StatusCode::INTERNAL_SERVER_ERROR, "The Adobe tools are missing from this kOpen.").into_response(),
        Err(_) => return (StatusCode::GATEWAY_TIMEOUT, "Adobe did not answer.").into_response(),
    };
    if !out.status.success() || !ready(&me.id) {
        let _ = std::fs::remove_dir_all(&d);
        let why = last_line(&out.stderr);
        let why = if why.is_empty() { last_line(&out.stdout) } else { why };
        return (StatusCode::BAD_GATEWAY, format!("Adobe did not accept that sign-in. {why}")).into_response();
    }
    events::audit("registered with Adobe", user);
    Json(json!({ "ready": true, "id": who(&me.id) })).into_response()
}

async fn forget() -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let _ = std::fs::remove_dir_all(dir(&me.id));
    StatusCode::NO_CONTENT.into_response()
}

/// Turn an .acsm ticket into the Adobe-protected book.
pub async fn fulfil(user: &str, acsm: &[u8]) -> Result<Vec<u8>, String> {
    if !ready(user) {
        return Err("kOpen is not registered with Adobe.".into());
    }
    let work = data_dir().join("adept").join(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&work).map_err(|_| "Could not make a work folder.")?;
    let result = async {
        std::fs::write(work.join("loan.acsm"), acsm).map_err(|_| "Could not save the ticket.")?;
        let run = Command::new(bin("acsmdownloader"))
            .arg("-D").arg(dir(user))
            .arg("-o").arg(work.join("book.epub"))
            .arg(work.join("loan.acsm"))
            .current_dir(&work)
            .kill_on_drop(true)
            .output();
        let out = match tokio::time::timeout(Duration::from_secs(300), run).await {
            Ok(Ok(o)) => o,
            Ok(Err(_)) => return Err("The Adobe tools are missing from this kOpen.".to_string()),
            Err(_) => return Err("The book took too long to download.".to_string()),
        };
        match std::fs::read(work.join("book.epub")) {
            Ok(b) if out.status.success() && !b.is_empty() => Ok(b),
            _ => Err(format!("Adobe did not hand over the book. {}", last_line(&out.stderr))),
        }
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// The Kobo keeps its device key in a Qt settings file:
/// `salt=@ByteArray(...)` with `\xNN`, `\\` and `\"` escapes. Adobe's key is
/// 16 bytes; the file libgourou wants holds those bytes raw.
fn kobo_salt(file: &[u8]) -> Option<Vec<u8>> {
    let text = String::from_utf8_lossy(file);
    let body = text
        .lines()
        .find_map(|line| {
            let value = line.trim().strip_prefix("salt=")?.trim_matches('"');
            value.strip_prefix("@ByteArray(")?.strip_suffix(')')
        })?;
    let mut out = Vec::new();
    let mut rest = body.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if first != b'\\' {
            out.push(first);
            rest = tail;
            continue;
        }
        match tail.split_first() {
            Some((b'x', hex)) => {
                let len = hex.iter().take(2).take_while(|c| c.is_ascii_hexdigit()).count();
                if len == 0 {
                    return None;
                }
                let digits = std::str::from_utf8(&hex[..len]).ok()?;
                out.push(u8::from_str_radix(digits, 16).ok()?);
                rest = &hex[len..];
            }
            Some((&escaped, tail)) => {
                out.push(escaped);
                rest = tail;
            }
            None => return None,
        }
    }
    (out.len() == 16).then_some(out)
}

/// The salt as libgourou wants it, from either file the Kobo may hold.
fn salt_bytes(file: &[u8]) -> Option<Vec<u8>> {
    if file.len() == 16 {
        return Some(file.to_vec());
    }
    kobo_salt(file)
}

/// Take over the Adobe authorization the Kobo already has, instead of
/// signing in again. The reader keeps working: this is the same device as
/// far as Adobe is concerned, and no second device is used up.
///
/// The three files come off the Kobo over USB:
///   `.adobe-digital-editions/activation.xml`, `.../device.xml` and
///   `.kobo/device.salt.conf`.
async fn import_kobo(mut form: Multipart) -> Response {
    let Some(me) = accounts::current() else { return StatusCode::UNAUTHORIZED.into_response() };
    let (mut activation, mut device, mut salt) = (Vec::new(), Vec::new(), Vec::new());
    while let Ok(Some(field)) = form.next_field().await {
        let name = field.name().unwrap_or_default().to_string();
        let Ok(bytes) = field.bytes().await else {
            return (StatusCode::BAD_REQUEST, "A file did not arrive whole.").into_response();
        };
        if bytes.len() > 256 * 1024 {
            return (StatusCode::BAD_REQUEST, "That is not one of the Kobo's Adobe files.").into_response();
        }
        match name.as_str() {
            "activation" => activation = bytes.to_vec(),
            "device" => device = bytes.to_vec(),
            "salt" => salt = bytes.to_vec(),
            _ => {}
        }
    }
    let Some(salt) = salt_bytes(&salt) else {
        return (StatusCode::BAD_REQUEST, "device.salt.conf is missing or does not hold a device key.").into_response();
    };
    let text = String::from_utf8_lossy(&activation);
    if !text.contains("<adept:username") || !text.contains("<activationToken") {
        return (StatusCode::BAD_REQUEST, "activation.xml is missing, or the Kobo is not authorized with an Adobe ID.").into_response();
    }
    if !String::from_utf8_lossy(&device).contains("<deviceSerial") {
        return (StatusCode::BAD_REQUEST, "device.xml is missing.").into_response();
    }

    let d = dir(&me.id);
    let _ = std::fs::remove_dir_all(&d);
    if std::fs::create_dir_all(&d).is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Could not make a folder for it.").into_response();
    }
    for (file, bytes) in [("device.xml", &device), ("devicesalt", &salt), ("activation.xml", &activation)] {
        if std::fs::write(d.join(file), bytes).is_err() {
            let _ = std::fs::remove_dir_all(&d);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Could not save it.").into_response();
        }
    }
    let _ = std::fs::write(d.join("from-reader"), b"kobo");
    events::audit("took over the reader's Adobe authorization", &who(&me.id));
    Json(json!({ "ready": true, "id": who(&me.id), "source": "kobo" })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_kobo_salt() {
        let conf = b"[General]\nsalt=\"@ByteArray(h;@5\\xfc\\x65\\x62;\\xa3z\\xe9~\\xbcy\\xac\\x9f)\"\n";
        let salt = kobo_salt(conf).expect("a key");
        assert_eq!(salt.len(), 16);
        assert_eq!(&salt[..4], b"h;@5");
        assert_eq!(&salt[4..7], &[0xfc, 0x65, 0x62]);
    }

    #[test]
    fn turns_down_anything_else() {
        assert!(kobo_salt(b"[General]\n").is_none());
        assert!(kobo_salt(b"salt=\"@ByteArray(\\x01)\"").is_none());
        assert!(salt_bytes(b"nope").is_none());
        assert_eq!(salt_bytes(&[7u8; 16]).as_deref(), Some(&[7u8; 16][..]));
    }
}
