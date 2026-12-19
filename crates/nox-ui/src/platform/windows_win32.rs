use std::cell::RefCell;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, ReleaseDC, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect,
    GetSystemMetrics, LoadCursorW, PeekMessageW, RegisterClassW, ShowWindow, TranslateMessage,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, IDC_ARROW, MSG, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN,
    SW_HIDE, SW_SHOW, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_SIZE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use crate::canvas::Canvas;
use crate::platform::{WindowConfig, WindowEvent};

thread_local! {
    static PENDING_EVENTS: RefCell<Vec<WindowEvent>> = const { RefCell::new(Vec::new()) };
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::MouseMove(x, y)));
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::MouseDown(x, y, 1)));
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::MouseUp(x, y, 1)));
            0
        }
        WM_RBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::MouseDown(x, y, 3)));
            0
        }
        WM_SIZE => {
            let w = (lparam & 0xFFFF) as u32;
            let h = ((lparam >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Resize(w, h)));
            }
            0
        }
        WM_CHAR => {
            let ch_code = wparam as u32;
            if ch_code == 8 {
                PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Backspace));
            } else if ch_code == 13 {
                PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Enter));
            } else if ch_code == 27 {
                PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Escape));
            } else if let Some(ch) = char::from_u32(ch_code) {
                if !ch.is_control() {
                    PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Char(ch)));
                }
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == 0x1B {
                PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Escape));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::Redraw));
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE | WM_DESTROY => {
            PENDING_EVENTS.with(|q| q.borrow_mut().push(WindowEvent::CloseRequested));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub struct NativeWindow {
    hwnd: HWND,
    width: u32,
    height: u32,
    screen_w: u32,
    screen_h: u32,
}

impl NativeWindow {
    pub fn create(cfg: WindowConfig) -> Result<Self, String> {
        unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_name = to_wide("NoxUiWindowClass");
            let app_icon = windows_sys::Win32::UI::WindowsAndMessaging::LoadIconW(
                hinstance,
                1usize as *const u16,
            );
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: app_icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: cfg.width as i32,
                bottom: cfg.height as i32,
            };
            AdjustWindowRectEx(&mut rc, style, 0, 0);

            let title = to_wide(&cfg.title);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                style,
                cfg.x.unwrap_or(CW_USEDEFAULT),
                cfg.y.unwrap_or(CW_USEDEFAULT),
                rc.right - rc.left,
                rc.bottom - rc.top,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                return Err("Win32 CreateWindowExW failed".into());
            }
            ShowWindow(hwnd, SW_SHOW);

            let mut client = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(hwnd, &mut client);
            let screen_w = GetSystemMetrics(SM_CXSCREEN).max(800) as u32;
            let screen_h = GetSystemMetrics(SM_CYSCREEN).max(600) as u32;

            Ok(Self {
                hwnd,
                width: (client.right - client.left).max(1) as u32,
                height: (client.bottom - client.top).max(1) as u32,
                screen_w,
                screen_h,
            })
        }
    }

    pub fn present(&mut self, canvas: &mut Canvas) -> Result<(), String> {
        let w = canvas.width() as i32;
        let h = canvas.height() as i32;
        let bytes = canvas.as_bgra_bytes();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [unsafe { std::mem::zeroed() }],
        };
        unsafe {
            let hdc = GetDC(self.hwnd);
            if !hdc.is_null() {
                StretchDIBits(
                    hdc,
                    0,
                    0,
                    w,
                    h,
                    0,
                    0,
                    w,
                    h,
                    bytes.as_ptr() as *const _,
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                ReleaseDC(self.hwnd, hdc);
            }
        }
        Ok(())
    }

    pub fn poll_events(&mut self) -> Vec<WindowEvent> {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let events = PENDING_EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for ev in &events {
            if let WindowEvent::Resize(w, h) = ev {
                self.width = *w;
                self.height = *h;
            }
        }
        events
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn screen_size(&self) -> (u32, u32) {
        (self.screen_w, self.screen_h)
    }

    pub fn set_visible(&mut self, visible: bool) {
        unsafe {
            ShowWindow(self.hwnd, if visible { SW_SHOW } else { SW_HIDE });
        }
    }
}
