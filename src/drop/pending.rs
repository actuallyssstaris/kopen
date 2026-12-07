// Books members sent in, waiting for an admin to add or turn them down.
// They live outside the library, so nobody syncs them before that.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::{
    extract::{Path as Route, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::info;

use crate::{
    accounts::{self, current},
    library::models::{refresh, unique, LibraryState},
};

type Library = Arc<Mutex<LibraryState>>;

pub fn router() -> Router<Library> {
    Router::new()
        .route("/api/uploads", get(mine))
        .route("/api/admin/pending", get(all))
        .route("/api/admin/pending/{user}/{file}/approve", post(approve))
        .route("/api/admin/pending/{user}/{file}", delete(reject))
        .route("/api/admin/settings", get(settings).put(set_settings))
}

fn root() -> PathBuf {
    accounts::data_dir().join("pending")
}

pub fn folder_for_me() -> PathBuf {
    root().join(current().map(|w| w.id).unwrap_or_default())
}

fn listing(only: Option<&str>) -> Vec<Value> {
    let names: std::collections::HashMap<String, String> = accounts::lock()
        .users
        .iter()
        .map(|u| (u.id.clone(), u.username.clone()))
        .collect();
    let mut out = Vec::new();

    let Ok(users) = std::fs::read_dir(root()) else {
        return out;
    };
    for user in users.flatten() {
        let id = user.file_name().to_string_lossy().into_owned();
        if only.is_some_and(|o| o != id) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(user.path()) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.ends_with(".part") || name.starts_with('.') {
                continue;
            }
            let meta = file.metadata().ok();
            out.push(json!({
                "user": id,
                "username": names.get(&id).cloned().unwrap_or_else(|| "deleted user".into()),
                "file": name,
                "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                "added": meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            }));
        }
    }
    out.sort_by(|a, b| a["added"].as_u64().cmp(&b["added"].as_u64()));
    out
}

fn is_admin() -> bool {
    current().is_some_and(|w| w.admin)
}

/// A file in the queue, if the names are safe.
fn located(user: &str, file: &str) -> Option<PathBuf> {
    let user_ok = !user.is_empty() && user.chars().all(|c| c.is_ascii_hexdigit());
    let name = super::safe_name(file).filter(|n| n == file)?;
    let path = root().join(user).join(name);
    (user_ok && path.is_file()).then_some(path)
}

async fn mine() -> Response {
    let Some(who) = current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    Json(json!({
        "can_upload": accounts::upload_mode().is_some(),
        "reviewed": matches!(accounts::upload_mode(), Some(accounts::Upload::Queued)),
        "pending": listing(Some(&who.id)),
    }))
    .into_response()
}

async fn all() -> Response {
    if !is_admin() {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(listing(None)).into_response()
}

async fn approve(State(library): State<Library>, Route((user, file)): Route<(String, String)>) -> Response {
    if !is_admin() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(source) = located(&user, &file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let library_path = library.lock().unwrap_or_else(|p| p.into_inner()).path.clone();
    let target = unique(Path::new(&library_path), &file).await;

    if let Err(error) = super::atomic_copy(&source, &target).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response();
    }
    let _ = tokio::fs::remove_file(&source).await;
    info!("approved upload {file}");
    refresh(library).await;
    StatusCode::NO_CONTENT.into_response()
}

async fn reject(Route((user, file)): Route<(String, String)>) -> Response {
    if !is_admin() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(source) = located(&user, &file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let _ = tokio::fs::remove_file(&source).await;
    info!("rejected upload {file}");
    StatusCode::NO_CONTENT.into_response()
}

async fn settings() -> Response {
    if !is_admin() {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(json!({ "uploads": accounts::lock().uploads })).into_response()
}

#[derive(Deserialize)]
struct Settings {
    uploads: accounts::UploadPolicy,
}

async fn set_settings(Json(body): Json<Settings>) -> Response {
    if !is_admin() {
        return StatusCode::FORBIDDEN.into_response();
    }
    accounts::change(|book| book.uploads = body.uploads);
    StatusCode::NO_CONTENT.into_response()
}
