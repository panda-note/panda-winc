//! Background Markdown diagnostics for the active note.
use super::*;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
use winc_editor::DocumentId;
use winc_lsp::{Diagnostic, DiagnosticCode, Position, Range, Severity};
use winc_preview::markdown::lint::{self, Issue};

const SOURCE: u64 = 0x50414e44414d44;
type Revision = (DocumentId, u64);
#[derive(Default)]
pub(super) struct Lint {
    stamp: Option<Revision>,
    due: Option<Instant>,
    pending: Option<Receiver<Vec<Issue>>>,
    issues: Vec<Issue>,
    open: bool,
}

fn diagnostic(item: &Issue) -> Diagnostic {
    let point = |character| Position {
        line: item.line,
        character,
    };
    Diagnostic {
        range: Range {
            start: point(item.columns.start),
            end: point(item.columns.end),
        },
        severity: Some(Severity::Warning),
        code: Some(DiagnosticCode::String(item.rule.into())),
        message: item.message.into(),
        source: Some("Markdown".into()),
        tags: Default::default(),
        data: None,
    }
}
impl App {
    fn lint_revision(&self) -> Option<Revision> {
        let lib = self.panda.as_ref()?;
        if lib.capture || !lib.lint_enabled {
            return None;
        }
        let doc = self.editor.active()?;
        if doc.is_pending() || !doc.path.as_ref()?.starts_with(&lib.root) {
            return None;
        }
        Some((doc.id, doc.revision))
    }
    pub(in crate::app) fn panda_lint_tick(&mut self, now: Instant) -> Option<Instant> {
        let stamp = self.lint_revision();
        let state = &mut self.panda.as_mut()?.lint;
        if state.stamp != stamp {
            if let Some(doc) = self.editor.active_mut() {
                doc.clear_run_diagnostics(SOURCE);
            }
            *state = Lint {
                stamp,
                due: stamp.map(|_| now + Duration::from_millis(350)),
                ..Default::default()
            };
            self.request_redraw();
        }
        stamp?;
        let state = &mut self.panda.as_mut()?.lint;
        let poll = now + Duration::from_millis(50);
        if let Some(deadline) = state.due {
            if deadline > now {
                return Some(deadline);
            }
            if !self.ime.preedit.is_empty() {
                return Some(poll);
            }
            state.due = None;
            let rope = self.editor.active()?.text().rope()?.clone();
            let (tx, rx) = mpsc::channel();
            state.pending = Some(rx);
            winc_editor::background::spawn(move || {
                let _ = tx.send(lint::check(&rope.to_string()));
            });
            return Some(poll);
        }
        match state.pending.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return Some(poll),
            Err(TryRecvError::Disconnected) => {
                state.pending = None;
                state.open = false;
                self.flash("Markdown check failed");
                return None;
            }
            Ok(items) => state.issues = items,
        }
        state.pending = None;
        let open = std::mem::take(&mut state.open);
        let items = state.issues.iter().map(diagnostic).collect();
        self.editor.active_mut()?.set_run_diagnostics(SOURCE, items);
        self.request_redraw();
        if open
            && !self.todo_open()
            && !self.search_dialog.open
            && self.settings_page().is_none()
            && self.popup().is_none()
        {
            self.panda_lint_list();
        }
        None
    }
    pub(crate) fn panda_lint_count(&self) -> usize {
        let Some(stamp) = self.lint_revision() else {
            return 0;
        };
        let state = &self.panda.as_ref().unwrap().lint;
        if state.stamp == Some(stamp) {
            state.issues.len()
        } else {
            0
        }
    }
    pub(crate) fn panda_lint_rect(&self) -> cpui_render::Rect {
        let r = self.layout.status;
        cpui_render::Rect::new(r.x + 86., r.y, 72., r.h)
    }
    pub(super) fn panda_lint_list(&mut self) {
        let Some(stamp) = self.lint_revision() else {
            self.flash(
                if self.panda.as_ref().is_some_and(|lib| !lib.lint_enabled) {
                    "Enable Markdown lint in Settings → Editor"
                } else {
                    "Open a note to check Markdown"
                },
            );
            return;
        };
        let now = Instant::now();
        let state = &mut self.panda.as_mut().unwrap().lint;
        if state.stamp != Some(stamp) {
            *state = Lint {
                stamp: Some(stamp),
                due: Some(now),
                ..Default::default()
            };
        }
        if state.due.is_some() || state.pending.is_some() {
            state.open = true;
            if state.due.is_some() {
                state.due = Some(now);
            }
            self.request_redraw();
            return;
        }
        if state.issues.is_empty() {
            self.flash("Markdown · No issues");
            return;
        }
        let rows = state
            .issues
            .iter()
            .enumerate()
            .map(|(i, item)| Choice {
                label: format!(
                    "{}:{}   {}",
                    item.line + 1,
                    item.columns.start + 1,
                    item.message
                ),
                section: item.rule,
                hint: "",
                action: menu::Action::Lint(stamp.0, stamp.1, i),
            })
            .collect();
        self.panda_choices(rows, false);
        self.panda.as_mut().unwrap().search.lint = true;
        self.request_redraw();
    }
    pub(super) fn panda_lint_goto(&mut self, id: DocumentId, rev: u64, index: usize) {
        if self.lint_revision() != Some((id, rev)) {
            self.flash("Note changed · Run Markdown lint again");
            return;
        }
        if let Some(item) = self.panda.as_ref().and_then(|l| l.lint.issues.get(index)) {
            self.go_to(item.line, item.columns.start, item.columns.len());
        }
    }
}
