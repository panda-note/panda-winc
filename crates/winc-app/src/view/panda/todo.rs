use super::*;
pub(in crate::view) fn draw(app: &mut App, f: &mut Frame<'_>) {
    let layout = app.todo_layout();
    let mut form = app.panda.as_mut().unwrap().composer.take().unwrap();
    let p = &*app.palette;
    let card = layout.card;
    let size = app.fonts.ui;
    let win = app.layout.window;
    surface(f, win, 0., Color::hex(0x101813).alpha(0.18), win);
    draw_card(f, p, card, RADIUS_CARD, p.popup_bg);
    line(
        f,
        app,
        Rect::new(card.x + 22., card.y + 10., card.w - 44., 36.),
        "New Todo",
        size + 3.,
        p.text,
        card,
    );
    for (i, r) in layout.input.into_iter().enumerate() {
        let active = form.active == i;
        surface(f, r, 7., if active { p.accent } else { p.border }, card);
        let pad = if active { 2. } else { 1. };
        surface(f, r.inset(pad, pad), 6., p.editor_bg, card);
        let field = &mut form.fields[i];
        let caret = if i == 0 {
            draw_form_field(app, f, r.inset(12., 4.), field, "Title", active)
        } else {
            let area = r.inset(12., 9.);
            let wrap = crate::view::fields::wrap_ui_area(app, f, area.w, field, active);
            crate::view::fields::draw_ui_area(
                app,
                f,
                area,
                field,
                wrap,
                "Details (optional)",
                active,
            )
        };
        if active {
            app.ime.cursor = caret;
        }
    }
    let (x, y) = app.mouse();
    for (r, label, primary) in [
        (layout.cancel, "Cancel", false),
        (layout.create, "Create", true),
    ] {
        surface(
            f,
            r,
            6.,
            if primary {
                p.accent
            } else if r.contains(x, y) {
                p.hover
            } else {
                p.frame_bg
            },
            card,
        );
        let dx = (r.w - f.measure(Font::ui(size), label)) / 2.;
        line(
            f,
            app,
            r.inset((dx - 1.).max(0.), 0.),
            label,
            size,
            if primary { p.text_on_accent } else { p.text },
            card,
        );
    }
    line(
        f,
        app,
        Rect::new(card.x + 22., layout.cancel.y, card.w - 240., 34.),
        form.error.unwrap_or("Ctrl+Enter to create"),
        size - 1.,
        if form.error.is_some() {
            p.error
        } else {
            p.text_muted
        },
        card,
    );
    app.panda.as_mut().unwrap().composer = Some(form);
}
