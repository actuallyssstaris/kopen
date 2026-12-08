// Sleep screens for the Kobo.
//
// Everyone keeps their own set. Pictures come from open art collections,
// from a link, or from an upload. Each one is cropped to the reader's screen
// once, here, so the device only downloads a finished JPEG. WayPoint on the
// Kobo copies the set into .kobo/screensaver, where Nickel picks one at random.

use std::{
    fs,
    io::Cursor,
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock},
};

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use image::{imageops::FilterType, DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::catalogs::get_public;
use crate::accounts::{self, data_file, INNER};

const MAX_SOURCE: usize = 25 * 1024 * 1024;
const MAX_PAGE: usize = 3 * 1024 * 1024;
const MAX_SIDE: u32 = 12_000;
const MAX_ITEMS: usize = 300;

pub struct Screen {
    pub id: &'static str,
    pub name: &'static str,
    pub w: u32,
    pub h: u32,
    pub colour: bool,
}

pub const SCREENS: &[Screen] = &[
    Screen { id: "clara-colour", name: "Kobo Clara Colour", w: 1072, h: 1448, colour: true },
    Screen { id: "clara", name: "Kobo Clara BW / 2E / HD", w: 1072, h: 1448, colour: false },
    Screen { id: "libra-colour", name: "Kobo Libra Colour", w: 1264, h: 1680, colour: true },
    Screen { id: "libra", name: "Kobo Libra 2 / H2O", w: 1264, h: 1680, colour: false },
    Screen { id: "sage", name: "Kobo Sage", w: 1440, h: 1920, colour: false },
    Screen { id: "elipsa", name: "Kobo Elipsa / Aura One", w: 1404, h: 1872, colour: false },
    Screen { id: "nia", name: "Kobo Nia", w: 758, h: 1024, colour: false },
    Screen { id: "kindle-pw", name: "Kindle Paperwhite 11/12", w: 1236, h: 1648, colour: false },
    Screen { id: "kindle", name: "Kindle 300 ppi 6\"", w: 1072, h: 1448, colour: false },
];

fn screen(id: &str) -> &'static Screen {
    SCREENS.iter().find(|s| s.id == id).unwrap_or(&SCREENS[0])
}

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    screen: String,
    gray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { screen: SCREENS[0].id.into(), gray: false }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Saver {
    id: String,
    title: String,
    #[serde(default)]
    credit: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    source: String,
    added: u64,
    /// Where the crop sits, 0..1 on each axis.
    fx: f32,
    fy: f32,
    /// "fill" crops to the screen, "fit" shows the whole picture on a border.
    fit: String,
    /// Paper colour around a "fit" picture.
    #[serde(default)]
    dark: bool,
    /// Copied to the reader.
    on: bool,
    /// Bumped on every render, so the reader notices changes.
    rev: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    settings: Settings,
    #[serde(default)]
    items: Vec<Saver>,
}

fn dir() -> PathBuf {
    data_file("screensavers")
}

fn lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|p| p.into_inner())
}

fn load() -> Index {
    fs::read(dir().join("index.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn store(index: &Index) {
    let _ = fs::create_dir_all(dir());
    if let Ok(bytes) = serde_json::to_vec_pretty(index) {
        let tmp = dir().join("index.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, dir().join("index.json"));
        }
    }
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

fn file_name(s: &Saver) -> String {
    format!("kopen-{}-{}.jpg", s.id, s.rev)
}

pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/screensavers", get(list).post(add_link))
        .route("/api/screensavers/settings", put(settings))
        .route("/api/screensavers/find", get(find))
        .route("/api/screensavers/peek", get(peek))
        .route(
            "/api/screensavers/upload",
            post(upload).layer(DefaultBodyLimit::max(MAX_SOURCE)),
        )
        .route("/api/screensavers/{id}", put(edit).delete(remove))
        .route("/api/screensavers/{id}/image", get(image_web))
        .route("/api/screensavers/{id}/source", get(source_web))
        .route(&format!("{INNER}/screensavers/list"), get(device_list))
        .route(&format!("{INNER}/screensavers/file/{{name}}"), get(device_file))
}

fn me() -> Result<(), Response> {
    accounts::current().map(|_| ()).ok_or_else(|| StatusCode::UNAUTHORIZED.into_response())
}

fn bad(text: impl Into<String>) -> Response {
    (StatusCode::BAD_REQUEST, text.into()).into_response()
}

fn view(index: &Index) -> Value {
    let s = screen(&index.settings.screen);
    json!({
        "settings": index.settings,
        "screen": { "id": s.id, "name": s.name, "w": s.w, "h": s.h, "colour": s.colour },
        "screens": SCREENS.iter().map(|s| json!({ "id": s.id, "name": s.name, "w": s.w, "h": s.h, "colour": s.colour })).collect::<Vec<_>>(),
        "items": index.items,
    })
}

async fn list() -> Response {
    if let Err(r) = me() {
        return r;
    }
    let index = accounts::blocking(|| {
        let _g = lock();
        load()
    })
    .await
    .unwrap_or_default();
    Json(view(&index)).into_response()
}

// ---- rendering ----

fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Not a picture.")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    match reader.format() {
        Some(ImageFormat::Jpeg | ImageFormat::Png) => {}
        _ => return Err("Use a JPEG or PNG picture.".into()),
    }
    reader.decode().map_err(|_| "That picture could not be read.".to_string())
}

fn render(src: &DynamicImage, settings: &Settings, s: &Saver) -> RgbImage {
    let screen = screen(&settings.screen);
    let (w, h) = (screen.w, screen.h);
    let (iw, ih) = src.dimensions();

    let out = if s.fit == "fit" {
        let scale = (w as f32 / iw as f32).min(h as f32 / ih as f32);
        let (nw, nh) = (((iw as f32 * scale).round() as u32).max(1), ((ih as f32 * scale).round() as u32).max(1));
        let small = src.resize_exact(nw, nh, FilterType::Lanczos3).to_rgb8();
        let paper = if s.dark { Rgb([0, 0, 0]) } else { Rgb([255, 255, 255]) };
        let mut canvas = RgbImage::from_pixel(w, h, paper);
        image::imageops::overlay(&mut canvas, &small, ((w - nw) / 2) as i64, ((h - nh) / 2) as i64);
        canvas
    } else {
        let scale = (w as f32 / iw as f32).max(h as f32 / ih as f32);
        let (nw, nh) = (((iw as f32 * scale).ceil() as u32).max(w), ((ih as f32 * scale).ceil() as u32).max(h));
        let big = src.resize_exact(nw, nh, FilterType::Lanczos3);
        let x = ((nw - w) as f32 * s.fx.clamp(0.0, 1.0)).round() as u32;
        let y = ((nh - h) as f32 * s.fy.clamp(0.0, 1.0)).round() as u32;
        big.crop_imm(x, y, w, h).to_rgb8()
    };

    if settings.gray || !screen.colour {
        DynamicImage::ImageLuma8(DynamicImage::ImageRgb8(out).to_luma8()).to_rgb8()
    } else {
        out
    }
}

fn write_jpeg(img: &RgbImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
        .encode_image(img)
        .map_err(|_| "Could not save the picture.".to_string())?;
    Ok(out)
}

/// Draws one screensaver from its kept source file.
fn redraw(settings: &Settings, s: &mut Saver) -> Result<(), String> {
    let bytes = fs::read(dir().join(format!("{}.src", s.id))).map_err(|_| "Source picture is gone.")?;
    let img = decode(&bytes)?;
    s.rev = accounts::now().max(s.rev + 1);
    let jpeg = write_jpeg(&render(&img, settings, s))?;
    fs::write(dir().join(format!("{}.jpg", s.id)), jpeg).map_err(|_| "Could not save the picture.".to_string())
}

struct New {
    title: String,
    credit: String,
    link: String,
    source: String,
    fx: f32,
    fy: f32,
    fit: String,
    dark: bool,
}

fn keep(bytes: Vec<u8>, new: New) -> Result<Saver, String> {
    decode(&bytes)?;
    let _g = lock();
    let mut index = load();
    if index.items.len() >= MAX_ITEMS {
        return Err("You have the most screensavers kOpen keeps. Remove some first.".into());
    }
    let _ = fs::create_dir_all(dir());
    let mut s = Saver {
        id: accounts::random_hex(1)[..12].to_string(),
        title: clip(&new.title, 200, "Screensaver"),
        credit: clip(&new.credit, 300, ""),
        link: clip(&new.link, 1000, ""),
        source: clip(&new.source, 40, ""),
        added: accounts::now(),
        fx: new.fx.clamp(0.0, 1.0),
        fy: new.fy.clamp(0.0, 1.0),
        fit: if new.fit == "fit" { "fit".into() } else { "fill".into() },
        dark: new.dark,
        on: true,
        rev: 0,
    };
    fs::write(dir().join(format!("{}.src", s.id)), &bytes).map_err(|_| "Could not save the picture.")?;
    if let Err(e) = redraw(&index.settings, &mut s) {
        let _ = fs::remove_file(dir().join(format!("{}.src", s.id)));
        return Err(e);
    }
    index.items.insert(0, s.clone());
    store(&index);
    Ok(s)
}

fn clip(text: &str, max: usize, fallback: &str) -> String {
    let t: String = text.trim().chars().filter(|c| !c.is_control()).take(max).collect();
    if t.is_empty() { fallback.to_string() } else { t }
}

// ---- adding ----

#[derive(Deserialize)]
struct LinkForm {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    credit: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    source: String,
    #[serde(default = "half")]
    fx: f32,
    #[serde(default = "half")]
    fy: f32,
    #[serde(default)]
    fit: String,
    #[serde(default)]
    dark: bool,
}

fn half() -> f32 {
    0.5
}

/// Finds the picture a page is about: og:image, or the full-size file on a
/// ReaderBackdrop page.
fn picture_in(page: &str, base: &Url) -> Option<Url> {
    let meta = |key: &str| {
        let at = page.find(key)?;
        let tag_start = page[..at].rfind('<')?;
        let tag_end = at + page[at..].find('>')?;
        let tag = &page[tag_start..tag_end];
        let c = tag.find("content=")? + 8;
        let q = tag[c..].chars().next()?;
        let rest = &tag[c + 1..];
        Some(rest[..rest.find(q)?].replace("&amp;", "&"))
    };
    let mut found = meta("\"og:image\"").or_else(|| meta("\"twitter:image\""));
    if base.host_str().is_some_and(|h| h.ends_with("readerbackdrop.com")) {
        for marker in ["https://utfs.io/f/", ".ufs.sh/f/"] {
            if let Some(at) = page.find(marker) {
                let start = page[..at].rfind("https://").filter(|_| marker.starts_with('.')).unwrap_or(at);
                let end = page[start..]
                    .find(|c: char| c == '"' || c == '\'' || c == ')' || c == '\\' || c.is_whitespace())
                    .map(|e| start + e)?;
                found = Some(page[start..end].to_string());
                break;
            }
        }
    }
    base.join(&found?).ok()
}

async fn fetch_picture(url: &str) -> Result<(Vec<u8>, Url, Option<String>), String> {
    let url = Url::parse(url.trim()).map_err(|_| "That is not a web address.")?;
    let (kind, body, at) = get_public(&url, MAX_SOURCE).await?;
    if kind.starts_with("image/") {
        return Ok((body, at, None));
    }
    if body.len() > MAX_PAGE {
        return Err("That page is too big.".into());
    }
    let page = String::from_utf8_lossy(&body);
    let title = page
        .find("<title")
        .and_then(|a| Some((a + page[a..].find('>')? + 1, a)))
        .and_then(|(s, _)| Some(page[s..s + page[s..].find("</title")?].trim().to_string()));
    let pic = picture_in(&page, &at).ok_or("No picture found on that page.")?;
    let (kind, body, _) = get_public(&pic, MAX_SOURCE).await?;
    if !kind.starts_with("image/") && !kind.is_empty() && kind != "application/octet-stream" {
        return Err("That page's picture could not be downloaded.".into());
    }
    Ok((body, at, title))
}

async fn add_link(Json(form): Json<LinkForm>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    let (bytes, at, page_title) = match fetch_picture(&form.url).await {
        Ok(v) => v,
        Err(e) => return bad(e),
    };
    let host = at.host_str().unwrap_or("").trim_start_matches("www.").to_string();
    let title = if form.title.trim().is_empty() {
        page_title.map(|t| t.split(" | ").next().unwrap_or("").split(" - ").next().unwrap_or("").to_string()).unwrap_or_default()
    } else {
        form.title
    };
    let source = if form.source.is_empty() { host.clone() } else { form.source };
    let credit = if form.credit.is_empty() { host } else { form.credit };
    let link = if form.link.is_empty() { form.url } else { form.link };
    let new = New { title, credit, link, source, fx: form.fx, fy: form.fy, fit: form.fit, dark: form.dark };
    match accounts::blocking(move || keep(bytes, new)).await {
        Ok(Ok(s)) => Json(s).into_response(),
        Ok(Err(e)) => bad(e),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct UploadQuery {
    #[serde(default)]
    title: String,
    #[serde(default)]
    source: String,
    #[serde(default = "half")]
    fx: f32,
    #[serde(default = "half")]
    fy: f32,
    #[serde(default)]
    fit: String,
    #[serde(default)]
    dark: bool,
}

/// The picture is the request body; the browser sends the file as is.
async fn upload(Query(q): Query<UploadQuery>, body: Bytes) -> Response {
    if let Err(r) = me() {
        return r;
    }
    if body.is_empty() {
        return bad("Pick a picture.");
    }
    let new = New {
        title: q.title,
        credit: String::new(),
        link: String::new(),
        source: if q.source.is_empty() { "upload".into() } else { q.source },
        fx: q.fx,
        fy: q.fy,
        fit: q.fit,
        dark: q.dark,
    };
    let bytes = body.to_vec();
    match accounts::blocking(move || keep(bytes, new)).await {
        Ok(Ok(s)) => Json(s).into_response(),
        Ok(Err(e)) => bad(e),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

// ---- editing ----

#[derive(Deserialize)]
struct EditForm {
    title: Option<String>,
    fx: Option<f32>,
    fy: Option<f32>,
    fit: Option<String>,
    dark: Option<bool>,
    on: Option<bool>,
}

async fn edit(Path(id): Path<String>, Json(form): Json<EditForm>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    if !safe_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let done = accounts::blocking(move || -> Result<Saver, (StatusCode, String)> {
        let _g = lock();
        let mut index = load();
        let settings = index.settings.clone();
        let s = index.items.iter_mut().find(|s| s.id == id).ok_or((StatusCode::NOT_FOUND, String::new()))?;
        let mut again = false;
        if let Some(t) = form.title {
            s.title = clip(&t, 200, &s.title);
        }
        if let Some(on) = form.on {
            s.on = on;
        }
        if let Some(fx) = form.fx {
            again |= (s.fx - fx).abs() > f32::EPSILON;
            s.fx = fx.clamp(0.0, 1.0);
        }
        if let Some(fy) = form.fy {
            again |= (s.fy - fy).abs() > f32::EPSILON;
            s.fy = fy.clamp(0.0, 1.0);
        }
        if let Some(fit) = form.fit {
            let fit = if fit == "fit" { "fit" } else { "fill" };
            again |= s.fit != fit;
            s.fit = fit.into();
        }
        if let Some(dark) = form.dark {
            again |= s.dark != dark;
            s.dark = dark;
        }
        if again {
            redraw(&settings, s).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        }
        let out = s.clone();
        store(&index);
        Ok(out)
    })
    .await;
    match done {
        Ok(Ok(s)) => Json(s).into_response(),
        Ok(Err((code, text))) => (code, text).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn remove(Path(id): Path<String>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    if !safe_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let gone = accounts::blocking(move || {
        let _g = lock();
        let mut index = load();
        let before = index.items.len();
        index.items.retain(|s| s.id != id);
        if index.items.len() == before {
            return false;
        }
        let _ = fs::remove_file(dir().join(format!("{id}.src")));
        let _ = fs::remove_file(dir().join(format!("{id}.jpg")));
        store(&index);
        true
    })
    .await
    .unwrap_or(false);
    if gone { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND }.into_response()
}

#[derive(Deserialize)]
struct SettingsForm {
    screen: String,
    #[serde(default)]
    gray: bool,
}

/// A new reader size redraws the whole set.
async fn settings(Json(form): Json<SettingsForm>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    let index = accounts::blocking(move || {
        let _g = lock();
        let mut index = load();
        index.settings = Settings { screen: screen(&form.screen).id.into(), gray: form.gray };
        let settings = index.settings.clone();
        for s in index.items.iter_mut() {
            let _ = redraw(&settings, s);
        }
        store(&index);
        index
    })
    .await
    .unwrap_or_default();
    Json(view(&index)).into_response()
}

fn jpeg(bytes: Vec<u8>) -> Response {
    (
        [(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")],
        bytes,
    )
        .into_response()
}

async fn image_web(Path(id): Path<String>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    if !safe_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match fs::read(dir().join(format!("{id}.jpg"))) {
        Ok(b) => jpeg(b),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn source_web(Path(id): Path<String>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    if !safe_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match fs::read(dir().join(format!("{id}.src"))) {
        Ok(b) => {
            let kind = match image::guess_format(&b) {
                Ok(ImageFormat::Png) => "image/png",
                _ => "image/jpeg",
            };
            ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "private, max-age=86400")], b).into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---- for WayPoint on the reader ----

/// One file name per line. WayPoint downloads what it lacks and deletes
/// kopen-* files that are no longer listed.
async fn device_list() -> Response {
    if let Err(r) = me() {
        return r;
    }
    let index = accounts::blocking(|| {
        let _g = lock();
        load()
    })
    .await
    .unwrap_or_default();
    let text: String = index.items.iter().filter(|s| s.on).map(|s| file_name(s) + "\n").collect();
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], text).into_response()
}

async fn device_file(Path(name): Path<String>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    let id = name
        .strip_prefix("kopen-")
        .and_then(|n| n.strip_suffix(".jpg"))
        .and_then(|n| n.split('-').next())
        .unwrap_or("")
        .to_string();
    if !safe_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match fs::read(dir().join(format!("{id}.jpg"))) {
        Ok(b) => jpeg(b),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---- finding pictures ----

#[derive(Deserialize)]
struct FindQuery {
    #[serde(default)]
    src: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    page: u32,
}

#[derive(Serialize)]
struct Found {
    title: String,
    credit: String,
    thumb: String,
    full: String,
    link: String,
    w: u32,
    h: u32,
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent("kOpen/1.0 (self-hosted e-reader server)")
            .build()
            .unwrap_or_default()
    })
}

async fn get_json(url: Url) -> Option<Value> {
    let resp = client().get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json().await.ok()
}

const PER_PAGE: u32 = 24;

/// The Met's open-access collection: search gives object numbers, each object
/// is then looked up for its picture. Public-domain works only.
async fn met(q: &str, page: u32) -> Option<(Vec<Found>, bool)> {
    let mut url = Url::parse("https://collectionapi.metmuseum.org/public/collection/v1.1/search").ok()?;
    url.query_pairs_mut()
        .append_pair("q", if q.is_empty() { "landscape" } else { q })
        .append_pair("hasImages", "true")
        .append_pair("isPublicDomain", "true")
        .append_pair("offset", &((page - 1) * PER_PAGE).to_string())
        .append_pair("limit", &PER_PAGE.to_string());
    let v = get_json(url).await?;
    let total = v["total"].as_u64().unwrap_or(0);
    let ids: Vec<u64> = v["objectIDs"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).take(PER_PAGE as usize).collect()).unwrap_or_default();

    let mut jobs = tokio::task::JoinSet::new();
    for (at, id) in ids.into_iter().enumerate() {
        jobs.spawn(async move {
            let url = Url::parse(&format!("https://collectionapi.metmuseum.org/public/collection/v1/objects/{id}")).ok()?;
            let o = get_json(url).await?;
            if o["isPublicDomain"].as_bool() != Some(true) {
                return None;
            }
            let full = o["primaryImage"].as_str().filter(|s| !s.is_empty())?.to_string();
            let thumb = o["primaryImageSmall"].as_str().filter(|s| !s.is_empty()).unwrap_or(&full).to_string();
            let by = o["artistDisplayName"].as_str().filter(|s| !s.is_empty()).unwrap_or("Unknown artist");
            let date = o["objectDate"].as_str().unwrap_or("");
            Some((at, Found {
                title: o["title"].as_str().unwrap_or("Untitled").to_string(),
                credit: format!("{by}{}{date} · The Met (CC0)", if date.is_empty() { "" } else { ", " }),
                thumb,
                full,
                link: o["objectURL"].as_str().unwrap_or("").to_string(),
                w: 0,
                h: 0,
            }))
        });
    }
    let mut found = Vec::new();
    while let Some(done) = jobs.join_next().await {
        if let Ok(Some(item)) = done {
            found.push(item);
        }
    }
    found.sort_by_key(|(at, _)| *at);
    Some((found.into_iter().map(|(_, f)| f).collect(), total > (page * PER_PAGE) as u64))
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Commons thumbnail URLs end in /<width>px-<name>; ask for a small one.
fn smaller(url: &str) -> String {
    if let Some(cut) = url.rfind("px-") {
        if let Some(slash) = url[..cut].rfind('/') {
            if url[slash + 1..cut].chars().all(|c| c.is_ascii_digit()) && cut > slash + 1 {
                return format!("{}/500{}", &url[..slash], &url[cut..]);
            }
        }
    }
    url.to_string()
}

async fn commons(q: &str, page: u32) -> Option<(Vec<Found>, bool)> {
    let mut url = Url::parse("https://commons.wikimedia.org/w/api.php").ok()?;
    let search = format!("{} filetype:bitmap", if q.is_empty() { "featured picture" } else { q });
    url.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("format", "json")
        .append_pair("generator", "search")
        .append_pair("gsrnamespace", "6")
        .append_pair("gsrsearch", &search)
        .append_pair("gsrlimit", &PER_PAGE.to_string())
        .append_pair("gsroffset", &((page - 1) * PER_PAGE).to_string())
        .append_pair("prop", "imageinfo")
        .append_pair("iiprop", "url|size|extmetadata|mime")
        .append_pair("iiurlwidth", "1920")
        .append_pair("iiextmetadatafilter", "Artist|LicenseShortName|ObjectName");
    let v = get_json(url).await?;
    let mut pages: Vec<&Value> = v["query"]["pages"].as_object().map(|m| m.values().collect()).unwrap_or_default();
    pages.sort_by_key(|p| p["index"].as_u64().unwrap_or(0));
    let list = pages
        .into_iter()
        .filter_map(|p| {
            let info = p["imageinfo"].get(0)?;
            let mime = info["mime"].as_str().unwrap_or("");
            if mime != "image/jpeg" && mime != "image/png" {
                return None;
            }
            let full = info["thumburl"].as_str().or(info["url"].as_str())?.to_string();
            let thumb = smaller(&full);
            let meta = &info["extmetadata"];
            let name = meta["ObjectName"]["value"].as_str().map(strip_tags).unwrap_or_default();
            let title = if name.is_empty() {
                p["title"].as_str().unwrap_or("").trim_start_matches("File:").rsplit_once('.').map(|(a, _)| a).unwrap_or("").to_string()
            } else {
                name
            };
            let by = meta["Artist"]["value"].as_str().map(strip_tags).unwrap_or_default();
            let licence = meta["LicenseShortName"]["value"].as_str().unwrap_or("").to_string();
            Some(Found {
                title,
                credit: [by.as_str(), licence.as_str(), "Wikimedia Commons"].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
                thumb,
                full,
                link: info["descriptionurl"].as_str().unwrap_or("").to_string(),
                w: info["width"].as_u64().unwrap_or(0) as u32,
                h: info["height"].as_u64().unwrap_or(0) as u32,
            })
        })
        .collect();
    let more = v.get("continue").is_some();
    Some((list, more))
}

async fn find(Query(q): Query<FindQuery>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    let page = q.page.clamp(1, 200);
    let query: String = q.q.trim().chars().take(100).collect();
    let found = match q.src.as_str() {
        "commons" => commons(&query, page).await,
        _ => met(&query, page).await,
    };
    match found {
        Some((items, more)) => Json(json!({ "items": items, "more": more })).into_response(),
        None => (StatusCode::BAD_GATEWAY, "That collection did not answer. Try again in a moment.").into_response(),
    }
}

#[derive(Deserialize)]
struct PeekQuery {
    url: String,
}

/// Previews a link before it is added: returns the picture's address and
/// title, so the page can show it on the reader frame.
async fn peek(Query(q): Query<PeekQuery>) -> Response {
    if let Err(r) = me() {
        return r;
    }
    let url = match Url::parse(q.url.trim()) {
        Ok(u) => u,
        Err(_) => return bad("That is not a web address."),
    };
    let (kind, body, at) = match get_public(&url, MAX_PAGE).await {
        Ok(v) => v,
        Err(e) if e == "Too big." => return Json(json!({ "image": url.as_str(), "title": "" })).into_response(),
        Err(e) => return bad(e),
    };
    if kind.starts_with("image/") {
        return Json(json!({ "image": at.as_str(), "title": "" })).into_response();
    }
    let page = String::from_utf8_lossy(&body);
    let title = page
        .find("<title")
        .and_then(|a| {
            let s = a + page[a..].find('>')? + 1;
            Some(page[s..s + page[s..].find("</title")?].trim().to_string())
        })
        .unwrap_or_default();
    let title = title.split(" | ").next().unwrap_or("").split(" - ").next().unwrap_or("").to_string();
    match picture_in(&page, &at) {
        Some(pic) => Json(json!({ "image": pic.as_str(), "title": title })).into_response(),
        None => bad("No picture found on that page."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_to_screen() {
        let src = DynamicImage::ImageRgb8(RgbImage::from_pixel(2000, 1000, Rgb([200, 10, 10])));
        let s = Saver {
            id: "a".into(), title: String::new(), credit: String::new(), link: String::new(),
            source: String::new(), added: 0, fx: 0.5, fy: 0.5, fit: "fill".into(), dark: false, on: true, rev: 0,
        };
        let out = render(&src, &Settings::default(), &s);
        assert_eq!(out.dimensions(), (1072, 1448));
        let fit = Saver { fit: "fit".into(), ..s };
        let out = render(&src, &Settings { screen: "clara".into(), gray: false }, &fit);
        assert_eq!(out.dimensions(), (1072, 1448));
        assert_eq!(out.get_pixel(0, 0), &Rgb([255, 255, 255]));
    }

    #[test]
    fn finds_backdrop_picture() {
        let base = Url::parse("https://www.readerbackdrop.com/backgrounds/abc").unwrap();
        let page = r#"<img src="https://67n00ixa74.ufs.sh/f/37de-ifm5my.jpg" alt="">"#;
        assert_eq!(picture_in(page, &base).unwrap().as_str(), "https://67n00ixa74.ufs.sh/f/37de-ifm5my.jpg");
        let og = r#"<meta property="og:image" content="/pic.png">"#;
        let other = Url::parse("https://example.com/x").unwrap();
        assert_eq!(picture_in(og, &other).unwrap().as_str(), "https://example.com/pic.png");
    }
}
