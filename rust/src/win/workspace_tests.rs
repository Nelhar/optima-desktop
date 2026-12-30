//! Workspace regressions driven through the hidden 03 Win32 harness.
use super::Role::{Book, Desk, Receipt};
use super::checks::{click, send, start};
use super::*;
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
};

// The 04 control IDs are part of the UI contract, not imports from the implementation.
const FLAGS: [i32; 2] = [216, 217];
const TILES: [i32; 2] = [218, 219];
const PANEL: [i32; 2] = [220, 221];
const WORKSPACE_TITLE: i32 = 222;
const PANEL_TITLE: i32 = 223;
const INSIDE: isize = 4 | (4 << 16);

fn hidden_root(a: &Host, role: Role) -> HWND {
    let h = a.root(role);
    assert!(alive(h), "missing {role:?} root");
    assert!(!unsafe { IsWindowVisible(h) }.as_bool());
    h
}

fn desk_from(a: &Host, role: Role) -> HWND {
    click(hidden_root(a, role), 113);
    assert_eq!(a.active(), Some(Desk));
    hidden_root(a, Desk)
}

fn with_desk(test: impl FnOnce(&Host, HWND)) {
    let a = start();
    let outcome = catch_unwind(AssertUnwindSafe(|| test(&a, desk_from(&a, Receipt))));
    // RED on 03 must also clean up its own hidden test windows.
    a.shutdown();
    if let Err(panic) = outcome {
        resume_unwind(panic);
    }
}

fn direct(h: HWND, id: i32) -> HWND {
    assert!(alive(h));
    let c = child(h, id);
    assert!(alive(c), "missing direct Desk control {id}");
    assert_eq!(unsafe { GetParent(c) }.expect("parent"), h, "control {id}");
    c
}

fn available(h: HWND, id: i32) -> HWND {
    let c = direct(h, id);
    assert!(
        shown(c) && unsafe { IsWindowEnabled(c) }.as_bool(),
        "unavailable control {id}"
    );
    c
}

fn caption(h: HWND, id: i32, expected: &str) {
    let c = direct(h, id);
    assert!(shown(c), "hidden caption {id}");
    assert_eq!(get_text(c), expected, "caption {id}");
}

fn queue(a: &Host, c: HWND, message: u32, w: usize, l: isize) {
    assert!(alive(c));
    assert!(ROLES.iter().any(|&role| {
        let h = a.root(role);
        alive(h) && (h == c || unsafe { IsChild(h, c) }.as_bool())
    }));
    let mut m = MSG::default();
    // As in parity, post and remove only the event for this test's own HWND.
    unsafe {
        PostMessageW(Some(c), message, WPARAM(w), LPARAM(l)).unwrap();
        assert!(PeekMessageW(&mut m, Some(c), message, message, PM_REMOVE).as_bool());
    }
    assert_eq!(
        (m.hwnd, m.message, m.wParam.0, m.lParam.0),
        (c, message, w, l)
    );
    assert!(alive(c));
    a.dispatch(&m);
}

fn own_focus(a: &Host) -> HWND {
    let c = unsafe { GetFocus() };
    // Do not hand GetFocus's result to any HWND API until it matches an owned handle.
    for role in ROLES {
        let h = a.root(role);
        if !alive(h) {
            continue;
        }
        if h == c {
            return h;
        }
        let ids = if role == Desk { 201..=223 } else { 100..=120 };
        for id in ids {
            let candidate = child(h, id);
            if candidate == c && alive(candidate) {
                return candidate;
            }
        }
    }
    panic!("keyboard target is not an owned control");
}

fn key(a: &Host, k: VIRTUAL_KEY, msg: u32, repeat: bool) {
    let flags = if repeat { 0x40000001 } else { 1 };
    queue(a, own_focus(a), msg, k.0 as usize, flags);
}

fn press(a: &Host, k: VIRTUAL_KEY) {
    key(a, k, WM_KEYDOWN, false);
    key(a, k, WM_KEYUP, false);
}

fn shift_f10(a: &Host) {
    a.shifted.set(true);
    press(a, VK_F10);
    a.shifted.set(false);
}

fn mouse(a: &Host, c: HWND, down: u32, up: u32, mask: usize) {
    queue(a, c, down, mask, INSIDE);
    queue(a, c, up, 0, INSIDE);
}

fn watch_writes(a: &Host, accepted: bool) -> Rc<Cell<usize>> {
    let writes = Rc::new(Cell::new(0));
    let calls = writes.clone();
    a.writer.replace(Some(Box::new(move |_| {
        calls.set(calls.get() + 1);
        accepted
    })));
    writes
}

fn flags(h: HWND) -> [bool; 2] {
    FLAGS.map(|id| {
        let c = available(h, id);
        match send(c, BM_GETCHECK, 0, 0) {
            0 => false,
            1 => true,
            other => panic!("checkbox {id} returned {other}"),
        }
    })
}

fn tiles(h: HWND) -> [bool; 2] {
    TILES.map(|id| shown(child(h, id)))
}

fn show_both_tiles(h: HWND) {
    // The test arranges its precondition without assuming fresh profile defaults.
    click(h, 203);
    for (id, checked) in FLAGS.into_iter().zip(flags(h)) {
        if !checked {
            click(h, id);
        }
    }
    click(h, 209);
    assert_eq!(tiles(h), [true; 2]);
}

#[test]
fn workspace_editor_flags_are_session_only() {
    with_desk(|a, h| {
        let writes = watch_writes(a, false);
        let op03 = a.desk.saved().encode();
        let initial = tiles(h);
        for id in FLAGS {
            assert!(!shown(child(h, id)), "editor checkbox outside editor: {id}");
        }

        click(h, 203);
        caption(h, 216, "Квитанция на столе");
        caption(h, 217, "Книга на столе");
        assert_eq!(flags(h), initial);
        for id in TILES
            .into_iter()
            .chain(PANEL)
            .chain([WORKSPACE_TITLE, PANEL_TITLE])
        {
            assert!(
                !shown(child(h, id)),
                "workspace control inside editor: {id}"
            );
        }
        click(h, 216);
        assert_eq!(flags(h), [!initial[0], initial[1]]);
        assert_eq!(writes.get(), 0, "draft wrote OP03");
        press(a, VK_ESCAPE);
        assert_eq!(tiles(h), initial, "Escape published the draft");
        assert!(!shown(child(h, 216)));

        click(h, 203);
        assert_eq!(flags(h), initial);
        click(h, 216);
        click(h, 217);
        let applied = initial.map(|v| !v);
        assert_eq!(flags(h), applied);
        click(h, 209);
        assert_eq!(tiles(h), applied);
        assert!(!shown(child(h, 217)));
        assert_eq!(a.desk.saved().encode(), op03);
        assert_eq!(writes.get(), 0, "flag-only Apply attempted an OP03 write");

        click(h, 203);
        assert_eq!(flags(h), applied);
        click(h, 216);
        assert_eq!(flags(h), [initial[0], applied[1]]);
        send(h, WM_CLOSE, 0, 0);
        assert!(a.entry(Desk).is_none());
        let h = desk_from(a, Receipt);
        assert_eq!(
            tiles(h),
            applied,
            "closing Desk lost Apply or committed its draft"
        );
        click(h, 204);
        assert_eq!(
            tiles(h),
            initial,
            "flag-only Undo did not restore both flags"
        );
        assert_eq!(a.desk.saved().encode(), op03);
        assert_eq!(
            writes.get(),
            0,
            "flag-only Undo or close attempted an OP03 write"
        );
    });
}

#[test]
fn workspace_editor_island_menu_is_draft() {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        let before = a.desk.saved();
        let next_mode = if before.receipt_mode == 1 { 2 } else { 1 };
        click(h, 203);
        let checked = flags(h);
        let r = available(h, 201);
        available(h, 202);
        assert!(focus(r));
        a.menu_choice.set(Some(next_mode));
        shift_f10(a);
        assert_eq!(
            a.menu_choice.get(),
            None,
            "editor island lost its appearance menu"
        );
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(flags(h), checked);
        assert_eq!(
            a.desk.saved(),
            before,
            "editor context published outside Apply"
        );
        assert_eq!(writes.get(), 0);
        click(h, 209);
        assert_eq!(a.desk.saved().receipt_mode, next_mode);
        assert_eq!(a.desk.saved().book_mode, before.book_mode);
        assert_eq!(tiles(h), checked);
        assert_eq!(writes.get(), 1, "appearance Apply must still write OP03");
    });
}

#[test]
fn workspace_tiles_select_move_and_open() {
    with_desk(|a, h| {
        show_both_tiles(h);
        caption(h, WORKSPACE_TITLE, "Ярлыки рабочего стола");
        for (id, name) in [(218, "Квитанция"), (219, "Книга")] {
            caption(h, id, name);
            let c = available(h, id);
            let style = unsafe { GetWindowLongW(c, GWL_STYLE) } as u32;
            assert_eq!(style & 0x0f, BS_OWNERDRAW as u32);
            assert_ne!(style & BS_NOTIFY as u32, 0);
        }
        let old_book = a.entry(Book).expect("initial Book").epoch;
        send(hidden_root(a, Book), WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        let [r, b] = TILES.map(|id| available(h, id));
        assert!(focus(available(h, 201)));
        let base = a.activations.get();
        mouse(a, r, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(
            unsafe { GetFocus() },
            r,
            "click did not select the receipt tile"
        );
        assert_eq!(a.active(), Some(Desk));
        press(a, VK_RIGHT);
        if unsafe { GetFocus() } == r {
            press(a, VK_DOWN);
        }
        assert_eq!(
            unsafe { GetFocus() },
            b,
            "arrow navigation did not select the book tile"
        );
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.activations.get(), base);
        mouse(a, b, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert!(a.entry(Book).is_none(), "single click reopened Book");
        assert_eq!(a.activations.get(), base);
        mouse(a, b, WM_LBUTTONDBLCLK, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
        assert_ne!(
            a.entry(Book).expect("double-click reopened Book").epoch,
            old_book
        );
        assert_eq!(
            a.activations.get(),
            base + 1,
            "double-click activation count"
        );

        let receipt = a.entry(Receipt).expect("Receipt");
        let h = desk_from(a, Book);
        assert!(focus(available(h, 218)));
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Receipt));
        assert!(a.live(&receipt), "Enter replaced a live Receipt");
    });
}

#[test]
fn workspace_tile_menu_hides_and_keeps_islands() {
    with_desk(|a, h| {
        show_both_tiles(h);
        let writes = watch_writes(a, false);
        let [_, b] = TILES.map(|id| available(h, id));
        let op03 = a.desk.saved().encode();
        let old_book = a.entry(Book).expect("initial Book").epoch;
        send(hidden_root(a, Book), WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());

        assert!(focus(b));
        let base = a.activations.get();
        a.menu_choice.set(None);
        shift_f10(a);
        assert_eq!(tiles(h), [true; 2]);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.activations.get(), base);
        assert!(a.entry(Book).is_none());

        a.menu_choice.set(Some(0));
        mouse(a, b, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_eq!(a.menu_choice.get(), None);
        assert_eq!(a.active(), Some(Book));
        let book = a.entry(Book).expect("menu reopened Book");
        assert_ne!(book.epoch, old_book);

        let h = desk_from(a, Book);
        let b = available(h, 219);
        let r = available(h, 218);
        assert!(focus(b));
        a.menu_choice.set(Some(1));
        shift_f10(a);
        assert_eq!(a.menu_choice.get(), None);
        assert_eq!(tiles(h), [true, false]);
        assert_eq!(a.active(), Some(Desk));
        assert!(a.live(&book), "hiding a tile closed its document");
        available(h, 202);
        assert_eq!(
            unsafe { GetFocus() },
            r,
            "focus must follow the remaining tile"
        );

        assert!(focus(r));
        a.menu_choice.set(Some(1));
        mouse(a, r, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_eq!(a.menu_choice.get(), None);
        assert_eq!(tiles(h), [false; 2]);
        caption(h, WORKSPACE_TITLE, "Нет ярлыков на столе");
        assert_eq!(get_text(child(h, 213)), "");
        assert_eq!(unsafe { GetFocus() }, available(h, 201));
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.desk.saved().encode(), op03);
        assert_eq!(writes.get(), 0, "tile menu attempted an OP03 write");
        assert!(a.live(&book));
        click(h, 202);
        assert_eq!(a.active(), Some(Book));
        assert!(a.live(&book));
    });
}

#[test]
fn closed_receipt_opens_from_tile_with_gesture_cue() {
    with_desk(|a, h| {
        send(a.root(Receipt), WM_CLOSE, 0, 0);
        assert!(!shown(child(h, 220)));
        let tile = available(h, 218);
        let count = a.activations.get();
        caption(h, 213, "Щёлкните дважды или нажмите Enter, чтобы открыть.");
        mouse(a, tile, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert!(a.active() == Some(Desk) && a.entry(Receipt).is_none());
        caption(h, 213, "Щёлкните дважды или нажмите Enter, чтобы открыть.");
        mouse(a, tile, WM_LBUTTONDBLCLK, WM_LBUTTONUP, 1);
        assert_eq!(a.activations.get(), count + 1);
        assert_eq!(a.active(), Some(Receipt));
        assert!(get_text(child(a.root(Receipt), 103)).contains("5 100 ₽"));
        assert_eq!(desk_from(a, Receipt), h);
        caption(h, 213, "Щёлкните дважды или нажмите Enter, чтобы открыть.");
    });
}
#[test]
fn hide_refusal_preserves_selected_tile() {
    with_desk(|a, h| {
        let b = available(h, 219);
        mouse(a, b, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        let before = raster::control_pixels(h, b);
        let writes = watch_writes(a, false);
        a.menu_choice.set(Some(1));
        parity::refuse(child(h, 201), 2, || shift_f10(a));
        assert_eq!(a.menu_choice.get(), None);
        assert_eq!(tiles(h), [true, true]);
        assert_eq!(own_focus(a), b);
        assert!(
            raster::control_pixels(h, b) == before,
            "hide rollback lost selection"
        );
        assert_eq!(writes.get(), 0);
        a.menu_choice.set(Some(1));
        shift_f10(a);
        assert_eq!(tiles(h), [true, false]);
    });
}

#[test]
fn arrows_respect_actual_tile_positions() {
    with_desk(|a, h| {
        let [first, last] = TILES.map(|id| available(h, id));
        let n = a.activations.get();
        for narrow in [false, true] {
            if narrow {
                let mut client = RECT::default();
                let bounds = frame(h).unwrap();
                unsafe {
                    GetClientRect(h, &mut client).unwrap();
                    SetWindowPos(
                        h,
                        None,
                        0,
                        0,
                        400 + bounds.right - bounds.left - client.right,
                        320 + bounds.bottom - bounds.top - client.bottom,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE,
                    )
                    .unwrap();
                }
            }
            let (f, l) = (child_box(h, first), child_box(h, last));
            assert_eq!(f.left == l.left, narrow);
            let (back, next, off1, off2) = if narrow {
                (VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT)
            } else {
                (VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN)
            };
            // Independent oracle: selected face from a click, with focus elsewhere.
            let faces = || TILES.map(|id| raster::control_pixels(h, child(h, id)));
            let selected = [first, last].map(|tile| {
                mouse(a, tile, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
                assert!(focus(available(h, 201)));
                faces()
            });
            assert!(selected[0] != selected[1]);
            mouse(a, first, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
            for (key, expected) in [
                (off1, first),
                (off2, first),
                (back, first),
                (next, last),
                (next, last),
                (off1, last),
                (off2, last),
                (back, first),
            ] {
                press(a, key);
                assert_eq!(
                    own_focus(a),
                    expected,
                    "arrow left axis or wrapped: {key:?} narrow={narrow}"
                );
                assert!(focus(available(h, 201)));
                assert!(
                    faces() == selected[usize::from(expected == last)],
                    "arrow selection mismatch"
                );
                assert!(focus(expected));
            }
            assert_eq!(a.activations.get(), n);
        }
    });
}

#[test]
fn refused_launch_keeps_closed_document_absent() {
    with_desk(|a, h| {
        let old = a.entry(Book).unwrap();
        send(old.h, WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        a.deny_activation.set(true);
        click(h, 202);
        assert_eq!(a.active(), Some(Desk));
        assert!(
            a.entry(Book).is_none() && !shown(child(h, 221)),
            "refused launch created a window"
        );
        assert_eq!(own_focus(a), available(h, 202));
        assert!(get_text(child(h, 213)).contains("Не удалось"));
        a.deny_activation.set(false);
        click(h, 202);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.entry(Book).unwrap().epoch, old.epoch + 2); // Desk was created after the initial Book.
    });
}

#[test]
fn late_launch_failure_discards_only_new_instance() {
    thread_local! { static OLD: Cell<WNDPROC>=const{Cell::new(None)}; static DROPPED:Cell<bool>=const{Cell::new(false)}; }
    unsafe extern "system" fn drop_focus(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let out = unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) };
        if msg == WM_KILLFOCUS && w.0 != 0 && !DROPPED.replace(true) {
            let _ = unsafe { SetFocus(Some(c)) };
        }
        out
    }
    with_desk(|a, h| {
        let receipt = a.entry(Receipt).unwrap();
        send(a.root(Book), WM_CLOSE, 0, 0);
        let c = available(h, 202);
        assert!(focus(c));
        let hook = drop_focus as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, hook) };
        assert_ne!(old, 0);
        OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        click(h, 202);
        assert_eq!(unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, old) }, hook);
        OLD.set(None);
        assert!(DROPPED.replace(false));
        assert!(get_text(child(h, 213)).contains("Не удалось"));
        assert!(
            a.entry(Book).is_none() && !shown(child(h, 221)),
            "late launch left a new window"
        );
        assert!(a.live(&receipt) && a.active() == Some(Desk));
        assert_eq!(own_focus(a), c);
        assert!(!unsafe { IsWindowEnabled(child(receipt.h, 100)) }.as_bool());
        click(h, 202);
        assert_eq!(a.active(), Some(Book));
    });
}

#[test]
fn late_focus_refusal_rolls_back_switch() {
    check_focus_rollback(false, false);
}
#[test]
fn failed_compensation_retries_original_frame() {
    check_focus_rollback(true, false);
}
#[test]
fn paired_close_supersedes_failed_switch() {
    check_focus_rollback(true, true);
}
fn check_focus_rollback(refuse: bool, paired: bool) {
    thread_local! { static OLD: Cell<WNDPROC>=const{Cell::new(None)}; }
    // Drop focus in a nested notification after the editor really received it.
    unsafe extern "system" fn reject(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let out = unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) };
        if msg == WM_SETFOCUS {
            let _ = unsafe { SetFocus(None) };
        }
        out
    }
    with_desk(|a, h| {
        let book = a.entry(Book).unwrap();
        let unpaired = frame(book.h);
        if paired {
            click(h, 201);
            click(a.root(Receipt), 100);
            assert!(a.paired() && frame(book.h) != unpaired);
            assert_eq!(desk_from(a, Receipt), h);
        }
        book.minimized.set(true);
        let edit = child(book.h, 105);
        let hook = reject as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, hook) };
        assert_ne!(old, 0);
        OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        let original = frame(book.h).unwrap();
        if refuse {
            parity::refuse(book.h, 10, || {
                click(h, 221);
                assert_ne!(frame(book.h), Some(original));
                assert!(
                    get_text(child(h, 213)).contains("возврат"),
                    "missing recovery notice"
                );
            });
        } else {
            click(h, 221);
        }
        assert_eq!(unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, old) }, hook);
        OLD.set(None);
        assert!(
            a.active() == Some(Desk) && a.minimized(&book),
            "partial switch after focus refusal"
        );
        assert_eq!(own_focus(a), available(h, 221));
        assert!(get_text(child(h, 213)).contains("Не удалось"));
        if paired {
            parity::refuse(book.h, 10, || {
                send(a.root(Receipt), WM_CLOSE, 0, 0);
                assert!(a.paired() && alive(a.root(Receipt)));
                assert!(get_text(child(book.h, 102)).contains("Повторите"));
            });
            send(a.root(Receipt), WM_CLOSE, 0, 0);
            assert!(!a.paired() && a.entry(Receipt).is_none());
            assert_eq!(frame(book.h), unpaired);
            assert!(focus(available(h, 221)));
        }
        press(a, VK_RETURN);
        if paired {
            assert_eq!(frame(book.h), unpaired, "stale compensation revived pair");
        } else {
            assert_eq!(frame(book.h), Some(original), "retry lost original frame");
        }
        assert_eq!(own_focus(a), edit);
        assert_eq!(a.active(), Some(Book));
    });
}
#[test]
fn workspace_panel_tracks_live_windows() {
    with_desk(|a, h| {
        caption(h, PANEL_TITLE, "Открытые окна");
        caption(h, 220, "Квитанция");
        caption(h, 221, "Книга");
        let book = a.entry(Book).expect("initial Book");
        assert!(a.live(&book));
        // Hidden-mode minimization from 03 parity; never show a top-level window.
        book.minimized.set(true);
        send(book.h, WM_SIZE, SIZE_MINIMIZED as usize, 0);
        assert!(a.minimized(&book));
        available(h, 221);

        a.deny_activation.set(true);
        click(h, 221);
        assert_eq!(a.active(), Some(Desk));
        assert!(a.live(&book));
        assert!(a.minimized(&book), "refused switch restored book");
        assert_eq!(own_focus(a), available(h, 221));
        a.deny_activation.set(false);
        assert!(focus(available(h, 221)));
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Book));
        assert!(a.live(&book) && !a.minimized(&book));

        let h = desk_from(a, Book);
        click(h, 220);
        assert_eq!(a.active(), Some(Receipt));
        let h = desk_from(a, Receipt);
        send(hidden_root(a, Book), WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        let closed_button = child(h, 221);
        assert!(!shown(closed_button), "closed Book still on the panel");
        // If the adapter keeps the button HWND alive but hidden, a late native
        // notification from that button is still not authority to reopen Book.
        if alive(closed_button) {
            assert_eq!(direct(h, 221), closed_button);
            send(
                h,
                WM_COMMAND,
                221 | ((BN_CLICKED as usize) << 16),
                closed_button.0 as isize,
            );
            assert!(a.entry(Book).is_none(), "stale panel click reopened Book");
            assert_eq!(a.active(), Some(Desk));
        }
        caption(h, PANEL_TITLE, "Открытые окна");
        send(hidden_root(a, Receipt), WM_CLOSE, 0, 0);
        assert!(a.entry(Receipt).is_none());
        for id in PANEL {
            assert!(
                !shown(child(h, id)),
                "closed document still on the panel: {id}"
            );
        }
        caption(h, PANEL_TITLE, "Нет открытых окон");
        available(h, 201);
        available(h, 202);
    });
}

#[test]
fn nested_resize_uses_final_client() {
    resize_during(201, WM_WINDOWPOSCHANGING);
}
#[test]
fn status_resize_uses_final_client() {
    resize_during(213, WM_SETTEXT);
}
fn resize_during(id: i32, trigger: u32) {
    thread_local! { static TRIGGER:Cell<u32>=const{Cell::new(0)}; }
    thread_local! { static OLD: Cell<WNDPROC>=const{Cell::new(None)}; static ONCE:Cell<Option<(HWND,RECT)>>=const{Cell::new(None)}; }
    unsafe extern "system" fn resize(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == TRIGGER.get()
            && let Some((h, r)) = ONCE.take()
        {
            move_to(h, r);
        }
        unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) }
    }
    with_desk(|a, h| {
        TRIGGER.set(trigger);
        let c = direct(h, id);
        let hook = resize as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, hook) };
        assert_ne!(old, 0);
        OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        let mut r = frame(h).unwrap();
        r.right -= 490;
        r.bottom -= 225;
        ONCE.set(Some((h, r)));
        send(h, WM_SIZE, 0, 0);
        assert_eq!(unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, old) }, hook);
        OLD.set(None);
        assert_eq!(frame(h), Some(r));
        let mut client = RECT::default();
        unsafe { GetClientRect(h, &mut client).unwrap() };
        let plan = layout::plan(client, 96, a.desk.saved(), false);
        for id in 218..=223 {
            assert_eq!(
                child_box(h, available(h, id)),
                plan.extra[(id - 216) as usize],
                "stale layout after nested resize: {id}, event {trigger}"
            );
        }
    });
}
#[test]
fn stale_permission_cannot_read_new_request() {
    thread_local! { static OLD: Cell<WNDPROC>=const{Cell::new(None)}; static READS:Cell<usize>=const{Cell::new(0)}; }
    unsafe extern "system" fn count(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if matches!(msg, WM_GETTEXT | WM_GETTEXTLENGTH) {
            READS.set(READS.get() + 1);
        }
        unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) }
    }
    with_desk(|a, h| {
        click(h, 202);
        let book = a.entry(Book).unwrap();
        let doc = book.doc.as_ref().unwrap();
        let b = book.h;
        let edit = child(b, 105);
        click(b, 107);
        click(b, 108);
        let allow = available(b, 111);
        let version = doc.review_version();
        unsafe {
            PostMessageW(Some(b), WM_COMMAND, WPARAM(111), LPARAM(allow.0 as isize)).unwrap()
        };
        click(b, 110);
        send(
            edit,
            windows::Win32::UI::Controls::EM_REPLACESEL,
            1,
            w!("Версия B").as_ptr() as isize,
        );
        assert_ne!(version, doc.review_version());
        click(b, 108);
        let report = child(b, 109);
        let pending = get_text(report);
        let mut m = MSG::default();
        assert!(
            unsafe { PeekMessageW(&mut m, Some(b), WM_COMMAND, WM_COMMAND, PM_REMOVE) }.as_bool()
        );
        assert_eq!((m.wParam.0, m.lParam.0), (111, allow.0 as isize));
        let hook = count as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, hook) };
        assert_ne!(old, 0);
        OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        READS.set(0);
        a.dispatch(&m);
        // A nested loop could also directly dispatch a notification held for A.
        send(b, WM_COMMAND, 111, allow.0 as isize);
        let current = child(b, 111);
        if shown(current) {
            assert!(focus(current));
            queue(a, b, WM_COMMAND, 111, current.0 as isize);
            queue(a, current, BM_CLICK, 0, 0);
        }
        let stale = (READS.get(), doc.timer_id(), get_text(report));
        if shown(child(b, 111)) {
            click(b, 111);
        }
        assert_eq!(unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, old) }, hook);
        OLD.set(None);
        assert_eq!(stale, (0, 0, pending), "stale permission read new request");
        assert_eq!(READS.get(), 2, "one length and one text read");
        let timer = doc.timer_id();
        assert_ne!(timer, 0);
        send(b, WM_TIMER, timer, 0);
        let result = get_text(report);
        assert!(result.contains("Результат снимка версии"));
        assert_eq!(doc.timer_id(), 0);
        send(b, WM_TIMER, timer, 0);
        assert_eq!(get_text(report), result);
    });
}
#[test]
fn posted_enter_cannot_select_successor() {
    with_desk(|a, h| {
        let b = available(h, 221);
        assert!(focus(b));
        let old = a.entry(Book).unwrap();
        let mut m = MSG::default();
        unsafe {
            PostMessageW(Some(b), WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(1)).unwrap();
            assert!(PeekMessageW(&mut m, Some(b), WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE).as_bool());
        }
        assert_eq!(m.hwnd, b);
        send(old.h, WM_CLOSE, 0, 0);
        click(h, 202);
        assert_ne!(old.epoch, a.entry(Book).unwrap().epoch);
        let h = desk_from(a, Book);
        assert!(focus(available(h, 221)));
        let base = a.activations.get();
        a.dispatch(&m);
        assert_eq!(a.activations.get(), base, "queued Enter reached successor");
        assert_eq!(a.active(), Some(Desk));
        press(a, VK_RETURN);
        assert_eq!(a.activations.get(), base + 1);
        assert_eq!(a.active(), Some(Book));
    });
}
#[test]
fn posted_panel_click_cannot_select_successor() {
    with_desk(|a, h| {
        let b = available(h, 221);
        let old = a.entry(Book).unwrap();
        unsafe { PostMessageW(Some(b), BM_CLICK, WPARAM(0), LPARAM(0)).unwrap() };
        let mut m = MSG::default();
        assert!(unsafe { PeekMessageW(&mut m, Some(b), BM_CLICK, BM_CLICK, PM_REMOVE) }.as_bool());
        send(old.h, WM_CLOSE, 0, 0);
        click(h, 202);
        assert_ne!(old.epoch, a.entry(Book).unwrap().epoch);
        let h = desk_from(a, Book);
        assert!(focus(available(h, 221)));
        let base = a.activations.get();
        a.dispatch(&m);
        queue(a, available(h, 221), BM_CLICK, 0, 0);
        assert_eq!(
            a.activations.get(),
            base,
            "queued panel click reached successor"
        );
        assert_eq!(a.active(), Some(Desk));
        click(h, 221);
        assert_eq!(a.active(), Some(Book));
    });
}
#[test]
fn workspace_panel_rejects_stale_space() {
    with_desk(|a, h| {
        let old_book = a.entry(Book).expect("initial Book");
        assert!(focus(available(h, 221)));
        let base = a.activations.get();
        key(a, VK_SPACE, WM_KEYDOWN, false);
        assert_eq!(a.active(), Some(Desk), "Space activated on press");
        assert_eq!(a.activations.get(), base);
        send(hidden_root(a, Book), WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        assert!(!shown(child(h, 221)));

        // Recreate with a different gesture while Space is still held. Retarget
        // the repeat/release through the queue, not to the destroyed document.
        click(h, 202);
        let new_book = a.entry(Book).expect("Book reopened via the island");
        assert_ne!(new_book.epoch, old_book.epoch);
        assert!(!a.live(&old_book));
        let h = desk_from(a, Book);
        assert!(focus(available(h, 221)));
        let base = a.activations.get();
        key(a, VK_SPACE, WM_KEYDOWN, true);
        assert_eq!(
            a.active(),
            Some(Desk),
            "old Space repeat addressed the new Book"
        );
        assert_eq!(a.activations.get(), base);
        key(a, VK_SPACE, WM_KEYUP, false);
        assert_eq!(
            a.active(),
            Some(Desk),
            "old Space release addressed the new Book"
        );
        assert_eq!(a.activations.get(), base);
        assert!(a.live(&new_book));

        assert!(focus(available(h, 221)));
        press(a, VK_SPACE);
        assert_eq!(a.active(), Some(Book), "fresh Space did not activate Book");
        assert!(a.live(&new_book));
    });
}
