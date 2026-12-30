//! Native Panda Note desktop runtime.
use serde_json::{Value as V, json};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
mod account;
pub use account::*;
mod sync;
pub use sync::{Sync, pending_note_titles};
mod runtime;
pub use runtime::*;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + std::marker::Sync>>;
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().ok_or("No parent")?)?;
    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&tmp, bytes)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(tmp);
        return Err(e.into());
    }
    Ok(())
}
fn read(path: &Path) -> Result<V> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn s<'a>(v: &'a V, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
fn valid(id: &str) -> Result<&str> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Err("Invalid ID".into())
    } else {
        Ok(id)
    }
}
#[derive(Clone)]
pub struct Api {
    url: String,
    token: String,
    client: ureq::Agent,
}
impl Api {
    fn new(url: &str, token: String) -> Self {
        let client = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(22)))
            .build()
            .new_agent();
        Self {
            url: url.to_string(),
            token,
            client,
        }
    }
    fn bytes(&self, method: &str, path: &str, mut data: V, max: u64) -> Result<Vec<u8>> {
        let mut b = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.url));
        if !self.token.is_empty() {
            b = b.header("Authorization", format!("Bearer {}", self.token));
        }
        let payload = if data.is_null() {
            Vec::new()
        } else {
            data["protocol_version"] = json!(1);
            b = b.header("Content-Type", "application/json");
            serde_json::to_vec(&data)?
        };
        let mut r = self.client.run(b.body(payload.as_slice())?)?;
        if !r.status().is_success() {
            return Err("Server rejected request".into());
        }
        Ok(r.body_mut().with_config().limit(max).read_to_vec()?)
    }
    fn request(&self, method: &str, path: &str, data: V) -> Result<V> {
        let b = self.bytes(method, path, data, 128_000_000)?;
        if b.is_empty() {
            Ok(V::Null)
        } else {
            Ok(serde_json::from_slice(&b)?)
        }
    }
    pub fn get(&self, path: &str) -> Result<V> {
        self.request("GET", path, V::Null)
    }
    fn post(&self, path: &str, data: V) -> Result<V> {
        self.request("POST", path, data)
    }
    fn pages(&self, path: &str) -> Result<Vec<V>> {
        let mut out = vec![];
        let mut cursor = String::new();
        let mut seen = std::collections::HashSet::new();
        while seen.insert(cursor.clone()) && seen.len() <= 1000 {
            let page = self.get(&format!("{path}&limit=200{cursor}"))?;
            out.extend(
                page["items"]
                    .as_array()
                    .ok_or("Invalid list")?
                    .iter()
                    .cloned(),
            );
            let next = s(&page, "next_cursor");
            if next.is_empty() {
                return Ok(out);
            }
            cursor = format!(
                "&cursor={}",
                url::form_urlencoded::byte_serialize(next.as_bytes()).collect::<String>()
            );
        }
        Err("Pagination cycle".into())
    }
}
