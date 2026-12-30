use super::*;
use crate::app::input::context_menu::MenuTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub label: String,
    pub action: Action,
    pub section: &'static str,
    pub hint: &'static str,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    Key(&'static str),
    Lint(winc_editor::DocumentId, u64, usize),
    Open(PathBuf, bool),
    Pop(PathBuf),
    New(String),
    Toggle(PathBuf),
    Delete(PathBuf),
    Edit(winc_keymap::Action),
    Prompt(&'static str, &'static str, String, String),
    Set(&'static str, String, String),
    Pick(&'static str, String),
}
use Action::*;
fn row(label: impl Into<String>, action: Action) -> Choice {
    Choice {
        label: label.into(),
        action,
        section: "",
        hint: "",
    }
}
fn relative(lib: &Library, path: &std::path::Path) -> Option<String> {
    Some(
        path.strip_prefix(lib.root.parent()?)
            .ok()?
            .to_str()?
            .replace('\\', "/"),
    )
}
fn valid_date(value: &str) -> bool {
    let b = value.as_bytes();
    if b.len() != 10
        || !b.iter().enumerate().all(|(i, c)| {
            if matches!(i, 4 | 7) {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year = value[..4].parse::<u32>().unwrap();
    let days = match &value[5..7] {
        "02" if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        "02" => 28,
        "04" | "06" | "09" | "11" => 30,
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
        _ => 0,
    };
    year > 0 && (1..=days).contains(&value[8..].parse::<u32>().unwrap())
}
impl Library {
    fn options(&self, path: &std::path::Path) -> Vec<Choice> {
        let Some(id) = relative(self, path) else {
            return vec![];
        };
        let mut rows = vec![];
        if let Some(t) = self.tasks.iter().find(|t| t.path == path) {
            rows.push(row(
                if t.done {
                    "Reopen task"
                } else {
                    "Complete task"
                },
                Toggle(path.into()),
            ));
            rows.push(row(
                "Due date…",
                Prompt("Due date", "due", id.clone(), t.due.clone()),
            ));
            if !t.due.is_empty() {
                rows.push(row("Clear due date", Set("due", id.clone(), String::new())));
            }
            rows.push(row("Priority…", Pick("priority", id.clone())));
            if let Some(n) = self
                .notes
                .iter()
                .filter_map(|n| n.path.as_ref())
                .find(|p| relative(self, p).as_deref() == Some(t.link.as_str()))
            {
                rows.push(row("Open linked note", Open(n.clone(), false)));
            }
            rows.push(row("Link note…", Pick("link", id.clone())));
            if !t.link.is_empty() {
                rows.push(row("Unlink note", Set("link", id.clone(), String::new())));
            }
        } else if let Some(n) = self.notes.iter().find(|n| n.path.as_deref() == Some(path)) {
            rows.push(row(
                "Rename…",
                Prompt("Title", "title", id.clone(), n.title.clone()),
            ));
            rows.push(row(
                if n.pinned { "Unpin note" } else { "Pin note" },
                Set("pin", id.clone(), if n.pinned { "0" } else { "1" }.into()),
            ));
            rows.push(row("Move to notebook…", Pick("move", id)));
            rows.push(row("Move to Trash", Delete(path.into())));
        } else {
            return rows;
        }
        rows.push(row("Pop out", Pop(path.into())));
        rows
    }
    fn choices(&self, op: &'static str, id: String) -> Vec<Choice> {
        match op {
            "move" => self
                .book_rows(true)
                .into_iter()
                .map(|(i, depth, _)| {
                    let b = &self.books[i];
                    row(
                        format!(
                            "{}{}{}",
                            "　".repeat(depth.min(10)),
                            if depth == 0 { "" } else { "└  " },
                            b.name
                        ),
                        Set(op, id.clone(), b.id.clone()),
                    )
                })
                .collect(),
            "priority" => ["None", "Low", "Medium", "High"]
                .iter()
                .enumerate()
                .map(|(i, label)| row(*label, Set(op, id.clone(), i.to_string())))
                .collect(),
            "link" => self
                .notes
                .iter()
                .filter_map(|n| {
                    let file = relative(self, n.path.as_ref()?)?;
                    if n.path.as_ref()?.with_extension("intent").exists()
                        || n.path.as_ref()?.with_extension("sending").exists()
                    {
                        return None;
                    }
                    let book = self
                        .books
                        .iter()
                        .find(|b| b.id == n.book)
                        .map_or("", |b| b.name.as_str());
                    Some(row(
                        format!("{}   ·   {}", n.title, book),
                        Set(op, id.clone(), file),
                    ))
                })
                .collect(),
            _ => vec![],
        }
    }
}
impl App {
    pub(crate) fn panda_title_rect(&self) -> cpui_render::Rect {
        let r = self.layout.tabs;
        let width = if self.panda_compact() {
            ((self.panda_popup_buttons()[0].0.x - r.x - 8.) * 0.68).max(0.)
        } else {
            (r.w - 76.).max(0.)
        };
        cpui_render::Rect::new(r.x + 5., r.y + 4., width, (r.h - 8.).max(0.))
    }
    pub(crate) fn panda_title_active(&self) -> bool {
        self.bars.goto_input.is_some()
            && matches!(
                self.bars.prompt_kind,
                PromptKind::Panda {
                    op: "inline" | "task_title",
                    ..
                }
            )
    }
    pub(in crate::app) fn panda_edit_title(&mut self) -> bool {
        use winc_core::Lines;
        let Some(lib) = self.panda.as_ref() else {
            return false;
        };
        let Some(doc) = self.editor.active() else {
            return false;
        };
        let Some(path) = doc.path.as_deref() else {
            return false;
        };
        let Some(target) = relative(lib, path) else {
            return false;
        };
        let (op, value) = if lib.tasks.iter().any(|t| t.path == path) {
            if doc.is_pending() || doc.readonly_reason().is_some() {
                return false;
            }
            (
                "task_title",
                doc.text().substring(0, doc.text().line_end(0)),
            )
        } else if let Some(n) = lib.notes.iter().find(|n| n.path.as_deref() == Some(path)) {
            ("inline", n.title.clone())
        } else {
            return false;
        };
        self.panda_choose(Prompt("Title", op, target, value));
        true
    }
    pub(super) fn panda_commands(&mut self, key: &str) {
        use winc_keymap::Action as A;
        let Some(lib) = self.panda.as_ref() else {
            return;
        };
        if key == "trash" {
            let rows = lib
                .trash
                .iter()
                .map(|(id, title)| row(title.clone(), Set("restore", id.clone(), "1".into())))
                .collect();
            self.panda_choices(rows, true);
            return;
        }
        let mut rows = Vec::new();
        let mut add = |section, label: &str, shortcut, action| {
            rows.push(Choice {
                label: label.into(),
                section,
                hint: shortcut,
                action,
            })
        };
        if key == "menu" {
            add("", "Command Palette…", "SPC p", Key("p"));
        }
        for (label, k) in [
            ("New note", "n"),
            ("New Todo", "a"),
            ("Today’s journal", "j"),
            ("Quick Capture", "c"),
            ("Save", "w"),
            ("Sync now", "r"),
            ("Trash…", "trash"),
        ] {
            add("File", label, k, Key(k));
        }
        add("File", "Instances…", "i", Key("i"));
        add("File", "Settings…", ",", Key(","));
        add("File", "Panda Note releases…", "", Key("releases"));
        add("File", "Quit", "Ctrl Q", Edit(A::Quit));
        for (label, shortcut, action) in [
            ("Undo", "Ctrl Z", A::Undo),
            ("Redo", "Ctrl Y", A::Redo),
            ("Cut", "Ctrl X", A::Cut),
            ("Copy", "Ctrl C", A::Copy),
            ("Paste", "Ctrl V", A::Paste),
            ("Select all", "Ctrl A", A::SelectAll),
        ] {
            add("Edit", label, shortcut, Edit(action));
        }
        add("Edit", "Search notes and todos…", "/", Key("/"));
        add("Edit", "Markdown lint…", "l", Key("l"));
        for (label, k) in [
            ("Toggle sidebar", "sidebar"),
            ("Notes / Tasks", "t"),
            ("Preview / Source", "v"),
            ("Live split", "s"),
            ("Light / Dark", "u"),
            ("Follow system theme", "system"),
        ] {
            add("View", label, k, Key(k));
        }
        if let Some(path) = self.editor.active().and_then(|d| d.path.as_deref()) {
            let section = if lib.tasks.iter().any(|t| t.path == path) {
                "Task"
            } else {
                "Note"
            };
            for mut item in lib.options(path) {
                item.section = section;
                item.hint = match item.action {
                    Delete(_) => "d",
                    Pop(_) => "o",
                    _ => "",
                };
                rows.push(item);
            }
        }
        if key == "menu" {
            let rect = Header::layout(&self.layout).menu;
            self.panda_show(rows, (rect.x, rect.bottom() + 4.));
        } else {
            self.panda_choices(rows, false);
        }
    }
    pub(super) fn panda_delete_active(&mut self) {
        if let Some(path) = self.editor.active().and_then(|d| d.path.clone()) {
            self.panda_choose(Delete(path));
        }
    }
    pub(in crate::app) fn panda_new_book(&mut self) {
        self.panda_choose(Prompt("Notebook", "book", String::new(), String::new()));
    }
    pub(in crate::app) fn panda_context(&mut self, active: bool) -> bool {
        let Some(lib) = self.panda.as_ref() else {
            return false;
        };
        if lib.parent.is_some()
            || self.popup().is_some()
            || self.settings.open
            || self.overlays.has_dialog()
            || self.overlays.picker.open
            || self.search_dialog.open
            || self.bars.goto_input.is_some()
        {
            return false;
        }
        let (x, y) = self.pointer.mouse;
        let side = self.layout.sidebar;
        let header = self.layout.sidebar_header;
        let tabs = self.panda_toolbar();
        let mut at = (x, y);
        let rows = if active || tabs.contains(x, y) {
            if active {
                at = (tabs.right() - 28., tabs.bottom());
            }
            self.editor
                .active()
                .and_then(|d| d.path.as_deref())
                .map(|p| lib.options(p))
                .unwrap_or_default()
        } else if self.sidebar_open()
            && side.contains(x, y)
            && y >= header.y
            && self.panels.sidebar.view == SidebarView::Files
        {
            let col = usize::from(x - side.x >= split(side.w));
            let offset = y - header.bottom() + lib.scroll[col];
            if y < header.bottom() {
                vec![
                    row("New note", Key("n")),
                    row("New Todo", Key("a")),
                    row("Sync now", Key("r")),
                ]
            } else if col == 0 && !lib.todos {
                let mut rows = vec![];
                if offset >= TREE_START
                    && let Some(&(i, _, _)) =
                        lib.tree().get(((offset - TREE_START) / BOOK) as usize)
                {
                    let b = &lib.books[i];
                    rows.push(row("New note here", New(b.id.clone())));
                    rows.push(row(
                        "New subfolder…",
                        Prompt("Subfolder", "book", b.id.clone(), String::new()),
                    ));
                    rows.push(row(
                        "Rename notebook…",
                        Prompt("Notebook", "rename", b.id.clone(), b.name.clone()),
                    ));
                }
                rows.push(row(
                    "New notebook…",
                    Prompt("Notebook", "book", String::new(), String::new()),
                ));
                rows
            } else if lib.todos {
                if col == 1
                    && let Some(index) = list_row(offset, TASK)
                    && let Some(&i) = lib.task_rows().get(index)
                {
                    lib.options(&lib.tasks[i].path)
                } else {
                    vec![row("New Todo", Key("a")), row("Sync now", Key("r"))]
                }
            } else if let Some(index) = list_row(offset, NOTE)
                && let Some(&i) = lib.visible().get(index)
                && let Some(path) = &lib.notes[i].path
            {
                lib.options(path)
            } else {
                vec![row("New note", Key("n")), row("Sync now", Key("r"))]
            }
        } else {
            return false;
        };
        self.panda_show(rows, at);
        true
    }
    fn panda_show(&mut self, rows: Vec<Choice>, at: (f32, f32)) {
        if rows.is_empty() {
            self.flash("No available items");
            return;
        }
        self.open_context_menu(MenuTarget::Panda(rows.into()), at);
        self.request_redraw();
    }
    pub(in crate::app) fn panda_choose(&mut self, action: Action) {
        let Some(lib) = self.panda.as_mut() else {
            return;
        };
        match action {
            Key(k) => self.panda_action(k),
            Lint(id, rev, i) => self.panda_lint_goto(id, rev, i),
            Edit(action) => {
                self.run_action(action);
            }
            Delete(path) => {
                if !lib.notes.iter().any(|n| n.path.as_ref() == Some(&path)) {
                    return;
                }
                let Some(id) = relative(lib, &path) else {
                    return;
                };
                let Some(home) = lib.root.parent() else {
                    return;
                };
                if !home.join("sync.txt").exists() {
                    self.flash("Requires a connected workspace");
                    return;
                }
                let open = self
                    .editor
                    .documents
                    .iter()
                    .find(|d| d.path.as_ref() == Some(&path))
                    .map(|d| (d.id, d.is_dirty()));
                if let Some((doc, true)) = open
                    && !self.save_document(doc, None)
                {
                    return;
                }
                if self.panda_queue("trash", &id, "1").is_err() {
                    self.flash("Could not queue deletion");
                    return;
                }
                if let Some((doc, _)) = open {
                    self.close_tabs(vec![doc]);
                }
                self.flash("Move to Trash queued");
            }
            New(id) => self.begin_new_note(Some(id)),
            Pop(path) => {
                self.panda_note(Some(path.clone()));
                if self
                    .editor
                    .active()
                    .is_some_and(|d| d.path.as_ref() == Some(&path))
                {
                    self.panda_action("o");
                }
            }
            Open(path, todos) => {
                lib.todos = todos;
                lib.selected.clear();
                lib.scroll = [0.; 2];
                self.panda_note(Some(path));
            }
            Toggle(path) => {
                if let Some(t) = lib.tasks.iter_mut().find(|t| t.path == path)
                    && let Err(e) = t.toggle()
                {
                    self.flash(e.to_string());
                }
            }
            Prompt(label, op, target, value) => {
                let mut field = TextField::default();
                field.set_text(&value);
                field.select_all();
                self.open_prompt(PromptKind::Panda { label, op, target }, field);
            }
            Set(op, id, value) => self.panda_submit(op, &id, &value),
            Pick(op, id) => {
                let rows = lib.choices(op, id);
                self.panda_show(rows, self.pointer.mouse);
            }
        }
        self.request_redraw();
    }
    fn panda_queue(&mut self, op: &str, id: &str, value: &str) -> std::io::Result<()> {
        let lib = self.panda.as_mut().unwrap();
        let dir = lib.root.parent().unwrap().join("Actions");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = dir.join(format!("{now}-{}.tmp", std::process::id()));
        fs::create_dir_all(&dir)?;
        fs::write(&tmp, format!("{op}\t{id}\t{value}"))?;
        fs::rename(&tmp, tmp.with_extension("pending"))?;
        lib.sync = "Queued".into();
        Ok(())
    }
    pub(in crate::app) fn panda_submit(&mut self, op: &str, id: &str, value: &str) {
        if (value.is_empty() && !matches!(op, "due" | "link")) || value.contains(['\n', '\r', '\t'])
        {
            self.flash("Enter a name");
            return;
        }
        if op == "due" && !value.is_empty() && !valid_date(value) {
            self.flash("Use YYYY-MM-DD");
            return;
        }
        let Some(lib) = self.panda.as_mut() else {
            return;
        };
        let Some(home) = lib.root.parent() else {
            return;
        };
        if op == "task_title" {
            use winc_core::Lines;
            if let Some(doc) = self.editor.active_mut()
                && doc.path.as_ref() == Some(&home.join(id))
                && !doc.is_pending()
            {
                let end = doc.text().line_end(0);
                if doc.text().substring(0, end) != value {
                    doc.selection = winc_core::Selection::new(0, end);
                    self.run(winc_editor::Command::Insert(value.into()));
                }
            }
            return;
        }
        let op = if op == "inline" { "title" } else { op };
        if op == "title"
            && lib
                .notes
                .iter()
                .any(|n| n.path.as_ref() == Some(&home.join(id)) && n.title == value)
        {
            return;
        }
        let draft_title = op == "title" && id.starts_with("Notes/Local/")
            && home.join(id).with_extension("intent").is_file();
        if !draft_title && !home.join("sync.txt").exists() {
            self.flash("Requires a connected workspace");
            return;
        }
        if self.panda_queue(op, id, value).is_err() {
            self.flash("Could not queue action");
            return;
        }
        let lib = self.panda.as_mut().unwrap();
        let home = lib.root.parent().unwrap();
        if let Some(n) = lib
            .notes
            .iter_mut()
            .find(|n| n.path.as_ref() == Some(&home.join(id)))
        {
            match op {
                "title" => n.title = value.into(),
                "pin" => n.pinned = value == "1",
                "move" => n.book = value.into(),
                _ => {}
            }
        }
        if let Some(t) = lib.tasks.iter_mut().find(|t| t.path == home.join(id)) {
            match op {
                "due" => t.due = value.into(),
                "priority" => t.priority = value.parse().unwrap_or_default(),
                "link" => t.link = value.into(),
                _ => {}
            }
        }
        self.request_redraw();
    }
}
#[test]
fn panda_dates() {
    assert!(valid_date("2028-02-29"));
    for bad in [
        "2026-02-29",
        "2026-00-01",
        "2026-11-31",
        "日期",
        "0000-01-01",
    ] {
        assert!(!valid_date(bad));
    }
}
