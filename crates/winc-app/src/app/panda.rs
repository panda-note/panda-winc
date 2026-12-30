use super::*;
mod create;
mod lint;
mod menu;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod todo;
pub(crate) use menu::Choice;
use std::{collections::HashSet, fs, path::PathBuf};
use winc_editor::PreviewMode;

pub(crate) struct Note {
    pub path: Option<PathBuf>,
    pub book: String,
    pub title: String,
    pub excerpt: String,
    pub pinned: bool,
    pub stamp: String,
}

pub(crate) struct Book {
    pub id: String,
    parent: String,
    pub name: String,
}

pub(crate) struct Task {
    pub path: PathBuf,
    pub title: String,
    pub due: String,
    pub done: bool,
    pub priority: u8,
    pub link: String,
}
impl Task {
    fn read(path: PathBuf, completed: bool, due: &str, priority: &str) -> Self {
        let title = fs::read_to_string(&path)
            .ok()
            .and_then(|s| s.lines().next().map(str::to_owned))
            .unwrap_or_default();
        let done = match fs::read_to_string(path.with_extension("state")).as_deref() {
            Ok("done") => true,
            Ok("open") => false,
            _ => completed,
        };
        Self {
            path,
            title,
            due: due.to_owned(),
            done,
            link: String::new(),
            priority: priority.parse().unwrap_or(0),
        }
    }
    fn toggle(&mut self) -> std::io::Result<()> {
        fs::write(
            self.path.with_extension("state"),
            if self.done { "open" } else { "done" },
        )?;
        self.done = !self.done;
        Ok(())
    }
}
pub(crate) const FILTERS: [&str; 5] = ["All Tasks", "Inbox", "Today", "Upcoming", "Completed"];
#[derive(Default)]
pub(crate) struct Library {
    creating: Option<create::NewNote>,
    last_created: Option<(DocumentId, std::time::Instant)>,
    pub search: search::Search,
    pub composer: Option<todo::Composer>,
    lint: lint::Lint,
    pub lint_enabled: bool,
    pub trash: Vec<(String, String)>,
    pub capture: bool,
    image_retries: std::collections::HashMap<PathBuf, std::time::SystemTime>,
    capture_lock: Option<fs::File>,
    pub(crate) root: PathBuf,
    pub notes: Vec<Note>,
    pub tasks: Vec<Task>,
    pub todos: bool,
    pub filter: usize,
    pub books: Vec<Book>,
    inbox: String,
    show_split: bool,
    pub(crate) settings_page: Option<settings::Page>,
    pub selected: String,
    pub folded: HashSet<String>,
    pub scroll: [f32; 2],
    pub leader: bool,
    pub parent: Option<crate::winc::WindowKey>,
    pub floating: Option<(crate::winc::WindowKey, PathBuf)>,
    pub dock: bool,
    pub sync: String,
    next_check: Option<std::time::Instant>,
    index_time: Option<std::time::SystemTime>,
}

impl Library {
    pub(super) fn load() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("PANDA_HOME")?);
        Self::from_home(home)
    }
    pub(super) fn from_home(home: PathBuf) -> Option<Self> {
        let mut lib = Self {
            root: home.join("Notes"),
            lint_enabled: !home.join("lint-off").exists(),
            show_split: home.join("show-split").is_file(),
            sync: fs::read_to_string(home.join("sync.txt")).unwrap_or_else(|_| "Offline".into()),
            index_time: fs::metadata(home.join("index.tsv"))
                .and_then(|m| m.modified())
                .ok(),
            ..Default::default()
        };
        for line in fs::read_to_string(home.join("index.tsv")).ok()?.lines() {
            let fields: Vec<_> = line.split('\t').collect();
            match fields.as_slice() {
                ["D", id, title] => lib.trash.push((id.to_string(), title.to_string())),
                ["I", id] => lib.inbox = id.to_string(),
                ["B", id, parent, name] => lib.books.push(Book {
                    id: id.to_string(),
                    parent: parent.to_string(),
                    name: name.to_string(),
                }),
                ["T", id, status, due, priority, rest @ ..] => {
                    let path = home.join("Tasks").join(format!("{id}.md"));
                    let mut task = Task::read(path, *status == "completed", due, priority);
                    task.link = rest.first().copied().unwrap_or_default().to_string();
                    lib.tasks.push(task);
                }
                ["N", file, book, title, excerpt, pin, stamp] => lib.notes.push(Note {
                    path: (!file.is_empty()).then(|| lib.root.join(file)),
                    book: book.to_string(),
                    title: title.to_string(),
                    excerpt: excerpt.to_string(),
                    pinned: *pin == "1",
                    stamp: stamp.to_string(),
                }),
                _ => {}
            }
        }
        let local_tasks = home.join("Tasks/Local");
        fs::create_dir_all(&local_tasks).ok()?;
        for entry in fs::read_dir(local_tasks).ok()?.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "md")
                && !lib.tasks.iter().any(|t| t.path == path)
            {
                lib.tasks.insert(0, Task::read(path, false, "", "0"));
            }
        }
        if lib.inbox.is_empty() {
            lib.inbox = lib
                .books
                .iter()
                .find(|b| b.parent.is_empty() && b.name.eq_ignore_ascii_case("Inbox"))
                .map(|b| b.id.clone())
                .unwrap_or_default();
        }
        let drafts = lib.root.join("Local");
        fs::create_dir_all(&drafts).ok()?;
        let mut files: Vec<_> = fs::read_dir(drafts)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .collect();
        files.sort();
        for path in files {
            if path.extension().is_some_and(|e| e == "md")
                && !path.with_extension("quick").exists()
                && !lib.notes.iter().any(|n| n.path.as_ref() == Some(&path))
            {
                lib.add_local(path);
            }
        }
        // The index can be refreshed before a queued rename reaches the server.
        let titles = panda_core::pending_note_titles(&home);
        for note in &mut lib.notes {
            if let Some(path) = &note.path
                && let Some(title) = titles.get(path)
            {
                note.title.clone_from(title);
            }
        }
        Some(lib)
    }

    fn add_local(&mut self, path: PathBuf) {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let journal = stem.len() == 8 && stem.bytes().all(|b| b.is_ascii_digit());
        let title = if journal {
            stem.to_string()
        } else {
            "Untitled".into()
        };
        let target = fs::read_to_string(path.with_extension("intent"))
            .or_else(|_| fs::read_to_string(path.with_extension("sending")))
            .unwrap_or_default();
        let book = if journal {
            self.books
                .iter()
                .find(|b| b.parent.is_empty() && b.name == "Journal")
                .map(|b| b.id.clone())
                .unwrap_or_default()
        } else if self.books.iter().any(|b| b.id == target) {
            target
        } else {
            self.inbox.clone()
        };
        let excerpt = fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(100)
            .collect();
        self.notes.insert(
            0,
            Note {
                path: Some(path),
                book,
                title,
                excerpt,
                pinned: false,
                stamp: String::new(),
            },
        );
    }

    pub fn tree(&self) -> Vec<(usize, usize, bool)> {
        self.book_rows(false)
    }
    fn book_rows(&self, expanded: bool) -> Vec<(usize, usize, bool)> {
        let mut rows = Vec::new();
        let mut pending = self
            .books
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, b)| b.parent.is_empty())
            .map(|(i, _)| (i, 0))
            .collect::<Vec<_>>();
        while let Some((i, depth)) = pending.pop() {
            let book = &self.books[i];
            let children = self
                .books
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, b)| b.parent == book.id);
            let branch = children.clone().next().is_some();
            rows.push((i, depth, branch));
            if branch && (expanded || !self.folded.contains(&book.id)) {
                pending.extend(children.map(|(j, _)| (j, depth + 1)));
            }
        }
        rows
    }

    pub fn task_rows(&self) -> Vec<usize> {
        let (y, m, d, ..) = crate::system::local_time();
        let today = format!("{y:04}-{m:02}-{d:02}");
        let mut rows: Vec<_> = self
            .tasks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                match self.filter {
                    1 => !t.done && t.due.is_empty(),
                    2 => !t.done && t.due == today,
                    3 => !t.done && t.due > today,
                    4 => t.done,
                    _ => true,
                }
                .then_some(i)
            })
            .collect();
        rows.sort_by_key(|&i| {
            let t = &self.tasks[i];
            (
                t.done,
                t.due.is_empty(),
                &t.due,
                std::cmp::Reverse(t.priority),
            )
        });
        rows
    }
    pub fn title(&self, path: &std::path::Path) -> Option<&str> {
        self.notes
            .iter()
            .find(|n| n.path.as_deref() == Some(path))
            .map(|n| n.title.as_str())
            .or_else(|| {
                self.tasks
                    .iter()
                    .find(|t| t.path == path)
                    .map(|t| t.title.as_str())
            })
    }
    fn new_task(&mut self, body: &str) -> std::io::Result<PathBuf> {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = self
            .root
            .with_file_name("Tasks")
            .join("Local")
            .join(format!("{id}.md"));
        use std::io::Write;
        fs::create_dir_all(path.parent().unwrap())?;
        let mut file = fs::File::create_new(&path)?;
        if let Err(err) = file
            .write_all(body.as_bytes())
            .and_then(|_| file.sync_all())
            .and_then(|_| fs::write(path.with_extension("intent"), "task"))
        {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(err);
        }
        self.tasks
            .insert(0, Task::read(path.clone(), false, "", "0"));
        self.filter = 0;
        self.scroll = [0.; 2];
        self.todos = true;
        Ok(path)
    }
    pub fn visible(&self) -> Vec<usize> {
        self.notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                self.selected.is_empty()
                    || if self.selected == "@pinned" {
                        n.pinned
                    } else {
                        n.book == self.selected
                    }
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn lock_capture(&self) -> std::io::Result<fs::File> {
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root.join("Local/capture.lock"))?;
        file.try_lock()?;
        Ok(file)
    }
    pub(super) fn quick_draft(&self) -> std::io::Result<Option<PathBuf>> {
        let _guard = match self.lock_capture() {
            Ok(lock) => lock,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                fs::write(self.root.parent().unwrap().join("quick-focus"), "")?;
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        let folder = self.root.join("Local");
        for e in fs::read_dir(&folder)? {
            let path = e?.path();
            if path.extension().is_some_and(|s| s == "quick") && path.with_extension("md").is_file()
            {
                return Ok(Some(path.with_extension("md")));
            }
        }
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = folder.join(format!("Capture-{id}.md"));
        fs::write(path.with_extension("quick"), "@capture")?;
        fs::File::create_new(&path)?;
        Ok(Some(path))
    }
    fn journal(&mut self) -> std::io::Result<Option<PathBuf>> {
        let (y, m, d, ..) = crate::system::local_time();
        let date = format!("{y:04}{m:02}{d:02}");
        if let Some(note) = self.notes.iter().find(|n| n.title == date) {
            return Ok(note.path.clone());
        }
        let path = self.root.join("Local").join(format!("{date}.md"));
        create::write_draft(&path, self.draft_book())?;
        self.add_local(path.clone());
        self.selected = self.notes[0].book.clone();
        self.scroll[1] = 0.;
        Ok(Some(path))
    }
}

impl App {
    // The authenticated downloader can populate the cache after the first paint.
    // Retry each new version once, even when the editor is otherwise idle.
    pub(super) fn panda_retry_images(&mut self) {
        use crate::app::preview::markdown::ImageSlot;
        let Some(lib) = self.panda.as_mut() else {
            return;
        };
        let md = &self.preview.markdown;
        lib.image_retries
            .retain(|path, _| md.images.contains_key(path));
        let mut pending = Vec::new();
        for (path, slot) in &md.images {
            if !matches!(slot, ImageSlot::Failed) {
                continue;
            }
            let Some(url) = md.urls.get(path) else {
                continue;
            };
            if !url.contains("/resources/")
                || !url.ends_with("/blob")
                || !(url.starts_with("https://") || url.starts_with("http://"))
            {
                continue;
            }
            let Ok(stamp) = fs::metadata(path).and_then(|m| m.modified()) else {
                continue;
            };
            if lib.image_retries.get(path) != Some(&stamp) {
                lib.image_retries.insert(path.clone(), stamp);
                pending.push((path.clone(), url.clone()));
            }
        }
        for (path, url) in pending {
            self.preview.markdown.images.remove(&path);
            self.request_markdown_image(&path, &url);
        }
    }

    pub(super) fn panda_tick(&mut self, now: std::time::Instant) -> Option<std::time::Instant> {
        if self.panda_compact() && self.editor.documents.is_empty() && !self.window.hidden {
            self.request_close_window();
            return None;
        }
        self.poll_settings();
        if self.panda.as_ref().is_some_and(Library::creating_note) {
            self.poll_new_note();
            self.request_redraw();
            return Some(now + std::time::Duration::from_millis(16));
        }
        if self.panda_poll_find() {
            return Some(now + std::time::Duration::from_millis(32));
        }
        let lib = self.panda.as_mut()?;
        if let Some(next) = lib.next_check
            && next > now
        {
            return Some(next);
        }
        self.panda_retry_images();
        let lib = self.panda.as_mut()?;
        let home = lib.root.parent()?.to_path_buf();
        if lib.parent.is_none() && fs::remove_file(home.join("activate-window")).is_ok() {
            self.show_window();
            return Some(now);
        }
        if lib.parent.is_none() && fs::remove_file(home.join("quick-request")).is_ok() {
            self.panda_action("c");
            return Some(now + std::time::Duration::from_millis(100));
        }
        if lib.capture && fs::remove_file(home.join("quick-focus")).is_ok() {
            self.show_window();
            return Some(now + std::time::Duration::from_millis(100));
        }
        let next = now + std::time::Duration::from_millis(350);
        lib.next_check = Some(next);
        lib.lint_enabled = !home.join("lint-off").exists();
        let show_split = home.join("show-split").is_file();
        if lib.show_split != show_split {
            lib.show_split = show_split;
            self.relayout();
            self.request_redraw();
            return Some(next);
        }
        let stamp = fs::metadata(home.join("index.tsv"))
            .and_then(|m| m.modified())
            .ok();
        if stamp != lib.index_time
            && let Some(mut fresh) = Library::from_home(home.clone())
        {
            fresh.search = std::mem::take(&mut lib.search);
            fresh.last_created = lib.last_created;
            fresh.image_retries = std::mem::take(&mut lib.image_retries);
            fresh.capture = lib.capture;
            fresh.settings_page = lib.settings_page.take();
            fresh.composer = lib.composer.take();
            fresh.lint = std::mem::take(&mut lib.lint);
            fresh.capture_lock = lib.capture_lock.take();
            fresh.parent = lib.parent;
            fresh.floating = lib.floating.take();
            fresh.dock = lib.dock;
            fresh.todos = lib.todos;
            fresh.selected = lib.selected.clone();
            fresh.folded = lib.folded.clone();
            fresh.scroll = lib.scroll;
            fresh.filter = lib.filter;
            fresh.leader = lib.leader;
            fresh.next_check = Some(next);
            if let Some(path) = self.editor.active().and_then(|d| d.path.as_deref())
                && !fresh.selected.is_empty()
                && lib
                    .notes
                    .iter()
                    .any(|n| n.path.as_deref() == Some(path) && n.book == fresh.selected)
                && let Some(n) = fresh.notes.iter().find(|n| n.path.as_deref() == Some(path))
            {
                fresh.selected = n.book.clone();
            }
            *lib = fresh;
            self.request_redraw();
        } else if let Ok(state) = fs::read_to_string(home.join("sync.txt"))
            && state != lib.sync
        {
            lib.sync = state;
            self.request_redraw();
        }
        Some(next)
    }
    pub(in crate::app) fn panda_flush_notes(&mut self) -> bool {
        if self.panda.is_none() {
            return true;
        }
        self.wait_for_saves();
        let dirty: Vec<_> = self
            .editor
            .documents
            .iter()
            .filter(|doc| doc.path.is_some() && doc.is_dirty())
            .map(|doc| (doc.id, doc.in_conflict()))
            .collect();
        for (id, conflict) in dirty {
            if conflict || !self.write_document(id, None, true) {
                self.flash("Couldn't save note · Check for conflicts");
                return false;
            }
        }
        true
    }

    pub(super) fn panda_note(&mut self, path: Option<PathBuf>) {
        if let Some(path) = path.filter(|p| p.is_file()) {
            if self
                .panda
                .as_ref()
                .and_then(|l| l.floating.as_ref())
                .is_some_and(|(_, p)| *p == path)
            {
                self.panda_action("o");
                return;
            }
            if !self.panda_flush_notes() {
                return;
            }
            self.panda_open_saved(&path);
        } else {
            self.flash("Body unavailable offline");
        }
    }

    /// Caller has already flushed the previous document.
    fn panda_open_saved(&mut self, path: &std::path::Path) -> bool {
        self.open_path(path);
        let Some(doc) = self
            .editor
            .active()
            .filter(|d| d.path.as_deref() == Some(path))
        else {
            return false;
        };
        let active = doc.id;
        let previous = self
            .editor
            .tabs()
            .iter()
            .filter(|d| d.id != active && !d.is_dirty())
            .map(|d| d.id)
            .collect();
        self.close_tabs(previous);
        self.set_focus(Focus::Editor);
        true
    }

    pub(crate) fn panda_finish_popup(&mut self) {
        if !self.panda_flush_notes() {
            return;
        }
        if let Some(window) = &self.window.handle
            && !window.is_maximized()
            && !window.is_minimized().unwrap_or(false)
            && let Some(home) = self.panda.as_ref().and_then(|l| l.root.parent())
            && let Ok(pos) = window.outer_position()
        {
            let size = window.inner_size();
            let _ = fs::write(
                home.join("floating-window"),
                format!("{} {} {} {}", pos.x, pos.y, size.width, size.height),
            );
        }
        if let Some(lib) = &mut self.panda {
            lib.parent = None;
            lib.dock = false;
        }
        self.request_close_window();
    }

    pub(crate) fn panda_popup(&mut self, parent: crate::winc::WindowKey) {
        let Some(lib) = self.panda.as_mut() else {
            return;
        };
        lib.settings_page = None;
        lib.parent = Some(parent);
        lib.leader = false;
        let quick = self
            .editor
            .active()
            .and_then(|d| d.path.as_ref())
            .is_some_and(|p| p.with_extension("quick").is_file());
        if quick {
            lib.capture = true;
            lib.capture_lock = lib.lock_capture().ok();
        }
        self.set_sidebar(false);
        if quick && !self.window.always_on_top {
            self.toggle_always_on_top();
        }
        if let Some(window) = &self.window.handle {
            window.set_maximized(false);
            window.set_min_inner_size(Some(winit::dpi::LogicalSize::new(360., 280.)));
            let saved = self
                .panda
                .as_ref()
                .and_then(|l| l.root.parent())
                .and_then(|home| fs::read_to_string(home.join("floating-window")).ok())
                .and_then(|s| {
                    s.split_whitespace()
                        .map(str::parse::<i32>)
                        .collect::<Result<Vec<_>, _>>()
                        .ok()
                });
            let restored = if let Some(&[x, y, w, h]) = saved.as_deref().filter(|_| !quick)
                && w > 0
                && h > 0
                && window.available_monitors().any(|monitor| {
                    let pos = monitor.position();
                    let size = monitor.size();
                    x >= pos.x
                        && y >= pos.y
                        && x.saturating_add(w) <= pos.x + size.width as i32
                        && y.saturating_add(48) <= pos.y + size.height as i32
                        && h <= size.height as i32
                }) {
                window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
                let _ =
                    window.request_inner_size(winit::dpi::PhysicalSize::new(w as u32, h as u32));
                true
            } else {
                false
            };
            if !restored {
                let _ = window.request_inner_size(winit::dpi::LogicalSize::new(600., 480.));
                if let Some(m) = window.current_monitor() {
                    let pos = m.position();
                    let size = m.size();
                    let scale = window.scale_factor();
                    window.set_outer_position(winit::dpi::PhysicalPosition::new(
                        pos.x + ((size.width as i32 - (600. * scale) as i32) / 2).max(0),
                        pos.y + ((size.height as i32 - (480. * scale) as i32) / 2).max(0),
                    ));
                }
            }
        }
        self.set_focus(Focus::Editor);
        self.relayout();
        self.request_redraw();
        if quick {
            self.set_preview_mode(PreviewMode::Source);
            self.vim_snippet_insert();
        }
    }

    pub(in crate::app) fn panda_capture_submit(&mut self) {
        use winc_core::Lines;
        if !self.panda.as_ref().is_some_and(|lib| lib.capture) {
            return;
        }
        self.wait_for_saves();
        let Some(doc) = self.editor.active() else {
            return;
        };
        let Some(path) = doc.path.clone() else { return };
        if doc.is_pending()
            || doc
                .text()
                .substring(0, doc.text().end_pos())
                .trim()
                .is_empty()
        {
            self.flash("Write something first");
            return;
        }
        let id = doc.id;
        if !self.save_document(id, None) {
            return;
        }
        if let Err(e) = fs::rename(path.with_extension("quick"), path.with_extension("intent")) {
            self.flash(e.to_string());
            return;
        }
        self.request_close_window();
    }

    pub(super) fn panda_action(&mut self, key: &str) {
        if self.panda.as_ref().is_some_and(|lib| lib.capture) {
            match key {
                "w" => self.panda_capture_submit(),
                "k" => self.toggle_always_on_top(),
                _ => {}
            }
            return;
        }
        let parent = self.panda.as_ref().and_then(|lib| lib.parent);
        if parent.is_some() && !matches!(key, "o" | "w" | "v" | "k" | "m" | "l") {
            return;
        }
        match key {
            "," | "i" => self.open_panda_settings(key),
            "releases" => self.open_release_notes_page(),
            "u" | "system" => {
                let choice = if key == "system" {
                    ThemeChoice::Auto
                } else if self.palette.dark {
                    ThemeChoice::Light
                } else {
                    ThemeChoice::Dark
                };
                self.set_theme_choice(choice);
                let dark = self.palette.dark;
                let name = self.appearance.themes.list(dark)[self.theme_slot(dark)].name();
                self.flash(name.to_owned());
            }
            "m" => {
                self.panda_context(true);
            }
            "k" => self.toggle_always_on_top(),
            "o" => {
                if parent.is_some() {
                    self.request_close_window();
                } else if let Some((key, _)) = &self.panda.as_ref().unwrap().floating {
                    self.link
                        .shared
                        .request(crate::winc::Request::Focus(*key, None));
                } else if !self.panda.as_ref().unwrap().todos
                    && let Some(id) = self.editor.active().map(|d| d.id)
                    && self.panda_flush_notes()
                {
                    self.move_tabs_to_new_window(&[id]);
                }
            }
            "c" => match self.panda.as_ref().unwrap().quick_draft() {
                Ok(Some(path)) => {
                    // Quick Capture is transferred straight to its own window.
                    self.open_path(&path);
                    if let Some(doc) = self
                        .editor
                        .active()
                        .filter(|d| d.path.as_ref() == Some(&path))
                    {
                        self.move_tabs_to_new_window(&[doc.id]);
                    }
                }
                Ok(None) => {}
                Err(e) => self.flash(e.to_string()),
            },
            "t" => {
                let lib = self.panda.as_mut().unwrap();
                lib.todos = !lib.todos;
                lib.scroll = [0.; 2];
                let path = if lib.todos {
                    lib.task_rows().first().map(|&i| lib.tasks[i].path.clone())
                } else {
                    lib.visible()
                        .into_iter()
                        .find_map(|i| lib.notes[i].path.clone())
                };
                if let Some(path) = path {
                    self.panda_note(Some(path));
                }
            }
            "a" => self.compose_todo(),
            "l" => self.panda_lint_list(),
            "n" => self.begin_new_note(None),
            "j" => {
                let path = match self.panda.as_mut().unwrap().journal() {
                    Ok(path) => path,
                    Err(e) => return self.flash(e.to_string()),
                };
                self.panda.as_mut().unwrap().todos = false;
                self.panda_note(path);
            }
            "v" => self.toggle_preview(),
            "s" => self.choose_preview_mode(if self.display_mode() == Some(PreviewMode::Split) {
                PreviewMode::Source
            } else {
                PreviewMode::Split
            }),
            "w" => self.save_active(),
            "/" => self.open_search_dialog_with(None),
            "p" | "menu" | "trash" => self.panda_commands(key),
            "d" => self.panda_delete_active(),
            "rename" => {
                self.panda_edit_title();
            }
            "sidebar" => self.set_sidebar(!self.sidebar_open()),
            "r" => {
                let lib = self.panda.as_mut().unwrap();
                if let Some(home) = lib.root.parent()
                    && home.join("sync.txt").exists()
                {
                    if fs::write(home.join("refresh"), "").is_ok() {
                        lib.sync = "Syncing".into();
                    }
                } else {
                    self.flash("Offline workspace");
                }
            }
            "b" => {
                self.panda.as_mut().unwrap().todos = false;
                self.set_sidebar_view(SidebarView::Files);
                self.panels.sidebar.visible = true;
                self.relayout();
            }
            _ => {}
        }
    }

    pub(super) fn panda_key(&mut self, base: &str, space: bool, repeat: bool) -> bool {
        if self.panda.is_none() {
            return false;
        }
        let ready = self.focus == Focus::Editor
            && self.pointer.modifiers.is_empty()
            && self.ime.preedit.is_empty()
            && self.ime.field_preedit.is_empty()
            && !self.lsp_renaming()
            && self.input.pending_chord.is_none()
            && (self.editor.active().is_none()
                || self.vim_engine().is_some_and(|v| {
                    v.mode() == winc_vim::Mode::Normal
                        && v.pending().is_empty()
                        && v.prompt().is_none()
                }));
        let lib = self.panda.as_mut().unwrap();
        if !ready {
            lib.leader = false;
            return false;
        }
        if lib.leader {
            if !repeat {
                lib.leader = false;
                self.panda_action(base);
            }
            return true;
        }
        lib.leader = space;
        space
    }
}

pub(crate) const BOOK: f32 = 30.;
pub(crate) const NOTE: f32 = 72.;
pub(crate) const TASK: f32 = 49.;
pub(crate) const LIST_INSET: f32 = 6.;
pub(crate) const LIST_GAP: f32 = 4.;

// Offset includes the scroll position. Keep the margins and gaps non-interactive.
fn list_row(offset: f32, height: f32) -> Option<usize> {
    let y = offset - LIST_INSET;
    (y >= 0. && y % height < height - LIST_GAP).then(|| (y / height) as usize)
}

pub(crate) const TREE_START: f32 = 123.;
use cpui_render::Rect as HeaderRect;
pub(crate) struct Header {
    pub bar: HeaderRect,
    pub brand: HeaderRect,
    pub search: HeaderRect,
    pub menu: HeaderRect,
}
impl Header {
    pub fn layout(l: &winc_layout::Layout) -> Self {
        let bar = HeaderRect::new(0., 0., l.window.w, winc_theme::TOP_BAR_END + 2.);
        let left = l.controls_left.right().max(l.window.x) + 10.;
        let right = if l.controls.w > 0. {
            l.controls.x - 14.
        } else {
            l.window.right() - 12.
        };
        let room = right - left;
        let y = (bar.h - 30.) / 2.;
        let menu = HeaderRect::new(left, y, 30., 30.);
        let brand = HeaderRect::new(
            menu.right() + 6.,
            0.,
            if room >= 470. { 118. } else { 0. },
            bar.h,
        );
        let start = brand.right() + 12.;
        let end = right - 14.;
        let w = (bar.w * 0.34).clamp(190., 430.).min((end - start).max(0.));
        let x = ((bar.w - w) / 2.).min(end - w).max(start).round();
        let search = HeaderRect::new(x, y, w, 30.);
        Self {
            bar,
            brand,
            search,
            menu,
        }
    }
    pub fn controls(&self) -> [(HeaderRect, &'static str); 2] {
        [(self.search, "/"), (self.menu, "menu")]
    }
}
#[cfg(test)]
pub(crate) fn search_rect(l: &winc_layout::Layout) -> HeaderRect {
    Header::layout(l).search
}
pub(crate) fn split(width: f32) -> f32 {
    (width * 0.42).round()
}

pub(crate) fn new_item_button(layout: &winc_layout::Layout) -> (HeaderRect, bool) {
    let side = layout.sidebar;
    let head = layout.sidebar_header;
    let cy = head.y + head.h / 2.;
    if side.w - split(side.w) > 190. {
        (
            HeaderRect::new(side.right() - 104., cy - 14., 96., 28.),
            true,
        )
    } else {
        (
            HeaderRect::new(side.right() - 34., cy - 12., 24., 24.),
            false,
        )
    }
}

impl App {
    pub(crate) fn panda_compact(&self) -> bool {
        self.panda
            .as_ref()
            .is_some_and(|lib| lib.capture || lib.parent.is_some())
    }
    pub(crate) fn show_split_button(&self) -> bool {
        self.panda.as_ref().is_none_or(|lib| lib.show_split)
    }
    pub(crate) fn preview_buttons(&self, group: HeaderRect) -> [HeaderRect; 3] {
        if self.show_split_button() {
            return winc_layout::preview_segments(group);
        }
        let gap = group.w * 0.04;
        let w = (group.w - gap) * 0.5;
        [
            HeaderRect::new(group.x, group.y, w, group.h),
            HeaderRect::default(),
            HeaderRect::new(group.right() - w, group.y, w, group.h),
        ]
    }
    pub(crate) fn panda_main(&self) -> bool {
        self.panda.is_some() && !self.panda_compact() && !self.settings.open
    }
    pub(in crate::app) fn panda_header_target(&self, x: f32, y: f32) -> Option<&'static str> {
        if !self.panda_main()
            || self.search_dialog.open
            || self.overlays.picker.open
            || self.overlays.has_dialog()
            || self.popup().is_some()
        {
            return None;
        }
        if let Some((_, key)) = Header::layout(&self.layout)
            .controls()
            .into_iter()
            .find(|(r, _)| r.w > 0. && r.contains(x, y))
        {
            return Some(key);
        }
        if self.editor.active().is_none() {
            return None;
        }
        if self.panda_title_rect().contains(x, y) {
            return Some("title");
        }
        let r = self.panda_toolbar();
        if r.contains(x, y) && x > r.right() - 68. {
            return Some(if x > r.right() - 34. { "m" } else { "o" });
        }
        None
    }
    pub(crate) fn panda_popup_buttons(&self) -> [(HeaderRect, &'static str); 3] {
        let r = self.layout.tabs;
        let pin = if r.w >= 400. { 122. } else { 32. };
        let btn = |offset, w| HeaderRect::new(r.right() - offset, r.y + (r.h - 28.) / 2., w, 28.);
        [
            (btn(pin + 68., pin), "k"),
            (btn(64., 30.), "v"),
            (btn(32., 30.), "o"),
        ]
    }
    pub(crate) fn panda_focus_button(&self) -> HeaderRect {
        let r = self.layout.editor;
        let w = r.w.min(216.);
        HeaderRect::new(r.x + (r.w - w) * 0.5, r.y + (r.h - 36.) * 0.5, w, 36.)
    }
    pub(crate) fn panda_capture_button(&self) -> HeaderRect {
        let r = self.layout.tabs;
        HeaderRect::new(r.right() - 92., r.y + (r.h - 28.) / 2., 90., 28.)
    }
    pub(crate) fn panda_toolbar(&self) -> HeaderRect {
        let mut r = self.layout.tabs;
        if self.panda_main() && self.layout.preview.w > 0. {
            r.w = self.layout.preview.right() + 68. - r.x;
        }
        r
    }
    pub(super) fn panda_pointer(&mut self, scroll: Option<f32>) -> bool {
        if self.panda.is_some()
            && scroll.is_none()
            && !self.settings.open
            && !self.overlays.has_dialog()
            && !self.search_dialog.open
            && !self.overlays.picker.open
            && self.popup().is_none()
        {
            let (x, y) = self.pointer.mouse;
            if self.panda.as_ref().is_some_and(|l| l.floating.is_some())
                && self.panda_focus_button().contains(x, y)
            {
                self.panda_action("o");
                return true;
            }
            if self.panda_lint_count() > 0 && self.panda_lint_rect().contains(x, y) {
                self.panda_lint_list();
                return true;
            }
            if self.panda_compact() && self.layout.tabs.contains(x, y) {
                let capture = self.panda.as_ref().unwrap().capture;
                if capture && self.panda_capture_button().contains(x, y) {
                    self.panda_capture_submit();
                } else if !capture
                    && let Some((_, key)) = self
                        .panda_popup_buttons()
                        .into_iter()
                        .find(|(r, _)| r.contains(x, y))
                {
                    self.panda_action(key);
                } else if !capture && self.panda_title_rect().contains(x, y) {
                    self.panda_edit_title();
                } else if let Some(window) = &self.window.handle {
                    let _ = window.drag_window();
                }
                return true;
            }
            if self.panda_main() {
                if let Some(key) = self.panda_header_target(x, y) {
                    if key == "title" {
                        return self.panda_edit_title();
                    }
                    self.panda_action(key);
                    self.request_redraw();
                    return true;
                }
            }
        }
        if self.panda.is_none()
            || self.panels.sidebar.view != SidebarView::Files
            || !self.sidebar_open()
            || self.settings.open
            || self.overlays.has_dialog()
            || self.overlays.picker.open
            || self.search_dialog.open
            || self.popup().is_some()
        {
            return false;
        }
        let (x, y) = self.pointer.mouse;
        let side = self.layout.sidebar;
        let header = self.layout.sidebar_header;
        if !side.contains(x, y) || y < header.y || x >= side.right() - 3. {
            return false;
        }
        self.request_redraw();
        let x = x - side.x;
        let col = usize::from(x >= split(side.w));
        let lib = self.panda.as_mut().unwrap();
        if let Some(dy) = scroll {
            lib.scroll[col] = (lib.scroll[col] - dy).max(0.);
            return true;
        }
        if y < header.bottom() {
            if col == 0 {
                if (x >= split(side.w) / 2.) != lib.todos {
                    self.panda_action("t");
                }
            } else if new_item_button(&self.layout).0.contains(x + side.x, y) {
                let key = if lib.todos { "a" } else { "n" };
                self.panda_action(key);
            }
            return true;
        }
        let offset = y - header.bottom() + lib.scroll[col];
        if col == 1
            && (44.0..66.0).contains(&offset)
            && (if lib.todos {
                lib.task_rows().is_empty()
            } else {
                lib.visible().is_empty()
            })
        {
            let key = if lib.todos { "a" } else { "n" };
            self.panda_action(key);
            return true;
        }
        if lib.todos {
            if col == 0 {
                let row = (offset / BOOK) as usize;
                if row < FILTERS.len() {
                    lib.filter = row;
                    lib.scroll[1] = 0.;
                }
            } else if let Some(row) = list_row(offset, TASK)
                && let Some(&i) = lib.task_rows().get(row)
            {
                if x - split(side.w) < 38. {
                    if let Err(e) = lib.tasks[i].toggle() {
                        self.flash(e.to_string());
                    }
                } else {
                    let path = lib.tasks[i].path.clone();
                    self.panda_note(Some(path));
                }
            }
            return true;
        }
        if col == 0 {
            if (2. * BOOK..3. * BOOK).contains(&offset) {
                self.panda_action("trash");
            } else if (3. * BOOK..TREE_START).contains(&offset) && x > split(side.w) - 32. {
                self.panda_new_book();
            } else if offset < 2. * BOOK {
                lib.selected = if offset < BOOK {
                    String::new()
                } else {
                    "@pinned".into()
                };
                lib.scroll[1] = 0.;
            } else if offset >= TREE_START
                && let Some(&(i, depth, branch)) =
                    lib.tree().get(((offset - TREE_START) / BOOK) as usize)
            {
                let id = lib.books[i].id.clone();
                if branch && x < 28. + depth as f32 * 13. {
                    if !lib.folded.remove(&id) {
                        lib.folded.insert(id);
                    }
                } else {
                    lib.selected = id;
                    lib.scroll[1] = 0.;
                }
            }
        } else if let Some(row) = list_row(offset, NOTE)
            && let Some(&i) = lib.visible().get(row)
        {
            let path = lib.notes[i].path.clone();
            self.panda_note(path);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panda_list_hits_only_visible_cards() {
        for height in [NOTE, TASK] {
            assert_eq!(list_row(LIST_INSET - 1., height), None);
            assert_eq!(list_row(LIST_INSET, height), Some(0));
            let end = LIST_INSET + height - LIST_GAP;
            assert_eq!(list_row(end - 1., height), Some(0));
            assert_eq!(list_row(end, height), None);
            assert_eq!(list_row(LIST_INSET + height, height), Some(1));
        }
    }

    #[test]
    fn panda_tree_collapse_preserves_siblings() {
        let mut lib = Library::default();
        for (id, parent) in [("a", ""), ("b", "a"), ("c", "b"), ("d", "")] {
            lib.books.push(Book {
                id: id.into(),
                parent: parent.into(),
                name: id.into(),
            });
        }
        assert_eq!(
            lib.tree(),
            [(0, 0, true), (1, 1, true), (2, 2, false), (3, 0, false)]
        );
        lib.folded.insert("a".into());
        assert_eq!(lib.tree(), [(0, 0, true), (3, 0, false)]);
    }
}
