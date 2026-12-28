use egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorStyle {
    Block,
    Bar,
    Underline,
}

impl CursorStyle {
    pub fn next(self) -> Self {
        match self {
            CursorStyle::Block => CursorStyle::Bar,
            CursorStyle::Bar => CursorStyle::Underline,
            CursorStyle::Underline => CursorStyle::Block,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CursorStyle::Block => "Блок",
            CursorStyle::Bar => "Линия",
            CursorStyle::Underline => "Подчёрк.",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: &'static str,
    // Window chrome
    pub bg_chrome: Color32,
    pub bg_tab_active: Color32,
    pub bg_tab_hover: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub close_hover: Color32,
    pub surface_popup: Color32,
    // Terminal palette
    pub bg: Color32,
    pub fg: Color32,
    pub cursor: Color32,
    pub selection_bg: Color32,
    pub ansi: [Color32; 16],
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb(((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
}

const fn rgba_blend(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let pr = ((r as u16 * a as u16) / 255) as u8;
    let pg = ((g as u16 * a as u16) / 255) as u8;
    let pb = ((b as u16 * a as u16) / 255) as u8;
    Color32::from_rgba_premultiplied(pr, pg, pb, a)
}

pub const THEMES: &[Theme] = &[
    // 0: Catppuccin Mocha
    Theme {
        name: "Catppuccin Mocha",
        bg_chrome: hex(0x11111B),
        bg_tab_active: hex(0x1E1E2E),
        bg_tab_hover: hex(0x181825),
        border: hex(0x313244),
        accent: hex(0xCBA6F7),
        text_primary: hex(0xCDD6F4),
        text_muted: hex(0x7F849C),
        close_hover: hex(0xE64553),
        surface_popup: hex(0x181825),
        bg: hex(0x1E1E2E),
        fg: hex(0xCDD6F4),
        cursor: hex(0xF5E0DC),
        selection_bg: rgba_blend(88, 91, 112, 165),
        ansi: [
            hex(0x45475A), // Black
            hex(0xF38BA8), // Red
            hex(0xA6E3A1), // Green
            hex(0xF9E2AF), // Yellow
            hex(0x89B4FA), // Blue
            hex(0xF5C2E7), // Magenta
            hex(0x94E2D5), // Cyan
            hex(0xBAC2DE), // White
            hex(0x585B70), // Bright Black
            hex(0xF38BA8), // Bright Red
            hex(0xA6E3A1), // Bright Green
            hex(0xF9E2AF), // Bright Yellow
            hex(0x89B4FA), // Bright Blue
            hex(0xF5C2E7), // Bright Magenta
            hex(0x94E2D5), // Bright Cyan
            hex(0xA6ADC8), // Bright White
        ],
    },
    // 1: Tokyo Night
    Theme {
        name: "Tokyo Night",
        bg_chrome: hex(0x101018),
        bg_tab_active: hex(0x1A1B26),
        bg_tab_hover: hex(0x16161E),
        border: hex(0x292E42),
        accent: hex(0x7AA2F7),
        text_primary: hex(0xC0CAF5),
        text_muted: hex(0x565F89),
        close_hover: hex(0xF7768E),
        surface_popup: hex(0x16161E),
        bg: hex(0x1A1B26),
        fg: hex(0xC0CAF5),
        cursor: hex(0xC0CAF5),
        selection_bg: rgba_blend(54, 74, 130, 175),
        ansi: [
            hex(0x15161E),
            hex(0xF7768E),
            hex(0x9ECE6A),
            hex(0xE0AF68),
            hex(0x7AA2F7),
            hex(0xBB9AF7),
            hex(0x7DCFFF),
            hex(0xA9B1D6),
            hex(0x414868),
            hex(0xF7768E),
            hex(0x9ECE6A),
            hex(0xE0AF68),
            hex(0x7AA2F7),
            hex(0xBB9AF7),
            hex(0x7DCFFF),
            hex(0xC0CAF5),
        ],
    },
    // 2: Dracula
    Theme {
        name: "Dracula",
        bg_chrome: hex(0x191A21),
        bg_tab_active: hex(0x282A36),
        bg_tab_hover: hex(0x21222C),
        border: hex(0x44475A),
        accent: hex(0xBD93F9),
        text_primary: hex(0xF8F8F2),
        text_muted: hex(0x6272A4),
        close_hover: hex(0xFF5555),
        surface_popup: hex(0x21222C),
        bg: hex(0x282A36),
        fg: hex(0xF8F8F2),
        cursor: hex(0xF8F8F2),
        selection_bg: rgba_blend(98, 114, 164, 165),
        ansi: [
            hex(0x21222C),
            hex(0xFF5555),
            hex(0x50FA7B),
            hex(0xF1FA8C),
            hex(0xBD93F9),
            hex(0xFF79C6),
            hex(0x8BE9FD),
            hex(0xF8F8F2),
            hex(0x6272A4),
            hex(0xFF6E6E),
            hex(0x69FF94),
            hex(0xFFFFA5),
            hex(0xD6ACFF),
            hex(0xFF92DF),
            hex(0xA4FFFF),
            hex(0xFFFFFF),
        ],
    },
    // 3: One Dark Pro
    Theme {
        name: "One Dark Pro",
        bg_chrome: hex(0x181A1F),
        bg_tab_active: hex(0x282C34),
        bg_tab_hover: hex(0x21252B),
        border: hex(0x3E4451),
        accent: hex(0x61AFEF),
        text_primary: hex(0xABB2BF),
        text_muted: hex(0x5C6370),
        close_hover: hex(0xE06C75),
        surface_popup: hex(0x21252B),
        bg: hex(0x282C34),
        fg: hex(0xABB2BF),
        cursor: hex(0x528BFF),
        selection_bg: rgba_blend(62, 68, 81, 190),
        ansi: [
            hex(0x282C34),
            hex(0xE06C75),
            hex(0x98C379),
            hex(0xE5C07B),
            hex(0x61AFEF),
            hex(0xC678DD),
            hex(0x56B6C2),
            hex(0xABB2BF),
            hex(0x5C6370),
            hex(0xE06C75),
            hex(0x98C379),
            hex(0xE5C07B),
            hex(0x61AFEF),
            hex(0xC678DD),
            hex(0x56B6C2),
            hex(0xFFFFFF),
        ],
    },
    // 4: Nord
    Theme {
        name: "Nord",
        bg_chrome: hex(0x242933),
        bg_tab_active: hex(0x2E3440),
        bg_tab_hover: hex(0x292F3A),
        border: hex(0x3B4252),
        accent: hex(0x88C0D0),
        text_primary: hex(0xECEFF4),
        text_muted: hex(0x7B88A1),
        close_hover: hex(0xBF616A),
        surface_popup: hex(0x292F3A),
        bg: hex(0x2E3440),
        fg: hex(0xD8DEE9),
        cursor: hex(0xD8DEE9),
        selection_bg: rgba_blend(76, 86, 106, 180),
        ansi: [
            hex(0x3B4252),
            hex(0xBF616A),
            hex(0xA3BE8C),
            hex(0xEBCB8B),
            hex(0x81A1C1),
            hex(0xB48EAD),
            hex(0x88C0D0),
            hex(0xE5E9F0),
            hex(0x4C566A),
            hex(0xBF616A),
            hex(0xA3BE8C),
            hex(0xEBCB8B),
            hex(0x81A1C1),
            hex(0xB48EAD),
            hex(0x8FBCBB),
            hex(0xECEFF4),
        ],
    },
];

pub fn resolve_color(color: vt100::Color, is_fg: bool, theme: &Theme) -> Color32 {
    match color {
        vt100::Color::Default => {
            if is_fg {
                theme.fg
            } else {
                theme.bg
            }
        }
        vt100::Color::Idx(idx) => {
            if idx < 16 {
                theme.ansi[idx as usize]
            } else if idx < 232 {
                let idx = idx - 16;
                let r = idx / 36;
                let g = (idx % 36) / 6;
                let b = idx % 6;
                let to_u8 = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                Color32::from_rgb(to_u8(r), to_u8(g), to_u8(b))
            } else {
                let gray = 8 + (idx - 232) * 10;
                Color32::from_rgb(gray, gray, gray)
            }
        }
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

pub fn brighten_ansi(idx: u8, theme: &Theme) -> Color32 {
    if idx < 8 {
        theme.ansi[(idx + 8) as usize]
    } else {
        resolve_color(vt100::Color::Idx(idx), true, theme)
    }
}
