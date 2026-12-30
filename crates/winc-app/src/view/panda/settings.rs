use super::*;
use crate::app::panda::settings::{
    Action::{self, *},
    MARKS, Page, Scale,
};
use winc_config::{TextWidth, ThemeChoice};

fn button(
    app: &App,
    f: &mut Frame<'_>,
    page: &mut Page,
    r: Rect,
    label: &str,
    a: Action,
    primary: bool,
    clip: Rect,
) {
    let p = &app.palette;
    let hover = r.contains(app.mouse().0, app.mouse().1);
    surface(f, r, 7., if primary { p.accent } else { p.border }, clip);
    if !primary {
        surface(
            f,
            r.inset(1., 1.),
            6.,
            if hover { p.hover } else { p.editor_bg },
            clip,
        );
    }
    let size = app.fonts.ui;
    let pad = ((r.w - f.measure(Font::ui(size), label)) / 2.).max(3.);
    line(
        f,
        app,
        r.inset(pad - 1., 0.),
        label,
        size,
        if primary { p.text_on_accent } else { p.text },
        clip,
    );
    page.hits.push((r.intersect(clip), a));
}

fn stepper(
    app: &App,
    f: &mut Frame<'_>,
    page: &mut Page,
    r: Rect,
    label: &str,
    scale: Scale,
    clip: Rect,
) {
    let p = &app.palette;
    let size = app.fonts.ui;
    let value = scale.value(app);
    let bounds = scale.bounds();
    let display = match scale {
        Scale::LineHeight => format!("{value:.2}×"),
        Scale::TabWidth => value.to_string(),
        _ => format!("{value} px"),
    };
    let size_label = size.min(16.);
    let value_width = f.measure(Font::ui(size_label), &display);
    let right = r.right();
    let reset = Rect::new(right - 176., r.y + 11., 30., 30.);
    let hover = reset.contains(app.mouse().0, app.mouse().1);
    if hover {
        surface(f, reset, 6., p.hover, clip);
    }
    icons::draw(
        f,
        Icon::RotateCcw,
        (reset.x + 15., reset.y + 15.),
        13.,
        1.4,
        p.text_muted,
        clip,
    );
    page.hits.push((reset.intersect(clip), Adjust(scale, 0)));
    line(
        f,
        app,
        Rect::new(r.x, r.y, r.w - 180., r.h),
        label,
        size,
        p.text,
        clip,
    );
    line(
        f,
        app,
        Rect::new(right - 68. - value_width / 2., r.y, value_width + 2., r.h),
        &display,
        size_label,
        p.text,
        clip,
    );
    for (direction, offset, symbol, enabled) in [
        (-1, 136., "−", value > *bounds.start()),
        (1, 30., "+", value < *bounds.end()),
    ] {
        let b = Rect::new(right - offset, r.y + 11., 30., 30.);
        if enabled {
            button(
                app,
                f,
                page,
                b,
                symbol,
                Adjust(scale, direction),
                false,
                clip,
            );
        } else {
            line(f, app, b.inset(9., 0.), symbol, size, p.text_dim, clip);
        }
    }
    surface(
        f,
        Rect::new(r.x, r.bottom() - 1., r.w, 1.),
        0.,
        p.border,
        clip,
    );
}

fn sample(app: &App, f: &mut Frame<'_>, r: Rect, clip: Rect) {
    let p = &app.palette;
    let preview = Scale::Preview.value(app);
    let code = app.fonts.code;
    let syntax = app.config.markdown_syntax_highlighting.unwrap_or(true);
    surface(f, r, 11., p.border, clip);
    surface(f, r.inset(1., 1.), 10., p.frame_bg, clip);
    let body = r.inset(20., 12.).intersect(clip);
    let x = body.x;
    line(
        f,
        app,
        Rect::new(x, r.y + 10., body.w, 30.),
        "Note preview",
        app.fonts.ui,
        p.text_muted,
        body,
    );
    let font = Font::new(winc_theme::PROSE_FONT, preview);
    let title = Font::new(winc_theme::PROSE_FONT, preview * 1.2);
    f.text(title, (x, r.y + 78.), "Daily journal", p.text, body);
    let baseline = r.y + 124.;
    let metrics = f.metrics(font);
    let mark = winc_typeset::Colors::mark_color(
        p.dark,
        app.config
            .markdown_mark_color
            .as_deref()
            .unwrap_or_default(),
    );
    let marked = Rect::new(
        x,
        baseline - metrics.ascent,
        f.measure(font, "今日重点") + 6.,
        metrics.ascent + metrics.descent,
    );
    surface(f, marked, 4., mark, body);
    f.text(font, (x + 3., baseline), "今日重点", p.text, body);
    surface(f, Rect::new(x, r.y + 151., body.w, 1.), 0., p.border, body);
    line(
        f,
        app,
        Rect::new(x, r.y + 160., body.w, 30.),
        "Editor",
        app.fonts.ui,
        p.text_muted,
        body,
    );
    let mono = Font::mono(code);
    let ink = if syntax {
        p.token(winc_syntax::TokenKind::Heading)
    } else {
        p.text
    };
    f.text(mono, (x, r.y + 223.), "# Journal", ink, body);
    f.text(
        mono,
        (x, r.y + 223. + app.fonts.line_height),
        "- [ ] Review",
        p.text,
        body,
    );
}

pub(in crate::view) fn draw(app: &mut App, f: &mut Frame<'_>) {
    let mut page = app.panda.as_mut().unwrap().settings_page.take().unwrap();
    page.hits.clear();
    let w = app.layout.window;
    let p = &*app.palette;
    let size = app.fonts.ui;
    let (mx, my) = app.mouse();
    let nav = if w.w < 680. {
        56.
    } else {
        (w.w * 0.19).clamp(178., 240.)
    };
    let head = 48.;
    let clip = Rect::new(nav, head, (w.w - nav).max(0.), (w.h - head).max(0.));
    surface(f, w, 0., p.frame_bg, w);
    surface(f, clip, 0., p.editor_bg, w);
    surface(f, Rect::new(nav - 1., head, 1., clip.h), 0., p.border, w);
    let tabs = ["Instances", "Appearance", "Editor", "Markdown"];
    for (i, icon) in [Icon::Server, Icon::Palette, Icon::Edit, Icon::FileText]
        .into_iter()
        .enumerate()
    {
        let r = Rect::new(9., head + 20. + i as f32 * 42., nav - 18., 36.);
        let active = i == page.tab;
        if active || r.contains(mx, my) {
            surface(f, r, 7., if active { p.selected } else { p.hover }, w);
        }
        let color = if active { p.accent } else { p.text_muted };
        icons::draw(f, icon, (r.x + 19., r.y + 18.), 15., 1.35, color, r);
        if nav > 60. {
            line(
                f,
                app,
                Rect::new(50., r.y, nav - 62., 36.),
                tabs[i],
                size,
                if active { p.text } else { p.text_muted },
                r,
            );
        }
        page.hits.push((r, Tab(i)));
    }
    let preview = clip.w >= 890. && page.tab != 0;
    let span = (clip.w - if preview { 340. } else { 0. }).min(720.);
    let pad = if span < 480. { 16. } else { 36. };
    let x = nav + pad + (clip.w - span - if preview { 340. } else { 0. }).max(0.) * 0.5;
    let width = (span - 2. * pad).max(100.);
    let right = x + width;
    let mut y = head + 26. - page.scroll;
    let form = page.adding || page.renaming.is_some();
    let title = if page.adding {
        "Add instance"
    } else if form {
        "Rename instance"
    } else {
        tabs[page.tab]
    };
    line(
        f,
        app,
        Rect::new(x, y, width, 34.),
        title,
        size + 7.,
        p.text,
        clip,
    );
    if page.tab == 0 && !form {
        button(
            app,
            f,
            &mut page,
            Rect::new(right - 128., y, 128., 34.),
            "+ Add instance",
            Add,
            true,
            clip,
        );
    }
    y += 56.;
    let c = &app.config;
    if page.tab == 0 {
        if form {
            let rows = if page.adding { 5 } else { 1 };
            for (i, (label, hint)) in [
                ("Name", "Personal"),
                ("Server address", "https://example.com/panda"),
                ("Username", "Account name"),
                ("Password", "Password"),
                ("Or use an API token", "Paste token"),
            ]
            .into_iter()
            .take(rows)
            .enumerate()
            {
                line(
                    f,
                    app,
                    Rect::new(x, y, width, 22.),
                    label,
                    size,
                    p.text_muted,
                    clip,
                );
                let r = Rect::new(x, y + 26., width, 38.);
                let focus = page.active == Some(i);
                surface(f, r, 7., if focus { p.accent } else { p.border }, clip);
                surface(
                    f,
                    r.inset(if focus { 2. } else { 1. }, if focus { 2. } else { 1. }),
                    6.,
                    p.editor_bg,
                    clip,
                );
                if r.y >= head && r.y < w.h {
                    let caret =
                        draw_form_field(app, f, r.inset(11., 3.), &mut page.fields[i], hint, focus);
                    if focus {
                        app.ime.cursor = caret;
                    }
                }
                page.hits.push((r.intersect(clip), Field(i)));
                y += 80.;
            }
            let label = if page.pending.is_some() {
                "Connecting…"
            } else if page.adding {
                "Connect"
            } else {
                "Save"
            };
            button(
                app,
                f,
                &mut page,
                Rect::new(x, y, 120., 36.),
                label,
                Submit,
                true,
                clip,
            );
            button(
                app,
                f,
                &mut page,
                Rect::new(x + 130., y, 88., 36.),
                "Cancel",
                Cancel,
                false,
                clip,
            );
            y += 46.;
        } else {
            let lib = app.panda.as_ref().unwrap();
            if page.instances.is_empty() {
                line(
                    f,
                    app,
                    Rect::new(x, y, width, 32.),
                    "Connect to your Panda Note server to sync notes.",
                    size,
                    p.text_muted,
                    clip,
                );
                y += 46.;
            }
            for i in 0..page.instances.len() {
                let item = &page.instances[i];
                let current = lib.root.parent() == Some(panda_core::home(&item.id).as_path());
                let card = Rect::new(x, y, width, 126.);
                surface(f, card, 10., p.border, clip);
                surface(f, card.inset(1., 1.), 9., p.editor_bg, clip);
                line(
                    f,
                    app,
                    Rect::new(x + 16., y + 12., width - 32., 24.),
                    &item.name,
                    size + 2.,
                    p.text,
                    clip,
                );
                line(
                    f,
                    app,
                    Rect::new(x + 16., y + 39., width - 32., 22.),
                    &item.url,
                    size,
                    p.text_muted,
                    clip,
                );
                let rect = |offset, len| Rect::new(x + 16. + offset, y + 78., len, 32.);
                if current {
                    line(
                        f,
                        app,
                        rect(0., width - 130.),
                        &format!("Current  ·  {}", lib.sync),
                        size,
                        p.accent,
                        clip,
                    );
                    button(
                        app,
                        f,
                        &mut page,
                        rect(width - 118., 86.),
                        "Rename",
                        Rename(i),
                        false,
                        clip,
                    );
                } else if page.removing == Some(i) {
                    button(
                        app,
                        f,
                        &mut page,
                        rect(0., 144.),
                        "Confirm removal",
                        Confirm(i),
                        true,
                        clip,
                    );
                    button(
                        app,
                        f,
                        &mut page,
                        rect(154., 82.),
                        "Cancel",
                        Cancel,
                        false,
                        clip,
                    );
                } else {
                    for (j, (label, action)) in [
                        ("Open", Use(i)),
                        ("Rename", Rename(i)),
                        ("Remove", Remove(i)),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let bw = ((width - 46.) / 3.).min(92.);
                        button(
                            app,
                            f,
                            &mut page,
                            rect(j as f32 * (bw + 7.), bw),
                            label,
                            action,
                            j == 0,
                            clip,
                        );
                    }
                }
                y += 140.;
            }
        }
    } else {
        if page.tab == 1 {
            stepper(
                app,
                f,
                &mut page,
                Rect::new(x, y, width, 52.),
                "Interface font size",
                Scale::Interface,
                clip,
            );
            y += 68.;
            line(
                f,
                app,
                Rect::new(x, y, width, 24.),
                "Color mode",
                size + 1.,
                p.text,
                clip,
            );
            y += 34.;
            let card = (width - 24.) / 3.;
            for (i, choice) in [ThemeChoice::Auto, ThemeChoice::Light, ThemeChoice::Dark]
                .into_iter()
                .enumerate()
            {
                let selected = choice == app.appearance.theme_choice;
                let r = Rect::new(x + (card + 12.) * i as f32, y, card, 110.);
                surface(f, r, 9., if selected { p.accent } else { p.border }, clip);
                surface(
                    f,
                    r.inset(
                        if selected { 2. } else { 1. },
                        if selected { 2. } else { 1. },
                    ),
                    8.,
                    p.editor_bg,
                    clip,
                );
                let sample = Rect::new(r.x + 10., y + 10., card - 20., 60.);
                for j in 0..2 {
                    let dark = i == 2 || i == 0 && j == 1;
                    let half = Rect::new(
                        sample.x + sample.w * 0.5 * j as f32,
                        y + 10.,
                        sample.w / 2.,
                        60.,
                    )
                    .intersect(clip);
                    let palette = app.theme_palette(dark);
                    let bg = palette.sidebar_bg;
                    let fg = palette.text_dim;
                    surface(f, sample, 5., bg, half);
                    for (k, len) in [0.58, 0.77, 0.43].into_iter().enumerate() {
                        surface(
                            f,
                            Rect::new(
                                sample.x + 9.,
                                y + 24. + 12. * k as f32,
                                (sample.w - 16.) * len,
                                4.,
                            ),
                            2.,
                            if k == 0 { palette.accent } else { fg },
                            half,
                        );
                    }
                }
                line(
                    f,
                    app,
                    Rect::new(r.x + 10., y + 72., card - 18., 33.),
                    ["System", "Light", "Dark"][i],
                    size,
                    p.text,
                    clip,
                );
                if selected && card > 95. {
                    icons::check(f, (r.x + card - 18., y + 88.), 10., p.accent, clip);
                }
                page.hits.push((r.intersect(clip), Mode(i)));
            }
            y += 134.;
            let dark = p.dark;
            let selected = app.theme_slot(dark);
            let themes = app.appearance.themes.list(dark);
            line(
                f,
                app,
                Rect::new(x, y, width, 26.),
                if dark { "Dark theme" } else { "Light theme" },
                size + 1.,
                p.text,
                clip,
            );
            y += 34.;
            let cols = if width < 410. { 2 } else { 3 };
            let step = (width + 10.) / cols as f32;
            let mut count = 0usize;
            for (i, t) in themes
                .iter()
                .enumerate()
                .filter(|(_, t)| t.id.starts_with("panda-"))
            {
                let r = Rect::new(
                    x + (count % cols) as f32 * step,
                    y + (count / cols) as f32 * 64.,
                    step - 10.,
                    56.,
                );
                let pal = &t.palette;
                surface(
                    f,
                    r,
                    7.,
                    if selected == i { p.accent } else { p.border },
                    clip,
                );
                let pad = if selected == i { 2. } else { 1. };
                surface(f, r.inset(pad, pad), 6., pal.editor_bg, clip);
                for (k, color) in [
                    pal.accent,
                    pal.text,
                    pal.syntax_keyword,
                    pal.warning,
                    pal.error,
                ]
                .into_iter()
                .enumerate()
                {
                    surface(
                        f,
                        Rect::new(r.x + 10. + k as f32 * 16., r.y + 10., 11., 11.),
                        5.5,
                        color,
                        clip,
                    );
                }
                if selected == i && r.w > 104. {
                    icons::check(f, (r.right() - 15., r.y + 16.), 10., pal.accent, clip);
                }
                line(
                    f,
                    app,
                    Rect::new(r.x + 10., r.y + 23., r.w - 18., 28.),
                    t.name(),
                    size - 1.,
                    pal.text,
                    clip,
                );
                page.hits.push((r.intersect(clip), Theme(i)));
                count += 1;
            }
            y += count.div_ceil(cols) as f32 * 64. + 6.;
        }
        if page.tab == 2 {
            for (label, scale) in [
                ("Editor font size", Scale::Editor),
                ("Line height", Scale::LineHeight),
                ("Tab width", Scale::TabWidth),
            ] {
                stepper(
                    app,
                    f,
                    &mut page,
                    Rect::new(x, y, width, 52.),
                    label,
                    scale,
                    clip,
                );
                y += 52.;
            }
        } else if page.tab == 3 {
            stepper(
                app,
                f,
                &mut page,
                Rect::new(x, y, width, 52.),
                "Preview font size",
                Scale::Preview,
                clip,
            );
            y += 52.;
            let stacked = width < 420. || size > 16.;
            let controls_y = if stacked { y + 30. } else { y };
            line(
                f,
                app,
                Rect::new(x, y, width, if stacked { 30. } else { 52. }),
                "Reading width",
                size,
                p.text,
                clip,
            );
            let slot = (width.min(if stacked { 345. } else { 278. }) - 8.) / 3.;
            for (i, mode) in TextWidth::ALL.into_iter().enumerate() {
                let xx = if stacked {
                    x + i as f32 * (slot + 4.)
                } else {
                    right - slot - (2 - i) as f32 * (slot + 4.)
                };
                let r = Rect::new(xx, controls_y + 9., slot, 34.);
                button(
                    app,
                    f,
                    &mut page,
                    r,
                    ["Standard", "Wide", "Full"][i],
                    ReadingWidth(mode),
                    c.markdown_text_width.unwrap_or_default() == mode,
                    clip,
                );
            }
            y = controls_y + 52.;
            let selected = c.markdown_mark_color.as_deref().unwrap_or("yellow");
            line(
                f,
                app,
                Rect::new(x, y, width, if stacked { 30. } else { 52. }),
                "Highlight color",
                size,
                p.text,
                clip,
            );
            if stacked {
                y += 30.;
            }
            for (i, name) in MARKS.iter().enumerate() {
                let start = if stacked { x } else { right - 152. };
                let r = Rect::new(start + i as f32 * 40., y + 10., 32., 32.);
                let color = winc_typeset::Colors::mark_color(p.dark, name);
                let active = *name == selected;
                surface(f, r, 9., if active { p.accent } else { p.border }, clip);
                surface(f, r.inset(2., 2.), 7., p.editor_bg, clip);
                surface(f, r.inset(3., 3.), 6., color, clip);
                if active {
                    icons::check(f, (r.x + 16., r.y + 16.), 12., p.text, clip);
                }
                page.hits.push((r.intersect(clip), Mark(i)));
            }
            y += 52.;
        }
        let rows = match page.tab {
            1 => vec![
                ("Show split view button", Split, app.show_split_button()),
                ("Show line numbers", Numbers, app.line_numbers_shown()),
            ],
            2 => vec![
                ("Wrap long lines", Wrap, c.word_wrap.unwrap_or(true)),
                ("Vim mode", Vim, c.vim_enabled.unwrap_or(true)),
                (
                    "Relative line numbers",
                    Relative,
                    c.vim_relative_number.unwrap_or(false),
                ),
                ("Blink cursor", Blink, c.cursor_blinking.unwrap_or(true)),
                (
                    "Zoom with Ctrl + mouse wheel",
                    Zoom,
                    c.wheel_zoom.unwrap_or(true),
                ),
            ],
            _ => vec![
                (
                    "Syntax highlighting",
                    Syntax,
                    c.markdown_syntax_highlighting.unwrap_or(true),
                ),
                (
                    "Markdown lint",
                    Lint,
                    app.panda.as_ref().unwrap().lint_enabled,
                ),
                (
                    "Heading outline",
                    Outline,
                    c.markdown_outline.unwrap_or(true),
                ),
                (
                    "Number headings",
                    HeadingNumbers,
                    c.markdown_number_headings.unwrap_or(false),
                ),
                (
                    "Selection toolbar",
                    SelectionTools,
                    c.markdown_selection_toolbar.unwrap_or(true),
                ),
                (
                    "Drag to reorder blocks",
                    DragBlocks,
                    c.markdown_drag.unwrap_or(false),
                ),
                (
                    "Fit tables to page",
                    FitTables,
                    c.markdown_fit_tables.unwrap_or(false),
                ),
                ("Focus mode", FocusMode, c.markdown_focus.unwrap_or(false)),
            ],
        };
        for (label, a, on) in rows {
            let r = Rect::new(x, y, width, 56.);
            surface(f, Rect::new(x, y, width, 1.), 0., p.border, clip);
            line(
                f,
                app,
                Rect::new(x, y, width - 50., 56.),
                label,
                size,
                p.text,
                clip,
            );
            surface(
                f,
                Rect::new(right - 38., y + 17., 38., 22.),
                11.,
                if on { p.accent } else { p.border },
                clip,
            );
            surface(
                f,
                Rect::new(right - if on { 19. } else { 35. }, y + 20., 16., 16.),
                8.,
                if on { p.text_on_accent } else { p.editor_bg },
                clip,
            );
            page.hits.push((r.intersect(clip), a));
            y += 56.;
        }
        if preview {
            sample(
                app,
                f,
                Rect::new(right + 42., head + 82., 298., 246. + app.fonts.line_height),
                clip,
            );
        }
    }
    if !page.message.is_empty() {
        line(
            f,
            app,
            Rect::new(x, y, width, 36.),
            &page.message,
            size,
            p.accent,
            clip,
        );
        y += 36.;
    }
    page.limit = (y + page.scroll + 24. - w.h).max(0.);
    page.scroll = page.scroll.min(page.limit);
    surface(f, Rect::new(0., 0., w.w, head), 0., p.frame_bg, w);
    surface(f, Rect::new(0., head - 1., w.w, 1.), 0., p.border, w);
    let back = Rect::new(10., 7., 86., 34.);
    if back.contains(mx, my) {
        surface(f, back, 6., p.hover, w);
    }
    icons::draw(f, Icon::ArrowLeft, (29., 24.), 15., 1.3, p.text, w);
    line(
        f,
        app,
        Rect::new(45., 7., 54., 34.),
        "Back",
        size,
        p.text,
        w,
    );
    line(
        f,
        app,
        Rect::new(114., 7., 130., 34.),
        "Settings",
        size + 1.,
        p.text,
        w,
    );
    page.hits.push((back, Back));
    let version = format!("Panda Note  {}", winc_version::VERSION);
    let vw = f.measure(Font::ui(size - 1.), &version);
    let end = w.right().min(app.layout.controls.x.max(w.right() - 150.)) - 16.;
    if end - vw > 248. {
        line(f, app, Rect::new(end - vw, 7., vw + 2., 34.), &version, size - 1., p.text_muted, w);
    }
    app.panda.as_mut().unwrap().settings_page = Some(page);
}
