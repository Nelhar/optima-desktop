//! Regression cases preserved from the immutable 03 host. Tests do not invoke
//! product commands directly: controls and the local thread queue deliver them.
use super::checks::{click, send, start};
use super::*;
use Role::*;
use std::{cell::Cell, rc::Rc};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, GetProcessHandleCount,
};

fn key(app: &Host, key: VIRTUAL_KEY, message: u32, repeat: bool) {
    let mut m = MSG::default();
    // Restrict both ends of this private queue operation to our focused child.
    unsafe {
        let c = GetFocus();
        assert!(alive(c) && ROLES.iter().any(|&r| IsChild(app.root(r), c).as_bool()));
        PostMessageW(
            Some(c),
            message,
            WPARAM(key.0 as usize),
            LPARAM(if repeat { 0x40000001 } else { 1 }),
        )
        .unwrap();
        assert!(PeekMessageW(&mut m, Some(c), message, message, PM_REMOVE).as_bool());
        assert_eq!((m.hwnd, m.wParam), (c, WPARAM(key.0 as usize)));
    }
    app.dispatch(&m);
}
fn press(app: &Host, k: VIRTUAL_KEY) {
    key(app, k, WM_KEYDOWN, false);
    key(app, k, WM_KEYUP, false);
}
fn choose(h: HWND, id: i32, n: u8) {
    let c = child(h, id);
    assert_eq!(send(c, CB_SETCURSEL, n as usize, 0), n as isize);
    send(
        h,
        WM_COMMAND,
        id as usize | ((CBN_SELCHANGE as usize) << 16),
        c.0 as isize,
    );
    assert_eq!(send(c, CB_GETCURSEL, 0, 0), n as isize);
}
fn open_desk() -> Rc<Host> {
    let a = start();
    click(a.root(Receipt), 113);
    assert_eq!(a.active(), Some(Desk));
    a
}
#[test]
fn queued_space_cancel_and_shortcut_identity() {
    paint::TEST_HC.set(Some(false));
    let a = open_desk();
    let h = a.root(Desk);
    let writes = Rc::new(Cell::new(0));
    let calls = writes.clone();
    a.writer.replace(Some(Box::new(move |_| {
        calls.set(calls.get() + 1);
        true
    })));
    let (r, b) = (child(h, 201), child(h, 202));
    let count = a.activations.get();
    assert_eq!(unsafe { GetFocus() }, r);
    key(&a, VK_SPACE, WM_KEYDOWN, false);
    press(&a, VK_TAB);
    key(&a, VK_SPACE, WM_KEYUP, false);
    assert_eq!(unsafe { GetFocus() }, b);
    assert_eq!(a.activations.get(), count);
    a.shifted.set(true);
    press(&a, VK_TAB);
    a.shifted.set(false);
    assert_eq!(unsafe { GetFocus() }, r);
    click(h, 203);
    assert!(focus(r));
    a.control.set(true);
    key(&a, VK_SPACE, WM_KEYDOWN, false);
    press(&a, VK_DOWN);
    key(&a, VK_SPACE, WM_KEYUP, false);
    assert_eq!(a.activations.get(), count, "reordering opened a document");
    assert_eq!(unsafe { GetFocus() }, r);
    assert!(child_box(h, b).bottom <= child_box(h, r).top);
    a.control.set(false);
    click(h, 208);
    let apply = child(h, 209);
    assert!(focus(apply));
    key(&a, VK_SPACE, WM_KEYDOWN, false);
    send(h, WM_CANCELMODE, 0, 0);
    key(&a, VK_SPACE, WM_KEYUP, false);
    assert_eq!(writes.get(), 0, "cancelled Apply wrote settings");
    assert!(shown(apply) && unsafe { GetFocus() } == apply);
    assert_eq!(send(child(h, 208), BM_GETCHECK, 0, 0), 1);
    press(&a, VK_SPACE);
    assert_eq!(writes.get(), 1);
    assert!(a.desk.saved().book_first);
    assert!(focus(r));
    a.menu_choice.set(Some(1));
    a.shifted.set(true);
    press(&a, VK_F10);
    a.shifted.set(false);
    assert_eq!(
        (a.desk.saved().receipt_mode, a.desk.saved().book_mode),
        (1, 0)
    );
    raster::check_original_receipt(h);
    assert_eq!(writes.get(), 2);
    click(h, 204);
    assert_eq!(a.desk.saved().receipt_mode, 0);
    assert!(focus(r));
    press(&a, VK_RETURN);
    assert_eq!(a.active(), Some(Receipt));
    assert_eq!(a.activations.get(), count + 1);
    a.shutdown();
}
#[test]
fn book_input_boundary() {
    use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
    let a = open_desk();
    click(a.root(Desk), 202);
    let h = a.root(Book);
    let e = child(h, 105);
    let replace = |s: &str| {
        let text: Vec<_> = s.encode_utf16().chain([0]).collect();
        send(e, EM_SETSEL, 0, -1);
        send(e, EM_REPLACESEL, 1, text.as_ptr() as isize);
    };
    click(h, 107);
    assert!(focus(e));
    docs::READS.set(0);
    let entry = a.entry(Book).unwrap();
    let doc = entry.doc.as_ref().unwrap();
    let check = child(h, 108);
    let enabled = || unsafe { IsWindowEnabled(check) }.as_bool();
    let report = || get_text(child(h, 109));
    for (size, tag) in [(15999, 'A'), (16000, 'B'), (16001, 'C')] {
        if size == 15999 {
            replace(&"x".repeat(15998));
        }
        docs::NOTICE.with_borrow_mut(Vec::clear);
        send(e, WM_CHAR, tag as usize, 1);
        let text = get_text(e);
        let events = docs::NOTICE.take();
        assert_eq!(text.len(), size.min(16000));
        assert_eq!(text.ends_with(tag), size <= 16000);
        assert_eq!(events.contains(&EN_MAXTEXT), size > 16000);
        if size <= 16000 {
            assert!(enabled());
        } else {
            assert!(
                report().contains("16 000") && !enabled(),
                "missing truncation warning: {}",
                report()
            );
        }
    }
    click(h, 107);
    click(h, 107);
    assert!(!enabled() && report().contains("16 000"));
    let prefix = format!("{}\r\n🦀", "y".repeat(15_996));
    assert_eq!(prefix.encode_utf16().count(), 16_000);
    for (n, tag) in [(0, ""), (1, "Z")] {
        docs::NOTICE.with_borrow_mut(Vec::clear);
        replace(&format!("{prefix}{tag}"));
        let text = get_text(e);
        let events = docs::NOTICE.take();
        assert_eq!(events.contains(&EN_MAXTEXT), n == 1);
        assert!(text == prefix);
        assert!(report().contains("16 000"));
        assert_eq!(enabled(), n == 0, "truncated replacement confirmed itself");
    }
    let correct = || {
        replace("один\r\n\u{202f}\r\nконец 🦀");
        assert!(enabled() && get_text(check).contains("исправлен"));
        click(h, 108);
        assert!(!shown(child(h, 111)) && doc.timer_id() == 0);
        click(h, 108);
        assert!(shown(child(h, 111)));
    };
    correct();
    assert_eq!(docs::READS.get(), 0);
    let old_allow = child(h, 111);
    let signal = |code: u32| send(h, WM_COMMAND, 105 | (code as usize) << 16, e.0 as isize);
    signal(EN_ERRSPACE);
    assert!(!enabled() && !shown(old_allow) && report().contains("памяти"));
    send(old_allow, BM_CLICK, 0, 0);
    correct();
    docs::NOTICE.with_borrow_mut(Vec::clear);
    docs::FAIL_REPLACE.set(true);
    replace("незавершённая правка");
    let notices = docs::NOTICE.take();
    let fault = notices.iter().position(|&n| n == EN_ERRSPACE).unwrap();
    assert!(notices[fault + 1..].contains(&EN_CHANGE));
    assert!(!enabled(), "same EDIT confirmed after EN_ERRSPACE");
    assert!(report().contains("памяти") && !shown(child(h, 111)));
    assert_eq!(doc.timer_id(), 0);
    assert_eq!(docs::READS.get(), 0);
    correct();
    assert_eq!(docs::READS.get(), 0);
    click(h, 111);
    let stale = doc.timer_id();
    assert_ne!(stale, 0);
    signal(EN_MAXTEXT);
    assert_eq!(doc.timer_id(), 0);
    signal(EN_CHANGE);
    assert!(report().contains("16 000"));
    assert!(!enabled(), "late EN_CHANGE accepted without a new edit");
    send(check, BM_CLICK, 0, 0);
    assert!(report().contains("16 000"));
    correct();
    assert_eq!(docs::READS.get(), 1);
    click(h, 111);
    let current = doc.timer_id();
    assert_ne!(current, 0);
    assert_ne!(current, stale);
    send(h, WM_TIMER, stale, 0);
    assert_eq!(doc.timer_id(), current);
    send(h, WM_TIMER, current, 0);
    assert!(report().contains("Пустой критерий: строка 2"));
    assert_eq!(docs::READS.get(), 2);
    a.shutdown();
}

#[test]
fn consent_space_requires_matching_release() {
    let a = open_desk();
    click(a.root(Desk), 202);
    let h = a.root(Book);
    let entry = a.entry(Book).unwrap();
    let d = entry.doc.as_ref().unwrap();
    click(h, 107);
    click(h, 108);
    let allow = child(h, 111);
    assert!(focus(allow));
    docs::READS.set(0);
    key(&a, VK_SPACE, WM_KEYDOWN, false);
    assert_eq!((d.timer_id(), docs::READS.get()), (0, 0));
    press(&a, VK_TAB);
    assert_ne!(unsafe { GetFocus() }, allow);
    key(&a, VK_SPACE, WM_KEYUP, false);
    assert_eq!((d.timer_id(), docs::READS.get()), (0, 0));
    assert!(focus(allow));
    key(&a, VK_SPACE, WM_KEYDOWN, false);
    key(&a, VK_SPACE, WM_KEYDOWN, true);
    assert_eq!((d.timer_id(), docs::READS.get()), (0, 0));
    key(&a, VK_SPACE, WM_KEYUP, false);
    let id = d.timer_id();
    assert_ne!(id, 0);
    key(&a, VK_SPACE, WM_KEYUP, false);
    assert_eq!((d.timer_id(), docs::READS.get()), (id, 1));
    a.shutdown();
}

#[test]
fn deliberate_consent_and_revocation_on_press() {
    let a = open_desk();
    click(a.root(Desk), 202);
    let h = a.root(Book);
    let book = a.entry(Book).unwrap();
    let doc = book.doc.as_ref().unwrap();
    let edit = child(h, 105);
    let original = get_text(edit);
    click(h, 107);
    assert!(focus(child(h, 108)));
    key(&a, VK_RETURN, WM_KEYDOWN, false);
    assert_eq!(unsafe { GetFocus() }, child(h, 110));
    assert!(focus(child(h, 111)));
    key(&a, VK_RETURN, WM_KEYDOWN, true);
    assert_eq!(doc.timer_id(), 0);
    key(&a, VK_RETURN, WM_KEYUP, false);
    press(&a, VK_ESCAPE);
    assert_eq!(doc.timer_id(), 0);
    for id in [112, 107] {
        click(h, 108);
        click(h, 111);
        let job = doc.timer_id();
        assert_ne!(job, 0);
        assert!(focus(child(h, id)));
        key(&a, VK_SPACE, WM_KEYDOWN, false);
        assert_eq!(
            doc.timer_id(),
            0,
            "Space held across timer permitted a result"
        );
        let status = get_text(child(h, 109));
        send(h, WM_TIMER, job, 0);
        key(&a, VK_SPACE, WM_KEYUP, false);
        assert_eq!(get_text(child(h, 109)), status);
        assert_eq!(get_text(edit), original);
    }
    a.shutdown();
}
thread_local! {
    static ORIGINAL:Cell<WNDPROC>=const{Cell::new(None)};
    static REFUSALS:Cell<u32>=const{Cell::new(0)};
}
// Change the actual WINDOWPOS, not SetWindowPos's success code. Only attached
// synchronously to a hidden HWND belonging to this test thread.
unsafe extern "system" fn narrower(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING && l.0 != 0 && REFUSALS.get() > 0 {
        let pos = unsafe { &mut *(l.0 as *mut WINDOWPOS) };
        if !pos.flags.contains(SWP_NOSIZE) && pos.cx > 1 {
            pos.cx -= 1;
            REFUSALS.set(REFUSALS.get() - 1);
        }
    }
    unsafe { CallWindowProcW(ORIGINAL.get(), h, msg, w, l) }
}
pub(super) fn refuse(h: HWND, n: u32, action: impl FnOnce()) {
    assert!(refused_count(h, n, action) > 0);
}
pub(super) fn refused_count(h: HWND, n: u32, action: impl FnOnce()) -> u32 {
    assert!(alive(h) && ORIGINAL.get().is_none());
    let proc = narrower as *const () as isize;
    let old = unsafe { SetWindowLongPtrW(h, GWLP_WNDPROC, proc) };
    assert_ne!(old, 0);
    // Nonzero previous value from GWLP_WNDPROC, passed only to CallWindowProcW.
    ORIGINAL.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
    REFUSALS.set(n);
    action();
    assert_eq!(unsafe { SetWindowLongPtrW(h, GWLP_WNDPROC, old) }, proc);
    ORIGINAL.set(None);
    n - REFUSALS.get()
}
#[test]
fn compensate_partial_placement_and_retry_close() {
    let a = start();
    let (r, b) = (a.root(Receipt), a.root(Book));
    let frames = || [frame(r), frame(b)];
    let original = frames();
    refuse(b, 1, || click(r, 100));
    assert!(!a.paired());
    assert_eq!(frames(), original);
    refuse(b, 10, || {
        click(r, 100);
        assert!(a.paired());
        assert_ne!(frames()[1], original[1]);
        send(r, WM_CLOSE, 0, 0);
        assert!(a.paired() && alive(r));
    });
    click(r, 101);
    assert!(!a.paired());
    assert_eq!(frames(), original);
    assert_eq!(unsafe { GetFocus() }, child(r, 100));
    a.entry(Book).unwrap().minimized.set(true);
    click(r, 100);
    assert!(a.paired());
    assert!(!a.entry(Book).unwrap().minimized.get());
    click(r, 101);
    assert!(a.entry(Book).unwrap().minimized.get());
    a.shutdown();
}
#[test]
fn failed_dpi_recovers_on_real_resize() {
    let a = open_desk();
    let h = a.root(Desk);
    let mut rect = frame(h).unwrap();
    rect.right += 48;
    let dpi = a.entry(Desk).unwrap().dpi.get() as usize;
    let notify = || {
        send(
            h,
            WM_DPICHANGED,
            dpi | (dpi << 16),
            (&rect as *const RECT) as isize,
        )
    };
    refuse(h, 10, || {
        notify();
    });
    assert_ne!(frame(h), Some(rect));
    click(h, 203);
    let can_apply = || unsafe { IsWindowEnabled(child(h, 209)) }.as_bool();
    assert!(!can_apply());
    assert!(get_text(child(h, 213)).contains("Не удалось"));
    assert!(move_to(h, rect));
    assert_eq!(frame(h), Some(rect));
    assert!(can_apply(), "resize did not recover");
    a.shutdown();
}
#[test]
fn child_refusal_preserves_draft_and_undo() {
    let a = open_desk();
    let h = a.root(Desk);
    let r = child(h, 201);
    let defaults = a.desk.saved();
    click(h, 203);
    choose(h, 206, 0);
    click(h, 209);
    let saved = a.desk.saved();
    assert_ne!(saved, defaults);
    click(h, 203);
    choose(h, 206, 1);
    refuse(r, 12, || click(h, 209));
    assert!(shown(child(h, 210)));
    assert_eq!(send(child(h, 206), CB_GETCURSEL, 0, 0), 1);
    assert_eq!(a.desk.saved(), saved);
    let can_apply = || unsafe { IsWindowEnabled(child(h, 209)) }.as_bool();
    let status = || get_text(child(h, 213));
    assert!(!can_apply());
    assert!(
        status().contains("размер окна"),
        "disabled Apply: {}",
        status()
    );
    let mut rect = frame(h).unwrap();
    rect.right += 32;
    assert!(move_to(h, rect) && can_apply());
    // position() retries a single WM_WINDOWPOSCHANGING fault internally.
    // Fail both calls in the publish pass, not the subsequent preview.
    refuse(r, 2, || click(h, 209));
    assert!(
        can_apply() && shown(child(h, 210)),
        "retry unavailable: {}",
        status()
    );
    assert!(status().contains("Повторите"));
    assert_eq!(a.desk.saved(), saved);
    press(&a, VK_ESCAPE);
    refuse(r, 12, || click(h, 204));
    assert_eq!(a.desk.saved(), saved);
    click(h, 204);
    assert_eq!(a.desk.saved(), defaults);
    a.shutdown();
}
fn at(x: i32, y: i32) -> isize {
    (x as u16 as isize) | ((y as u16 as isize) << 16)
}
#[test]
fn drag_and_reopen_no_capture_or_resource_growth() {
    let a = open_desk();
    let h = a.root(Desk);
    click(h, 203);
    let (r, b) = (child(h, 201), child(h, 202));
    let rb = child_box(h, b);
    let drop = at(rb.left + 9, rb.top + 9);
    let before = a.activations.get();
    for cancel in 0..4 {
        send(r, WM_LBUTTONDOWN, 1, at(9, 9));
        assert_eq!(unsafe { GetCapture() }, h);
        send(h, WM_MOUSEMOVE, 1, drop);
        if cancel == 0 {
            press(&a, VK_ESCAPE);
        }
        if cancel == 1 {
            unsafe { ReleaseCapture() }.unwrap();
        }
        send(
            h,
            WM_LBUTTONUP,
            0,
            if cancel == 2 { at(-20, -20) } else { drop },
        );
        assert_ne!(unsafe { GetCapture() }, h);
        assert_eq!(a.activations.get(), before);
        assert_eq!(child_box(h, r).top > child_box(h, b).top, cancel == 3);
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(h, &mut client) }.unwrap();
    let grip = layout::plan(client, 96, Default::default(), true).grips[1];
    for (y, n) in [(client.bottom - 5, 3), (5, 0)] {
        send(h, WM_LBUTTONDOWN, 1, at(grip.left + 5, grip.top + 5));
        assert_eq!(unsafe { GetCapture() }, h);
        send(h, WM_LBUTTONUP, 0, at(client.right / 2, y));
        assert_eq!(send(child(h, 206), CB_GETCURSEL, 0, 0), n);
    }
    click(h, 209);
    let saved = a.desk.saved();
    assert!(saved.book_first);
    send(h, WM_CLOSE, 0, 0);
    let cycle = || {
        click(a.root(Receipt), 113);
        let h = a.root(Desk);
        assert_eq!(saved, a.desk.saved());
        click(h, 203);
        send(child(h, 201), WM_LBUTTONDOWN, 1, at(9, 9));
        assert_eq!(unsafe { GetCapture() }, h);
        send(h, WM_CLOSE, 0, 0);
        assert!(!alive(h));
        assert_eq!(unsafe { GetCapture() }, HWND::default());
    };
    for _ in 0..4 {
        cycle();
    }
    let start = resources();
    assert!(start.0 > 0 && start.1 > 0 && start.2 > 0);
    for _ in 0..32 {
        cycle();
    }
    assert_eq!(resources(), start, "GDI/USER/handles grew");
    click(a.root(Receipt), 113);
    click(a.root(Desk), 204);
    assert_eq!(a.desk.saved(), Default::default());
    a.shutdown();
}
fn resources() -> (u32, u32, u32) {
    unsafe {
        assert!(GdiFlush().as_bool());
        let p = GetCurrentProcess();
        let mut handles = 0;
        GetProcessHandleCount(p, &mut handles).unwrap();
        (
            GetGuiResources(p, GR_GDIOBJECTS),
            GetGuiResources(p, GR_USEROBJECTS),
            handles,
        )
    }
}
fn inside(r: RECT, b: RECT) -> bool {
    r.left >= b.left
        && r.top >= b.top
        && r.right <= b.right
        && r.bottom <= b.bottom
        && r.right > r.left
        && r.bottom > r.top
}
fn disjoint(a: RECT, b: RECT) -> bool {
    a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
}
#[test]
fn real_hwnd_matrix_192_and_glyphs() {
    matrix(
        false,
        &[(0, 0, 400, 320), (0, 0, 1366, 768), (-1250, 73, 840, 562)],
    );
}
#[test]
fn glass_matrix_and_resources() {
    matrix(true, &[(0, 0, 400, 320), (0, 0, 900, 560)]);
}
fn notice_text_fits(h: HWND, id: i32, dpi: u32) {
    let c = child(h, id);
    let bounds = child_box(h, c);
    let mut text = if id == 229 {
        let len = send(c, LB_GETTEXTLEN, 0, 0);
        assert!((1..=128).contains(&len));
        let mut line = vec![0u16; len as usize + 1];
        assert_eq!(send(c, LB_GETTEXT, 0, line.as_mut_ptr() as isize), len);
        line.pop();
        line
    } else {
        get_text(c).encode_utf16().collect()
    };
    let margin = px(
        match id {
            213 => 0,
            229 => 22,
            230 => 20,
            _ => 6,
        },
        dpi,
    );
    let mut rect = RECT::default();
    let font = send(c, WM_GETFONT, 0, 0);
    assert_ne!(font, 0);
    // Measure the actual native label and font, leaving room for borders and glyphs.
    unsafe {
        let dc = CreateCompatibleDC(None);
        assert!(!dc.is_invalid());
        let prior = SelectObject(dc, HGDIOBJ(font as *mut _));
        DrawTextW(dc, &mut text, &mut rect, DT_CALCRECT | DT_NOPREFIX);
        SelectObject(dc, prior);
        let _ = DeleteDC(dc);
    }
    assert!(
        rect.right > 0
            && rect.right + margin <= bounds.right - bounds.left
            && rect.bottom <= bounds.bottom - bounds.top,
        "notice clipped {id} dpi={dpi} {rect:?} margin={margin} {bounds:?}"
    );
}
fn matrix(glass: bool, sizes: &[(i32, i32, i32, i32)]) {
    paint::TEST_HC.set(Some(false));
    let a = start();
    a.desk.glass_requested.set(glass);
    click(a.root(Receipt), 113);
    assert_eq!(a.active(), Some(Desk));
    let h = a.root(Desk);
    click(h, 203);
    click(h, 208);
    let mut client = RECT::default();
    unsafe { GetClientRect(h, &mut client) }.unwrap();
    let f = frame(h).unwrap();
    let (dw, dh) = (
        f.right - f.left - client.right,
        f.bottom - f.top - client.bottom,
    );
    let mut n = 0;
    for dpi in [96, 120, 144, 192] {
        for &(x, y, w, height) in sizes {
            let (cx, cy) = (px(w, dpi), px(height, dpi));
            let goal = RECT {
                left: x,
                top: y,
                right: x + cx + dw,
                bottom: y + cy + dh,
            };
            // Injected DPI does not rescale the real nonclient area. First test
            // a legal outer suggestion, then the exact client size as in 03.
            let mut min = RECT {
                right: px(400, dpi),
                bottom: px(320, dpi),
                ..Default::default()
            };
            unsafe {
                AdjustWindowRectExForDpi(
                    &mut min,
                    WS_OVERLAPPEDWINDOW,
                    false,
                    WINDOW_EX_STYLE::default(),
                    dpi,
                )
            }
            .unwrap();
            let (mx, my) = (min.right - min.left, min.bottom - min.top);
            let suggestion = RECT {
                left: x,
                top: y,
                right: x
                    + (cx + dw)
                        .max(mx)
                        .min(unsafe { GetSystemMetrics(SM_CXMAXTRACK) }),
                bottom: y
                    + (cy + dh)
                        .max(my)
                        .min(unsafe { GetSystemMetrics(SM_CYMAXTRACK) }),
            };
            send(
                h,
                WM_DPICHANGED,
                (dpi | (dpi << 16)) as usize,
                (&suggestion as *const RECT) as isize,
            );
            assert_eq!(frame(h), Some(suggestion), "suggested DPI frame lost");
            let mut limits = MINMAXINFO::default();
            send(
                h,
                WM_GETMINMAXINFO,
                0,
                (&mut limits as *mut MINMAXINFO) as isize,
            );
            assert_eq!((limits.ptMinTrackSize.x, limits.ptMinTrackSize.y), (mx, my));
            unsafe {
                SetWindowPos(
                    h,
                    None,
                    x,
                    y,
                    cx + dw,
                    cy + dh,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING,
                )
            }
            .unwrap();
            assert_eq!(frame(h), Some(goal));
            unsafe { GetClientRect(h, &mut client) }.unwrap();
            assert_eq!((client.right, client.bottom), (cx, cy));
            for system in 0..4 {
                choose(h, 205, system);
                for islands in 0..4 {
                    choose(h, 206, islands);
                    let view = crate::model::Settings {
                        system,
                        islands,
                        captions: true,
                        ..Default::default()
                    };
                    let plan = layout::plan(client, dpi, view, true);
                    let mut boxes = Vec::new();
                    assert!(
                        unsafe { IsWindowEnabled(child(h, 209)) }.as_bool(),
                        "{system}/{islands} dpi={dpi}"
                    );
                    for id in 201..=217 {
                        let c = child(h, id);
                        assert!(shown(c), "missing {id}");
                        let r = child_box(h, c);
                        let band = match id {
                            201 | 202 | 214 | 215 => plan.islands,
                            203 | 204 => plan.system,
                            _ => plan.work,
                        };
                        assert!(inside(r, band), "id={id} {r:?} outside {band:?}");
                        let p = if id <= 215 {
                            plan.cells[(id - 201) as usize]
                        } else {
                            plan.extra[(id - 216) as usize]
                        };
                        if matches!(id, 205 | 206) {
                            assert_eq!((r.left, r.top, r.right), (p.left, p.top, p.right));
                        } else {
                            assert_eq!(r, p);
                        }
                        assert!(
                            boxes.iter().all(|&b| disjoint(b, r)),
                            "overlap {id} {r:?} {boxes:?}"
                        );
                        boxes.push(r);
                    }
                    if glass {
                        verify_scene(&a, client, dpi, &[201, 202, 203, 204]);
                    } else {
                        for id in [201, 202] {
                            raster::check_labelled(h, id, dpi);
                        }
                    }
                    assert!((218..=225).all(|id| !shown(child(h, id))));
                    click(h, 209);
                    assert_eq!(a.desk.saved(), view);
                    let idle = layout::plan(client, dpi, view, false);
                    let mut visible = Vec::new();
                    for id in 213..=225 {
                        let control = child(h, id);
                        if matches!(id, 216 | 217) {
                            assert!(!shown(control));
                            continue;
                        }
                        let bounds = child_box(h, control);
                        let expected = if id <= 215 {
                            idle.cells[(id - 201) as usize]
                        } else {
                            idle.extra[(id - 216) as usize]
                        };
                        assert!(
                            shown(control)
                                && inside(
                                    bounds,
                                    if matches!(id, 214 | 215) {
                                        idle.islands
                                    } else {
                                        idle.work
                                    }
                                ),
                            "workspace {id} {bounds:?}"
                        );
                        assert_eq!(bounds, expected, "workspace {id}");
                        if matches!(id, 213 | 222 | 224 | 225) {
                            let mut text: Vec<u16> = get_text(control).encode_utf16().collect();
                            let mut rect = RECT {
                                right: bounds.right - bounds.left,
                                ..Default::default()
                            };
                            let font = send(control, WM_GETFONT, 0, 0);
                            assert_ne!(font, 0);
                            // Select the actual control font into a private memory DC.
                            let height = unsafe {
                                let dc = CreateCompatibleDC(None);
                                assert!(!dc.is_invalid());
                                let prior = SelectObject(dc, HGDIOBJ(font as *mut _));
                                let n = DrawTextW(
                                    dc,
                                    &mut text,
                                    &mut rect,
                                    DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
                                );
                                SelectObject(dc, prior);
                                let _ = DeleteDC(dc);
                                n
                            };
                            assert!(
                                height > 0
                                    && height <= bounds.bottom - bounds.top
                                    && rect.right <= bounds.right - bounds.left,
                                "clipped cue: {id} dpi={dpi}, {height}, {bounds:?}"
                            );
                        }
                        assert!(
                            visible.iter().all(|&b| disjoint(b, bounds)),
                            "workspace overlap {id}"
                        );
                        visible.push(bounds);
                    }
                    if glass {
                        verify_scene(&a, client, dpi, &[201, 202, 203, 204, 218, 219, 220, 221]);
                    }
                    click(h, 225);
                    let mut search_boxes = Vec::new();
                    for id in [213, 225, 226, 227] {
                        let c = child(h, id);
                        let b = child_box(h, c);
                        assert!(
                            shown(c)
                                && b.left >= idle.work.left
                                && b.top >= idle.work.top
                                && b.right <= idle.work.right
                                && b.bottom <= idle.work.bottom
                                && b.right > b.left
                                && b.bottom > b.top,
                            "search {id} dpi={dpi}: {b:?}"
                        );
                        assert!(search_boxes.iter().all(|&other| disjoint(other, b)));
                        search_boxes.push(b);
                    }
                    assert!((218..=224).all(|id| !shown(child(h, id))));
                    if system == 0 && islands == 0 {
                        let input = child(h, 226);
                        let bounds = child_box(h, input);
                        let empty = raster::capture(&a, Desk);
                        send(input, WM_CHAR, 'К' as usize, 1);
                        assert_eq!(get_text(input), "К");
                        let typed = raster::capture(&a, Desk);
                        assert!(
                            (bounds.top..bounds.bottom).any(|y| {
                                let row = (y * client.right + bounds.left) as usize * 4;
                                let end = row + (bounds.right - bounds.left) as usize * 4;
                                empty[row..end] != typed[row..end]
                            }),
                            "search text absent from frame, dpi={dpi}"
                        );
                        raster::verify_backend(&a, glass);
                    }
                    click(h, 225);
                    assert!(!shown(child(h, 226)) && !shown(child(h, 227)));
                    let bell = child_box(h, child(h, 228));
                    notice_text_fits(h, 228, dpi);
                    assert!(
                        bell.left >= idle.system.left
                            && bell.top >= idle.system.top
                            && bell.right <= idle.system.right
                            && bell.bottom <= idle.system.bottom
                            && disjoint(bell, idle.grips[0])
                            && [203, 204]
                                .iter()
                                .all(|&id| disjoint(bell, child_box(h, child(h, id)))),
                        "notification button overlaps system controls"
                    );
                    click(h, 228);
                    let mut center = Vec::new();
                    for id in [213, 229, 230, 231, 232, 233] {
                        notice_text_fits(h, id, dpi);
                        let c = child(h, id);
                        let b = child_box(h, c);
                        assert!(
                            shown(c)
                                && b.left >= idle.work.left
                                && b.top >= idle.work.top
                                && b.right <= idle.work.right
                                && b.bottom <= idle.work.bottom
                                && b.right > b.left
                                && b.bottom > b.top
                                && center.iter().all(|&other| disjoint(other, b)),
                            "notice layout {id} dpi={dpi}: {b:?}"
                        );
                        center.push(b);
                    }
                    assert!((218..=227).all(|id| !shown(child(h, id))));
                    if system == 0 && islands == 0 {
                        let _ = raster::capture(&a, Desk);
                        raster::verify_backend(&a, glass);
                    }
                    click(h, 230);
                    notice_text_fits(h, 228, dpi);
                    let label = get_text(child(h, 228));
                    assert!(
                        matches!(label.as_str(), "Не беспокоить" | "Тихо" | "✉"),
                        "unrecognizable quiet control"
                    );
                    click(h, 230);
                    click(h, 233);
                    click(h, 204);
                    assert_eq!(a.desk.saved(), Default::default());
                    click(h, 203);
                    click(h, 208);
                    choose(h, 205, system);
                    n += 1;
                }
            }
        }
    }
    assert_eq!(n, if glass { 128 } else { 192 });
    press(&a, VK_ESCAPE);
    assert_eq!(a.desk.saved(), Default::default());
    if glass {
        let cycle = || {
            let _ = raster::capture(&a, Desk);
            raster::verify_backend(&a, true);
        };
        for _ in 0..4 {
            cycle();
        }
        let base = resources();
        assert!(base.0 > 0 && base.1 > 0 && base.2 > 0);
        for _ in 0..32 {
            cycle();
        }
        let end = resources();
        assert!(
            end.0 <= base.0 && end.1 <= base.1 && end.2 <= base.2,
            "glass GDI/USER/handles grew {base:?} -> {end:?}"
        );
    }
    a.shutdown();
}
// Test the first pictogram, not a second rendering of the same ID. Exclude
// the focus ring and the label below (stack) or to the right (inline).
fn verify_glass_glyph(id: i32, dpi: u32, image: &[u8], width: usize) {
    let scale = |dip| px(dip, dpi) as usize;
    let height = image.len() / (width * 4);
    let ink = |x: usize, y: usize| {
        let green = image[(y * width + x) * 4 + 1];
        if id < 203 { green > 150 } else { green < 130 }
    };
    let pad = scale(5);
    let first = (pad..width - pad)
        .find(|&x| (pad..height / 2).any(|y| ink(x, y)))
        .unwrap_or_else(|| panic!("missing glass glyph {id} dpi={dpi}"));
    let stacked = first + scale(12) >= width / 2;
    let rows = pad..if stacked { height / 2 } else { height - pad };
    let cols = first..(first + scale(18)).min(width - pad);
    let occupied = |x| rows.clone().any(|y| ink(x, y));
    let last = cols.clone().rfind(|&x| occupied(x)).unwrap();
    let w = last - first + 1;
    let seam = (first + 1..last).any(|x| !occupied(x));
    let h = rows.filter(|&y| cols.clone().any(|x| ink(x, y))).count();
    let shape = if matches!(id, 201 | 218) {
        h > w && !seam
    } else {
        w > h && seam
    };
    assert!(
        shape && w.min(h) >= scale(10),
        "wrong glass glyph {id} dpi={dpi}: {w}x{h}, seam={seam}, stacked={stacked}"
    );
}
fn verify_scene(a: &Host, client: RECT, dpi: u32, ids: &[i32]) {
    let h = a.root(Desk);
    let image = raster::capture(a, Desk);
    raster::verify_backend(a, true);
    for &id in ids {
        let c = child(h, id);
        assert!(shown(c));
        let b = child_box(h, c);
        assert!(inside(b, client));
        let solo = raster::control_pixels(h, c);
        let row = (b.right - b.left) as usize * 4;
        if matches!(id, 201 | 202 | 218 | 219) {
            verify_glass_glyph(id, dpi, &solo, row / 4);
        }
        if matches!(id, 220 | 221) {
            // Inside the light face only: exclude border, focus and dot/dash.
            let width = row / 4;
            let height = solo.len() / row;
            let ink = solo
                .chunks_exact(row)
                .skip(height / 5)
                .take(height / 2)
                .map(|line| {
                    line.as_chunks::<4>().0[width / 8..width - width / 8]
                        .iter()
                        .filter(|p| p[1] < 140)
                        .count()
                })
                .sum::<usize>();
            assert!(ink > 20, "absent window caption {id}");
        }
        assert!(
            solo.chunks_exact(row).enumerate().all(|(y, part)| {
                let start = ((b.top as usize + y) * client.right as usize + b.left as usize) * 4;
                part == &image[start..start + row]
            }),
            "misplaced glass control {id} {b:?}"
        );
        assert!(
            solo.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| if id < 205 { p[1] > 145 } else { p[1] < 140 })
                .count()
                > 20,
            "blank glass control {id}"
        );
    }
}
