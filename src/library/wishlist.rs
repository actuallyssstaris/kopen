// Books people would like to read. Everyone keeps their own list; admins see
// every wish, so the list doubles as a request queue for the shared library.

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock},
};

use axum::{
    extract::{Path, Query},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::accounts::{self, data_dir};

#[derive(Clone, Serialize, Deserialize)]
pub struct Wish {
    pub id: String,
    pub user: String,
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub cover_id: Option<i64>,
    #[serde(default)]
    pub note: String,
    pub added: u64,
    /// The library book it points at, when wished from a Kobo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book: Option<String>,
}

/// Book ids on a user's list that came from (or match) the Kobo, with the date added.
pub fn kobo_items(user: &str) -> Vec<(String, u64)> {
    all()
        .iter()
        .filter(|w| w.user == user)
        .filter_map(|w| Some((w.book.clone()?, w.added)))
        .collect()
}

pub fn kobo_add(user: &str, book: &str, title: &str, author: &str) {
    let mut wishes = all();
    if wishes.iter().any(|w| w.user == user && w.book.as_deref() == Some(book)) {
        return;
    }
    wishes.push(Wish {
        id: accounts::random_hex(1)[..12].to_string(),
        user: user.to_string(),
        title: title.chars().take(300).collect(),
        author: author.chars().take(300).collect(),
        cover_id: None,
        note: String::new(),
        added: now(),
        book: Some(book.to_string()),
    });
    save(&wishes);
}

pub fn kobo_remove(user: &str, book: &str) {
    let mut wishes = all();
    let before = wishes.len();
    wishes.retain(|w| !(w.user == user && w.book.as_deref() == Some(book)));
    if wishes.len() != before {
        save(&wishes);
    }
}

fn file() -> PathBuf {
    data_dir().join("wishlist.json")
}

fn all() -> MutexGuard<'static, Vec<Wish>> {
    static ALL: OnceLock<Mutex<Vec<Wish>>> = OnceLock::new();
    ALL.get_or_init(|| {
        Mutex::new(
            fs::read(file())
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default(),
        )
    })
    .lock()
    .unwrap_or_else(|p| p.into_inner())
}

fn save(list: &[Wish]) {
    let _ = fs::create_dir_all(data_dir());
    if let Ok(bytes) = serde_json::to_vec_pretty(list) {
        let tmp = file().with_extension("tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, file());
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/wishlist", get(list).post(add))
        .route("/api/wishlist/{id}", delete(remove))
        .route("/api/wishlist/{id}/added", axum::routing::post(fulfilled))
        .route("/api/openlibrary", get(find))
        .route("/api/wishlist-settings", get(settings).put(set_settings))
}

fn username(id: &str) -> String {
    accounts::find(id).map(|u| u.username).unwrap_or_default()
}

async fn list() -> Response {
    let Some(me) = accounts::current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let wishes = all();
    let shown: Vec<_> = wishes
        .iter()
        .filter(|w| me.admin || w.user == me.id)
        .map(|w| {
            json!({
                "id": w.id, "title": w.title, "author": w.author, "cover_id": w.cover_id,
                "note": w.note, "added": w.added, "mine": w.user == me.id,
                "username": if me.admin { username(&w.user) } else { String::new() },
            })
        })
        .collect();
    Json(shown).into_response()
}

#[derive(Deserialize)]
struct WishForm {
    title: String,
    #[serde(default)]
    author: String,
    cover_id: Option<i64>,
    #[serde(default)]
    note: String,
}

async fn add(Json(form): Json<WishForm>) -> Response {
    let Some(me) = accounts::current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let title: String = form.title.trim().chars().take(300).collect();
    if title.is_empty() {
        return (StatusCode::BAD_REQUEST, "Give a title.").into_response();
    }
    let mut wishes = all();
    if wishes.iter().filter(|w| w.user == me.id).count() >= 500 {
        return (StatusCode::CONFLICT, "Your wishlist is full.").into_response();
    }
    if wishes.iter().any(|w| w.user == me.id && w.title.eq_ignore_ascii_case(&title)) {
        return (StatusCode::CONFLICT, "Already on your wishlist.").into_response();
    }
    let wish = Wish {
        id: accounts::random_hex(1)[..12].to_string(),
        user: me.id,
        title,
        author: form.author.trim().chars().take(300).collect(),
        cover_id: form.cover_id.filter(|c| *c > 0),
        note: form.note.trim().chars().take(1000).collect(),
        added: now(),
        book: None,
    };
    wishes.push(wish.clone());
    save(&wishes);
    Json(json!({ "id": wish.id })).into_response()
}

async fn remove(Path(id): Path<String>) -> Response {
    let Some(me) = accounts::current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let mut wishes = all();
    let before = wishes.len();
    wishes.retain(|w| !(w.id == id && (me.admin || w.user == me.id)));
    if wishes.len() == before {
        return StatusCode::NOT_FOUND.into_response();
    }
    save(&wishes);
    StatusCode::NO_CONTENT.into_response()
}

/// An admin added the wished-for book: tell the person and clear the wish.
async fn fulfilled(Path(id): Path<String>) -> Response {
    if !accounts::current().is_some_and(|w| w.admin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut wishes = all();
    let Some(at) = wishes.iter().position(|w| w.id == id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let wish = wishes.remove(at);
    save(&wishes);
    drop(wishes);
    accounts::events::notify(&wish.user, &format!("\"{}\" is in the library now.", wish.title));
    accounts::events::audit("wish added", &wish.title);
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct FindQuery {
    q: String,
}

async fn find(Query(query): Query<FindQuery>) -> Response {
    if accounts::current().is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !open_search() {
        return (StatusCode::FORBIDDEN, "Your admin limited wishes to books in the store.").into_response();
    }
    if query.q.trim().len() < 2 {
        return Json(Vec::<()>::new()).into_response();
    }
    match super::edits::search(query.q.trim()).await {
        Some(list) => Json(list).into_response(),
        None => (StatusCode::BAD_GATEWAY, "Open Library did not answer.").into_response(),
    }
}

/// One person's wishes, for their data export.
pub fn of(user: &str) -> Vec<serde_json::Value> {
    all()
        .iter()
        .filter(|w| w.user == user)
        .map(|w| json!({ "title": w.title, "author": w.author, "note": w.note, "added": w.added }))
        .collect()
}

// Admin choice: wish for any book (Open Library search) or only for books in this store.
fn settings_file() -> PathBuf {
    data_dir().join("wishlist-settings.json")
}

fn open_search() -> bool {
    fs::read(settings_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("scope").and_then(|s| s.as_str()).map(|s| s != "store"))
        .unwrap_or(true)
}

async fn settings() -> Response {
    if accounts::current().is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({ "scope": if open_search() { "all" } else { "store" } })).into_response()
}

#[derive(Deserialize)]
struct SettingsForm {
    scope: String,
}

async fn set_settings(Json(form): Json<SettingsForm>) -> Response {
    let Some(me) = accounts::current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !me.admin {
        return StatusCode::FORBIDDEN.into_response();
    }
    let scope = if form.scope == "store" { "store" } else { "all" };
    let _ = fs::create_dir_all(data_dir());
    if fs::write(settings_file(), json!({ "scope": scope }).to_string()).is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Could not save.").into_response();
    }
    Json(json!({ "scope": scope })).into_response()
}
