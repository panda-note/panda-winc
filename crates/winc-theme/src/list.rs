//! 按外观分组的主题列表。

use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use winc_i18n::t;

use super::*;

/// 主题的配置标识及其共享配色。
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeEntry {
    /// 配置文件中的主题 id（如 `winc-night`）。
    pub id: Cow<'static, str>,
    /// 主题的配色，各窗口共用。
    pub palette: Arc<Palette>,
    /// 用户主题文件中的 `name`；内置主题为 `None`，显示名随界面语言取译文。
    display_name: Option<String>,
    /// 推算配色所用的基本颜色，以此主题为起点新建主题时写进文件。
    tokens: Tokens,
    /// 推算后做调整的内置主题 id：内置主题是自身，用户主题是其 `base`。
    base: &'static str,
    /// 用户主题的文件；内置主题为 `None`。
    path: Option<PathBuf>,
}

impl ThemeEntry {
    /// 从插件目录读取主题，插件主题的标识包含插件标识和主题路径。
    ///
    /// # Errors
    ///
    /// 路径超出插件目录、文件无法读取或主题无效时返回错误。
    pub fn load_plugin(
        root: &Path,
        relative: &Path,
        plugin: &str,
    ) -> Result<(Self, Vec<String>), String> {
        let path = winc_config::files::canonicalize(root.join(relative)).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                t!(
                    "settings-plugin-file-missing",
                    path = relative.to_string_lossy()
                )
            } else {
                error.to_string()
            }
        })?;
        let root = winc_config::files::canonicalize(root).map_err(|error| error.to_string())?;
        if !path.starts_with(&root) || !winc_backend::fs::is_file(&path) {
            return Err(t!("settings-plugin-invalid-package").to_owned());
        }
        let text = winc_backend::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        let id = format!(
            "plugin:{plugin}/{}",
            relative.to_string_lossy().replace('\\', "/")
        );
        let (theme, warnings) = super::custom::parse_theme(&id, &text)?;
        let entry = Self {
            id: Cow::Owned(theme.id),
            palette: Arc::new(theme.palette),
            display_name: Some(theme.name),
            tokens: theme.tokens,
            base: theme.base,
            path: None,
        };
        Ok((entry, warnings))
    }

    /// 返回用户主题的文件；内置主题返回 `None`。
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 返回以此主题为起点、显示名为 `name` 的新主题文件的内容。
    pub fn template(&self, name: &str) -> String {
        super::custom::theme_file(name, self.base, &self.tokens, &self.palette)
    }

    /// 返回设置里显示的主题名。
    pub fn name(&self) -> &str {
        self.display_name.as_deref().unwrap_or_else(|| {
            BuiltIn::by_id(&self.id).map_or(self.id.as_ref(), |theme| (theme.name)())
        })
    }
}

/// 内置主题的基本颜色、配色调整和显示名称。
pub(super) struct BuiltIn {
    /// 配置文件中的主题 id。
    pub(super) id: &'static str,
    /// 推算配色所用的基本颜色；用户主题以 `base` 继承时从这组颜色开始修改。
    pub(super) tokens: Tokens,
    /// 推算之后对配色的调整；没有调整时为 `None`。
    adjust: Option<fn(Palette) -> Palette>,
    /// 编译期算好的配色，等于 `tokens` 推算并调整的结果。
    pub(super) palette: &'static Palette,
    /// 返回当前界面语言下的显示名。
    name: fn() -> &'static str,
}

impl BuiltIn {
    const fn new(
        id: &'static str,
        tokens: Tokens,
        adjust: Option<fn(Palette) -> Palette>,
        palette: &'static Palette,
        name: fn() -> &'static str,
    ) -> Self {
        Self {
            id,
            tokens,
            adjust,
            palette,
            name,
        }
    }

    /// 按配置标识查找内置主题。
    pub(super) fn by_id(id: &str) -> Option<&'static Self> {
        BUILT_INS.iter().find(|theme| theme.id == id)
    }

    /// 返回对应外观的首个内置主题。
    pub(super) fn default_for(dark: bool) -> &'static Self {
        BUILT_INS
            .iter()
            .find(|theme| theme.tokens.dark == dark)
            .expect("每种外观都应包含内置主题")
    }

    /// 返回外观为 `dark` 的内置主题中卡片底色与 `card` 最接近的一个。
    ///
    /// 为背景图设计的「幕」系列不参与比较。没有给出底色时返回该外观的默认主题。
    pub(super) fn closest(dark: bool, card: Option<Color>) -> &'static Self {
        let Some(card) = card else {
            return Self::default_for(dark);
        };
        let distance = |theme: &Self| {
            let c = theme.tokens.card;
            (c.r - card.r).powi(2) + (c.g - card.g).powi(2) + (c.b - card.b).powi(2)
        };
        BUILT_INS
            .iter()
            .filter(|theme| theme.tokens.dark == dark && !theme.id.starts_with("veil-"))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or_else(|| Self::default_for(dark))
    }

    /// 外观一致时沿用内置主题的调整，最后应用文件中明确指定的颜色。
    pub(super) fn build(&self, tokens: Tokens) -> Palette {
        let mut palette = Palette::build(tokens);
        if tokens.dark == self.tokens.dark
            && let Some(adjust) = self.adjust
        {
            palette = adjust(palette);
        }
        tokens.overrides.apply(&mut palette);
        palette
    }
}

// Native themes from Panda Note 0.3.1. Keep the Winc defaults for non-Panda builds.
macro_rules! note_theme {
    ($id:literal,$name:literal,$base:ident,$colors:expr) => {{
        const T: Tokens = panda::tokens($colors, $base);
        static P: Palette = Palette::build(T);
        BuiltIn::new($id, T, None, &P, || $name)
    }};
}
static BUILT_INS: [BuiltIn; 41] = [
    BuiltIn::new("winc-day", WINC_DAY_TOKENS, None, &WINC_DAY, || {
        t!("settings-theme-name-winc-day")
    }),
    BuiltIn::new("winc-paper", WINC_PAPER_TOKENS, None, &WINC_PAPER, || {
        t!("settings-theme-name-winc-paper")
    }),
    BuiltIn::new("sky", LIGHT_TOKENS, Some(adjust_light), &LIGHT, || {
        t!("settings-theme-name-sky")
    }),
    BuiltIn::new("paper", PAPER_TOKENS, None, &PAPER, || {
        t!("settings-theme-name-paper")
    }),
    BuiltIn::new("vermilion", VERMILION_TOKENS, None, &VERMILION, || {
        t!("settings-theme-name-vermilion")
    }),
    BuiltIn::new("mist", MIST_TOKENS, None, &MIST, || {
        t!("settings-theme-name-mist")
    }),
    BuiltIn::new("veil-snow", VEIL_SNOW_TOKENS, None, &VEIL_SNOW, || {
        t!("settings-theme-name-veil-snow")
    }),
    BuiltIn::new("veil-linen", VEIL_LINEN_TOKENS, None, &VEIL_LINEN, || {
        t!("settings-theme-name-veil-linen")
    }),
    BuiltIn::new("winc-night", WINC_NIGHT_TOKENS, None, &WINC_NIGHT, || {
        t!("settings-theme-name-winc-night")
    }),
    BuiltIn::new("winc-slate", WINC_SLATE_TOKENS, None, &WINC_SLATE, || {
        t!("settings-theme-name-winc-slate")
    }),
    BuiltIn::new("ink", DARK_TOKENS, None, &DARK, || {
        t!("settings-theme-name-ink")
    }),
    BuiltIn::new("ember", EMBER_TOKENS, Some(adjust_ember), &EMBER, || {
        t!("settings-theme-name-ember")
    }),
    BuiltIn::new("midnight", MIDNIGHT_TOKENS, None, &MIDNIGHT, || {
        t!("settings-theme-name-midnight")
    }),
    BuiltIn::new("dusk", DUSK_TOKENS, None, &DUSK, || {
        t!("settings-theme-name-dusk")
    }),
    BuiltIn::new("veil-night", VEIL_NIGHT_TOKENS, None, &VEIL_NIGHT, || {
        t!("settings-theme-name-veil-night")
    }),
    BuiltIn::new("veil-umber", VEIL_UMBER_TOKENS, None, &VEIL_UMBER, || {
        t!("settings-theme-name-veil-umber")
    }),
    BuiltIn::new(
        "panda-bamboo",
        panda::DAY,
        Some(panda::bamboo),
        &panda::DAY_PALETTE,
        || "Panda Bamboo",
    ),
    BuiltIn::new(
        "panda-bamboo-dark",
        panda::NIGHT,
        Some(panda::bamboo),
        &panda::NIGHT_PALETTE,
        || "Panda Bamboo Dark",
    ),
    note_theme!(
        "panda-dark",
        "NsVim dark",
        WINC_NIGHT_TOKENS,
        [
            0x0E1016, 0x0A0C11, 0x151925, 0x232838, 0xD6DAE4, 0x8B93A6, 0x7C8497, 0x6C9EFF,
            0xA7D46F, 0xC39BFF, 0xFFA266, 0xC39BFF, 0x6C9EFF, 0xA7D46F, 0xFFA266, 0x5ED3D3,
            0xF2777A, 0x7C8497, 0x8B93A6, 0xE5C07B, 0xE5C07B, 0xF2777A, 0x2A3150, 0x0A0C11
        ]
    ),
    note_theme!(
        "panda-catppuccin",
        "Catppuccin Mocha",
        WINC_NIGHT_TOKENS,
        [
            0x1E1E2E, 0x181825, 0x2A2B3C, 0x313244, 0xCDD6F4, 0xA6ADC8, 0x9095A9, 0x89B4FA,
            0xA6E3A1, 0xCBA6F7, 0xFAB387, 0xCBA6F7, 0x89B4FA, 0xA6E3A1, 0xFAB387, 0xF9E2AF,
            0xF38BA8, 0x9095A9, 0x9399B2, 0x89DCEB, 0xF9E2AF, 0xF38BA8, 0x45475A, 0x181825
        ]
    ),
    note_theme!(
        "panda-tokyo-night",
        "Tokyo Night",
        WINC_NIGHT_TOKENS,
        [
            0x1A1B26, 0x16161E, 0x232433, 0x292E42, 0xC0CAF5, 0xA9B1D6, 0x888EB0, 0x7AA2F7,
            0x9ECE6A, 0xBB9AF7, 0xFF9E64, 0xBB9AF7, 0x7AA2F7, 0x9ECE6A, 0xFF9E64, 0x2AC3DE,
            0xF7768E, 0x888EB0, 0x89DDFF, 0xE0AF68, 0xE0AF68, 0xF7768E, 0x283457, 0x16161E
        ]
    ),
    note_theme!(
        "panda-gruvbox",
        "Gruvbox",
        WINC_NIGHT_TOKENS,
        [
            0x282828, 0x1D2021, 0x32302F, 0x3C3836, 0xEBDBB2, 0xBDAE93, 0xA89984, 0x83A598,
            0xB8BB26, 0xD3869B, 0xFE8019, 0xFC6D5C, 0xFABD2F, 0xB8BB26, 0xD3869B, 0x8EC07C,
            0xFE8019, 0xA4978B, 0xA89984, 0x83A598, 0xFABD2F, 0xFC6D5C, 0x504945, 0x1D2021
        ]
    ),
    note_theme!(
        "panda-kanagawa",
        "Kanagawa",
        WINC_NIGHT_TOKENS,
        [
            0x1F1F28, 0x16161D, 0x2A2A37, 0x363646, 0xDCD7BA, 0xC8C093, 0x96958D, 0x7E9CD8,
            0x98BB6C, 0xA08CBF, 0xFFA066, 0xA08CBF, 0x7E9CD8, 0x98BB6C, 0xD27E99, 0x7AA89F,
            0xE6717E, 0x96958D, 0x9CABCA, 0xE6C384, 0xFF9E3B, 0xEF6969, 0x2D4F67, 0x16161D
        ]
    ),
    note_theme!(
        "panda-rose-pine",
        "Rosé Pine",
        WINC_NIGHT_TOKENS,
        [
            0x191724, 0x151320, 0x211F30, 0x26233A, 0xE0DEF4, 0x908CAA, 0x8B88A1, 0xC4A7E7,
            0x9CCFD8, 0xC4A7E7, 0xF6C177, 0x4195B8, 0xEBBCBA, 0xF6C177, 0xEBBCBA, 0x9CCFD8,
            0xEB6F92, 0x8B88A1, 0x908CAA, 0xC4A7E7, 0xF6C177, 0xEB6F92, 0x403D52, 0x151320
        ]
    ),
    note_theme!(
        "panda-one-dark",
        "One Dark",
        WINC_NIGHT_TOKENS,
        [
            0x282C34, 0x21252B, 0x2C313C, 0x3E4451, 0xABB2BF, 0x9DA5B4, 0x959BA8, 0x61AFEF,
            0x98C379, 0xC980DF, 0xD19A66, 0xC980DF, 0x61AFEF, 0x98C379, 0xD19A66, 0xE5C07B,
            0x56B6C2, 0x959BA8, 0xABB2BF, 0xE47D85, 0xE5C07B, 0xE47D85, 0x3E4451, 0x21252B
        ]
    ),
    note_theme!(
        "panda-everforest",
        "Everforest",
        WINC_NIGHT_TOKENS,
        [
            0x2D353B, 0x232A2E, 0x343F44, 0x3D484D, 0xD3C6AA, 0xA2AEA5, 0xA3ACA6, 0x7FBBB3,
            0xA7C080, 0xD699B6, 0xE69875, 0xEA9395, 0xA7C080, 0xDBBC7F, 0xD699B6, 0x83C092,
            0xE69875, 0xA3ACA6, 0xA2AEA5, 0x7FBBB3, 0xDBBC7F, 0xEA9395, 0x475258, 0x232A2E
        ]
    ),
    note_theme!(
        "panda-nord",
        "Nord",
        WINC_NIGHT_TOKENS,
        [
            0x2E3440, 0x272C36, 0x3B4252, 0x434C5E, 0xECEFF4, 0xD8DEE9, 0xA8B0C0, 0x88C0D0,
            0xA3BE8C, 0xC4A7BF, 0xDBA493, 0x99B3CD, 0x88C0D0, 0xA3BE8C, 0xC4A7BF, 0x8FBCBB,
            0xD9A2A8, 0xA8B0C0, 0x99B3CD, 0xEBCB8B, 0xEBCB8B, 0xD9A2A8, 0x434C5E, 0x272C36
        ]
    ),
    note_theme!(
        "panda-light",
        "NsVim light",
        WINC_DAY_TOKENS,
        [
            0xFAFAF7, 0xF0F0EB, 0xECEDF2, 0xD9DAE0, 0x1F2330, 0x5B6273, 0x626877, 0x2F5FD0,
            0x39761D, 0x7A3FC8, 0xAB5019, 0x7A3FC8, 0x2F5FD0, 0x39761D, 0xAB5019, 0x0E7575,
            0xB83A3E, 0x626877, 0x5B6273, 0x8A6200, 0x8A6200, 0xB83A3E, 0xD3DDF8, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-catppuccin-latte",
        "Catppuccin Latte",
        WINC_DAY_TOKENS,
        [
            0xEFF1F5, 0xE6E9EF, 0xE2E5ED, 0xCCD0DA, 0x4C4F69, 0x616377, 0x606376, 0x0A55EA,
            0x2D701E, 0x8230EE, 0xAC4001, 0x8230EE, 0x0A55EA, 0x2D701E, 0xAC4001, 0x8E5A12,
            0xC80E36, 0x606376, 0x616476, 0x127076, 0x8E5A12, 0xC80E36, 0xCCD0DA, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-tokyo-night-day",
        "Tokyo Night Day",
        WINC_DAY_TOKENS,
        [
            0xE1E2E7, 0xD5D6DB, 0xD7D9E3, 0xC4C8DA, 0x3156AB, 0x485891, 0x4F5884, 0x1359B7,
            0x49602F, 0x761BEC, 0x8D4900, 0x761BEC, 0x1359B7, 0x49602F, 0x8D4900, 0x006283,
            0xB6093B, 0x4F5884, 0x006279, 0x705631, 0x705631, 0xB6093B, 0xB7C1E3, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-gruvbox-light",
        "Gruvbox Light",
        WINC_DAY_TOKENS,
        [
            0xFBF1C7, 0xF2E5BC, 0xF2E5BC, 0xD5C4A1, 0x3C3836, 0x665C54, 0x6E6259, 0x076678,
            0x6B670C, 0x8F3F71, 0xAF3A03, 0x9D0006, 0x6B670C, 0x6B670C, 0x8F3F71, 0x8C5B0F,
            0x3B6E4F, 0x6E6256, 0x6E6259, 0x076678, 0x8C5B0F, 0x9D0006, 0xD5C4A1, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-rose-pine-dawn",
        "Rosé Pine Dawn",
        WINC_DAY_TOKENS,
        [
            0xFAF4ED, 0xF2E9E1, 0xF4EDE8, 0xDFDAD9, 0x575279, 0x686480, 0x6A6478, 0x286983,
            0x416F77, 0x765E92, 0x945C0F, 0x286983, 0xB63E39, 0x945C0F, 0xA14D65, 0x416F77,
            0xA14D65, 0x6A6478, 0x686480, 0x765E92, 0x945C0F, 0xA14D65, 0xDFDAD9, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-one-light",
        "One Light",
        WINC_DAY_TOKENS,
        [
            0xFAFAFA, 0xF0F0F1, 0xEEEEEF, 0xDBDBDC, 0x383A42, 0x676A74, 0x676870, 0x1A5DEF,
            0x3A7539, 0xA626A4, 0x8E6101, 0xA626A4, 0x1A5DEF, 0x3A7539, 0x8E6101, 0x8E6101,
            0x0172A3, 0x676870, 0x383A42, 0xC82C1E, 0x8E6101, 0xC82C1E, 0xE5E5E6, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-ayu-dark",
        "Ayu Dark",
        WINC_NIGHT_TOKENS,
        [
            0x0D1016, 0x1F2127, 0x2D2F34, 0x3F4043, 0xBFBDB6, 0x8A8986, 0x696A6A, 0x5AC1FE,
            0xAAD84C, 0x39BAE5, 0xFEB454, 0xFF8F3F, 0xFFB353, 0xA9D94B, 0xD2A6FF, 0x59C2FF,
            0xFF8F3F, 0x5C6773, 0xA6A5A0, 0x5AC1FE, 0xFEB454, 0xEF7177, 0x3E4043, 0x0D1016
        ]
    ),
    note_theme!(
        "panda-ayu-light",
        "Ayu Light",
        WINC_DAY_TOKENS,
        [
            0xFCFCFC, 0xF4F4F5, 0xDFE0E1, 0xCFD1D2, 0x2A2F36, 0x5C6166, 0x7A8086, 0x2080C8,
            0x85B304, 0x55B4D3, 0xF1AD49, 0xFA8D3E, 0xF2AD48, 0x86B300, 0xA37ACC, 0x389EE6,
            0xFA8D3E, 0xABB0B6, 0x73777B, 0x3B9EE5, 0xF1AD49, 0xEF7271, 0xCFD0D2, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-ayu-mirage",
        "Ayu Mirage",
        WINC_NIGHT_TOKENS,
        [
            0x242835, 0x353944, 0x43464F, 0x53565D, 0xCCCAC2, 0x9A9A98, 0x7B7D7F, 0x72CFFE,
            0xD5FE80, 0x5BCDE5, 0xFECF72, 0xFFAD65, 0xFFD173, 0xD4FE7F, 0xDFBFFF, 0x73CFFF,
            0xFFAD65, 0x5C6773, 0xB4B3AE, 0x72CFFE, 0xFECF72, 0xF18779, 0x53565D, 0x242835
        ]
    ),
    note_theme!(
        "panda-tokyo-night-storm",
        "Tokyo Night Storm",
        WINC_NIGHT_TOKENS,
        [
            0x24283B, 0x1F2335, 0x292E42, 0x414868, 0xA9B1D6, 0x7982A9, 0x787C99, 0x7DCFFF,
            0x73DACA, 0xBB9AF7, 0xE0AF68, 0xBB9AF7, 0x7AA2F7, 0x9ECE6A, 0xFF9E64, 0x2AC3DE,
            0x73DACA, 0x5F6996, 0x89DDFF, 0xC0CAF5, 0xE0AF68, 0xF7768E, 0x565F89, 0x1F2335
        ]
    ),
    note_theme!(
        "panda-tokyo-night-light",
        "Tokyo Night Light",
        WINC_DAY_TOKENS,
        [
            0xD5D6DB, 0xCBCCD1, 0xC5C6CE, 0xC1C2C7, 0x343B59, 0x4C505E, 0x4C505E, 0x0F4B6E,
            0x33635C, 0x5A4A78, 0x8F5E15, 0x5A4A78, 0x34548A, 0x485E30, 0x965027, 0x166775,
            0x33635C, 0x9699A3, 0x4C505E, 0x343B58, 0x8F5E15, 0x8C4351, 0x9699A3, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-catppuccin-mocha-teal",
        "Catppuccin Mocha (teal)",
        WINC_NIGHT_TOKENS,
        [
            0x1E1E2E, 0x181825, 0x313244, 0x313244, 0xCDD6F4, 0xBAC2DE, 0x585B70, 0x94E2D5,
            0xA6E3A1, 0xF5C2E7, 0xF9E2AF, 0xCBA6F7, 0x89B4FA, 0xA6E3A1, 0xFAB387, 0xF9E2AF,
            0xF5C2E7, 0x9399B2, 0x9399B2, 0xB4BEFE, 0xF9E2AF, 0xF38BA8, 0x313244, 0x45475A
        ]
    ),
    note_theme!(
        "panda-catppuccin-latte-teal",
        "Catppuccin Latte (teal)",
        WINC_DAY_TOKENS,
        [
            0xEFF1F5, 0xE6E9EF, 0xCCD0DA, 0xCCD0DA, 0x4C4F69, 0x5C5F77, 0xACB0BE, 0x179299,
            0x40A02B, 0xEA76CB, 0xDF8E1D, 0x8839EF, 0x1E66F5, 0x40A02B, 0xFE640B, 0xDF8E1D,
            0xEA76CB, 0x7C7F93, 0x7C7F93, 0x7287FD, 0xDF8E1D, 0xD20F39, 0xCCD0DA, 0xFFFFFF
        ]
    ),
    note_theme!(
        "panda-flexoki-light",
        "Flexoki Light",
        WINC_DAY_TOKENS,
        [
            0xFFFCF0, 0xF2F0E5, 0xECE9DD, 0xDAD8CE, 0x100F0F, 0x676662, 0x686662, 0x205EA6,
            0x576D09, 0x5E409D, 0xAA4A13, 0x5E409D, 0xAA4A13, 0x20736C, 0x5E409D, 0x7F6001,
            0xAF3029, 0x686662, 0x676662, 0x205EA6, 0x7F6001, 0xAF3029, 0xDAD8CE, 0xFFFFFF
        ]
    ),
];

/// 浅色和深色主题的有序列表，每组的首项为默认主题。
#[derive(Debug, Clone, PartialEq)]
pub struct Themes {
    /// 浅色主题：内置主题在前，用户主题按 id 排在其后。
    light: Vec<ThemeEntry>,
    /// 深色主题，顺序同 `light`。
    dark: Vec<ThemeEntry>,
}

impl Themes {
    /// 构建内置主题列表。每组先列出 Winc 系列，最后列出为背景图设计的「幕」系列。
    pub fn built_in() -> Self {
        let mut themes = Self {
            light: Vec::new(),
            dark: Vec::new(),
        };
        for theme in &BUILT_INS {
            let list = if theme.tokens.dark {
                &mut themes.dark
            } else {
                &mut themes.light
            };
            list.push(ThemeEntry {
                id: Cow::Borrowed(theme.id),
                palette: Arc::new(theme.palette.clone()),
                display_name: None,
                tokens: theme.tokens,
                base: theme.id,
                path: None,
            });
        }
        themes
    }

    /// 读取主题目录中的 JSON 文件，在每组内置主题之后按标识追加用户主题。
    ///
    /// 目录不存在时只返回内置主题。读取及解析问题随列表返回。
    #[allow(
        clippy::disallowed_methods,
        reason = "只访问本机：用户主题存放在本机的配置目录"
    )]
    pub fn load(dir: Option<&Path>) -> (Self, Vec<String>) {
        let mut themes = Self::built_in();
        let mut problems = Vec::new();
        let Some(dir) = dir else {
            return (themes, problems);
        };
        let read_problem = |path: &Path, error: io::Error| {
            let message = t!("config-custom-theme-read-failed", error = error.to_string());
            format!("{}: {message}", path.display())
        };
        let entries = match winc_config::files::canonicalize(dir).and_then(fs::read_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return (themes, problems),
            Err(error) => return (themes, vec![read_problem(dir, error)]),
        };
        let mut custom = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    problems.push(read_problem(dir, error));
                    continue;
                }
            };
            let path = entry.path();
            if path.extension() != Some("json".as_ref()) {
                continue;
            }
            // 跟随链接检查目标类型，主题标识和管理路径仍取自主题目录中的文件名。
            match fs::metadata(&path) {
                Ok(meta) if meta.is_file() => {}
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => {
                    problems.push(read_problem(&path, error));
                    continue;
                }
            }
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                let message = t!("config-custom-theme-invalid-id");
                problems.push(format!("{}: {message}", path.display()));
                continue;
            };
            if BuiltIn::by_id(id).is_some() {
                let message = t!("config-custom-theme-built-in-id");
                problems.push(format!("{}: {message}", path.display()));
                continue;
            }
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => {
                    problems.push(read_problem(&path, error));
                    continue;
                }
            };
            match super::custom::parse_theme(id, &text) {
                Ok((theme, warnings)) => {
                    problems.extend(
                        warnings
                            .into_iter()
                            .map(|warning| format!("{}: {warning}", path.display())),
                    );
                    custom.push((theme, path));
                }
                Err(message) => problems.push(format!("{}: {message}", path.display())),
            }
        }
        custom.sort_unstable_by(|(a, _), (b, _)| a.id.cmp(&b.id));
        for (theme, path) in custom {
            let list = if theme.dark {
                &mut themes.dark
            } else {
                &mut themes.light
            };
            list.push(ThemeEntry {
                id: Cow::Owned(theme.id),
                palette: Arc::new(theme.palette),
                display_name: Some(theme.name),
                tokens: theme.tokens,
                base: theme.base,
                path: Some(path),
            });
        }
        (themes, problems)
    }

    /// 返回加入插件主题的列表。用户主题在插件主题之前。
    pub fn with_plugins(&self, entries: &[ThemeEntry]) -> Self {
        let mut themes = self.clone();
        for theme in entries {
            let list = if theme.palette.dark {
                &mut themes.dark
            } else {
                &mut themes.light
            };
            list.push(theme.clone());
        }
        themes
    }

    /// 返回对应外观的主题列表。
    pub fn list(&self, dark: bool) -> &[ThemeEntry] {
        if dark { &self.dark } else { &self.light }
    }

    /// 返回 id 为 `id` 的主题在对应外观列表中的位置；没有时返回 `None`。
    pub fn index_of(&self, dark: bool, id: &str) -> Option<usize> {
        self.list(dark).iter().position(|theme| theme.id == id)
    }

    /// 返回指定主题在列表中的位置。配置未指定或列表中没有该标识时返回 0。
    pub fn index(&self, dark: bool, id: Option<&str>) -> usize {
        id.and_then(|id| self.index_of(dark, id)).unwrap_or(0)
    }
}
