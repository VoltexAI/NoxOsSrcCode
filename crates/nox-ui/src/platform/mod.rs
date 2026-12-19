use crate::canvas::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Normal,
    DockBottom,
    PopupBorderless,
}

#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub kind: WindowKind,
}

impl WindowConfig {
    pub fn normal(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            x: None,
            y: None,
            kind: WindowKind::Normal,
        }
    }
}

#[derive(Debug, Clone)]
pub enum WindowEvent {
    MouseMove(i32, i32),
    MouseDown(i32, i32, u8),
    MouseUp(i32, i32, u8),
    Char(char),
    Backspace,
    Enter,
    Escape,
    Resize(u32, u32),
    Redraw,
    CloseRequested,
}

#[cfg(target_os = "linux")]
mod linux_x11;
#[cfg(target_os = "windows")]
mod windows_win32;

#[cfg(target_os = "linux")]
pub use linux_x11::NativeWindow;

#[cfg(target_os = "windows")]
pub use windows_win32::NativeWindow;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub struct NativeWindow {
    w: u32,
    h: u32,
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
impl NativeWindow {
    pub fn create(cfg: WindowConfig) -> Result<Self, String> {
        Ok(Self {
            w: cfg.width,
            h: cfg.height,
        })
    }
    pub fn present(&mut self, _canvas: &mut Canvas) -> Result<(), String> {
        Ok(())
    }
    pub fn poll_events(&mut self) -> Vec<WindowEvent> {
        Vec::new()
    }
    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
    pub fn screen_size(&self) -> (u32, u32) {
        (1280, 720)
    }
    pub fn set_visible(&mut self, _visible: bool) {}
}

// Keep Canvas referenced across cfg variants.
#[allow(dead_code)]
fn _assert_canvas_type(_: &Canvas) {}
