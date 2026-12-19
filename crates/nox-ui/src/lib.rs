//! Pure-Rust lightweight 2D UI toolkit for Nox OS Desktop (Linux X11) and Nox VM Manager (Windows Win32 & Linux X11).

pub mod canvas;
pub mod platform;
pub mod theme;
pub mod widgets;

pub use canvas::{Canvas, Color, Rect};
pub use platform::{NativeWindow, WindowConfig, WindowEvent, WindowKind};
pub use theme::Theme;
pub use widgets::UiInput;
