use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(super) struct NewNote {
    source: Option<DocumentId>,
    book: String,
    saving: bool,
    writing: Option<Receiver<std::io::Result<PathBuf>>>,
}

impl Library {
    pub(crate) fn creating_note(&self) -> bool {
        self.creating.is_some()
    }

    pub(super) fn draft_book(&self) -> &str {
        if self.books.iter().any(|b| b.id == self.selected) {
            &self.selected
        } else {
            &self.inbox
        }
    }
}

pub(super) fn write_draft(path: &std::path::Path, book: &str) -> std::io::Result<()> {
    fs::File::create_new(path)?;
    if let Err(error) = fs::write(path.with_extension("intent"), book) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

impl App {
    pub(super) fn begin_new_note(&mut self, book: Option<String>) {
        let Some(lib) = self.panda.as_mut() else {
            return;
        };
        let source = self.editor.active().map(|doc| doc.id);
        if lib.creating_note()
            || lib.last_created.is_some_and(|(id, at)| {
                Some(id) == source
                    && at.elapsed() < Duration::from_millis(400)
                    && book.as_ref().is_none_or(|b| *b == lib.selected)
            })
        {
            return;
        }
        lib.creating = Some(NewNote {
            source,
            book: book.unwrap_or_else(|| lib.draft_book().to_owned()),
            saving: false,
            writing: None,
        });
        self.request_redraw();
    }

    // Let the event loop paint and process outstanding autosaves before switching notes.
    pub(super) fn poll_new_note(&mut self) {
        let Some(mut job) = self.panda.as_mut().and_then(|lib| lib.creating.take()) else {
            return;
        };
        let same_document = self.editor.active().map(|doc| doc.id) == job.source;
        if let Some(rx) = &job.writing {
            let path = match rx.try_recv() {
                Ok(Ok(path)) => path,
                Ok(Err(e)) => return self.flash(format!("Couldn't create note · {e}")),
                Err(TryRecvError::Disconnected) => return self.flash("Couldn't create note"),
                Err(TryRecvError::Empty) => {
                    self.panda.as_mut().unwrap().creating = Some(job);
                    return;
                }
            };
            let lib = self.panda.as_mut().unwrap();
            lib.notes.insert(
                0,
                Note {
                    path: Some(path.clone()),
                    book: job.book.clone(),
                    title: "Untitled".into(),
                    excerpt: String::new(),
                    stamp: String::new(),
                    pinned: false,
                },
            );
            // Don't steal focus if the user moved on while the local disk was busy.
            if !same_document
                || lib.settings_page.is_some()
                || lib.composer.is_some()
                || self.editor.documents.iter().any(|d| d.is_dirty())
            {
                self.flash("Created Untitled");
                return;
            }
            lib.todos = false;
            lib.selected = job.book;
            lib.scroll[1] = 0.;
            if self.panda_open_saved(&path) {
                if self.display_mode() != Some(PreviewMode::Preview) {
                    self.set_preview_mode(PreviewMode::Preview);
                }
                self.advance_markdown();
                self.start_live_editing();
                self.vim_snippet_insert();
                self.reset_blink();
                self.panda.as_mut().unwrap().last_created =
                    self.editor.active().map(|doc| (doc.id, Instant::now()));
            } else {
                self.flash("Created Untitled but couldn't open it");
            }
            return;
        }
        if !same_document {
            return;
        }
        if self.editor.documents.iter().any(|d| self.saving(d.id)) {
            self.panda.as_mut().unwrap().creating = Some(job);
            return;
        }
        let dirty: Vec<_> = self
            .editor
            .documents
            .iter()
            .filter(|d| d.path.is_some() && d.is_dirty())
            .map(|d| (d.id, d.in_conflict()))
            .collect();
        if dirty.is_empty() {
            let folder = self.panda.as_ref().unwrap().root.join("Local");
            let book = job.book.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = std::thread::Builder::new().spawn(move || {
                let id = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                let path = folder.join(format!("Note-{id}.md"));
                let _ = tx.send(write_draft(&path, &book).map(|()| path));
            });
            if let Err(e) = worker {
                return self.flash(e.to_string());
            }
            job.writing = Some(rx);
        } else {
            for (id, conflict) in dirty {
                if job.saving || conflict || !self.write_document_with(id, None, true, true) {
                    return self.flash("Couldn't save the current note");
                }
            }
            job.saving = true;
        }
        self.panda.as_mut().unwrap().creating = Some(job);
    }
}
