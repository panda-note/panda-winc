use super::*;
use cpui_render::Rect;
use winit::keyboard::{Key, NamedKey};

pub(crate) struct Composer {
    pub fields: [TextField; 2],
    pub active: usize,
    pub error: Option<&'static str>,
}
pub(crate) struct Layout {
    pub card: Rect,
    pub input: [Rect; 2],
    pub cancel: Rect,
    pub create: Rect,
}
impl App {
    pub(crate) fn todo_open(&self) -> bool {
        self.panda.as_ref().is_some_and(|l| l.composer.is_some())
    }
    pub(crate) fn todo_layout(&self) -> Layout {
        let win = self.layout.window;
        let w = (win.w - 32.).clamp(1., 510.);
        let h = (win.h - 60.).clamp(1., 354.);
        let x = (win.w - w) / 2.;
        let y = ((win.h - h) * 0.34).max(40.);
        Layout {
            card: Rect::new(x, y, w, h),
            input: [
                Rect::new(x + 22., y + 56., w - 44., 40.),
                Rect::new(x + 22., y + 114., w - 44., (h - 190.).max(26.)),
            ],
            cancel: Rect::new(x + w - 214., y + h - 56., 82., 34.),
            create: Rect::new(x + w - 122., y + h - 56., 100., 34.),
        }
    }
    pub(super) fn compose_todo(&mut self) {
        if !self.panda_main() || self.todo_open() {
            return;
        }
        self.panda.as_mut().unwrap().composer = Some(Composer {
            fields: [TextField::default(), TextField::multiline()],
            active: 0,
            error: None,
        });
        self.set_focus(Focus::Setting);
        self.reset_blink();
        self.request_redraw();
    }
    fn cancel_todo(&mut self) {
        self.panda.as_mut().unwrap().composer = None;
        self.set_focus(Focus::Editor);
        self.request_redraw();
    }
    fn submit_todo(&mut self) {
        let form = self.panda.as_mut().unwrap().composer.as_mut().unwrap();
        let title = form.fields[0].text().trim();
        if title.is_empty() {
            form.active = 0;
            form.error = Some("Enter a title");
            self.request_redraw();
            return;
        }
        let body = format!("{}\n\n{}", title, form.fields[1].text());
        if !self.panda_flush_notes() {
            return;
        }
        let lib = self.panda.as_mut().unwrap();
        match lib.new_task(&body) {
            Ok(path) => {
                self.cancel_todo();
                self.panda_note(Some(path));
            }
            Err(_) => {
                lib.composer.as_mut().unwrap().error = Some("Could not save Todo");
                self.request_redraw();
            }
        }
    }
    pub(in crate::app) fn todo_key(&mut self, key: &Key, cmd: bool) -> bool {
        let Some(form) = self.panda.as_mut().and_then(|l| l.composer.as_mut()) else {
            return false;
        };
        if !self.ime.field_preedit.is_empty() {
            return true;
        }
        match key {
            Key::Named(NamedKey::Escape) => self.cancel_todo(),
            Key::Named(NamedKey::Tab) => {
                form.active = 1 - form.active;
                self.reset_blink();
                self.request_redraw();
            }
            Key::Named(NamedKey::Enter) if cmd || form.active == 0 => self.submit_todo(),
            Key::Named(NamedKey::Enter) => self.edit_field(|f| f.insert("\n")),
            _ => return false,
        }
        true
    }
    pub(in crate::app) fn todo_click(&mut self, x: f32, y: f32) {
        let layout = self.todo_layout();
        if let Some(i) = layout.input.iter().position(|r| r.contains(x, y)) {
            self.panda
                .as_mut()
                .unwrap()
                .composer
                .as_mut()
                .unwrap()
                .active = i;
            self.click_field(x, y);
        } else if layout.cancel.contains(x, y) {
            self.cancel_todo();
        } else if layout.create.contains(x, y) {
            self.submit_todo();
        }
    }
}
