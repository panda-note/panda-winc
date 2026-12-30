//! Compatible with existing Panda workspaces. All server writes go through the revision guards below.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
const NOTES: &str = "notes";
const TASKS: &str = "tasks";
fn dir(k: &str) -> &'static str {
    if k == NOTES { "Notes" } else { "Tasks" }
}
fn clean(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn digest(body: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(body.replace("\r\n", "\n").as_bytes())
    )
}
fn title(v: &V) -> &str {
    v["title"]
        .as_str()
        .filter(|x| !x.is_empty())
        .unwrap_or("Untitled")
}
fn is_date(stem: &str) -> bool {
    stem.len() == 8 && stem.bytes().all(|b| b.is_ascii_digit())
}
fn task_body(t: &V) -> String {
    format!("{}\n\n{}", clean(title(t)), s(t, "note"))
}
fn done(path: &Path) -> bool {
    fs::read_to_string(path.with_extension("state")).is_ok_and(|v| v == "done")
}
fn path_str(p: &Path) -> Result<&str> {
    Ok(p.file_name()
        .and_then(|v| v.to_str())
        .ok_or("Missing name")?)
}
fn list(path: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|v| v == ext))
        .collect();
    files.sort();
    files
}

/// Pending titles in queue order. Keep local and server titles consistent
/// while a new note has no server id, including after an offline restart.
pub fn pending_note_titles(home: &Path) -> HashMap<PathBuf, String> {
    let mut titles = HashMap::new();
    for path in list(&home.join("Actions"), "pending") {
        let Ok(line) = fs::read_to_string(path) else { continue };
        let Some(rename) = line.strip_prefix("title\t") else { continue };
        let Some((target, title)) = rename.split_once('\t') else { continue };
        if target.starts_with("Notes/") && !title.trim().is_empty() {
            titles.insert(home.join(target), title.to_owned());
        }
    }
    titles
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_reopens_and_preserves_unpushed_edits() {
        let dir = tempfile::tempdir().unwrap();
        let api = Api::new("https://example.invalid/api/v1", "test".into());
        let mut sync = Sync::open(api.clone(), dir.path().to_owned()).unwrap();
        let meta = json!({"id":"one","title":"日志","revision":1});
        sync.install(NOTES, meta.clone(), "a\nb").unwrap();
        sync.install(
            TASKS,
            json!({"id":"two","title":"task","status":"completed","linked_memo_id":"one"}),
            "task\n\n",
        )
        .unwrap();
        sync.save().unwrap();
        let index = fs::read_to_string(dir.path().join("index.tsv")).unwrap();
        assert!(index.contains("日志") && index.contains("Notes/one.md"));
        let mut reopened = Sync::open(api, dir.path().to_owned()).unwrap();
        assert!(
            !reopened
                .modified(TASKS, &reopened.data[TASKS]["two"].clone())
                .unwrap()
        );
        let path = dir.path().join("Notes/one.md");
        fs::write(&path, "a\r\nb").unwrap();
        assert!(
            !reopened
                .modified(NOTES, &reopened.data[NOTES]["one"].clone())
                .unwrap()
        );
        fs::write(&path, "edited").unwrap();
        reopened.install(NOTES, meta, "remote").unwrap();
        assert!(reopened.status().contains("Conflict"));
        assert_eq!(fs::read_to_string(path).unwrap(), "edited");
    }
    #[test]
    fn saves_once_against_the_opened_revision() {
        use std::io::{BufRead, BufReader, Read, Write};
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let server = thread::spawn(move || {
            for route in ["open", "save", "memos", "todos"] {
                let (mut stream, _) = socket.accept().unwrap();
                let mut request = BufReader::new(&stream);
                let mut headers = String::new();
                while !headers.ends_with("\r\n\r\n") {
                    assert!(request.read_line(&mut headers).unwrap() > 0);
                }
                let endpoint = match route {
                    "todos" | "memos" => format!("/{route}"),
                    _ => format!("/memos/one/{route}"),
                };
                assert!(headers.starts_with(&format!("POST {endpoint} ")));
                let size = headers
                    .to_lowercase()
                    .lines()
                    .find_map(|s| {
                        s.strip_prefix("content-length: ")
                            .map(|s| s.parse::<usize>().unwrap())
                    })
                    .unwrap();
                let mut bytes = vec![0; size];
                request.read_exact(&mut bytes).unwrap();
                let payload: V = serde_json::from_slice(&bytes).unwrap();
                let response = if route == "memos" {
                    assert_eq!(payload["title"], "先写标题");
                    assert_eq!(payload["markdown"], "");
                    assert_eq!(payload["notebook_id"], "work");
                    json!({"summary":{"id":"new","title":payload["title"],"notebook_id":"work","revision":1}})
                } else if route=="todos" {
                    assert_eq!(payload["title"],"整理资料");
                    assert_eq!(payload["note"],"第一行\n第二行");
                    json!({"id":"todo-1","title":payload["title"],"note":payload["note"],"status":"inbox","revision":1})
                }else if route=="open"{
                    json!({"memo":{"summary":{"revision":1,"content_hash":"first"}},"etag":"etag1","lease":{"id":"lease"}})
                }else{
                    assert_eq!(payload["markdown_full"],"中文正文");
                    assert_eq!(payload["base_revision"],1);
                    assert_eq!(payload["if_match_etag"],"etag1");
                    json!({"revision":2,"etag":"etag2","content_hash":"second"})
                }.to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",
                    response.len()
                )
                .unwrap();
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let mut sync = Sync::open(Api::new(&url, "test".into()), dir.path().to_owned()).unwrap();
        sync.install(
            NOTES,
            json!({"id":"one","revision":1,"content_hash":"first"}),
            "old",
        )
        .unwrap();
        fs::write(dir.path().join("Notes/one.md"), "中文正文").unwrap();
        sync.data["books"] = json!([{"id":"work","name":"Work"}]);
        let draft = dir.path().join("Notes/Local/new.md");
        fs::write(&draft, "").unwrap();
        fs::write(draft.with_extension("intent"), "work").unwrap();
        let actions = dir.path().join("Actions");
        fs::create_dir_all(&actions).unwrap();
        fs::write(actions.join("1.pending"), "title\tNotes/Local/new.md\t先写标题").unwrap();
        let task=dir.path().join("Tasks/Local/one.md");
        fs::write(&task,"整理资料\n\n第一行\n第二行").unwrap();
        fs::write(task.with_extension("intent"),"task").unwrap();
        sync.push().unwrap();
        server.join().unwrap();
        assert!(!task.with_extension("intent").exists());
        assert!(!draft.with_extension("intent").exists());
        assert!(!actions.join("1.pending").exists());
        assert_eq!(sync.data[NOTES]["new"]["title"], "先写标题");
        assert_eq!(sync.data[TASKS]["todo-1"]["file"],"Local/one.md");
        assert_eq!(sync.data[NOTES]["one"]["revision"], 2);
        sync.push().unwrap();
    }
    #[test]
    fn refuses_other_server_and_invalid_cache_paths() {
        let dir = tempfile::tempdir().unwrap();
        let sync = Sync::open(
            Api::new("https://example.invalid/api/v1", "".into()),
            dir.path().to_owned(),
        )
        .unwrap();
        assert!(
            sync.path(NOTES, &json!({"file":"Local/../bad.md"}))
                .is_err()
        );
        sync.save().unwrap();
        assert!(
            Sync::open(
                Api::new("https://other.invalid/api/v1", "".into()),
                dir.path().to_owned()
            )
            .is_err()
        );
    }
}
fn merge(item: &mut V, patch: V) -> Result<()> {
    item.as_object_mut()
        .ok_or("Invalid item")?
        .extend(patch.as_object().ok_or("Invalid patch")?.clone());
    Ok(())
}
pub struct Sync {
    api: Api,
    home: PathBuf,
    data: V,
    conflicts: HashSet<String>,
    stamps: HashMap<PathBuf, (std::time::SystemTime, u64, String)>,
}
impl Sync {
    pub fn open(api: Api, home: PathBuf) -> Result<Self> {
        let base = home.join("base.json");
        let data = if base.exists() {
            read(&base)?
        } else {
            json!({"url":api.url,"books":[],"tasks":{},"notes":{}})
        };
        if s(&data, "url") != api.url || !data["notes"].is_object() || !data["tasks"].is_object() {
            return Err("Wrong instance".into());
        }
        for k in [NOTES, TASKS] {
            fs::create_dir_all(home.join(dir(k)).join("Local"))?;
        }
        Ok(Self {
            api,
            home,
            data,
            conflicts: Default::default(),
            stamps: Default::default(),
        })
    }
    fn save(&self) -> Result<()> {
        atomic(
            &self.home.join("base.json"),
            &serde_json::to_vec(&self.data)?,
        )?;
        let mut index = String::new();
        let mut row = |fields: &[&str]| {
            index.push_str(
                &fields
                    .iter()
                    .map(|x| clean(x))
                    .collect::<Vec<_>>()
                    .join("\t"),
            );
            index.push('\n')
        };
        let mut books = self.data["books"]
            .as_array()
            .ok_or("Invalid books")?
            .iter()
            .collect::<Vec<_>>();
        books.sort_by_key(|x| x["sort_order"].as_i64().unwrap_or_default());
        for b in books {
            row(&["B", s(b, "id"), s(b, "parent_id"), s(b, "name")]);
            if b["slug"] == "inbox" {
                row(&["I", s(b, "id")]);
            }
        }
        let mut notes: Vec<_> = self.data[NOTES].as_object().unwrap().values().collect();
        notes.sort_by(|a, b| {
            (b["is_pinned"] == true, s(b, "updated_at"))
                .cmp(&(a["is_pinned"] == true, s(a, "updated_at")))
        });
        for n in notes {
            let stamp = chrono::DateTime::parse_from_rfc3339(s(n, "updated_at"))
                .map(|d| {
                    d.with_timezone(&chrono::Local)
                        .format("%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_default();
            row(&[
                "N",
                s(n, "file"),
                s(n, "notebook_id"),
                title(n),
                &clean(s(n, "excerpt")).chars().take(100).collect::<String>(),
                if n["is_pinned"] == true { "1" } else { "0" },
                &stamp,
            ]);
        }
        for k in ["trash", "draft_trash"] {
            if let Some(items) = self.data[k].as_object() {
                for (id, t) in items {
                    row(&["D", id, t.as_str().unwrap_or_else(|| title(t))]);
                }
            }
        }
        for t in self.data[TASKS].as_object().unwrap().values() {
            let link = self.data[NOTES][s(t, "linked_memo_id")]["file"]
                .as_str()
                .map(|p| format!("Notes/{p}"))
                .unwrap_or_default();
            row(&[
                "T",
                s(t, "file").trim_end_matches(".md"),
                s(t, "status"),
                s(t, "due_date"),
                &t["priority"].as_i64().unwrap_or_default().to_string(),
                &link,
            ]);
        }
        let path = self.home.join("index.tsv");
        if fs::read_to_string(&path).ok().as_ref() != Some(&index) {
            atomic(&path, index.as_bytes())?;
        }
        Ok(())
    }
    fn path(&self, k: &str, item: &V) -> Result<PathBuf> {
        let file = s(item, "file");
        let name = file.strip_prefix("Local/").unwrap_or(file);
        if name.contains(['/', '\\', ':']) || !name.ends_with(".md") {
            return Err("Invalid cache path".into());
        }
        Ok(self.home.join(dir(k)).join(file))
    }
    fn modified(&mut self, k: &str, item: &V) -> Result<bool> {
        let p = self.path(k, item)?;
        if !p.is_file() {
            return Ok(true);
        }
        let meta = p.metadata()?;
        let time = meta.modified()?;
        if self
            .stamps
            .get(&p)
            .is_none_or(|(t, l, _)| *t != time || *l != meta.len())
        {
            self.stamps.insert(
                p.clone(),
                (time, meta.len(), digest(&fs::read_to_string(&p)?)),
            );
        }
        Ok(item["base"] != self.stamps[&p].2
            || k == TASKS && done(&p) != (item["status"] == "completed"))
    }
    fn install(&mut self, k: &str, mut item: V, body: &str) -> Result<()> {
        let id = valid(s(&item, "id"))?.to_string();
        let old = self.data[k][&id].clone();
        item["file"] = old["file"]
            .as_str()
            .map(|v| json!(v))
            .unwrap_or_else(|| json!(format!("{id}.md")));
        item["base"] = json!(digest(body));
        let path = self.path(k, &item)?;
        if (!old.is_null() && self.modified(k, &old)?)
            || (old.is_null()
                && path.exists()
                && item["base"] != digest(&fs::read_to_string(&path)?))
        {
            self.conflicts.insert(id);
            return Ok(());
        }
        if old["base"] != item["base"] {
            atomic(&path, body.as_bytes())?;
        }
        if k == TASKS {
            atomic(
                &path.with_extension("state"),
                if item["status"] == "completed" {
                    b"done"
                } else {
                    b"open"
                },
            )?;
        }
        self.data[k][&id] = item;
        Ok(())
    }
    fn archive(&mut self, k: &str, id: &str) -> Result<()> {
        let item = &self.data[k][id].clone();
        if self.modified(k, item)? {
            self.conflicts.insert(id.into());
            return Ok(());
        }
        let path = self.path(k, item)?;
        let into = self.home.join("Archive").join(k);
        fs::create_dir_all(&into)?;
        fs::rename(&path, into.join(path_str(&path)?))?;
        self.data[k].as_object_mut().unwrap().remove(id);
        Ok(())
    }
    pub fn pull(&mut self) -> Result<()> {
        let books = self.api.get("/notebooks")?["items"]
            .as_array()
            .ok_or("Invalid notebooks")?
            .clone();
        let tasks = self.api.pages("/todos?filter=all")?;
        let notes = self.api.pages("/memos?trash=false")?;
        let trash = self.api.pages("/memos?trash=true")?;
        self.data["books"] = V::Array(
            books
                .into_iter()
                .filter(|x| x["is_deleted"] != true)
                .collect(),
        );
        self.data["trash"] = json!({});
        for t in trash {
            if t["is_deleted"] == true {
                self.data["trash"][valid(s(&t, "id"))?] = json!(title(&t));
            }
        }
        for (k, items) in [(TASKS, tasks), (NOTES, notes)] {
            let mut ids = HashSet::new();
            let mut changed = vec![];
            for item in items {
                if item["is_deleted"] == true || item["is_archived"] == true {
                    continue;
                }
                let id = valid(s(&item, "id"))?.to_owned();
                ids.insert(id.clone());
                if item["revision"].is_null() {
                    return Err("Missing revision".into());
                }
                if self.data[k][&id]["revision"] == item["revision"] {
                    let old = &mut self.data[k][&id];
                    for name in ["notebook_id", "is_pinned", "updated_at"] {
                        if let Some(value) = item.get(name) {
                            old[name] = value.clone()
                        }
                    }
                } else if k == TASKS {
                    let body = task_body(&item);
                    self.install(k, item, &body)?
                } else {
                    changed.push(id)
                }
            }
            for batch in changed.chunks(25) {
                let result = self.api.post(
                    "/memos/batch-get",
                    json!({"ids":batch,"include_content":true}),
                )?;
                let mut expected: HashSet<_> = batch.iter().map(String::as_str).collect();
                for detail in result["items"].as_array().ok_or("Missing memos")? {
                    let summary = &detail["summary"];
                    if !expected.remove(s(summary, "id")) {
                        return Err("Unexpected memo".into());
                    }
                    let body = &detail["content"]["body"];
                    let text = if let Some(md) = body["Markdown"].as_str() {
                        md.to_owned()
                    } else {
                        let id = valid(s(body, "ContentRef"))?;
                        String::from_utf8(self.api.bytes(
                            "GET",
                            &format!("/contents/{id}"),
                            V::Null,
                            128_000_000,
                        )?)?
                    };
                    self.install(NOTES, summary.clone(), &text)?;
                }
                if !expected.is_empty() {
                    return Err("Incomplete memo batch".into());
                }
            }
            let removed: Vec<_> = self.data[k]
                .as_object()
                .unwrap()
                .keys()
                .filter(|id| !ids.contains(*id))
                .cloned()
                .collect();
            for id in removed {
                self.archive(k, &id)?;
            }
        }
        self.save()
    }

    fn update(&mut self, k: &str, id: &str, changes: V) -> Result<()> {
        let mut item = self.data[k][valid(id)?].clone();
        let path = self.path(k, &item)?;
        let body = fs::read_to_string(&path)?.replace("\r\n", "\n");
        let mut guard = json!({"base_revision":item["revision"],"if_match_etag":item["etag"]});
        if k == NOTES {
            let opened = self
                .api
                .post(&format!("/memos/{id}/open"), json!({"lease_mode":"soft"}))?;
            let summary = &opened["memo"]["summary"];
            if summary["revision"] != item["revision"]
                || summary["content_hash"] != item["content_hash"]
            {
                self.conflicts.insert(id.to_owned());
                return Ok(());
            }
            merge(
                &mut guard,
                json!({"if_match_etag":opened["etag"],"base_content_hash":item["content_hash"],
        "idempotency_key":uuid::Uuid::new_v4().to_string(),"markdown_full":body,"lease_id":opened["lease"]["id"],
        "title":title(&item),"tags":item.get("tags").cloned().unwrap_or(json!([]))}),
            )?;
            merge(&mut guard, changes.clone())?;
            let ack = self.api.post(&format!("/memos/{id}/save"), guard)?;
            merge(&mut item, changes)?;
            for field in ["revision", "content_hash", "etag"] {
                item[field] = ack.get(field).ok_or("Missing acknowledgement")?.clone();
            }
            item["updated_at"] = ack
                .get("updated_at")
                .cloned()
                .unwrap_or(json!(chrono::Utc::now().to_rfc3339()));
            item["excerpt"] = json!(clean(&body).chars().take(100).collect::<String>());
            item["base"] = json!(digest(&body));
        } else {
            if changes != json!({}) || item["base"] != digest(&body) {
                let (head, rest) = body.split_once('\n').unwrap_or((&body, ""));
                for f in ["status", "due_date", "priority", "linked_memo_id"] {
                    guard[f] = item[f].clone();
                }
                guard["title"] = json!(if head.trim().is_empty() {
                    "Untitled"
                } else {
                    head.trim()
                });
                guard["note"] = json!(rest.strip_prefix('\n').unwrap_or(rest));
                merge(&mut guard, changes)?;
                merge(
                    &mut item,
                    self.api.request("PATCH", &format!("/todos/{id}"), guard)?,
                )?;
                item["base"] = json!(digest(&body));
                self.data[k][id] = item.clone();
                self.save()?;
            }
            let complete = done(&path);
            if complete != (item["status"] == "completed") {
                let response=self.api.post(&format!("/todos/{id}/complete"),json!({"completed":complete,"base_revision":item["revision"],"if_match_etag":item["etag"]}))?;
                merge(&mut item, response)?;
            }
        }
        self.data[k][id] = item;
        self.save()
    }
    fn journal(&mut self, date: &str) -> Result<V> {
        let mut parent = V::Null;
        for name in ["Journal", &date[..4], &date[4..6]] {
            let books = self.data["books"].as_array_mut().ok_or("Invalid books")?;
            if let Some(b) = books.iter().find(|b| {
                b["name"] == name
                    && (b["parent_id"] == parent
                        || parent.is_null() && s(b, "parent_id").is_empty())
            }) {
                parent = b["id"].clone()
            } else {
                let book = self
                    .api
                    .post("/notebooks", json!({"name":name,"parent_id":parent}))?;
                parent = json!(valid(s(&book, "id"))?);
                books.push(book);
                self.save()?;
            }
        }
        Ok(parent)
    }
    fn create(&mut self, k: &str, intent: &Path, draft_title: Option<&str>) -> Result<()> {
        let path = intent.with_extension("md");
        let body = fs::read_to_string(&path)?.replace("\r\n", "\n");
        if body.trim().is_empty() && draft_title.is_none() {
            return Ok(());
        }
        let file = format!("Local/{}", path_str(&path)?);
        if self.data[k]
            .as_object()
            .unwrap()
            .values()
            .any(|x| x["file"] == file)
        {
            fs::remove_file(intent)?;
            return Ok(());
        }
        let stem = path.file_stem().unwrap().to_str().ok_or("Invalid name")?;
        let payload = if k == NOTES {
            let target = fs::read_to_string(intent)?;
            let book = if is_date(stem) {
                self.journal(stem)?
            } else {
                let books = self.data["books"].as_array().unwrap();
                let book = books
                    .iter()
                    .find(|b| b["id"] == target)
                    .or_else(|| books.iter().find(|b| b["slug"] == "inbox"))
                    .ok_or("Missing inbox")?;
                book["id"].clone()
            };
            let title = draft_title.unwrap_or(if is_date(stem) { stem } else { "Untitled" });
            json!({"title":title,"markdown":body,"notebook_id":book,"tags":[]})
        } else {
            let (title, details) = body.split_once('\n').unwrap_or((&body, ""));
            let title = title.trim();
            json!({"title":if title.is_empty(){"Untitled"}else{title},"note":details.strip_prefix('\n').unwrap_or(details)})
        };
        let sent = intent.with_extension("sending");
        if sent.exists() {
            return Err("Pending receipt".into());
        }
        fs::rename(intent, &sent)?;
        let mut item = if k == NOTES {
            self.api.post("/memos", payload)?["summary"].clone()
        } else {
            let t = self.api.post("/todos", payload)?;
            if !path.with_extension("state").exists() {
                atomic(&path.with_extension("state"), b"open")?
            }
            t
        };
        let id = valid(s(&item, "id"))?.to_string();
        item["file"] = json!(file);
        item["base"] = json!(if k == NOTES {
            digest(&body)
        } else {
            digest(&task_body(&item))
        });
        self.data[k][id] = item;
        self.save()?;
        fs::remove_file(sent)?;
        Ok(())
    }
    fn resolve(&self, k: &str, target: &str) -> Option<String> {
        self.data[k]
            .as_object()?
            .iter()
            .find(|(_, v)| format!("{}/{}", dir(k), s(v, "file")) == target)
            .map(|(id, _)| id.clone())
    }
    fn action(&mut self, p: &Path) -> Result<bool> {
        let line = fs::read_to_string(p)?;
        let mut fields = line.splitn(3, '\t');
        let (op, target, value) = (
            fields.next().unwrap_or(""),
            fields.next().ok_or("Missing target")?,
            fields.next().ok_or("No value")?,
        );
        let books = self.data["books"]
            .as_array_mut()
            .ok_or("Missing notebooks")?;
        if op == "book" || op == "rename" {
            if value.trim().is_empty()
                || (!target.is_empty() && !books.iter().any(|b| b["id"] == target))
            {
                return Err("Invalid notebook".into());
            }
            if op == "book" {
                let sent = p.with_extension("sending");
                fs::rename(p, &sent)?;
                let b = self.api.post(
                    "/notebooks",
                    json!({"name":value,"parent_id":if target.is_empty(){None}else{Some(target)}}),
                )?;
                valid(s(&b, "id"))?;
                books.push(b);
                self.save()?;
                fs::remove_file(sent)?;
            } else {
                let b = books
                    .iter_mut()
                    .find(|b| b["id"] == target)
                    .ok_or("Missing book")?;
                merge(
                    b,
                    self.api.request(
                        "PATCH",
                        &format!("/notebooks/{}", valid(target)?),
                        json!({"name":value}),
                    )?,
                )?;
                self.save()?;
            }
            return Ok(true);
        }
        if op == "restore" {
            valid(target)?;
            if let Some(name) = self.data["draft_trash"][target]["name"].as_str() {
                if path_str(Path::new(name))? != name || name.contains(':') {
                    return Err("Invalid local name".into());
                }
                let dst = self.home.join("Notes/Local").join(name);
                if dst.exists() {
                    return Err("Already exists".into());
                }
                let src = self.home.join("Archive/drafts").join(target);
                fs::rename(src.with_extension("md"), &dst)?;
                fs::rename(src.with_extension("intent"), dst.with_extension("intent"))?;
                self.data["draft_trash"]
                    .as_object_mut()
                    .unwrap()
                    .remove(target);
                self.save()?;
            } else if !self.data["trash"][target].is_null() {
                self.api
                    .post(&format!("/memos/{target}/restore"), json!({}))?;
                self.pull()?;
                return Ok(!self.data[NOTES][target].is_null());
            }
            return Ok(true);
        }
        let k = if matches!(op, "priority" | "due" | "link") {
            TASKS
        } else {
            NOTES
        };
        let Some(id) = self.resolve(k, target) else {
            if let Some(name) = target.strip_prefix("Notes/Local/") {
                if path_str(Path::new(name))? != name
                    || name.contains(':')
                    || !name.ends_with(".md")
                {
                    return Err("Invalid draft".into());
                }
                let path = self.home.join(target);
                if op == "trash"
                    && path.with_extension("intent").exists()
                    && fs::read_to_string(&path)?.trim().is_empty()
                {
                    let uid = format!("draft-{}", uuid::Uuid::new_v4());
                    let dest = self.home.join("Archive/drafts").join(&uid);
                    fs::create_dir_all(dest.parent().unwrap())?;
                    fs::rename(path.with_extension("intent"), dest.with_extension("intent"))?;
                    fs::rename(&path, dest.with_extension("md"))?;
                    let stem = name.trim_end_matches(".md");
                    self.data["draft_trash"][&uid] =
                        json!({"name":name,"title":if is_date(stem){stem}else{"Untitled"}});
                    self.save()?;
                    return Ok(true);
                }
            }
            return Ok(false);
        };
        valid(&id)?;
        if self.conflicts.contains(&id) {
            return Ok(false);
        }
        let item = self.data[k][&id].clone();
        if op == "trash" {
            if self.modified(k, &item)? {
                return Ok(false);
            }
            self.api
                .request("DELETE", &format!("/memos/{id}?permanent=false"), V::Null)?;
            self.data["trash"][&id] = json!(title(&item));
            self.archive(k, &id)?;
            self.save()?;
            return Ok(!self.conflicts.contains(&id));
        }
        if op == "move" {
            if item["notebook_id"] != value {
                self.api.post(
                    "/memos/batch/move",
                    json!({"memo_ids":[id],"notebook_id":value}),
                )?;
                self.pull()?;
            }
            return Ok(self.data[k][&id]["notebook_id"] == value);
        }
        let changes = match op {
            "title" if !value.trim().is_empty() => json!({"title":value}),
            "pin" => json!({"is_pinned":value=="1"}),
            "due" => json!({"due_date":if value.is_empty(){None}else{Some(value)}}),
            "priority" => json!({"priority":value.parse::<u8>()?}),
            "link" => {
                json!({"linked_memo_id":if value.is_empty(){None}else{Some(self.resolve(NOTES,value).ok_or("Missing link")?)}})
            }
            _ => return Err("Unsupported operation".into()),
        };
        if changes
            .as_object()
            .unwrap()
            .iter()
            .any(|(key, v)| item[key] != *v)
        {
            self.update(k, &id, changes)?;
        }
        Ok(!self.conflicts.contains(&id))
    }
    pub fn push(&mut self) -> Result<()> {
        let titles = pending_note_titles(&self.home);
        for k in [NOTES, TASKS] {
            let ids: Vec<_> = self.data[k].as_object().unwrap().keys().cloned().collect();
            for id in ids {
                if !self.conflicts.contains(&id) && self.modified(k, &self.data[k][&id].clone())? {
                    if let Err(e) = self.update(k, &id, json!({})) {
                        if matches!(
                            e.downcast_ref::<ureq::Error>(),
                            Some(ureq::Error::StatusCode(409 | 412))
                        ) {
                            self.conflicts.insert(id);
                        } else {
                            return Err(e);
                        }
                    }
                }
            }
            let local = self.home.join(dir(k)).join("Local");
            for p in list(&local, "intent") {
                let title = titles.get(&p.with_extension("md")).map(String::as_str);
                self.create(k, &p, title)?;
            }
            for p in list(&local, "sending") {
                self.conflicts.insert(path_str(&p)?.to_owned());
            }
        }
        let actions = self.home.join("Actions");
        for p in list(&actions, "pending") {
            match self.action(&p) {
                Ok(true) if p.exists() => fs::remove_file(p)?,
                Err(e)
                    if matches!(
                        e.downcast_ref::<ureq::Error>(),
                        Some(ureq::Error::StatusCode(400 | 404 | 409 | 412 | 422))
                    ) && p.exists() =>
                {
                    fs::rename(&p, p.with_extension("rejected"))?
                }
                Err(e) => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
    pub fn status(&self) -> &'static str {
        let actions = self.home.join("Actions");
        if !self.conflicts.is_empty()
            || !list(&actions, "sending").is_empty()
            || !list(&actions, "rejected").is_empty()
        {
            "Conflict · local copy kept"
        } else if !list(&actions, "pending").is_empty() {
            "Queued · waiting for content"
        } else {
            "Synced"
        }
    }
}
