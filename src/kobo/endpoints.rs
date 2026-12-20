use std::sync::{Arc, Mutex, OnceLock};

use crate::{
    auth::public_base,
    library::models::LibraryState,
};

use super::{
    library::create_library_router,
    shelf, store,
};

use axum::{
    body::Bytes,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get},
    Router,
};
use serde_json::Value;
use tracing::info;

const INITIALIZATION_DATA: &str = include_str!("./data/initialization.json");

pub fn create_kobo_router() -> Router<Arc<Mutex<LibraryState>>> {
    if store::enabled() {
        info!("kobo store: on, unknown requests go to storeapi.kobo.com");

        if super::capture::enabled() {
            info!("kobo capture: on, writing store traffic to DATA_DIR/capture");
            return Router::new()
                .route("/initialization", get(handle_store_initialization))
                .nest("/library", create_library_router())
                .fallback(store::forward)
                .layer(axum::middleware::from_fn(super::capture::log));
        }

        return Router::new()
            .route("/initialization", get(handle_store_initialization))
            .route("/products", any(shelf::products))
            .route("/products/{*rest}", any(shelf::products))
            .route("/user/recommendations", get(shelf::empty_page))
            .route("/user/wishlist", get(shelf::empty_page))
            .route("/user/reviews", get(shelf::user_reviews))
            .nest("/library", create_library_router())
            .fallback(store::forward);
    }

    info!("kobo store: off, kOpen answers every Kobo service itself");
    Router::new()
        .merge(super::standalone::routes())
        .route("/initialization", get(handle_initialization))
        .route("/products", any(shelf::products))
        .route("/products/{*rest}", any(shelf::products))
        .route("/user/recommendations", get(shelf::empty_page))
        .route("/user/recommendations/{*_}", get(shelf::empty_page))
        .route("/user/reviews", get(shelf::user_reviews))
        .nest("/library", create_library_router())
        .fallback(stub)
}

async fn handle_initialization() -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    headers.insert("x-kobo-apitoken", HeaderValue::from_static("e30="));

    (headers, initialization()).into_response()
}

// Kobo's own resource list, with sync and covers pointed back at us.
async fn handle_store_initialization(headers: HeaderMap) -> Response {
    let reply = store::send(
        Method::GET,
        "/initialization",
        &store::without_gzip(&headers),
        Bytes::new(),
    )
    .await;

    let Some(reply) = reply.filter(|reply| reply.status().is_success()) else {
        return handle_initialization().await;
    };

    let token = reply.headers().get("x-kobo-apitoken").cloned();
    let Ok(mut root) = reply.json::<Value>().await else {
        return handle_initialization().await;
    };

    patch(&mut root);

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    if let Some(token) = token {
        headers.insert("x-kobo-apitoken", token);
    }

    (headers, root.to_string()).into_response()
}

// Built once with a placeholder; each user gets their own token in the URLs.
fn initialization() -> String {
    static INITIALIZED: OnceLock<String> = OnceLock::new();

    INITIALIZED
        .get_or_init(|| {
            let mut root: Value =
                serde_json::from_str(INITIALIZATION_DATA).unwrap_or(Value::Null);
            localize(&mut root, TOKEN_SLOT);
            patch_with(&mut root, TOKEN_SLOT);
            root.to_string()
        })
        .replace(TOKEN_SLOT, &crate::accounts::token())
}

const TOKEN_SLOT: &str = "__kopen_token__";

// Without the store, nothing should reach Kobo: its API comes to us and its
// web pages open kOpen instead.
fn localize(root: &mut Value, key: &str) {
    let base = public_base();
    let api = format!("{base}/{key}/kobo/v1");
    let Some(resources) = root.get_mut("Resources").and_then(Value::as_object_mut) else {
        return;
    };
    for value in resources.values_mut() {
        let Some(text) = value.as_str() else { continue };
        let local = if let Some(rest) = text.strip_prefix("https://storeapi.kobo.com/v1") {
            format!("{api}{rest}")
        } else if [
            "kobo.com",
            "kobobooks.com",
            "kbdownload1-a.akamaihd.net",
            "rakuten.co.jp",
            "zopim.com",
        ]
        .iter()
        .any(|host| {
            text.split("//")
                .nth(1)
                .and_then(|rest| rest.split(['/', ':']).next())
                .is_some_and(|h| h == *host || h.ends_with(&format!(".{host}")))
        }) {
            format!("{base}/")
        } else {
            continue;
        };
        *value = Value::String(local);
    }
}

fn patch(root: &mut Value) {
    patch_with(root, &crate::accounts::token());
}

fn patch_with(root: &mut Value, key: &str) {
    let base = public_base();

    if let Some(resources) = root.get_mut("Resources").and_then(Value::as_object_mut) {
        resources.insert("image_host".to_string(), Value::String(base.to_string()));
        resources.insert(
            "image_url_template".to_string(),
            Value::String(format!(
                "{base}/{key}/covers/{{ImageId}}/{{width}}/{{height}}/false/image.jpg"
            )),
        );
        resources.insert(
            "image_url_quality_template".to_string(),
            Value::String(format!(
                "{base}/{key}/covers/{{ImageId}}/{{width}}/{{height}}/{{Quality}}/{{isGreyscale}}/image.jpg"
            )),
        );
        resources.insert(
            "library_sync".to_string(),
            Value::String(format!("{base}/{key}/kobo/v1/library/sync")),
        );
        super::overdrive::patch(resources, key);
    }
}

// Kobo services kOpen has nothing to say about still want an answer, not an
// error. A path that repeats the API prefix is a routing mistake, though, so
// that one is left to fail.
async fn stub(uri: axum::http::Uri) -> (StatusCode, &'static str) {
    if uri.path().trim_start_matches('/').starts_with("v1/") {
        return (StatusCode::NOT_FOUND, "{}");
    }
    (StatusCode::OK, "{}")
}
