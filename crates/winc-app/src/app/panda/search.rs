use super::*;
use cpui_render::Rect;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use winit::keyboard::{Key, NamedKey};

pub(crate) const ROW: f32 = 60.;
pub(crate) struct Entry {
    pub path: PathBuf,
    pub title: String,
    pub book: String,
    pub todo: bool,
    pub snippet: String,
    body: String,
    folded: String,
}
#[derive(Default)]
pub(crate) struct Search {
    pub commands: Option<Vec<Choice>>,
    pub trash: bool,
    pub lint: bool,
    pub entries: Vec<Entry>,
    pub results: Vec<usize>,
    pub first: usize,
    pub loading: Option<Receiver<Vec<Entry>>>,
}
impl Search {
    fn filter(&mut self, text: &str) {
        let query = text.trim().to_lowercase();
        self.results.clear();
        let mut bodies = Vec::new();
        for (i, item) in self.entries.iter_mut().enumerate() {
            let title_hit = item.title.to_lowercase().contains(&query);
            if self.commands.is_some() {
                let haystack = format!("{} {}", item.title.to_lowercase(), item.folded);
                if query.split_whitespace().all(|part| haystack.contains(part)) {
                    if title_hit {
                        self.results.push(i);
                    } else {
                        bodies.push(i);
                    }
                }
                continue;
            }
            let pos = if query.is_empty() {
                None
            } else {
                item.folded.find(&query)
            };
            if !title_hit && pos.is_none() {
                continue;
            }
            if title_hit {
                self.results.push(i);
            } else {
                bodies.push(i);
            }
            let start = pos.map_or(0, |p| item.folded[..p].chars().count().saturating_sub(16));
            let snippet = item.body.chars().skip(start).take(160).collect::<String>();
            item.snippet = if start > 0 {
                format!("…{}", snippet.trim())
            } else {
                snippet.trim().into()
            };
        }
        self.results.extend(bodies);
        self.first = 0;
    }
}

impl App {
    pub(crate) fn panda_row_height(&self) -> f32 {
        if self
            .panda
            .as_ref()
            .is_some_and(|lib| lib.search.commands.is_some())
        {
            38.
        } else {
            ROW
        }
    }
    fn panda_capacity(&self) -> usize {
        let h = self.layout.window.h;
        ((h - (h * 0.12).clamp(14., 88.) - 112.) / self.panda_row_height())
            .floor()
            .clamp(1., 7.) as usize
    }
    pub(crate) fn panda_card(&self) -> Rect {
        let win = self.layout.window;
        let w = (win.w - 32.).clamp(1., 620.);
        let y = (win.h * 0.12).clamp(14., 88.);
        let limit = self
            .panda
            .as_ref()
            .map_or(7, |lib| lib.search.results.len().clamp(1, 7));
        let rows = self.panda_capacity().min(limit) as f32;
        Rect::new(
            win.x + (win.w - w) * 0.5,
            win.y + y,
            w,
            rows * self.panda_row_height() + 92.,
        )
    }
    pub(crate) fn panda_rows(&self) -> usize {
        ((self.panda_card().h - 92.) / self.panda_row_height()).round() as usize
    }
    pub(super) fn panda_choices(&mut self, commands: Vec<Choice>, trash: bool) {
        let entries = commands
            .iter()
            .map(|row| {
                let hint = match row.hint {
                    "" | "sidebar" | "trash" => String::new(),
                    s if s.len() == 1 => format!("SPC {s}"),
                    s => s.to_string(),
                };
                let body = if trash {
                    "Restore note".to_owned()
                } else {
                    row.section.to_string()
                };
                Entry {
                    title: row.label.clone(),
                    path: PathBuf::new(),
                    book: hint.clone(),
                    todo: false,
                    folded: format!("{body} {hint}").to_lowercase(),
                    body,
                    snippet: String::new(),
                }
            })
            .collect();
        self.panda.as_mut().unwrap().search = Search {
            entries,
            commands: Some(commands),
            trash,
            ..Default::default()
        };
        self.search_dialog.open = true;
        self.search_dialog.vim_normal = false;
        self.search_dialog.query = TextField::default();
        self.set_focus(Focus::SearchDialog);
        self.panda_filter();
        self.reset_blink();
    }
    pub(in crate::app) fn panda_find(&mut self, seed: Option<String>) {
        self.close_log_refs_popover();
        let Some(lib) = self.panda.as_mut() else {
            return;
        };
        let mut entries = Vec::new();
        for n in &lib.notes {
            let Some(path) = &n.path else { continue };
            let book = lib
                .books
                .iter()
                .find(|b| b.id == n.book)
                .map(|b| b.name.clone())
                .unwrap_or_default();
            entries.push(Entry {
                path: path.clone(),
                title: n.title.clone(),
                book: if book.is_empty() {
                    "Note".into()
                } else {
                    format!("Note · {book}")
                },
                todo: false,
                body: n.excerpt.clone(),
                folded: n.excerpt.to_lowercase(),
                snippet: String::new(),
            });
        }
        for t in &lib.tasks {
            entries.push(Entry {
                path: t.path.clone(),
                title: t.title.clone(),
                book: "Todo".into(),
                todo: true,
                body: String::new(),
                folded: String::new(),
                snippet: String::new(),
            });
        }
        let active = self
            .editor
            .active()
            .and_then(|d| Some((d.path.clone()?, d.text().rope()?.clone())));
        let (tx, rx) = mpsc::channel();
        let files = entries
            .iter()
            .map(|e| {
                (
                    e.path.clone(),
                    e.title.clone(),
                    e.book.clone(),
                    e.body.clone(),
                    e.todo,
                )
            })
            .collect::<Vec<_>>();
        std::thread::spawn(move || {
            let mut complete = Vec::new();
            for (path, mut title, book, excerpt, todo) in files {
                let body = if let Some((p, text)) = &active
                    && *p == path
                {
                    text.to_string()
                } else {
                    fs::read_to_string(&path).unwrap_or(excerpt)
                };
                let body = if todo {
                    let mut lines = body.lines();
                    if let Some(first) = lines.next() {
                        title = first.to_owned();
                    }
                    lines.collect::<Vec<_>>().join(" ")
                } else {
                    body
                };
                let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
                complete.push(Entry {
                    path,
                    title,
                    book,
                    todo,
                    folded: body.to_lowercase(),
                    body,
                    snippet: String::new(),
                });
            }
            let _ = tx.send(complete);
        });
        lib.search = Search {
            entries,
            loading: Some(rx),
            ..Default::default()
        };
        lib.next_check = None;
        self.search_dialog.open = true;
        self.search_dialog.vim_normal = false;
        self.search_dialog.query = TextField::default();
        if let Some(seed) = seed {
            self.search_dialog.query.set_text(&seed);
            self.search_dialog.query.select_all();
        }
        self.set_focus(Focus::SearchDialog);
        self.panda_filter();
        self.reset_blink();
    }
    pub(in crate::app) fn panda_filter(&mut self) {
        self.search_dialog.selected = 0;
        self.search_dialog.scroll = 0.;
        self.panda
            .as_mut()
            .unwrap()
            .search
            .filter(self.search_dialog.query.text());
        self.request_redraw();
    }
    pub(super) fn panda_poll_find(&mut self) -> bool {
        let capacity = self.panda_capacity();
        let Some(lib) = self.panda.as_mut() else {
            return false;
        };
        let Some(rx) = &lib.search.loading else {
            return false;
        };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(entries) => {
                let s = &mut lib.search;
                let previous = s.results.get(self.search_dialog.selected).copied();
                let first = s.first;
                s.entries = entries;
                s.filter(self.search_dialog.query.text());
                self.search_dialog.selected = 0;
                if let Some(i) = previous.and_then(|i| s.results.iter().position(|r| *r == i)) {
                    self.search_dialog.selected = i;
                    s.first = first.clamp((i + 1).saturating_sub(capacity), i);
                }
            }
            Err(TryRecvError::Disconnected) => {}
        }
        lib.search.loading = None;
        self.request_redraw();
        false
    }
    fn panda_accept(&mut self) {
        let lib = self.panda.as_mut().unwrap();
        let search = &lib.search;
        let Some(&i) = search.results.get(self.search_dialog.selected) else {
            return;
        };
        if let Some(commands) = &search.commands {
            let action = commands[i].action.clone();
            self.close_search_dialog();
            self.panda_choose(action);
            return;
        }
        let path = search.entries[i].path.clone();
        lib.todos = search.entries[i].todo;
        lib.selected.clear();
        lib.filter = 0;
        lib.scroll[1] = if lib.todos {
            lib.task_rows()
                .iter()
                .position(|&idx| lib.tasks[idx].path == path)
                .unwrap_or(0) as f32
                * TASK
        } else {
            lib.notes
                .iter()
                .position(|n| n.path.as_ref() == Some(&path))
                .unwrap_or(0) as f32
                * NOTE
        };
        self.close_search_dialog();
        self.panda_note(Some(path));
    }
    pub(in crate::app) fn panda_find_key(&mut self, key: &Key) -> bool {
        let rows = self.panda_rows();
        let shift = self.pointer.modifiers.shift_key();
        let s = &mut self.panda.as_mut().unwrap().search;
        let last = s.results.len().saturating_sub(1);
        let cur = self.search_dialog.selected;
        let next = match key {
            Key::Named(NamedKey::Escape) => {
                self.close_search_dialog();
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                self.panda_accept();
                return true;
            }
            Key::Named(NamedKey::Tab) if shift => {
                if cur == 0 {
                    last
                } else {
                    cur - 1
                }
            }
            Key::Named(NamedKey::Tab) => {
                if cur >= last {
                    0
                } else {
                    cur + 1
                }
            }
            Key::Named(NamedKey::ArrowDown) => cur + 1,
            Key::Named(NamedKey::ArrowUp) => cur.saturating_sub(1),
            Key::Named(NamedKey::PageDown) => cur + rows,
            Key::Named(NamedKey::PageUp) => cur.saturating_sub(rows),
            _ => return false,
        }
        .min(last);
        self.search_dialog.selected = next;
        s.first = s.first.clamp((next + 1).saturating_sub(rows), next);
        self.request_redraw();
        true
    }
    pub(crate) fn panda_query_rect(&self) -> Rect {
        let card = self.panda_card();
        Rect::new(card.x, card.y, card.w, 52.).inset(44., 5.)
    }
    pub(in crate::app) fn panda_find_pointer(&mut self, scroll: Option<f32>) {
        let (x, y) = self.pointer.mouse;
        let card = self.panda_card();
        if scroll.is_none() && self.panda_query_rect().contains(x, y) {
            self.search_dialog.vim_normal = false;
            self.set_focus(Focus::SearchDialog);
            self.click_field(x, y);
            self.request_redraw();
            return;
        }
        let height = self.panda_row_height();
        let rows = self.panda_rows();
        let s = &mut self.panda.as_mut().unwrap().search;
        if let Some(dy) = scroll {
            if dy != 0. {
                self.search_dialog.scroll -= dy;
                let count = (self.search_dialog.scroll / height).trunc() as isize;
                self.search_dialog.scroll -= count as f32 * height;
                s.first = s
                    .first
                    .saturating_add_signed(count)
                    .min(s.results.len().saturating_sub(rows));
                self.request_redraw();
            }
        } else if !card.contains(x, y) || (y < card.y + 54. && x > card.right() - 42.) {
            self.close_search_dialog();
        } else if y < card.y + 54. {
            self.set_focus(Focus::SearchDialog);
            self.click_field(x, y);
        } else if y < card.bottom() - 38. {
            let index = s.first.min(s.results.len().saturating_sub(rows))
                + ((y - card.y - 54.) / height) as usize;
            if index < s.results.len() {
                self.search_dialog.selected = index;
                self.panda_accept();
            }
        }
    }
}
