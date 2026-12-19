// Store capture. With KOBO_CAPTURE=1 every request the Kobo makes to kOpen's
// store address is written to DATA_DIR/capture/store-DATE.jsonl with the
// reply, and wishlist, reviews and recommendations go to the real store
// instead of kOpen's stand-ins. Secrets are masked; the log stays here.

use std::io::Write;

use axum::{
    body::{to_bytes, Body},
    extract::Request,
    middleware::Next,
    response::Response,
};
use serde_json::json;

use super::overdrive::{body_log, header_log};
use crate::accounts;

pub fn enabled() -> bool {
    std::env::var("KOBO_CAPTURE").is_ok_and(|v| v == "1" || v == "true")
}

const LIMIT: usize = 8 * 1024 * 1024;

pub async fn log(request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let sent = to_bytes(body, LIMIT).await.unwrap_or_default();
    let method = parts.method.to_string();
    let path = parts.uri.path().to_string();
    let query = parts.uri.query().unwrap_or("").to_string();
    let sent_headers = header_log(&parts.headers);
    let request = Request::from_parts(parts, Body::from(sent.clone()));

    let response = next.run(request).await;
    let (parts, body) = response.into_parts();
    let got = to_bytes(body, LIMIT).await.unwrap_or_default();
    let gzip = parts.headers.get("content-encoding").is_some_and(|v| v == "gzip");
    let shown = if gzip {
        let mut out = Vec::new();
        let _ = std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&got[..]), &mut out);
        out
    } else {
        got.to_vec()
    };

    write(json!({
        "at": chrono::Local::now().to_rfc3339(),
        "method": method, "path": path, "query": query,
        "request": { "headers": sent_headers, "body": body_log(&sent) },
        "status": parts.status.as_u16(),
        "response": { "headers": header_log(&parts.headers), "body": body_log(&shown) },
    }));
    Response::from_parts(parts, Body::from(got))
}

fn write(entry: serde_json::Value) {
    let dir = accounts::data_dir().join("capture");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(format!("store-{}.jsonl", chrono::Local::now().format("%Y-%m-%d")));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{entry}");
    }
}
