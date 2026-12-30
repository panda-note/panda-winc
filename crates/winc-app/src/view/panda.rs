use super::*;
pub(super) mod settings;
pub(super) mod todo;
use crate::app::panda::{BOOK, FILTERS, Header, LIST_GAP, LIST_INSET, NOTE, TASK, TREE_START, split};
use icons::Icon;
use winc_core::Lines;

/// Two mirrored cubics per corner. The first two controls lie on the
/// straight edge so curvature starts at zero and flows into the diagonal.
pub(super) fn surface(f: &mut Frame<'_>, r: Rect, radius: f32, color: Color, clip: Rect) {
    if r.w <= 0. || r.h <= 0. {
        return;
    }
    if radius <= 0. || !cfg!(feature = "panda") {
        f.rect_clipped(r, radius, color, clip);
        return;
    }
    let d = (1.45 * radius).min(0.5 * r.w.min(r.h));
    let mut path = cpui_render::Path::new();
    path.move_to(r.x + d, r.y);
    for (x, y, ax, ay, bx, by) in [
        (r.right(), r.y, -d, 0., 0., d),
        (r.right(), r.bottom(), 0., -d, -d, 0.),
        (r.x, r.bottom(), d, 0., 0., -d),
        (r.x, r.y, 0., d, d, 0.),
    ] {
        path.line_to(x + ax, y + ay)
            .cubic_to(
                x + 0.62 * ax,
                y + 0.62 * ay,
                x + 0.40 * ax,
                y + 0.40 * ay,
                x + 0.20 * (ax + bx),
                y + 0.20 * (ay + by),
            )
            .cubic_to(
                x + 0.40 * bx,
                y + 0.40 * by,
                x + 0.62 * bx,
                y + 0.62 * by,
                x + bx,
                y + by,
            );
    }
    path.close();
    f.fill_path(&path, cpui_render::FillRule::NonZero, color, clip);
}

fn notebook(f: &mut Frame<'_>, x: f32, y: f32, color: Color, clip: Rect) {
    use cpui_render::Stroke::{Arc, Line};
    use std::f32::consts::{FRAC_PI_2 as Q, PI};
    f.stroke(
        &[
            Line(x - 3., y - 6., x + 5., y - 6.),
            Arc(x - 3., y - 4., 2., PI, PI + Q),
            Line(x - 5., y - 4., x - 5., y + 4.),
            Arc(x - 3., y + 4., 2., Q, PI + Q),
            Line(x - 3., y + 2., x + 5., y + 2.),
            Line(x - 3., y + 6., x + 5., y + 6.),
            Line(x + 5., y - 6., x + 5., y + 2.),
            Line(x + 4., y + 2., x + 4., y + 6.),
        ],
        1.2,
        color,
        clip,
    );
}

fn line(f: &mut Frame<'_>, app: &App, row: Rect, label: &str, size: f32, color: Color, clip: Rect) {
    if row.w > 0. && row.h > 0. {
        let label = super::ellipsize(f, label, size, row.w);
        caps_label(
            f,
            app,
            size,
            (row.x, row),
            &label,
            color,
            row.intersect(clip),
        );
    }
}

pub(super) fn header(app: &App, f: &mut Frame<'_>, h: &Header) {
    let p = &app.palette;
    let size = app.fonts.ui;
    let (mx, my) = app.mouse();
    let cy = h.bar.h / 2.;
    surface(f, h.bar, 0., p.frame_bg, h.bar);
    if h.menu.contains(mx, my) {
        surface(f, h.menu, 6., p.hover, h.bar);
    }
    for dy in [-5., 0., 5.] {
        surface(
            f,
            Rect::new(h.menu.x + 8., cy + dy, 14., 1.5),
            0.75,
            p.text,
            h.bar,
        );
    }
    if h.brand.w > 0. {
        surface(
            f,
            Rect::new(h.brand.x, cy - 9., 1., 18.),
            0.,
            p.border,
            h.bar,
        );
        line(
            f,
            app,
            Rect::new(h.brand.x + 14., 0., h.brand.w - 14., h.bar.h),
            "Panda Note",
            size + 1.,
            p.text,
            h.bar,
        );
    }
    let r = h.search;
    if r.w > 0. {
        let active = app.search_dialog.open || r.contains(mx, my);
        surface(f, r, 8., if active { p.accent } else { p.border }, h.bar);
        surface(f, r.inset(1., 1.), 7., p.editor_bg, r);
        icons::search(
            f,
            (r.x + 16., cy),
            1.,
            if active { p.accent } else { p.text_muted },
            r,
        );
        let hint = if r.w >= 265. { 58. } else { 0. };
        line(
            f,
            app,
            Rect::new(r.x + 32., r.y, r.w - 40. - hint, r.h),
            if r.w >= 195. {
                "Search notes and todos"
            } else {
                "Search"
            },
            size,
            p.text_muted,
            r,
        );
        if hint > 0. {
            let key = Rect::new(r.right() - 55., cy - 10., 48., 20.);
            surface(f, key, 4., p.frame_bg, r);
            let label = "SPC /";
            let dx = (key.w - f.measure(Font::ui(size - 2.), label)) / 2.;
            line(
                f,
                app,
                Rect::new(key.x + dx, key.y, key.w, key.h),
                label,
                size - 2.,
                p.text_muted,
                r,
            );
        }
    }
}

fn title_style(app: &App) -> (Rect, f32) {
    let area = app.panda_title_rect().inset(7., 1.);
    let size = app.fonts.ui + if app.panda_compact() { 1. } else { 3. };
    (area, size)
}

pub(super) fn title(app: &mut App, f: &mut Frame<'_>) -> bool {
    if app.panda.as_ref().is_some_and(|lib| lib.capture) {
        let p = &app.palette;
        let r = app.layout.tabs;
        let b = app.panda_capture_button();
        line(
            f,
            app,
            Rect::new(r.x + 10., r.y, r.w - 110., r.h),
            "Quick Capture",
            app.fonts.ui + 1.,
            p.text,
            r,
        );
        surface(f, b, 7., p.accent, r);
        let label = "Capture";
        let x = b.x + (b.w - f.measure(Font::ui(app.fonts.ui), label)) / 2.;
        line(
            f,
            app,
            Rect::new(x, b.y, b.w, b.h),
            label,
            app.fonts.ui,
            p.text_on_accent,
            b,
        );
        return true;
    }
    let Some(lib) = app.panda.as_mut() else {
        return false;
    };
    // Never fall through to the file tab strip during startup or a refresh.
    let Some(doc) = app.editor.active() else {
        return true;
    };
    let Some(path) = doc.path.as_deref() else {
        return true;
    };
    if !doc.is_pending() {
        if let Some(task) = lib.tasks.iter_mut().find(|t| t.path == path) {
            task.title = doc.text().line_prefix(0, 256).slice().to_string();
        }
        if let Some(note) = lib
            .notes
            .iter_mut()
            .find(|n| n.path.as_deref() == Some(path))
        {
            note.excerpt = doc.text().line_prefix(0, 300).slice().to_string();
        }
    }
    let title = app
        .panda
        .as_ref()
        .and_then(|library| library.title(path))
        .unwrap_or_default();
    let r = app.panda_toolbar();
    let more = app.panda.as_ref().is_some_and(|lib| lib.parent.is_none());
    if !more {
        let p = &app.palette;
        let (x, y) = app.mouse();
        let pinned = app.window.always_on_top;
        for (b, key) in app.panda_popup_buttons() {
            let active = key == "k" && pinned;
            if active || b.contains(x, y) {
                surface(f, b, 6., if active { p.selected } else { p.hover }, r);
            }
            let color = if active { p.accent } else { p.text_muted };
            let icon = match key {
                "k" => Icon::Pin,
                "v" if app.display_mode() == Some(winc_editor::PreviewMode::Source) => Icon::Eye,
                "v" => Icon::Edit,
                _ => Icon::ArrowDownLeft,
            };
            icons::draw(f, icon, (b.x + 15., b.y + 14.), 14., 1.35, color, r);
            if b.w > 40. {
                line(
                    f,
                    app,
                    Rect::new(b.x + 28., b.y, b.w - 30., b.h),
                    "Always on top",
                    app.fonts.ui - 1.,
                    color,
                    r,
                );
            }
        }
    }
    let extra = 34.;
    if more && r.w > 68. {
        let button = Rect::new(r.right() - 31., r.y + r.h / 2. - 14., 28., 28.);
        let (x, y) = app.mouse();
        if button.contains(x, y) {
            surface(f, button, 5., app.palette.hover, r);
        }
        icons::more(
            f,
            (r.right() - 17., r.y + r.h / 2.),
            app.palette.text_muted,
            r,
        );
    }
    if more && r.w > 34. + extra {
        let button = Rect::new(r.right() - 31. - extra, r.y + r.h / 2. - 14., 28., 28.);
        let (x, y) = app.mouse();
        if button.contains(x, y) {
            surface(f, button, 5., app.palette.hover, r);
        }
        icons::external(
            f,
            (r.right() - 17. - extra, r.y + r.h / 2.),
            app.palette.text_muted,
            r,
        );
    }
    if !app.panda_title_active() {
        let (area, size) = title_style(app);
        if area.w > 0. {
            let text = if title.is_empty() { "Untitled" } else { title };
            let text = super::ellipsize(f, text, size, area.w);
            label(f, app, size, (area.x, area), &text, app.palette.text, area);
        }
    }
    let bar = app.layout.top_bar;
    surface(
        f,
        Rect::new(bar.x, r.bottom() - 1., bar.w, 1.),
        0.,
        app.palette.border,
        bar,
    );
    true
}

pub(super) fn edit_title(app: &mut App, f: &mut Frame<'_>) {
    let r = app.panda_title_rect();
    let p = &app.palette;
    surface(f, r, 6., p.accent, r);
    surface(f, r.inset(1., 1.), 5., p.editor_bg, r);
    let mut field = app.bars.goto_input.take().unwrap();
    let (area, size) = title_style(app);
    app.ime.cursor = super::fields::draw_title_field(app, f, area, &mut field, size);
    app.bars.goto_input = Some(field);
}

pub(super) fn find(app: &mut App, f: &mut Frame<'_>) {
    let height = app.panda_row_height();
    let card = app.panda_card();
    let p = &app.palette;
    let size = app.fonts.ui;
    draw_card(f, p, card, RADIUS_CARD, p.popup_bg);
    let top = Rect::new(card.x, card.y, card.w, 52.);
    icons::search(f, (top.x + 23., top.y + 26.), 1., p.accent, top);
    let close = Rect::new(top.right() - 38., top.y + 12., 28., 28.);
    let (x, y) = app.mouse();
    if close.contains(x, y) {
        surface(f, close, 6., p.hover, card);
    }
    icons::close(f, center(close), 10., p.text_muted, close);
    let mut field = std::mem::take(&mut app.search_dialog.query);
    app.ime.cursor = draw_form_field(
        app,
        f,
        app.panda_query_rect(),
        &mut field,
        if app.panda.as_ref().unwrap().search.trash {
            "Trash · Find a note to restore"
        } else if app.panda.as_ref().unwrap().search.lint {
            "Filter Markdown issues"
        } else if app.panda.as_ref().unwrap().search.commands.is_some() {
            "Type a command"
        } else {
            "Search notes and todos"
        },
        true,
    );
    app.search_dialog.query = field;
    let search = &app.panda.as_ref().unwrap().search;
    let empty = app.search_dialog.query.text().trim().is_empty();
    let rows = app.panda_rows();
    let first = search.first.min(search.results.len().saturating_sub(rows));
    for y in [top.bottom() - 1., card.bottom() - 36.] {
        surface(
            f,
            Rect::new(card.x + 1., y, card.w - 2., 1.),
            0.,
            p.border,
            card,
        );
    }
    for (index, &i) in search.results.iter().enumerate().skip(first).take(rows) {
        let item = &search.entries[i];
        let r = Rect::new(
            card.x + 7.,
            card.y + 55. + (index - first) as f32 * height,
            card.w - 14.,
            height - 2.,
        );
        let selected = index == app.search_dialog.selected;
        if selected || r.contains(x, y) {
            surface(f, r, 6., if selected { p.selected } else { p.hover }, card);
        }
        let color = if selected { p.accent } else { p.text_muted };
        if let Some(commands) = &search.commands {
            let hint = if search.trash { "Restore" } else { &item.book };
            let hw = f.measure(Font::ui(size - 1.), hint) + 5.;
            let category = commands[i].section;
            let pad = if search.trash { 14. } else { 80. };
            if !category.is_empty() {
                line(
                    f,
                    app,
                    Rect::new(r.x + 14., r.y, 60., r.h),
                    category,
                    size - 1.,
                    color,
                    r,
                );
            }
            line(
                f,
                app,
                Rect::new(r.x + pad, r.y, r.w - pad - hw - 18., r.h),
                &item.title,
                size,
                p.text,
                r,
            );
            line(
                f,
                app,
                Rect::new(r.right() - hw - 10., r.y, hw, r.h),
                hint,
                size - 1.,
                color,
                r,
            );
            continue;
        }
        if item.todo {
            icons::draw(
                f,
                Icon::Checklist,
                (r.x + 17., r.y + 19.),
                14.,
                1.25,
                color,
                r,
            );
        } else {
            icons::files(f, (r.x + 17., r.y + 19.), 1., color, r);
        }
        let width = (f.measure(Font::ui(size - 1.), &item.book) + 4.).min(r.w * 0.32);
        line(
            f,
            app,
            Rect::new(r.x + 34., r.y + 6., r.w - width - 54., 24.),
            &item.title,
            size + 1.,
            p.text,
            r,
        );
        line(
            f,
            app,
            Rect::new(r.right() - width - 12., r.y + 6., width, 24.),
            &item.book,
            size - 1.,
            color,
            r,
        );
        line(
            f,
            app,
            Rect::new(r.x + 34., r.y + 29., r.w - 46., 22.),
            &item.snippet,
            size - 1.,
            p.text_muted,
            r,
        );
    }
    if search.results.is_empty() {
        let msg = if search.loading.is_some() {
            "Searching…"
        } else if search.trash && empty {
            "Trash is empty"
        } else if search.lint {
            "No matching issues"
        } else if search.commands.is_some() && !search.trash {
            "No matching commands"
        } else if empty {
            "No notes or todos yet"
        } else {
            "No matching notes or todos"
        };
        let width = f.measure(Font::ui(size), msg);
        line(
            f,
            app,
            Rect::new(
                card.x + (card.w - width) / 2.,
                card.y + card.h / 2. - 10.,
                width + 2.,
                24.,
            ),
            msg,
            size,
            p.text_muted,
            card,
        );
    }
    let footer = Rect::new(card.x + 18., card.bottom() - 35., card.w - 36., 34.);
    let count = if search.lint {
        format!("Markdown · {}", search.results.len())
    } else if search.trash {
        "Trash".into()
    } else if search.commands.is_some() {
        "Commands".into()
    } else if search.loading.is_some() {
        "Searching…".into()
    } else {
        if search.results.len() == 1 {
            "1 result".into()
        } else {
            format!("{} results", search.results.len())
        }
    };
    line(f, app, footer, &count, size - 1., p.text_muted, card);
    let keys = if search.lint {
        "↑ ↓   Select      Enter   Go to line      Esc   Close"
    } else if search.trash {
        "↑ ↓   Select      Enter   Restore      Esc   Close"
    } else if search.commands.is_some() {
        "↑ ↓   Select      Enter   Run      Esc   Close"
    } else {
        "↑ ↓   Select      Enter   Open      Esc   Close"
    };
    let w = f.measure(Font::ui(size - 1.), keys);
    if footer.w > w + 110. {
        line(
            f,
            app,
            Rect::new(footer.right() - w, footer.y, w + 1., footer.h),
            keys,
            size - 1.,
            p.text_muted,
            card,
        );
    }
}

pub(super) fn status(app: &App, f: &mut Frame<'_>) {
    let bar = app.layout.status;
    let p = &app.palette;
    let size = app.fonts.ui - 1.;
    let [insert, visual, _] = winc_theme::panda_mode_colors(p.dark);
    let (mode, bg) = match app.vim_mode() {
        Some(winc_vim::Mode::Insert) => ("INSERT", insert),
        Some(winc_vim::Mode::Visual) => ("VISUAL", visual),
        Some(_) => ("NORMAL", p.accent),
        None => ("PANDA", p.accent),
    };
    let badge = Rect::new(bar.x, bar.y, 82., bar.h);
    surface(f, badge, 0., bg, bar);
    let x = badge.x + (badge.w - f.measure(Font::ui(size), mode)) / 2.;
    caps_label(f, app, size, (x, badge), mode, p.text_on_accent, badge);
    let doc = app.editor.active();
    let save = match doc {
        _ if app.panda.as_ref().is_some_and(|lib| lib.creating_note()) => "Creating note…",
        Some(d) if d.is_pending() => "Loading…",
        Some(d) if d.is_dirty() => "Unsaved changes",
        Some(_) if app.panda.as_ref().unwrap().capture => "Ctrl+Enter to capture",
        Some(d) if d.path.is_some() => "Autosave · Saved",
        _ => "",
    };
    let hint = if app.panda.as_ref().is_some_and(|l| l.leader) {
        "SPC"
    } else {
        "Space for keys"
    };
    let sync = &app.panda.as_ref().unwrap().sync;
    let state = if app.panda.as_ref().unwrap().capture {
        save.to_string()
    } else if bar.w > 610. {
        format!("{hint}     |     {sync}     ·     {save}")
    } else {
        format!("{sync}    {save}")
    };
    let right = (bar.right() - f.measure(Font::ui(size), &state) - 14.).max(badge.right() + 10.);
    line(
        f,
        app,
        Rect::new(right, bar.y, bar.right() - right, bar.h),
        &state,
        size,
        p.text_muted,
        bar,
    );
    let mut left = badge.right() + 10.;
    let lint = app.panda_lint_count();
    if lint > 0 {
        let r = app.panda_lint_rect();
        let (x, y) = app.mouse();
        if r.contains(x, y) {
            surface(f, r, 4., p.hover, bar);
        }
        let plus = if lint == winc_preview::markdown::lint::LIMIT {
            "+"
        } else {
            ""
        };
        line(
            f,
            app,
            r.inset(4., 0.),
            &format!("Lint {lint}{plus}"),
            size,
            p.warning,
            bar,
        );
        left = r.right() + 6.;
    }
    let pending = app
        .vim_status()
        .filter(|s| !s.starts_with("--"))
        .unwrap_or_default();
    let message = app
        .status_text()
        .unwrap_or(std::borrow::Cow::Borrowed(&pending));
    line(
        f,
        app,
        Rect::new(left, bar.y, right - left - 6., bar.h),
        &message,
        size,
        p.text,
        bar,
    );
}

pub(super) fn sidebar(app: &mut App, f: &mut Frame<'_>) {
    let side = app.layout.sidebar;
    let head = app.layout.sidebar_header;
    let mid = side.x + split(side.w);
    let top = head.bottom();
    let left = Rect::new(side.x, top, mid - side.x, side.bottom() - top);
    let right = Rect::new(mid, top, side.right() - mid, left.h);
    let lib = app.panda.as_mut().unwrap();
    let tree = lib.tree();
    let notes = lib.visible();
    let tasks = lib.task_rows();
    let (h1, h2) = if lib.todos {
        (BOOK * FILTERS.len() as f32, TASK * tasks.len() as f32)
    } else {
        (
            TREE_START + BOOK * tree.len() as f32,
            NOTE * notes.len() as f32,
        )
    };
    lib.scroll[0] = lib.scroll[0].min((h1 - left.h).max(0.));
    let list_height = h2 + 2. * LIST_INSET - LIST_GAP;
    lib.scroll[1] = lib.scroll[1].min((list_height - right.h).max(0.));
    let lib = app.panda.as_ref().unwrap();
    let p = &app.palette;
    let size = app.fonts.ui;
    let (mx, my) = app.mouse();
    surface(f, right, 0., p.editor_bg, side);
    surface(f, Rect::new(mid, head.y, 1., side.h), 0., p.border, side);
    surface(
        f,
        Rect::new(head.x, top - 1., head.w, 1.),
        0.,
        p.border,
        side,
    );
    let cy = head.y + head.h / 2.;
    for (i, label) in ["Notes", "Todos"].iter().enumerate() {
        let r = Rect::new(
            left.x + left.w / 2. * i as f32 + 4.,
            head.y + 4.,
            left.w / 2. - 8.,
            head.h - 8.,
        );
        let selected = lib.todos == (i == 1);
        if selected || r.contains(mx, my) {
            surface(f, r, 5., if selected { p.selected } else { p.hover }, head);
        }
        let color = if selected { p.text } else { p.text_muted };
        let icon = if i == 0 { Icon::Files } else { Icon::Checklist };
        let compact = r.w < f.measure(Font::ui(size), label) + 32.;
        icons::draw(
            f,
            icon,
            (if compact { r.x + r.w / 2. } else { r.x + 14. }, cy),
            13.,
            1.2,
            color,
            r,
        );
        if compact {
            continue;
        }
        line(
            f,
            app,
            Rect::new(r.x + 27., head.y, r.w - 28., head.h),
            label,
            size,
            color,
            r,
        );
    }
    let (header, count) = if lib.todos {
        (
            FILTERS.get(lib.filter).copied().unwrap_or("All Tasks"),
            tasks.len(),
        )
    } else {
        let scope = if lib.selected == "@pinned" {
            "Pinned"
        } else {
            lib.books
                .iter()
                .find(|b| b.id == lib.selected)
                .map_or("All Notes", |b| b.name.as_str())
        };
        (scope, notes.len())
    };
    let (button, wide) = crate::app::panda::new_item_button(&app.layout);
    let margin = side.right() - button.x + 6.;
    let hw = f.measure(Font::ui(size + 1.), header);
    let header_inset = LIST_INSET + 10.;
    line(
        f,
        app,
        Rect::new(mid + header_inset, head.y, right.w - margin - header_inset, head.h),
        header,
        size + 1.,
        p.text,
        head,
    );
    let count = count.to_string();
    let width = f.measure(Font::ui(size - 2.), &count) + 14.;
    let pill = Rect::new(mid + header_inset + hw + 10., cy - 10., width, 20.);
    if pill.right() < side.right() - margin {
        surface(f, pill, 10., p.frame_bg, head);
        line(
            f,
            app,
            Rect::new(pill.x + 7., pill.y, pill.w, pill.h),
            &count,
            size - 2.,
            p.text_muted,
            head,
        );
    }
    if lib.creating_note() && !lib.todos {
        if wide {
            surface(f, button, 6., p.accent.mix(p.editor_bg, 0.12), head);
            line(
                f, app, Rect::new(button.x + 24., button.y, button.w - 26., button.h),
                "Creating…", size - 1., p.text_on_accent, head,
            );
        }
        let ink = if wide { p.text_on_accent } else { p.accent };
        icons::spinner(f, (button.x + 13., cy), 5., icons::spin_turn(), ink, head);
    } else if wide {
        let r = button;
        let fill = if r.contains(mx, my) {
            p.accent.mix(p.text, 0.15)
        } else {
            p.accent
        };
        surface(f, r, 6., fill, head);
        icons::plus(f, (r.x + 13., cy), 10., p.text_on_accent, head);
        line(
            f,
            app,
            Rect::new(r.x + 24., r.y, r.w - 26., r.h),
            if lib.todos { "New Todo" } else { "New Note" },
            size - 1.,
            p.text_on_accent,
            head,
        );
    } else {
        let plus = button;
        if plus.contains(mx, my) {
            surface(f, plus, 5., p.hover, head);
        }
        icons::plus(f, (plus.x + 12., cy), 13., p.accent, head);
    }
    let start = top - lib.scroll[0];
    let highlight = |f: &mut Frame<'_>, r: Rect, selected: bool, clip: Rect| {
        if selected || r.contains(mx, my) {
            surface(f, r, 4., if selected { p.selected } else { p.hover }, clip);
        }
    };
    let labels: &[&str] = if lib.todos {
        &FILTERS
    } else {
        &["All Notes", "Pinned", "Trash"]
    };
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::new(
            left.x + 4.,
            start + i as f32 * BOOK + 1.,
            left.w - 8.,
            BOOK - 2.,
        );
        if r.bottom() < top || r.y > left.bottom() {
            continue;
        }
        let selected = if lib.todos {
            lib.filter == i
        } else {
            i < 2 && lib.selected == ["", "@pinned"][i]
        };
        highlight(f, r, selected, left);
        let at = (r.x + 15., r.y + r.h / 2.);
        let icon = match (lib.todos, i) {
            (false, 0) => Icon::FileText,
            (false, 1) => Icon::Pin,
            (false, _) => Icon::Trash,
            (true, 0) => Icon::Checklist,
            (true, 1) => Icon::Inbox,
            (true, 2) => Icon::Clock,
            (true, 3) => Icon::ArrowRight,
            _ => Icon::Check,
        };
        icons::draw(
            f,
            icon,
            at,
            12.,
            1.2,
            if selected { p.text } else { p.text_muted },
            left,
        );
        line(
            f,
            app,
            Rect::new(r.x + 31., r.y, r.w - 33., r.h),
            label,
            size,
            p.text,
            left,
        );
    }
    if !lib.todos {
        line(
            f,
            app,
            Rect::new(left.x + 12., start + 3. * BOOK + 3., left.w - 18., BOOK),
            "NOTEBOOKS",
            size - 2.,
            p.text_muted,
            left,
        );
        let add = Rect::new(left.right() - 29., start + 3. * BOOK + 6., 24., 24.);
        if add.contains(mx, my) {
            surface(f, add, 5., p.hover, left);
        }
        icons::plus(f, (add.x + 12., add.y + 12.), 11., p.text_muted, left);
        for (row, (i, depth, branch)) in tree.into_iter().enumerate() {
            let r = Rect::new(
                left.x + 4.,
                start + TREE_START + row as f32 * BOOK + 1.,
                left.w - 8.,
                BOOK - 2.,
            );
            if r.bottom() < top || r.y > side.bottom() {
                continue;
            }
            let b = &lib.books[i];
            highlight(f, r, lib.selected == b.id, left);
            let x = r.x + 10. + depth as f32 * 13.;
            let y = r.y + r.h / 2.;
            if branch {
                icons::chevron(
                    f,
                    (x, y),
                    7.,
                    if lib.folded.contains(&b.id) {
                        icons::Direction::Right
                    } else {
                        icons::Direction::Down
                    },
                    p.text_muted,
                    left,
                );
            }
            notebook(
                f,
                x + 17.,
                y,
                if lib.selected == b.id {
                    p.text
                } else {
                    p.text_muted
                },
                left,
            );
            line(
                f,
                app,
                Rect::new(x + 30., r.y, r.right() - x - 32., r.h),
                &b.name,
                size,
                p.text,
                left,
            );
        }
    }

    let active = app.editor.active().and_then(|d| d.path.as_deref());
    let rows = if lib.todos { tasks } else { notes };
    let height = if lib.todos { TASK } else { NOTE };
    if rows.is_empty() {
        line(
            f,
            app,
            Rect::new(mid + 16., top + 20., right.w - 32., 24.),
            if lib.todos {
                "No tasks here"
            } else if lib.selected == "@pinned" {
                "No pinned notes"
            } else {
                "No notes here"
            },
            size,
            p.text_muted,
            right,
        );
        line(
            f,
            app,
            Rect::new(mid + 16., top + 44., right.w - 32., 22.),
            if lib.todos {
                "SPC a   New Todo"
            } else {
                "SPC n   New note"
            },
            size - 1.,
            p.accent,
            right,
        );
    }
    for (row, i) in rows.into_iter().enumerate() {
        let r = Rect::new(
            mid + LIST_INSET,
            top + LIST_INSET + row as f32 * height - lib.scroll[1],
            right.w - 2. * LIST_INSET,
            height - LIST_GAP,
        );
        if r.bottom() < top || r.y > side.bottom() {
            continue;
        }
        let clip = r.intersect(right);
        if lib.todos {
            let t = &lib.tasks[i];
            highlight(f, r, active == Some(&t.path), right);
            let check = Rect::new(r.x + 9., r.y + r.h / 2. - 7., 14., 14.);
            surface(
                f,
                check,
                3.,
                if t.done { p.accent } else { p.text_muted },
                clip,
            );
            if t.done {
                icons::check(f, (check.x + 7., check.y + 7.), 9., p.text_on_accent, clip);
            } else {
                surface(f, check.inset(1., 1.), 2., p.editor_bg, clip);
            }
            let label = if t.title.is_empty() {
                "Untitled"
            } else {
                &t.title
            };
            let mut details = Vec::new();
            if !t.due.is_empty() {
                details.push(t.due.as_str());
            }
            if let Some(priority) = ["", "Low", "Medium", "High"]
                .get(t.priority as usize)
                .filter(|s| !s.is_empty())
            {
                details.push(*priority);
            }
            if !t.link.is_empty() {
                details.push("Linked");
            }
            let y = if details.is_empty() {
                r.y + 11.
            } else {
                r.y + 2.
            };
            let width = r.w - 40.;
            line(
                f,
                app,
                Rect::new(r.x + 34., y, width, 22.),
                label,
                size,
                if t.done { p.text_muted } else { p.text },
                clip,
            );
            if t.done {
                let strike = f.measure(Font::ui(size), label).min(width);
                surface(
                    f,
                    Rect::new(r.x + 34., y + 11., strike, 1.),
                    0.,
                    p.text_muted,
                    clip,
                );
            }
            if !details.is_empty() {
                line(
                    f,
                    app,
                    Rect::new(r.x + 34., r.y + 23., width, 18.),
                    &details.join("  ·  "),
                    size - 2.,
                    p.text_muted,
                    clip,
                );
            }
        } else {
            let n = &lib.notes[i];
            highlight(f, r, active.is_some() && active == n.path.as_deref(), right);
            let x = r.x + 10.;
            let w = r.w - 20.;
            line(
                f,
                app,
                Rect::new(x, r.y + 3., w, r.h.min(24.)),
                &n.title,
                size + 1.,
                p.text,
                clip,
            );
            line(
                f,
                app,
                Rect::new(x, r.y + 26., w, 20.),
                if n.path.is_some() {
                    &n.excerpt
                } else {
                    "Not cached"
                },
                size - 1.,
                p.text_muted,
                clip,
            );
            let mut meta = n.stamp.clone();
            if (lib.selected.is_empty() || lib.selected == "@pinned")
                && let Some(b) = lib.books.iter().find(|b| b.id == n.book)
            {
                if !meta.is_empty() {
                    meta.push_str("   ·   ");
                }
                meta.push_str(&b.name);
            }
            line(
                f,
                app,
                Rect::new(x, r.y + 45., w - if n.pinned { 20. } else { 0. }, 18.),
                &meta,
                size - 2.,
                p.text_muted,
                clip,
            );
            if n.pinned {
                icons::draw(
                    f,
                    Icon::Pin,
                    (r.right() - 16., r.y + 54.),
                    10.,
                    1.2,
                    p.accent,
                    clip,
                );
            }
        }
    }
}

pub(super) fn leader(app: &App, frame: &mut Frame<'_>) {
    if !app.panda.as_ref().is_some_and(|lib| lib.leader) {
        return;
    }
    let status = app.layout.status;
    let p = &app.palette;
    let w = (status.w - 32.).max(0.);
    let cols = if w < 580. { 2 } else { 4 };
    let keys: &[(&str, &str)] = if app.panda.as_ref().unwrap().capture {
        &[("w", "Capture"), ("k", "Always on top")]
    } else if app.panda.as_ref().unwrap().parent.is_some() {
        &[
            ("o", "Return note"),
            ("k", "Always on top"),
            ("v", "Preview"),
            ("l", "Markdown lint"),
            ("w", "Save"),
        ]
    } else {
        &[
            ("p", "Commands"),
            ("n", "New note"),
            ("j", "Today’s journal"),
            ("/", "Search notes and todos"),
            ("c", "Quick capture"),
            ("o", "Pop out"),
            ("r", "Sync now"),
            ("v", "Preview"),
            ("l", "Markdown lint"),
            ("s", "Live split"),
            ("a", "New Todo"),
            ("t", "Toggle tasks"),
            ("w", "Save"),
            ("b", "Notebooks"),
            ("m", "More actions"),
            ("d", "Move to trash"),
            ("u", "Light / dark"),
            (",", "Settings"),
            ("i", "Instances"),
        ]
    };
    let h = 44. + keys.len().div_ceil(cols) as f32 * 32.;
    let r = Rect::new(status.x + (status.w - w) * 0.5, status.y - h - 14., w, h);
    surface(frame, r, 10., p.popup_border, r);
    surface(
        frame,
        Rect::new(r.x + 1., r.y + 1., r.w - 2., r.h - 2.),
        9.,
        p.popup_bg,
        r,
    );
    let size = app.fonts.ui;
    caps_label(
        frame,
        app,
        size,
        (r.x + 18., Rect::new(r.x, r.y + 4., w, 28.)),
        "SPC    /    Panda Note",
        p.accent,
        r,
    );
    for (i, (key, label)) in keys.iter().enumerate() {
        let x = r.x + 18. + (i % cols) as f32 * (w - 20.) / cols as f32;
        let row = Rect::new(x, r.y + 34. + (i / cols) as f32 * 32., 24., 24.);
        surface(frame, row, 5., p.selected, r);
        caps_label(frame, app, size, (x + 8., row), key, p.accent, r);
        caps_label(frame, app, size, (x + 34., row), label, p.text, r);
    }
}
