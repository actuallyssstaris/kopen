// Store-style web pages: home shelves, search, book, series and author pages.
// One HTML shell; the script draws each page from /api/books.

use std::sync::{Arc, Mutex};

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::api_key,
    drop::authorised,
    kobo::reviews,
    library::{
        models::{book_id, LibraryState},
        progress,
    },
};

const PAGE: &str = include_str!("store.html");
const STYLE: &str = include_str!("store.css");
const SCRIPT: &str = include_str!("store.js");

pub fn create_web_router() -> Router<Arc<Mutex<LibraryState>>> {
    Router::new()
        .route("/store", get(page))
        .route("/store/{*rest}", get(page))
        .route("/store.css", get(style))
        .route("/store.js", get(script))
        .route("/api/books", get(books))
        .route("/api/books/{id}/review", put(review))
}

async fn page(headers: HeaderMap) -> Response {
    if !authorised(&headers) {
        return Redirect::to("/").into_response();
    }

    let key: String = api_key().chars().filter(|c| c.is_ascii_alphanumeric() || "-_.~".contains(*c)).collect();
    Html(PAGE.replace("{{KEY}}", &key)).into_response()
}

async fn style() -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], STYLE).into_response()
}

async fn script() -> Response {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        SCRIPT,
    )
        .into_response()
}

#[derive(Serialize)]
struct Series {
    id: String,
    name: String,
    number: f64,
}

#[derive(Serialize)]
struct Item {
    id: String,
    title: String,
    author: String,
    description: String,
    series: Option<Series>,
    format: &'static str,
    size: u64,
    added: u64,
    percent: f64,
    status: &'static str,
    rating: Option<u8>,
    review_title: String,
    review_body: String,
}

async fn books(State(library): State<Arc<Mutex<LibraryState>>>, headers: HeaderMap) -> Response {
    if !authorised(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let (path, books) = {
        let library = library
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (library.path.clone(), Arc::clone(&library.books))
    };
    let states = progress::snapshot(&path);

    let items: Vec<Item> = books
        .iter()
        .map(|book| {
            let id = book.id.to_string();
            let state = states.get(&id);
            let percent = state.map(|s| s.percent).unwrap_or(0.0);
            let status = match state {
                Some(s) if s.status == "Finished" || (s.status != "ReadyToRead" && s.percent >= 99.5) => "finished",
                Some(s) if s.percent > 0.0 && s.status != "ReadyToRead" => "reading",
                _ => "unread",
            };
            let review = reviews::get(&id).unwrap_or_default();

            Item {
                title: book.title.clone(),
                author: book.author.clone(),
                description: book.description.clone(),
                series: book.series.as_ref().map(|s| Series {
                    id: book_id(&format!("series|{}", s.name)).to_string(),
                    name: s.name.clone(),
                    number: s.number,
                }),
                format: book.format(),
                size: book.size,
                added: book
                    .modified
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
                percent,
                status,
                rating: review.rating,
                review_title: review.title,
                review_body: review.body,
                id,
            }
        })
        .collect();

    Json(items).into_response()
}

#[derive(Deserialize)]
struct ReviewForm {
    rating: Option<u8>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
}

async fn review(
    State(library): State<Arc<Mutex<LibraryState>>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(form): Json<ReviewForm>,
) -> Response {
    if !authorised(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let known = library
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .find_book_by_id(&id)
        .is_some();
    if !known {
        return StatusCode::NOT_FOUND.into_response();
    }

    reviews::set(&id, form.rating, form.title, form.body);
    StatusCode::NO_CONTENT.into_response()
}
