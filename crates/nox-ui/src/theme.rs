use crate::canvas::Color;

/// Nox OS "Obsidian Crimson" palette — subtle Windows 10-inspired flat dark surfaces
/// paired with crimson red accents matching the Nox OS wallpaper & 4-tile emblem.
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
        Self::nox_crimson()
    }
}

impl Theme {
    pub const fn nox_crimson() -> Self {
        Self {
            bg_deep: Color::rgb(14, 14, 17),         // Deep obsidian charcoal
            bg_panel: Color::rgb(21, 21, 26),        // Win10-inspired dark nav/taskbar
            bg_card: Color::rgb(28, 28, 34),         // Crisp flat elevated tile
            bg_card_hover: Color::rgb(39, 39, 48),   // Subtle Fluent hover highlight
            bg_input: Color::rgb(18, 18, 22),
            border: Color::rgb(50, 50, 60),          // Hairline crisp border
            border_focus: Color::rgb(229, 40, 52),   // Nox Crimson focus outline
            accent: Color::rgb(229, 40, 52),         // Nox Crimson Red (#E52834)
            accent_hover: Color::rgb(255, 65, 77),   // Bright Crimson Hover
            accent_secondary: Color::rgb(96, 165, 250), // Crisp steel blue secondary telemetry
            text_primary: Color::rgb(243, 244, 246),
            text_secondary: Color::rgb(184, 188, 198),
            text_muted: Color::rgb(122, 127, 140),
            success: Color::rgb(34, 197, 94),
            warning: Color::rgb(245, 158, 11),
            danger: Color::rgb(239, 68, 68),
        }
    }

    /// Alias kept for API compatibility; returns the unified Nox Crimson theme.
    pub const fn midnight_mint() -> Self {
        Self::nox_crimson()
    }
}
