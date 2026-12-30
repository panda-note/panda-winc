use super::*;
use cpui_render::Rect;
use panda_core::Instance;
use std::sync::mpsc::{Receiver, TryRecvError};
use winc_config::{Config, TextWidth};

pub(crate) const MARKS: [&str; 4] = ["yellow", "mint", "blue", "rose"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Scale {
    Interface,
    Editor,
    Preview,
    LineHeight,
    TabWidth,
}

impl Scale {
    pub(crate) fn value(self, app: &App) -> f32 {
        match self {
            Self::Interface => app.fonts.ui,
            Self::Editor => app.fonts.code,
            Self::Preview => crate::app::preview::markdown::laid::body_size(app),
            Self::LineHeight => app
                .config
                .editor_line_height
                .unwrap_or(winc_theme::LINE_HEIGHT_RATIO),
            Self::TabWidth => app.config.tab_width.unwrap_or(app.editor.tab_width) as f32,
        }
    }

    pub(crate) fn bounds(self) -> std::ops::RangeInclusive<f32> {
        match self {
            Self::Interface => Config::UI_SIZE_RANGE,
            Self::Editor | Self::Preview => Config::EDITOR_SIZE_RANGE,
            Self::LineHeight => Config::LINE_HEIGHT_RANGE,
            Self::TabWidth => 1.0..=8.0,
        }
    }

    fn change(self, app: &App, config: &mut Config, direction: i32) {
        let step = if self == Self::LineHeight { 0.05 } else { 1.0 };
        let range = self.bounds();
        let next = if direction == 0 {
            None
        } else {
            let value = (self.value(app) / step).round() + direction as f32;
            Some((value * step).clamp(*range.start(), *range.end()))
        };
        match self {
            Self::Interface => config.ui_size = next,
            Self::Editor => {
                // Old profiles derive the preview size from the editor. Preserve what was visible.
                config
                    .markdown_size
                    .get_or_insert(Self::Preview.value(app).clamp(8., 32.));
                config.editor_size = next;
            }
            Self::Preview => config.markdown_size = next,
            Self::LineHeight => config.editor_line_height = next,
            Self::TabWidth => config.tab_width = Some(next.unwrap_or(4.) as usize),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Back,
    Tab(usize),
    Mode(usize),
    Theme(usize),
    Split,
    Wrap,
    Lint,
    Numbers,
    Relative,
    Blink,
    Vim,
    Zoom,
    Adjust(Scale, i32),
    Syntax,
    Mark(usize),
    ReadingWidth(TextWidth),
    Outline,
    HeadingNumbers,
    DragBlocks,
    FocusMode,
    SelectionTools,
    FitTables,
    Add,
    Cancel,
    Field(usize),
    Submit,
    Use(usize),
    Rename(usize),
    Remove(usize),
    Confirm(usize),
}
use Action::*;
pub(crate) struct Page {
    pub tab: usize,
    pub hits: Vec<(Rect, Action)>,
    pub instances: Vec<Instance>,
    pub fields: [TextField; 5],
    pub active: Option<usize>,
    pub adding: bool,
    pub renaming: Option<usize>,
    pub removing: Option<usize>,
    pub message: String,
    pub pending: Option<Receiver<panda_core::Result<Instance>>>,
    pub scroll: f32,
    pub limit: f32,
}
impl Page {
    pub(super) fn new(key: &str) -> Self {
        Self {
            tab: if key == "i" { 0 } else { 1 },
            hits: vec![],
            instances: panda_core::instances(),
            fields: Self::blank(),
            active: None,
            adding: false,
            renaming: None,
            removing: None,
            message: String::new(),
            pending: None,
            scroll: 0.,
            limit: 0.,
        }
    }
    fn blank() -> [TextField; 5] {
        std::array::from_fn(|i| {
            if i >= 3 {
                TextField::masked()
            } else {
                TextField::default()
            }
        })
    }
    fn reset(&mut self) {
        self.fields = Self::blank();
        self.active = None;
        self.adding = false;
        self.renaming = None;
        self.removing = None;
        self.message.clear();
        self.scroll = 0.;
    }
    pub fn action(&self, x: f32, y: f32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, a)| *a)
    }
}
impl App {
    pub(crate) fn settings_page(&self) -> Option<&Page> {
        self.panda.as_ref()?.settings_page.as_ref()
    }
    pub(crate) fn open_panda_settings(&mut self, key: &str) {
        if self.panda_compact() {
            return;
        }
        if let Some(lib) = &mut self.panda {
            lib.settings_page = Some(Page::new(key));
            self.set_focus(Focus::Editor);
            self.request_redraw();
        }
    }
    fn finish_instance(&mut self, page: &mut Page, item: &Instance) -> bool {
        let current = self.panda.as_ref().unwrap().root.parent().unwrap();
        if current == panda_core::home(&item.id) {
            if item.activate().is_ok() {
                return true;
            }
        } else if panda_core::open_instance(item).is_ok() {
            if current == panda_core::home("welcome") {
                self.request_close_window();
            }
            return true;
        }
        page.message = "Could not open instance. Check your credentials.".into();
        false
    }
    pub(super) fn poll_settings(&mut self) {
        let Some(result) = self
            .settings_page()
            .and_then(|p| p.pending.as_ref())
            .map(|rx| rx.try_recv())
        else {
            return;
        };
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        let mut page = self.panda.as_mut().unwrap().settings_page.take().unwrap();
        page.pending = None;
        if let Ok(Ok(item)) = result {
            page.reset();
            page.instances = panda_core::instances();
            if self.finish_instance(&mut page, &item) {
                self.request_redraw();
                return;
            }
        } else {
            page.message = "Connection failed. Check the HTTPS address and credentials.".into();
        }
        self.panda.as_mut().unwrap().settings_page = Some(page);
        self.request_redraw();
    }
    pub(in crate::app) fn settings_action(&mut self, action: Action) {
        let Some(mut page) = self.panda.as_mut().and_then(|l| l.settings_page.take()) else {
            return;
        };
        let mut config = self.config.clone();
        let mut changed = false;
        let mut close = false;
        if page.pending.is_none() {
            page.message.clear();
            page.active = None;
            match action {
                Back if page.adding || page.renaming.is_some() || page.removing.is_some() => {
                    page.reset()
                }
                Back => {
                    close = true;
                    if self.panda.as_ref().unwrap().root.parent()
                        == Some(panda_core::home("welcome").as_path())
                    {
                        self.request_close_window();
                    }
                }
                Tab(i) => {
                    page.reset();
                    page.tab = i;
                }
                Mode(i) => self.set_theme_choice(
                    [ThemeChoice::Auto, ThemeChoice::Light, ThemeChoice::Dark][i],
                ),
                Theme(slot) => {
                    let dark = self.palette.dark;
                    let id = self.appearance.themes.list(dark)[slot].id.to_string();
                    if dark {
                        config.dark_theme = Some(id);
                    } else {
                        config.light_theme = Some(id);
                    }
                    changed = true;
                }
                Lint => {
                    let lib = self.panda.as_mut().unwrap();
                    let path = lib.root.parent().unwrap().join("lint-off");
                    let result = if lib.lint_enabled {
                        fs::write(path, b"1")
                    } else {
                        fs::remove_file(path)
                    };
                    if result.is_ok() {
                        lib.lint_enabled = !lib.lint_enabled;
                    } else {
                        page.message = "Could not save preference.".into();
                    }
                }
                Split => {
                    let lib = self.panda.as_mut().unwrap();
                    let path = lib.root.parent().unwrap().join("show-split");
                    let result = if lib.show_split {
                        fs::remove_file(path)
                    } else {
                        fs::write(path, b"1")
                    };
                    if result.is_ok() {
                        lib.show_split = !lib.show_split;
                    } else {
                        page.message = "Could not save preference.".into();
                    }
                }
                Add => {
                    page.reset();
                    page.adding = true;
                    page.active = Some(0);
                }
                Cancel => page.reset(),
                Field(i) => page.active = Some(i),
                Rename(i) => {
                    page.reset();
                    page.renaming = Some(i);
                    page.fields[0].set_text(&page.instances[i].name);
                    page.fields[0].select_all();
                    page.active = Some(0);
                }
                Remove(i) => page.removing = Some(i),
                Confirm(i) => {
                    if page.instances[i].forget().is_ok() {
                        page.reset();
                        page.instances = panda_core::instances();
                    } else {
                        page.message = "Could not remove instance.".into();
                    }
                }
                Use(i) => {
                    let item = page.instances[i].clone();
                    close = self.finish_instance(&mut page, &item);
                }
                Submit if page.renaming.is_some() => {
                    let i = page.renaming.unwrap();
                    let name = page.fields[0].text().trim();
                    if !name.is_empty() && page.instances[i].rename(name).is_ok() {
                        page.reset();
                        page.instances = panda_core::instances();
                    } else {
                        page.message = "Enter a valid name.".into();
                    }
                }
                Submit if page.adding => {
                    let fields: [String; 5] =
                        std::array::from_fn(|i| page.fields[i].text().to_owned());
                    if fields[1].trim().is_empty()
                        || (fields[4].trim().is_empty()
                            && (fields[2].trim().is_empty() || fields[3].is_empty()))
                    {
                        page.message =
                            "Enter the address and either your login or an API token.".into();
                    } else {
                        let (tx, rx) = std::sync::mpsc::channel();
                        page.pending = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(panda_core::connect(fields));
                        });
                    }
                }
                Submit => {}
                Adjust(scale, direction) => {
                    scale.change(self, &mut config, direction);
                    changed = true;
                }
                Mark(i) => {
                    config.markdown_mark_color = Some(MARKS[i].into());
                    changed = true;
                }
                ReadingWidth(width) => {
                    config.markdown_text_width = Some(width);
                    changed = true;
                }
                _ => {
                    let (slot, default) = match action {
                        Wrap => (&mut config.word_wrap, true),
                        Numbers => (&mut config.line_numbers, true),
                        Relative => (&mut config.vim_relative_number, false),
                        Vim => (&mut config.vim_enabled, true),
                        Blink => (&mut config.cursor_blinking, true),
                        Zoom => (&mut config.wheel_zoom, true),
                        Syntax => (&mut config.markdown_syntax_highlighting, true),
                        Outline => (&mut config.markdown_outline, true),
                        HeadingNumbers => (&mut config.markdown_number_headings, false),
                        DragBlocks => (&mut config.markdown_drag, false),
                        FocusMode => (&mut config.markdown_focus, false),
                        SelectionTools => (&mut config.markdown_selection_toolbar, true),
                        FitTables => (&mut config.markdown_fit_tables, false),
                        _ => unreachable!(),
                    };
                    *slot = Some(!slot.unwrap_or(default));
                    if action == Numbers {
                        config.markdown_line_numbers = config.line_numbers;
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.adopt_config(config);
            self.save_config();
            self.relayout();
        }
        let focus = if page.active.is_some() {
            Focus::Setting
        } else {
            Focus::Editor
        };
        if !close {
            page.hits.clear();
            self.panda.as_mut().unwrap().settings_page = Some(page);
        }
        self.set_focus(focus);
        self.request_redraw();
    }
}
