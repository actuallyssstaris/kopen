// Collections ("tags" in the Kobo API) made on the Kobo or the web,
// kept in one JSON file and sent back to the device on sync.

use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tracing::warn;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub modified: u64,
    #[serde(default)]
    pub deleted: bool,
}

fn file() -> PathBuf {
    let dir = std::env::var("DATA_DIR").unwrap_or_else(|_| "/app/data".to_string());
    PathBuf::from(dir).join("collections.json")
}

fn all() -> &'static Mutex<Vec<Tag>> {
    static ALL: OnceLock<Mutex<Vec<Tag>>> = OnceLock::new();

    ALL.get_or_init(|| {
        let tags: Vec<Tag> = fs::read(file())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let newest = tags.iter().map(|t| t.modified).max().unwrap_or(0);
        GENERATION.store(newest, Ordering::Relaxed);
        Mutex::new(tags)
    })
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Changes whenever a collection changes, so sync knows to resend them.
pub fn generation() -> u64 {
    let _ = all();
    GENERATION.load(Ordering::Relaxed)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn save(tags: &[Tag]) {
    let path = file();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    let written = serde_json::to_vec_pretty(tags)
        .map_err(std::io::Error::other)
        .and_then(|bytes| fs::write(&tmp, bytes))
        .and_then(|_| fs::rename(&tmp, &path));
    if let Err(error) = written {
        warn!("cannot save collections: {error}");
    }
}

fn change<T>(edit: impl FnOnce(&mut Vec<Tag>, u64) -> T) -> T {
    let mut tags = all().lock().unwrap_or_else(|p| p.into_inner());
    let stamp = now().max(GENERATION.load(Ordering::Relaxed) + 1);
    let out = edit(&mut tags, stamp);
    GENERATION.store(stamp, Ordering::Relaxed);
    save(&tags);
    out
}

pub fn list() -> Vec<Tag> {
    all().lock().unwrap_or_else(|p| p.into_inner()).iter().filter(|t| !t.deleted).cloned().collect()
}

pub fn exists(id: &str) -> bool {
    all().lock().unwrap_or_else(|p| p.into_inner()).iter().any(|t| t.id == id)
}

fn clean_name(name: &str) -> String {
    name.trim().chars().filter(|c| !c.is_control()).take(100).collect()
}

pub fn create(name: &str, items: Vec<String>) -> Option<Tag> {
    let name = clean_name(name);
    if name.is_empty() {
        return None;
    }
    Some(change(|tags, stamp| {
        let tag = Tag {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            items: dedupe(items),
            created: stamp,
            modified: stamp,
            deleted: false,
        };
        tags.push(tag.clone());
        tag
    }))
}

fn dedupe(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !item.is_empty() && item.len() <= 64 && !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn with_tag(id: &str, edit: impl FnOnce(&mut Tag)) -> bool {
    change(|tags, stamp| match tags.iter_mut().find(|t| t.id == id && !t.deleted) {
        Some(tag) => {
            edit(tag);
            tag.modified = stamp;
            true
        }
        None => false,
    })
}

pub fn rename(id: &str, name: &str) -> bool {
    let name = clean_name(name);
    !name.is_empty() && with_tag(id, |t| t.name = name)
}

pub fn remove(id: &str) -> bool {
    with_tag(id, |t| {
        t.deleted = true;
        t.items.clear();
    })
}

pub fn add_items(id: &str, items: Vec<String>) -> bool {
    with_tag(id, |t| {
        let mut all = std::mem::take(&mut t.items);
        all.extend(items);
        t.items = dedupe(all);
    })
}

pub fn remove_items(id: &str, items: &[String]) -> bool {
    with_tag(id, |t| t.items.retain(|i| !items.contains(i)))
}

pub fn set_items(id: &str, items: Vec<String>) -> bool {
    with_tag(id, |t| t.items = dedupe(items))
}

/// Book ids from a Kobo request body: {"Items":[{"RevisionId":"..."}]}.
pub fn items_from(body: &Value) -> Vec<String> {
    body.get("Items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.get("RevisionId").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn date(ms: u64) -> String {
    let secs = ms / 1000;
    let (y, m, d) = super::reviews::civil((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Sync entries for every collection, deleted ones included.
pub fn sync_events() -> Vec<Value> {
    let tags = all().lock().unwrap_or_else(|p| p.into_inner());
    tags.iter()
        .map(|t| {
            if t.deleted {
                return json!({ "DeletedTag": { "Tag": { "Id": t.id, "LastModified": date(t.modified) } } });
            }
            json!({ "ChangedTag": { "Tag": {
                "Id": t.id,
                "Name": t.name,
                "Type": "UserTag",
                "Created": date(t.created),
                "LastModified": date(t.modified),
                "Items": t.items.iter().map(|i| json!({ "RevisionId": i, "Type": "ProductRevisionTagItem" })).collect::<Vec<_>>(),
            } } })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_items() {
        let body = json!({ "Items": [{ "RevisionId": "a", "Type": "ProductRevisionTagItem" }, { "Type": "x" }] });
        assert_eq!(items_from(&body), vec!["a".to_string()]);
    }

    #[test]
    fn dedupes() {
        assert_eq!(dedupe(vec!["a".into(), "a".into(), "".into(), "b".into()]), vec!["a", "b"]);
    }

    #[test]
    fn formats_dates() {
        assert_eq!(date(0), "1970-01-01T00:00:00Z");
    }
}
