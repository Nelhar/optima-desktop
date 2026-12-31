//! Win32 adapter. Handles never cross the UI thread. The window procedures do
//! not receive Rust pointers and may re-enter through any synchronous OS call.
#[cfg(test)]
mod checks;
#[cfg(test)]
mod parity;
#[cfg(test)]
mod profile_test;
#[cfg(any(test, feature = "hidden-checks"))]
mod raster;
#[cfg(any(test, feature = "hidden-checks"))]
mod steps;
#[cfg(test)]
mod workspace_tests;
#[cfg(feature = "hidden-checks")]
pub use raster::composition::probe;
#[cfg(feature = "hidden-checks")]
pub use raster::render_frame;
#[cfg(feature = "hidden-checks")]
pub use steps::serve;
mod desk;
mod docs;
mod explorer;
mod glass;
mod host;
mod layout;
mod paint;
mod pair;
pub use host::run;
use host::{Host, desk_event};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Role {
    Receipt,
    Book,
    Desk,
}
const ROLES: [Role; 3] = [Role::Receipt, Role::Book, Role::Desk];
fn px(dip: i32, dpi: u32) -> i32 {
    let n = i64::from(dip) * i64::from(dpi);
    ((n + 48 * n.signum()) / 96) as i32
}
// All HWND arguments in this module originate in this thread's own registry
// or in a synchronous control notification. Null never denotes the desktop.
fn alive(h: HWND) -> bool {
    !h.0.is_null() && unsafe { IsWindow(Some(h)) }.as_bool()
}
fn child(root: HWND, id: i32) -> HWND {
    if !alive(root) {
        return HWND::default();
    }
    unsafe { GetDlgItem(Some(root), id) }.unwrap_or_default()
}
fn shown(c: HWND) -> bool {
    alive(c) && unsafe { GetWindowLongW(c, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0
}
fn focus(c: HWND) -> bool {
    if !shown(c) || !unsafe { IsWindowEnabled(c) }.as_bool() {
        return false;
    }
    unsafe {
        let _ = SetFocus(Some(c));
        GetFocus() == c
    }
}
fn get_text(c: HWND) -> String {
    if !alive(c) {
        return String::new();
    }
    // Buffer is owned by this frame; GetWindowTextW is bounded by the slice.
    unsafe {
        let mut b = vec![0; GetWindowTextLengthW(c).max(0) as usize + 1];
        let n = GetWindowTextW(c, &mut b).max(0) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}
fn set_text(c: HWND, text: &str) {
    if alive(c) {
        let _ = unsafe { SetWindowTextW(c, &HSTRING::from(text)) };
    }
}
fn frame(c: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    if !alive(c) {
        return None;
    }
    unsafe { GetWindowRect(c, &mut r) }.ok()?;
    Some(r)
}
fn child_box(root: HWND, c: HWND) -> RECT {
    let Some(r) = frame(c) else {
        return RECT::default();
    };
    if !alive(root) {
        return RECT::default();
    }
    let mut pts = [
        POINT {
            x: r.left,
            y: r.top,
        },
        POINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    unsafe { MapWindowPoints(None, Some(root), &mut pts) };
    RECT {
        left: pts[0].x,
        top: pts[0].y,
        right: pts[1].x,
        bottom: pts[1].y,
    }
}
fn move_to(h: HWND, r: RECT) -> bool {
    alive(h)
        && unsafe {
            SetWindowPos(
                h,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        }
        .is_ok()
}
fn position(c: HWND, r: RECT) -> bool {
    let Ok(parent) = (unsafe { GetParent(c) }) else {
        return false;
    };
    for _ in 0..2 {
        if move_to(c, r) && child_box(parent, c) == r {
            return true;
        }
    }
    false
}
fn make_child(root: HWND, id: i32, class: &str, text: &str, style: u32, ex_style: u32) -> HWND {
    if !alive(root) {
        return HWND::default();
    }
    // A child HMENU encodes the numeric control ID, never dereferenced.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return HWND::default();
        };
        CreateWindowExW(
            WINDOW_EX_STYLE(ex_style),
            &HSTRING::from(class),
            &HSTRING::from(text),
            WINDOW_STYLE(style) | WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            Some(root),
            Some(HMENU(id as usize as *mut _)),
            Some(HINSTANCE(module.0)),
            None,
        )
        .unwrap_or_default()
    }
}
// A queued Win32 event identifies a control by HWND, not by our logical ID.
// Never rebind the same button to a different consent request or task instance.
// Prepare its replacement while the old HWND is still reserved and hidden.
fn renew_button(root: HWND, id: i32, install: fn(HWND) -> bool) -> Option<HWND> {
    let old = child(root, id);
    if !alive(old) || shown(old) {
        return None;
    }
    let bounds = child_box(root, old);
    let style = unsafe { GetWindowLongW(old, GWL_STYLE) } as u32;
    let next = make_child(root, 0, "BUTTON", &get_text(old), style, 0);
    if !alive(next) {
        return None;
    }
    // Only the two owned UI-thread children are touched. Preserve the old
    // button's place in tab order and borrow its current font from the parent.
    let prepared = unsafe {
        let _ = ShowWindow(next, SW_HIDE);
        let font = SendMessageW(old, WM_GETFONT, None, None);
        apply_font(next, HFONT(font.0 as *mut _));
        install(next)
            && child(root, id) == old
            && SetWindowPos(
                next,
                Some(old),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
            .is_ok()
            && child_box(root, next) == bounds
            && child(root, id) == old
            && !shown(old)
            && {
                SetWindowLongPtrW(next, GWLP_ID, id as isize);
                GetDlgCtrlID(next) == id
            }
            && DestroyWindow(old).is_ok()
    };
    if prepared && child(root, id) == next {
        return Some(next);
    }
    if alive(next) && unsafe { GetParent(next) } == Ok(root) {
        let _ = unsafe { DestroyWindow(next) };
    }
    None
}
fn font(height_dip: i32, weight: i32, dpi: u32) -> HFONT {
    // Caller owns the font until all controls using it are destroyed or rebound.
    unsafe {
        CreateFontW(
            -px(height_dip, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}
fn apply_font(c: HWND, f: HFONT) {
    if alive(c) {
        unsafe { SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1))) };
    }
}
