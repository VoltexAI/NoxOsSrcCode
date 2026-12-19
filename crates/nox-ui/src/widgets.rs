use crate::canvas::{Canvas, Color, Rect};
use crate::theme::Theme;

#[derive(Debug, Clone, Default)]
pub struct UiInput {
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_down: bool,
    pub clicked: bool,
    pub right_clicked: bool,
    pub typed_chars: Vec<char>,
    pub backspace: bool,
    pub enter: bool,
}

impl UiInput {
    pub fn begin_frame(&mut self) {
        self.clicked = false;
        self.right_clicked = false;
        self.typed_chars.clear();
        self.backspace = false;
        self.enter = false;
    }
}

pub fn draw_card(canvas: &mut Canvas, rect: Rect, theme: &Theme) {
    canvas.fill_rounded_rect(rect, 10.0, theme.bg_card);
    canvas.stroke_rounded_rect(rect, 10.0, 1.0, theme.border);
}

pub fn button(
    canvas: &mut Canvas,
    input: &UiInput,
    rect: Rect,
    label: &str,
    primary: bool,
    theme: &Theme,
) -> bool {
    let hovered = rect.contains(input.mouse_x, input.mouse_y);
    let bg = if primary {
        if hovered {
            theme.accent_hover
        } else {
            theme.accent
        }
    } else if hovered {
        theme.bg_card_hover
    } else {
        theme.bg_card
    };
    let fg = if primary {
        theme.bg_deep
    } else {
        theme.text_primary
    };
    canvas.fill_rounded_rect(rect, 8.0, bg);
    if !primary {
        canvas.stroke_rounded_rect(
            rect,
            8.0,
            1.0,
            if hovered {
                theme.border_focus
            } else {
                theme.border
            },
        );
    }
    let font_size = 13.5;
    let tw = canvas.measure_text(label, font_size, primary);
    let tx = rect.x + (rect.w - tw) * 0.5;
    let ty = rect.y + (rect.h - font_size) * 0.5 - 1.0;
    canvas.draw_text_styled(tx, ty, label, font_size, fg, primary);
    hovered && input.clicked
}

pub fn nav_item(
    canvas: &mut Canvas,
    input: &UiInput,
    rect: Rect,
    label: &str,
    active: bool,
    theme: &Theme,
) -> bool {
    let hovered = rect.contains(input.mouse_x, input.mouse_y);
    if active {
        canvas.fill_rounded_rect(rect, 8.0, theme.bg_card_hover);
        canvas.fill_rounded_rect(
            Rect::new(rect.x + 2.0, rect.y + 8.0, 3.5, rect.h - 16.0),
            2.0,
            theme.accent,
        );
    } else if hovered {
        canvas.fill_rounded_rect(rect, 8.0, theme.bg_card);
    }
    let fg = if active {
        theme.text_primary
    } else if hovered {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    canvas.draw_text_styled(rect.x + 14.0, rect.y + (rect.h - 14.0) * 0.5, label, 13.5, fg, active);
    hovered && input.clicked
}

pub fn badge(canvas: &mut Canvas, x: f32, y: f32, text: &str, bg: Color, fg: Color) -> f32 {
    let tw = canvas.measure_text(text, 11.5, true);
    let w = tw + 16.0;
    let h = 22.0;
    canvas.fill_rounded_rect(Rect::new(x, y, w, h), 11.0, bg);
    canvas.draw_text_bold(x + 8.0, y + 4.5, text, 11.5, fg);
    w
}
