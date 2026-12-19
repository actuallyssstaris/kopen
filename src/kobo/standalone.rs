// Kobo services answered by kOpen itself, so a Kobo can run without Kobo's
// servers: sign-in tokens, profile, wishlist, promotions, analytics and the
// firmware update check. Shapes follow captured storeapi.kobo.com replies.

use std::{fs, path::PathBuf};

use axum::{
    body::Bytes,
    extract::OriginalUri,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::accounts::{self, data_dir};

use super::store;

pub fn routes() -> Router<std::sync::Arc<std::sync::Mutex<crate::library::models::LibraryState>>> {
    Router::new()
        .route("/auth/device", post(auth))
        .route("/auth/refresh", post(auth))
        .route("/auth/exchange", post(auth))
        .route("/user/profile", get(profile))
        .route("/user/loyalty/benefits", get(|| async { Json(json!({ "Benefits": {} })) }))
        .route("/user/platform", get(ok_empty))
        .route("/user/ratings", get(ok_items))
        .route("/user/wishlist", get(wishlist))
        .route("/user/wishlist/items", post(wishlist_change))
        .route("/deals", get(|| async { Json(json!({ "Deals": [] })) }))
        .route("/assets", get(|| async { Json(json!({ "AssetGroups": [], "KeepGoing": false })) }))
        .route("/analytics/gettests", post(gettests))
        .route("/analytics/{*_}", get(success).post(success))
        .route("/notifications/{*_}", get(success).post(success))
        .route("/affiliate", get(ok_empty).post(ok_empty))
        .route("/configuration", get(ok_empty))
        .route("/categories", get(ok_items))
        .route("/categories/{*_}", get(ok_items))
        .route("/store/{*_}", get(no_store).post(no_store))
        .route("/library/borrow", post(no_store))
}

async fn ok_empty() -> Json<Value> {
    Json(json!({}))
}

async fn ok_items() -> Json<Value> {
    Json(json!({ "Items": [], "TotalItemCount": 0, "TotalPageCount": 1 }))
}

async fn success() -> Json<Value> {
    Json(json!({ "Result": "Success" }))
}

// Buying goes through Kobo's store, which this mode leaves out.
async fn no_store() -> Response {
    (StatusCode::FORBIDDEN, Json(json!({ "Result": "StoreDisabled" }))).into_response()
}

async fn gettests(body: Bytes) -> Json<Value> {
    let key = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("TestKey").cloned())
        .unwrap_or(Value::Null);
    Json(json!({ "Result": "Success", "TestKey": key, "Tests": {} }))
}

// The device keeps whatever tokens we give; kOpen knows the user from the URL.
async fn auth() -> Json<Value> {
    let user = accounts::current().map(|w| w.id).unwrap_or_else(|| "kopen".into());
    Json(json!({
        "AccessToken": accounts::random_hex(16),
        "RefreshToken": accounts::random_hex(16),
        "TokenType": "Bearer",
        "TrackingId": accounts::random_hex(8),
        "UserKey": user,
    }))
}

async fn profile() -> Json<Value> {
    let culture = std::env::var("KOBO_CULTURE").unwrap_or_else(|_| "en-US".into());
    let country = culture.rsplit('-').next().unwrap_or("US").to_string();
    Json(json!({
        "IsOneStore": true,
        "IsChildAccount": false,
        "CountryCode": country,
        "Geo": country,
        "StoreFront": country,
        "AffiliateName": "Kobo",
        "IsoCultureCode": culture,
        "LoyaltyDetails": { "LoyaltyIsActive": false, "LoyaltyTags": 0, "LoyaltyCurrentBalance": 0 },
        "IsLibraryMigrated": true,
        "VipMembershipPurchased": false,
        "HasPurchased": false,
        "HasPurchasedBook": false,
        "HasPurchasedAudiobook": false,
        "SafeSearch": false,
        "AudiobooksEnabled": false,
        "IsOrangeAffiliated": false,
        "IsEligibleForOrangeDeal": false,
        "PrivacyPermissions": [],
    }))
}

// Wishlist: the Kobo's heart button and kOpen's wishlist are one list.

async fn wishlist(
    axum::extract::State(library): axum::extract::State<
        std::sync::Arc<std::sync::Mutex<crate::library::models::LibraryState>>,
    >,
) -> Response {
    let Some(me) = accounts::current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let books = {
        let library = library.lock().unwrap_or_else(|p| p.into_inner());
        crate::library::owners::filter(&library.books)
    };
    let items: Vec<Value> = crate::library::wishlist::kobo_items(&me.id)
        .into_iter()
        .filter_map(|(id, added)| {
            let book = books.iter().find(|b| b.id.to_string() == id)?;
            Some(json!({
                "DateAdded": iso(added),
                "CrossRevisionId": id,
                "IsPurchaseable": false,
                "IsSupportedOnCurrentPlatform": true,
                "ProductMetadata": { "Book": super::shelf::product(book) },
            }))
        })
        .collect();
    Json(json!({
        "TotalCountByProductType": { "book": items.len() },
        "Items": items,
        "TotalPageCount": 1,
        "CurrentPageIndex": 0,
    }))
    .into_response()
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct WishChange {
    #[serde(default)]
    Add: Vec<WishAdd>,
    #[serde(default)]
    Remove: Vec<String>,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct WishAdd {
    CrossRevisionId: String,
}

async fn wishlist_change(
    axum::extract::State(library): axum::extract::State<
        std::sync::Arc<std::sync::Mutex<crate::library::models::LibraryState>>,
    >,
    body: Bytes,
) -> Response {
    let Some(me) = accounts::current() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(change) = serde_json::from_slice::<WishChange>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let books = {
        let library = library.lock().unwrap_or_else(|p| p.into_inner());
        crate::library::owners::filter(&library.books)
    };
    let mut done = Vec::new();
    for add in change.Add {
        if let Some(book) = books.iter().find(|b| b.id.to_string() == add.CrossRevisionId) {
            crate::library::wishlist::kobo_add(&me.id, &add.CrossRevisionId, &book.title, &book.author);
            done.push(add.CrossRevisionId);
        }
    }
    for id in change.Remove {
        crate::library::wishlist::kobo_remove(&me.id, &id);
        done.push(id);
    }
    Json(json!({ "SuccessfulIds": done })).into_response()
}

fn iso(secs: u64) -> String {
    chrono::DateTime::from_timestamp(secs as i64, 0)
        .map(|t| t.format("%Y-%m-%dT%H:%M:%S%.7fZ").to_string())
        .unwrap_or_default()
}

// Firmware updates. Nickel asks {UpgradeServiceUrl}/1.0/UpgradeCheck/Device/
// {device}/{affiliate}/{version}/{serial}; WayPoint points that key here.

#[derive(Clone, Serialize, Deserialize)]
pub struct UpgradeSettings {
    /// "block": never offer an update; "kobo": ask Kobo; "custom": offer `url`.
    pub mode: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub notes: String,
}

impl Default for UpgradeSettings {
    fn default() -> Self {
        Self { mode: "block".into(), url: String::new(), version: String::new(), notes: String::new() }
    }
}

fn upgrade_file() -> PathBuf {
    data_dir().join("upgrade-settings.json")
}

pub fn upgrade_settings() -> UpgradeSettings {
    fs::read(upgrade_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

const NONE: &str = r#"{"UpgradeType":0,"UpgradeURL":null,"ReleaseNoteURL":null,"Data":null}"#;

pub async fn upgrade_check(OriginalUri(uri): OriginalUri) -> Response {
    let settings = upgrade_settings();
    let rest = uri.path().split("/1.0/").nth(1).unwrap_or("");
    let installed = rest.split('/').nth(3).unwrap_or("");

    let body = match settings.mode.as_str() {
        "kobo" => {
            let url = format!("https://api.kobobooks.com/1.0/{rest}");
            match store::plain_get(&url).await {
                Some(text) => text,
                None => NONE.to_string(),
            }
        }
        "custom" if !settings.url.is_empty() && newer(&settings.version, installed) => json!({
            "UpgradeType": 3,
            "UpgradeURL": settings.url,
            "ReleaseNoteURL": if settings.notes.is_empty() { Value::Null } else { json!(settings.notes) },
            "Data": null,
        })
        .to_string(),
        _ => NONE.to_string(),
    };
    ([("content-type", "application/json; charset=utf-8")], body).into_response()
}

// Offer the custom firmware only to devices on an older version.
fn newer(offered: &str, installed: &str) -> bool {
    let parse = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    offered.is_empty() || installed.is_empty() || parse(offered) > parse(installed)
}

pub fn admin_router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().route("/api/upgrade-settings", get(get_upgrade).put(set_upgrade))
}

async fn get_upgrade() -> Response {
    if !accounts::current().is_some_and(|w| w.admin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(upgrade_settings()).into_response()
}

async fn set_upgrade(Json(form): Json<UpgradeSettings>) -> Response {
    if !accounts::current().is_some_and(|w| w.admin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !matches!(form.mode.as_str(), "block" | "kobo" | "custom") {
        return (StatusCode::BAD_REQUEST, "mode is block, kobo or custom").into_response();
    }
    if form.mode == "custom" && !(form.url.starts_with("https://") || form.url.starts_with("http://")) {
        return (StatusCode::BAD_REQUEST, "Give the firmware zip's address.").into_response();
    }
    let _ = fs::create_dir_all(data_dir());
    match serde_json::to_vec_pretty(&form) {
        Ok(bytes) if accounts::private_write(&upgrade_file(), &bytes).is_ok() => {
            StatusCode::NO_CONTENT.into_response()
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("4.47.1", "4.46.23852"));
        assert!(!newer("4.46.23852", "4.46.23852"));
        assert!(!newer("4.40.0", "4.46.23852"));
    }
}
