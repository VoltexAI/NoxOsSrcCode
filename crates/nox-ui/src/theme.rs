use crate::canvas::Color;

/// Nox OS "Midnight Mint" design palette — inspired by modern Linux Mint Dark & Ubuntu.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg_deep: Color,
    pub bg_panel: Color,
    pub bg_card: Color,
    pub bg_card_hover: Color,
    pub bg_input: Color,
    pub border: Color,
    pub border_focus: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_secondary: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self::midnight_mint()
    }
}

impl Theme {
    pub const fn midnight_mint() -> Self {
        Self {
            bg_deep: Color::rgb(13, 18, 27),
            bg_panel: Color::rgb(20, 27, 39),
            bg_card: Color::rgb(28, 37, 54),
            bg_card_hover: Color::rgb(37, 49, 71),
            bg_input: Color::rgb(17, 23, 34),
            border: Color::rgb(46, 59, 84),
            border_focus: Color::rgb(38, 211, 152),
            accent: Color::rgb(30, 198, 138),          // Nox Mint Emerald
            accent_hover: Color::rgb(52, 222, 162),
            accent_secondary: Color::rgb(108, 114, 245), // Nox Indigo
            text_primary: Color::rgb(241, 245, 249),
            text_secondary: Color::rgb(179, 193, 214),
            text_muted: Color::rgb(118, 134, 158),
            success: Color::rgb(34, 197, 94),
            warning: Color::rgb(245, 158, 11),
            danger: Color::rgb(239, 68, 68),
        }
    }
}
