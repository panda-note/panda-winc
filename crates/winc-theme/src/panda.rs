//! Panda Note Bamboo, based on the native 0.3.1 palette with higher contrast for small labels.
use super::*;

const LIGHT: [u32; 24] = [
    0xFCFBF7, 0xF3F4ED, 0xE5EBE1, 0xC6CFC4, 0x22342E, 0x44584E, 0x51655B, 0x216650, 0x39755B,
    0x7A3E9D, 0x9C5D27, 0x4B69C6, 0xAA3731, 0x4A7358, 0x9C5D27, 0x7A3E9D, 0xAAAAAA, 0xAAAAAA,
    0x777777, 0x9C5D27, 0x9C5D27, 0xAA3731, 0xC9D0D9, 0xFFFFFF,
];
const DARK: [u32; 24] = [
    0x171E1C, 0x1D2724, 0x273630, 0x465A51, 0xE8EEE8, 0xB9CDC2, 0xA8BCB1, 0x91CEAC, 0xA1C89F,
    0xC4A6D5, 0xE3B783, 0xAEBBE9, 0xE9A5A0, 0xA1C89F, 0xE3B783, 0xC4A6D5, 0xA8C0B0, 0x819489,
    0xC4D3C9, 0xE3B783, 0xE3B783, 0xF0A09A, 0x365648, 0x171E1C,
];

pub(super) const fn tokens(c: [u32; 24], base: Tokens) -> Tokens {
    let mut extra = [None; EXTRA_SYNTAX_COUNT];
    extra[5] = Some(hex(c[18]));
    extra[9] = Some(hex(c[16]));
    Tokens {
        frame: hex(c[1]),
        card: hex(c[0]),
        popup: hex(c[0]),
        text: hex(c[4]),
        text_muted: hex(c[5]),
        text_dim: hex(c[6]),
        accent: hex(c[7]),
        accent_fill: hex(c[7]),
        selection: hex(c[22]),
        gutter: [hex(c[6]), hex(c[4])],
        warning: hex(c[20]),
        error: hex(c[21]),
        syntax: [
            hex(c[4]),
            hex(c[11]),
            hex(c[15]),
            hex(c[13]),
            hex(c[14]),
            hex(c[17]),
            hex(c[12]),
            hex(c[16]),
            hex(c[19]),
            hex(c[18]),
        ],
        syntax_extra: extra,
        ..base
    }
}

pub(super) const DAY: Tokens = tokens(LIGHT, WINC_DAY_TOKENS);
pub(super) const NIGHT: Tokens = tokens(DARK, WINC_NIGHT_TOKENS);

pub(super) const fn bamboo(mut p: Palette) -> Palette {
    let c = if p.dark { DARK } else { LIGHT };
    p.sidebar_bg = hex(c[1]);
    p.group_bg = hex(c[2]);
    p.border = hex(c[3]);
    p.popup_border = p.border;
    p.separator = p.border;
    p.tab_divider = p.border;
    p.text_on_accent = hex(c[23]);
    p.selected = hex(if p.dark { 0x324D42 } else { 0xCFE3D6 });
    p.selected_inactive = hex(c[2]);
    p.selected_unfocused = p.selected;
    p.hover = p.accent.alpha(0.08);
    p.current_line = hex(c[1]);
    p.caret = p.accent;
    p.terminal_cursor = p.caret;
    p.terminal_selection_inactive = p.selected_inactive;
    p.indent_guide = p.border;
    p.indent_guide_active = p.text_dim;
    p
}

pub(super) static DAY_PALETTE: Palette = bamboo(Palette::build(DAY));
pub(super) static NIGHT_PALETTE: Palette = bamboo(Palette::build(NIGHT));

/// Insert, visual and command mode colours in the original Bamboo palette.
pub fn panda_mode_colors(dark: bool) -> [Color; 3] {
    let c = if dark { DARK } else { LIGHT };
    [hex(c[8]), hex(c[9]), hex(c[10])]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(color: Color) -> f32 {
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    #[test]
    fn panda_bamboo_both_appearances() {
        let themes = Themes::built_in();
        for (id, dark, c) in [
            ("panda-bamboo", false, LIGHT),
            ("panda-bamboo-dark", true, DARK),
        ] {
            let p = &themes.list(dark)[themes.index_of(dark, id).unwrap()].palette;
            assert_eq!(p.dark, dark);
            assert_eq!(p.editor_bg, hex(c[0]));
            assert_eq!(p.sidebar_bg, hex(c[1]));
            assert_eq!(p.accent, hex(c[7]));
            assert_eq!(p.syntax_keyword, hex(c[11]));
            assert_eq!(p.selection, hex(c[22]));
            assert_eq!(p.text_on_accent, hex(c[23]));
            assert_ne!(p.selected, p.group_bg);
            for bg in [p.sidebar_bg, p.editor_bg, p.selected] {
                for fg in [p.text, p.text_muted, p.text_dim, p.accent] {
                    let (a, b) = (luminance(fg), luminance(bg));
                    assert!(
                        (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{id}: {fg:?} on {bg:?}"
                    );
                }
            }
        }
    }
}
