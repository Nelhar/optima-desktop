//! Workspace regressions driven through the hidden 03 Win32 harness.
use super::Role::{Book, Desk, Receipt};
use super::checks::{click, send, start};
#[path = "mixed_tests.rs"]
mod mixed_tests;
#[path = "notice_tests.rs"]
mod notice_tests;
#[path = "return_tests.rs"]
mod return_tests;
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
    with_desk_rc(|a, h| test(a, h));
}

fn with_desk_rc(test: impl FnOnce(&Rc<Host>, HWND)) {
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
        let ids = if role == Desk { 201..=233 } else { 100..=120 };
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

fn choose_space(a: &Host, h: HWND, choice: u8) {
    a.menu_choice.set(Some(choice));
    mouse(a, available(h, 224), WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
    assert_eq!(a.menu_choice.get(), None);
}

fn type_query(a: &Host, h: HWND, text: &str) {
    let input = available(h, 226);
    for unit in text.encode_utf16() {
        assert_eq!(own_focus(a), input);
        queue(a, input, WM_CHAR, unit as usize, 1);
    }
}

fn result_text(h: HWND, index: usize) -> String {
    let list = available(h, 227);
    list_text(list, index)
}
fn list_text(list: HWND, index: usize) -> String {
    let count = send(list, LB_GETTEXTLEN, index, 0);
    assert!((1..=256).contains(&count));
    let mut buffer = vec![0u16; count as usize + 1];
    assert_eq!(
        send(list, LB_GETTEXT, index, buffer.as_mut_ptr() as isize),
        count
    );
    String::from_utf16(&buffer[..count as usize]).unwrap()
}

#[test]
fn notices_lazy_empty_and_settings() {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        assert!(shown(child(h, 228)), "notification button missing");
        assert!(!alive(child(h, 229)));
        click(h, 228);
        assert_eq!(own_focus(a), available(h, 230));
        assert_eq!(send(child(h, 229), LB_GETCOUNT, 0, 0), 0);
        press(a, VK_ESCAPE);
        assert_eq!(own_focus(a), available(h, 228));
        click(h, 203);
        click(h, 208);
        click(h, 209);
        assert!(
            get_text(available(h, 228)).contains('1'),
            "missing applied notification"
        );
        click(h, 228);
        assert_eq!(own_focus(a), available(h, 229));
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), available(h, 205));
        press(a, VK_ESCAPE);
        assert!(
            get_text(available(h, 228)).contains('0'),
            "notice still unread"
        );
        assert_eq!(writes.get(), 1);
    });
}

#[test]
fn notices_history_quiet_and_removal() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_F3};
    with_desk(|a, h| {
        let epoch = a.entry(Book).unwrap().epoch;
        click(h, 228);
        let quiet = available(h, 230);
        assert!(!unsafe { IsWindowEnabled(child(h, 232)) }.as_bool());
        press(a, VK_SPACE);
        assert_eq!(send(quiet, BM_GETCHECK, 0, 0), 1);
        let muted = get_text(child(h, 228));
        for version in 1..=23 {
            a.desk.notify_review(epoch, version);
        }
        assert_eq!(own_focus(a), quiet);
        assert_eq!(get_text(child(h, 228)), muted, "quiet leaked badge");
        let list = available(h, 229);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 20, "history not bounded");
        click(h, 230);
        assert!(
            get_text(child(h, 228)).contains("20"),
            "lost unread in quiet mode"
        );
        click(h, 233);
        click(h, 228);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        assert!(
            list_text(list, 0).ends_with("23") && list_text(list, 19).ends_with('4'),
            "wrong eviction order"
        );
        press(a, VK_DOWN);
        press(a, VK_DELETE);
        assert_eq!(own_focus(a), list);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
        assert!(list_text(list, 1).ends_with("21"));
        mouse(a, list, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        click(h, 231);
        assert!(list_text(list, 0).ends_with("21"));
        assert!(get_text(child(h, 228)).contains("18"));
        press(a, VK_TAB);
        assert_eq!(own_focus(a), available(h, 231));
        a.shifted.set(true);
        press(a, VK_TAB);
        a.shifted.set(false);
        assert_eq!(own_focus(a), list);
        press(a, VK_F3);
        assert!(!shown(list));
        assert_eq!(own_focus(a), available(h, 226));
        click(h, 228);
        assert!(!shown(child(h, 226)));
        click(h, 232);
        assert_eq!(own_focus(a), quiet);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 0);
        assert!(get_text(child(h, 228)).contains('0'));
        click(h, 203);
        assert!(!shown(list) && shown(child(h, 205)));
    });
}

#[test]
fn notices_cancel_and_refresh_invalidate_click() {
    with_desk(|a, h| {
        let epoch = a.entry(Book).unwrap().epoch;
        a.desk.notify_review(epoch, 1);
        click(h, 228);
        let list = available(h, 229);
        for receiver in [list, h] {
            queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
            send(receiver, WM_CANCELMODE, 0, 0);
            queue(a, list, WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(a.active(), Some(Desk), "cancelled notice click acted");
        }
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        a.desk.notify_review(epoch, 2);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.active(), Some(Desk), "rebound notice click acted");
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
        desk_from(a, Book);
        assert_eq!(own_focus(a), available(h, 228));
        click(h, 228);
        assert_eq!(
            send(list, LB_GETCURSEL, 0, 0),
            1,
            "first unread not selected"
        );
        assert!(!list_text(list, 0).contains('●') && list_text(list, 1).contains('●'));
    });
}

#[test]
fn notices_reject_failed_and_unchanged_settings() {
    use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    with_desk(|a, h| {
        let writes = watch_writes(a, false);
        click(h, 203);
        click(h, 209);
        click(h, 203);
        click(h, 208);
        click(h, 209);
        press(a, VK_ESCAPE);
        click(h, 228);
        assert_eq!(
            send(child(h, 229), LB_GETCOUNT, 0, 0),
            0,
            "phantom settings notice"
        );
        click(h, 203);
        click(h, 216);
        click(h, 209);
        assert_eq!(writes.get(), 1);
        click(h, 228);
        let field = direct(h, 205);
        let _ = unsafe { EnableWindow(field, false) };
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), available(h, 229));
        assert!(get_text(child(h, 228)).contains('1'));
        let _ = unsafe { EnableWindow(field, true) };
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), field);
        assert_eq!(writes.get(), 1);
    });
}

#[test]
fn explorer_search_button_menu() {
    with_desk(|a, h| {
        let button = available(h, 225);
        a.menu_choice.set(Some(1));
        mouse(a, button, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_eq!(a.menu_choice.get(), None, "missing folder menu");
        assert_request(a, 1);
        caption(h, 213, "Загрузки: запрос передан");
        assert_eq!(own_focus(a), button);
        assert!(!shown(child(h, 226)));
    });
}

#[test]
fn explorer_downloads_by_name() {
    with_desk(|a, h| {
        let count = a.activations.get();
        mouse(a, available(h, 225), WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        type_query(a, h, "загрузки");
        let list = available(h, 227);
        assert_eq!(
            send(list, LB_GETCOUNT, 0, 0),
            1,
            "missing Downloads destination"
        );
        assert!(result_text(h, 0).contains("Загрузки"));
        assert_eq!(a.activations.get(), count);
        press(a, VK_ESCAPE);
        assert_eq!(own_focus(a), available(h, 225));
    });
}

// Independent Windows Known Folder IDs: don't derive the oracle from the menu.
const FOLDERS: [(&str, u128); 4] = [
    ("Этот компьютер", 0x0ac0837c_bbf8_452a_850d_79d08e667ca7),
    ("Загрузки", 0x374de290_123f_4565_9164_39c4925e467b),
    ("Документы", 0xfdd39ad0_238f_46af_adb4_6c85480369c7),
    ("Сеть", 0xd20beec4_5ca8_4905_ae3b_bf251ea09b53),
];

fn assert_request(a: &Host, index: usize) {
    assert_eq!(
        a.folders.requests.take(),
        [windows::core::GUID::from_u128(FOLDERS[index].1)],
        "wrong Shell request"
    );
}

#[test]
fn explorer_exact_destinations() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_F3;
    with_desk(|a, h| {
        let count = a.activations.get();
        let button = available(h, 225);
        assert!(focus(button));
        for (i, (name, _)) in FOLDERS.iter().enumerate() {
            a.menu_choice.set(Some(i as u8));
            shift_f10(a);
            assert_request(a, i);
            assert_eq!(own_focus(a), button);
            press(a, VK_F3);
            type_query(a, h, "пРоводник");
            let list = available(h, 227);
            assert_eq!(send(list, LB_GETCOUNT, 0, 0), 4);
            assert_eq!(result_text(h, i), format!("{name} · Проводник"));
            for _ in 0..i {
                press(a, VK_DOWN);
            }
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), i as isize);
            assert!(a.folders.requests.borrow().is_empty());
            key(a, VK_RETURN, WM_KEYDOWN, false);
            key(a, VK_RETURN, WM_KEYDOWN, true);
            key(a, VK_RETURN, WM_KEYUP, false);
            assert_request(a, i);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), i as isize);
            assert_eq!(own_focus(a), available(h, 226));
            press(a, VK_ESCAPE);
            assert_eq!(own_focus(a), button);
        }
        assert_eq!(a.activations.get(), count);
    });
}

#[test]
fn explorer_failure_keeps_context() {
    use super::explorer::Outcome::*;
    use windows::Win32::UI::Controls::{
        EM_GETMODIFY, EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO,
    };
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        let book = a.entry(Book).unwrap();
        let edit = child(book.h, 105);
        let original = get_text(edit);
        send(edit, EM_SETSEL, 0, 0);
        send(edit, EM_REPLACESEL, 1, w!("Правка ").as_ptr() as isize);
        send(edit, EM_SETSEL, 1, 4);
        let selection = send(edit, EM_GETSEL, 0, 0);
        click(h, 225);
        type_query(a, h, "сеть ");
        let input = available(h, 226);
        let list = available(h, 227);
        send(input, EM_SETSEL, 1, 3);
        let caret = send(input, EM_GETSEL, 0, 0);
        for (outcome, text) in [
            (Denied, "Сеть: доступ запрещён"),
            (Unavailable, "Сеть: недоступно"),
            (Unconfirmed, "Сеть: нет подтверждения"),
            (Accepted, "Сеть: запрос передан"),
        ] {
            a.folders.outcome.set(Some(outcome));
            press(a, VK_RETURN);
            assert_request(a, 3);
            caption(h, 213, text);
            assert_eq!(own_focus(a), input);
            assert_eq!(get_text(input), "сеть ");
            assert_eq!(send(input, EM_GETSEL, 0, 0), caret);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
            assert!(a.live(&book) && child(book.h, 105) == edit);
            assert_eq!(get_text(edit), format!("Правка {original}"));
            assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
            assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
        }
        assert_eq!(writes.get(), 0);
        assert_ne!(send(edit, EM_UNDO, 0, 0), 0);
        assert_eq!(get_text(edit), original);
    });
}

#[test]
fn explorer_stale_selection() {
    use windows::Win32::UI::Controls::EM_SETSEL;
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "загрузки");
        let input = available(h, 226);
        let list = available(h, 227);
        a.folders.preparing.set(Some(|a| {
            let input = available(a.root(Desk), 226);
            send(input, EM_SETSEL, 0, -1);
            send(input, WM_CLEAR, 0, 0);
        }));
        press(a, VK_RETURN);
        assert_eq!(get_text(input), "");
        assert!(result_text(h, 0).starts_with("Квитанция"));
        assert!(
            a.folders.requests.borrow().is_empty(),
            "stale folder request"
        );
        type_query(a, h, "загрузки");
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        send(h, WM_LBUTTONUP, 0, INSIDE);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert!(a.folders.requests.borrow().is_empty());
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_request(a, 1);
    });
}

#[test]
fn explorer_focus_loss_cancels_press() {
    with_desk(|a, h| {
        let button = available(h, 225);
        assert!(focus(button));
        a.menu_choice.set(Some(0));
        queue(a, button, WM_RBUTTONDOWN, 2, INSIDE);
        assert!(focus(available(h, 202)));
        queue(a, button, WM_RBUTTONUP, 0, INSIDE);
        assert!(a.folders.requests.borrow().is_empty(), "menu survived blur");
        assert_eq!(a.menu_choice.get(), Some(0));
        mouse(a, button, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_request(a, 0);
    });
}

#[test]
fn explorer_cancel_during_preparation() {
    with_desk(|a, h| {
        let button = available(h, 225);
        a.menu_choice.set(Some(3));
        a.folders.preparing.set(Some(|a| {
            send(a.root(Desk), WM_CANCELMODE, 0, 0);
        }));
        mouse(a, button, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert!(a.folders.preparing.get().is_none());
        assert!(
            a.folders.requests.borrow().is_empty(),
            "late cancellation ignored"
        );
        a.menu_choice.set(Some(3));
        shift_f10(a);
        assert_request(a, 3);
    });
}

#[test]
fn explorer_menu_cancellation() {
    with_desk(|a, h| {
        let button = available(h, 225);
        assert!(focus(button));
        shift_f10(a);
        assert_eq!(own_focus(a), button);
        a.folders.menu.set(Some(|a| {
            send(a.root(Desk), WM_CANCELMODE, 0, 0);
        }));
        a.menu_choice.set(Some(3));
        shift_f10(a);
        assert!(
            a.folders.requests.borrow().is_empty(),
            "menu survived cancellation"
        );
        a.menu_choice.set(Some(4));
        shift_f10(a);
        assert_eq!(a.menu_choice.get(), None);
        a.menu_choice.set(Some(2));
        queue(a, button, WM_RBUTTONDOWN, 2, INSIDE);
        send(h, WM_CANCELMODE, 0, 0);
        queue(a, button, WM_RBUTTONUP, 0, INSIDE);
        assert_eq!(a.menu_choice.get(), Some(2));
        a.folders.menu.set(Some(|a| {
            assert!(focus(available(a.root(Desk), 202)));
        }));
        shift_f10(a);
        assert_eq!(own_focus(a), available(h, 202));
        assert!(
            a.folders.requests.borrow().is_empty(),
            "cancelled folder menu acted"
        );
        a.menu_choice.set(Some(2));
        mouse(a, button, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_request(a, 2);
    });
}

#[test]
fn explorer_mouse_from_unfiltered_list() {
    with_desk(|a, h| {
        mouse(a, available(h, 225), WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        let list = available(h, 227);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        assert!(result_text(h, 0).starts_with("Квитанция"));
        for (i, (title, _)) in FOLDERS.iter().enumerate() {
            let mut r = RECT::default();
            assert!(send(list, LB_GETITEMRECT, i + 2, (&raw mut r) as isize) >= 0);
            let mut bounds = RECT::default();
            // SAFETY: own list and writable rectangle.
            unsafe { GetClientRect(list, &mut bounds) }.unwrap();
            assert!(
                r.top >= 0 && r.bottom <= bounds.bottom,
                "folder off screen: {title}"
            );
            assert!(result_text(h, i + 2).starts_with(title));
            let point = 4 | (((r.top + r.bottom) as isize / 2) << 16);
            queue(a, list, WM_LBUTTONDOWN, 1, point);
            assert!(a.folders.requests.borrow().is_empty());
            queue(a, list, WM_LBUTTONUP, 0, point);
            assert_request(a, i);
            assert_eq!(own_focus(a), list);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), (i + 2) as isize);
        }
        press(a, VK_ESCAPE);
        click(h, 225);
        type_query(a, h, "\\\\server\\share");
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 0);
        press(a, VK_RETURN);
        assert!(a.folders.requests.borrow().is_empty());
    });
}

#[test]
fn explorer_escape_before_submit() {
    escape_before_submit(|a| press(a, VK_ESCAPE), "Esc submitted folder");
}

#[test]
fn explorer_route_escape_before_submit() {
    escape_before_submit(
        |a| {
            // dispatch() would let the child's direct handler mask a route failure.
            let esc = MSG {
                hwnd: own_focus(a),
                message: WM_KEYDOWN,
                wParam: WPARAM(VK_ESCAPE.0 as usize),
                lParam: LPARAM(1),
                ..Default::default()
            };
            assert!(a.route(&esc), "Esc fell through route");
        },
        "routed Esc submitted folder",
    );
}

#[test]
fn explorer_direct_escape_before_submit() {
    escape_before_submit(
        |a| {
            send(own_focus(a), WM_KEYDOWN, VK_ESCAPE.0 as usize, 1);
        },
        "direct Esc submitted folder",
    );
}

fn escape_before_submit(cancel: fn(&Host), reason: &str) {
    with_desk(|a, h| {
        for from_list in [false, true] {
            click(h, 225);
            type_query(a, h, "сеть");
            if from_list {
                press(a, VK_TAB);
            }
            assert_eq!(
                own_focus(a),
                available(h, if from_list { 227 } else { 226 })
            );
            a.folders.preparing.set(Some(cancel));
            press(a, VK_RETURN);
            assert!(a.folders.preparing.get().is_none());
            assert!(
                a.folders.requests.borrow().is_empty(),
                "{reason}: from_list={from_list}"
            );
            assert_eq!(own_focus(a), available(h, 225));
            assert!(!shown(child(h, 226)) && !shown(child(h, 227)));
            click(h, 225);
            type_query(a, h, "сеть");
            press(a, VK_RETURN);
            assert_request(a, 3);
            press(a, VK_ESCAPE);
        }
    });
}

fn first_selection(a: &Host, list: HWND, interrupt: impl FnOnce() -> bool + 'static) {
    thread_local! {
        static OLD: Cell<WNDPROC> = const { Cell::new(None) };
        static ONCE: Cell<Option<Box<dyn FnOnce() -> bool>>> = const { Cell::new(None) };
        static FIRED: Cell<bool> = const { Cell::new(false) };
    }
    unsafe extern "system" fn hop(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == LB_GETCURSEL
            && let Some(interrupt) = ONCE.take()
        {
            FIRED.set(catch_unwind(AssertUnwindSafe(interrupt)).unwrap_or(false));
        }
        unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) }
    }
    let hook = hop as *const () as isize;
    let old = unsafe { SetWindowLongPtrW(list, GWLP_WNDPROC, hook) };
    assert_ne!(old, 0);
    OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
    ONCE.set(Some(Box::new(interrupt)));
    let outcome = catch_unwind(AssertUnwindSafe(|| press(a, VK_RETURN)));
    let restored = unsafe { SetWindowLongPtrW(list, GWLP_WNDPROC, old) };
    ONCE.take();
    OLD.set(None);
    let fired = FIRED.replace(false);
    assert_eq!(restored, hook);
    if let Err(panic) = outcome {
        resume_unwind(panic);
    }
    assert!(fired, "first selection injection failed");
}

#[test]
fn explorer_nested_enter_repeat() {
    with_desk_rc(|a, h| {
        for from_list in [false, true] {
            click(h, 225);
            type_query(a, h, "проводник");
            press(a, VK_DOWN);
            if from_list {
                press(a, VK_TAB);
            }
            let source = available(h, if from_list { 227 } else { 226 });
            let list = available(h, 227);
            assert_eq!(own_focus(a), source);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
            key(a, VK_RETURN, WM_KEYDOWN, true);
            key(a, VK_RETURN, WM_KEYUP, false);
            assert!(
                a.folders.requests.borrow().is_empty(),
                "orphan repeat submitted"
            );
            assert_eq!(own_focus(a), source);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
            press(a, VK_RETURN);
            assert_request(a, 1);
            for cancel in [false, true] {
                assert_eq!(own_focus(a), source);
                assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
                let app = Rc::clone(a);
                first_selection(a, list, move || {
                    if own_focus(&app) != source {
                        return false;
                    }
                    key(&app, VK_RETURN, WM_KEYDOWN, true);
                    if !app.folders.requests.borrow().is_empty() || own_focus(&app) != source {
                        return false;
                    }
                    if cancel {
                        let esc = MSG {
                            hwnd: source,
                            message: WM_KEYDOWN,
                            wParam: WPARAM(VK_ESCAPE.0 as usize),
                            lParam: LPARAM(1),
                            ..Default::default()
                        };
                        if !app.route(&esc) {
                            return false;
                        }
                    }
                    true
                });
                if cancel {
                    assert!(a.folders.requests.borrow().is_empty(), "repeat masked Esc");
                    assert_eq!(own_focus(a), available(h, 225));
                    assert!(!shown(child(h, 226)) && !shown(child(h, 227)));
                } else {
                    assert_eq!(
                        a.folders.requests.borrow().len(),
                        1,
                        "nested repeat lost or duplicated Enter"
                    );
                    assert_request(a, 1);
                    assert_eq!(get_text(available(h, 226)), "проводник");
                }
            }
        }
    });
}

#[test]
fn explorer_early_query_blur() {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "документы");
        let input = available(h, 226);
        let list = available(h, 227);
        let button = available(h, 202);
        let status = get_text(child(h, 213));
        assert_eq!(own_focus(a), input);
        first_selection(a, list, move || {
            (unsafe { GetFocus() } == input)
                && focus(button)
                && unsafe { GetFocus() } == button
                && focus(input)
                && unsafe { GetFocus() } == input
        });
        assert_eq!(own_focus(a), input);
        assert_eq!(a.active(), Some(Desk));
        assert!(
            a.folders.requests.borrow().is_empty(),
            "early blur revived folder"
        );
        assert_eq!(get_text(child(h, 213)), status);
        assert_eq!(get_text(input), "документы");
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        press(a, VK_RETURN);
        assert_request(a, 2);
    });
}

#[test]
fn explorer_query_focus_roundtrip() {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "документы");
        let input = available(h, 226);
        let status = get_text(child(h, 213));
        assert_eq!(own_focus(a), input);
        a.folders.preparing.set(Some(|a| {
            let h = a.root(Desk);
            let button = available(h, 202);
            assert!(focus(button));
            assert_eq!(own_focus(a), button);
            assert!(focus(available(h, 226)));
        }));
        press(a, VK_RETURN);
        assert!(a.folders.preparing.get().is_none());
        assert_eq!(own_focus(a), input);
        assert_eq!(a.active(), Some(Desk));
        assert!(
            a.folders.requests.borrow().is_empty(),
            "query blur revived folder"
        );
        assert_eq!(get_text(child(h, 213)), status);
        assert_eq!(get_text(input), "документы");
        press(a, VK_RETURN);
        assert_request(a, 2);
    });
}

#[test]
fn explorer_cancel_is_not_failure() {
    with_desk(|a, h| {
        let button = available(h, 225);
        assert!(focus(button));
        let status = get_text(child(h, 213));
        let cancel: fn(&Host) = |a| {
            send(a.root(Desk), WM_CANCELMODE, 0, 0);
        };
        for in_menu in [true, false] {
            if in_menu {
                a.folders.menu.set(Some(cancel));
            } else {
                a.folders.preparing.set(Some(cancel));
            }
            a.menu_choice.set(Some(1));
            shift_f10(a);
            assert!(a.folders.menu.get().is_none() && a.folders.preparing.get().is_none());
            assert!(a.folders.requests.borrow().is_empty());
            assert_eq!(own_focus(a), button);
            assert_eq!(
                get_text(child(h, 213)),
                status,
                "cancel reported as failure"
            );
        }
        a.menu_choice.set(Some(1));
        a.folders
            .outcome
            .set(Some(super::explorer::Outcome::Unavailable));
        shift_f10(a);
        assert_request(a, 1);
        caption(h, 213, "Загрузки: недоступно");
        click(h, 225);
        type_query(a, h, "сеть");
        let hint = get_text(child(h, 213));
        a.folders.preparing.set(Some(cancel));
        press(a, VK_RETURN);
        assert!(a.folders.preparing.get().is_none());
        assert!(a.folders.requests.borrow().is_empty());
        assert_eq!(
            get_text(child(h, 213)),
            hint,
            "search cancel reported as failure"
        );
        press(a, VK_RETURN);
        assert_request(a, 3);
    });
}

#[test]
fn explorer_menu_escape_before_submit() {
    with_desk(|a, h| {
        let button = available(h, 225);
        assert!(focus(button));
        let status = get_text(child(h, 213));
        a.folders.preparing.set(Some(|a| press(a, VK_ESCAPE)));
        a.menu_choice.set(Some(0));
        shift_f10(a);
        assert!(a.folders.preparing.get().is_none());
        assert!(
            a.folders.requests.borrow().is_empty(),
            "menu Esc submitted folder"
        );
        assert_eq!(own_focus(a), button);
        assert_eq!(get_text(child(h, 213)), status);
        a.menu_choice.set(Some(0));
        shift_f10(a);
        assert_request(a, 0);
    });
}

#[test]
fn explorer_lookup_failure_never_submits() {
    use windows::core::HRESULT;
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "загрузки");
        let input = available(h, 226);
        for (error, expected) in [
            (5, "доступ запрещён"),
            (3, "недоступно"),
            (31, "нет подтверждения"),
        ] {
            a.folders.lookup_error.set(Some(HRESULT::from_win32(error)));
            press(a, VK_RETURN);
            assert!(
                a.folders.requests.borrow().is_empty(),
                "submitted after lookup failure"
            );
            assert!(a.folders.lookup_error.get().is_none());
            caption(h, 213, &format!("Загрузки: {expected}"));
            assert_eq!(own_focus(a), input);
            assert_eq!(get_text(input), "загрузки");
        }
        press(a, VK_RETURN);
        assert_request(a, 1);
    });
}

#[test]
fn search_closed_receipt_by_name() {
    with_desk(|a, h| {
        send(a.root(Receipt), WM_CLOSE, 0, 0);
        assert!(a.entry(Receipt).is_none());
        assert!(!alive(child(h, 226)) && !alive(child(h, 227)));
        let count = a.activations.get();
        mouse(a, available(h, 225), WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        let list = available(h, 227);
        assert!(send(list, LB_GETCOUNT, 0, 0) >= 3);
        type_query(a, h, "кВи");
        assert_eq!(
            send(list, LB_GETCOUNT, 0, 0),
            1,
            "search did not narrow immediately"
        );
        assert!(result_text(h, 0).contains("Квитанция"));
        assert_eq!(a.activations.get(), count);
        press(a, VK_RETURN);
        assert_eq!(a.activations.get(), count + 1);
        assert_eq!(a.active(), Some(Receipt));
        assert!(get_text(child(hidden_root(a, Receipt), 103)).contains("5 100 ₽"));
        assert_eq!(desk_from(a, Receipt), h);
        assert_eq!(own_focus(a), available(h, 225));
        assert!(!shown(list) && get_text(child(h, 226)).is_empty());
    });
}

#[test]
fn search_keyboard_settings_and_cancel() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_F3;
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        let saved = a.desk.saved();
        let count = a.activations.get();
        press(a, VK_F3);
        let input = available(h, 226);
        let list = available(h, 227);
        assert!((218..=224).all(|id| !shown(child(h, id))));
        press(a, VK_DOWN);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
        press(a, VK_UP);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        type_query(a, h, "нет совпадений");
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 0);
        caption(h, 213, "Ничего не найдено");
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), input);
        assert_eq!(a.activations.get(), count);
        press(a, VK_ESCAPE);
        assert_eq!(own_focus(a), available(h, 225));
        press(a, VK_F3);
        assert_eq!(available(h, 226), input);
        assert_eq!(get_text(input), "", "search retained old query");
        type_query(a, h, "наст ОСТРОВ");
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        assert!(result_text(h, 0).starts_with("Острова"));
        press(a, VK_TAB);
        assert_eq!(own_focus(a), list);
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), available(h, 206), "wrong search setting");
        assert_eq!(a.desk.saved(), saved);
        assert_eq!(writes.get(), 0);
        press(a, VK_ESCAPE);
        assert!(shown(child(h, 225)));
    });
}

#[test]
fn search_refused_setting_keeps_query() {
    use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        click(h, 225);
        type_query(a, h, "подписи");
        let input = available(h, 226);
        let field = direct(h, 208);
        let _ = unsafe { EnableWindow(field, false) };
        press(a, VK_RETURN);
        assert!(
            shown(input) && own_focus(a) == input,
            "setting refusal lost search"
        );
        assert_eq!(get_text(input), "подписи");
        assert!(!shown(child(h, 209)));
        let _ = unsafe { EnableWindow(field, true) };
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), field);
        assert_eq!(writes.get(), 0);
    });
}

#[test]
fn search_cancel_at_list_or_desk_requires_fresh_click() {
    with_desk(|a, h| {
        let book = a.entry(Book).unwrap();
        click(h, 225);
        type_query(a, h, "книга");
        let list = available(h, 227);
        let count = a.activations.get();
        for receiver in [list, h] {
            queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
            send(receiver, WM_CANCELMODE, 0, 0);
            assert_eq!(own_focus(a), list);
            queue(a, list, WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(
                a.activations.get(),
                count,
                "cancelled search click acted: {receiver:?}"
            );
            assert_eq!(a.active(), Some(Desk));
            assert_eq!(own_focus(a), list);
        }
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.activations.get(), count + 1);
        assert!(a.active() == Some(Book) && a.live(&book));
    });
}

#[test]
fn search_rejects_replaced_book() {
    with_desk(|a, h| {
        let old = a.entry(Book).unwrap();
        click(h, 225);
        type_query(a, h, "книга");
        let revision = a.space_revision();
        let list = available(h, 227);
        send(old.h, WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        assert!(a.activate(Book));
        let next = a.entry(Book).unwrap();
        assert_ne!(old.epoch, next.epoch);
        assert_eq!(desk_from(a, Book), h);
        assert_eq!(a.space_revision(), revision);
        assert_eq!(available(h, 227), list);
        let count = a.activations.get();
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(
            a.activations.get(),
            count,
            "stale search followed successor"
        );
        assert!(a.live(&next) && a.active() == Some(Desk));
        assert_eq!(own_focus(a), available(h, 226));
        assert_eq!(get_text(child(h, 226)), "книга");
        assert!(get_text(child(h, 213)).contains("недоступна"));
        type_query(a, h, " ");
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert!(a.live(&next) && a.active() == Some(Book));
        assert_eq!(a.activations.get(), count + 1);
    });
}

#[test]
fn search_receipt_focus_failure_and_retry() {
    use windows::Win32::UI::Controls::{EM_GETSEL, EM_SETSEL};
    with_desk(|a, h| {
        send(a.root(Receipt), WM_CLOSE, 0, 0);
        assert!(a.entry(Receipt).is_none());
        let revision = a.space_revision();
        let space = a.space_number();
        let count = a.activations.get();
        click(h, 225);
        type_query(a, h, "квитанция ");
        let input = available(h, 226);
        let list = available(h, 227);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
        send(input, EM_SETSEL, 1, 5);
        let selection = send(input, EM_GETSEL, 0, 0);
        assert_eq!(selection, 1 | (5 << 16));
        docs::REDIRECT_BUTTON_FOCUS.set(Some(list));
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert!(
            docs::REDIRECT_BUTTON_FOCUS.take().is_none(),
            "receipt focus not redirected"
        );
        assert!(a.entry(Receipt).is_none(), "failed receipt left a window");
        assert_eq!(a.activations.get(), count + 1);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.space_revision(), revision);
        assert_eq!(a.space_number(), space);
        assert_eq!(own_focus(a), input);
        assert_eq!(get_text(input), "квитанция ");
        assert_eq!(send(input, EM_GETSEL, 0, 0), selection);
        assert!(get_text(child(h, 213)).contains("недоступна"));
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Receipt));
        assert_eq!(a.activations.get(), count + 2);
        assert!(get_text(child(hidden_root(a, Receipt), 103)).contains("5 100 ₽"));
        assert_eq!(a.space_revision(), revision);
        assert!(!shown(list));
    });
}

#[test]
fn search_mouse_and_stale_result() {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "книга");
        let list = available(h, 227);
        assert!(result_text(h, 0).contains("стол 1"));
        let count = a.activations.get();
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        send(list, WM_CANCELMODE, 0, 0);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), count, "cancelled search click acted");
        send(a.root(Book), WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert!(a.entry(Book).is_none(), "stale search reopened book");
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(get_text(available(h, 226)), "книга");
        assert_eq!(own_focus(a), available(h, 226));
        assert!(get_text(child(h, 213)).contains("недоступна"));
        type_query(a, h, " ");
        assert!(result_text(h, 0).contains("документ"));
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.activations.get(), count + 1);
    });
}

#[test]
fn spaces_create_switch_and_follow_book() {
    with_desk(|a, h| {
        let writes = watch_writes(a, false);
        let book = a.entry(Book).unwrap();
        let receipt = a.entry(Receipt).unwrap();
        let frames = [book.h, receipt.h].map(frame);
        let button = available(h, 224);
        caption(h, 224, "Столы: 1");
        choose_space(a, h, 4);
        caption(h, 224, "Столы: 2");
        assert_eq!(unsafe { GetFocus() }, button);
        assert!(
            !shown(child(h, 221)) && !shown(child(h, 220)),
            "remote tasks exposed"
        );
        caption(h, 223, "Нет открытых окон");
        send(h, WM_CLOSE, 0, 0);
        assert!(alive(h), "desk close orphaned remote windows");
        a.menu_choice.set(Some(0));
        press(a, VK_RETURN);
        caption(h, 224, "Столы: 1");
        available(h, 221);
        available(h, 220);
        choose_space(a, h, 1);
        a.deny_activation.set(true);
        click(h, 202);
        assert_eq!(a.active(), Some(Desk));
        caption(h, 224, "Столы: 2");
        assert!(!shown(child(h, 221)), "failed activation changed desk");
        a.deny_activation.set(false);
        click(h, 202);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(desk_from(a, Book), h);
        caption(h, 224, "Столы: 1");
        assert!(a.live(&book) && a.live(&receipt));
        assert_eq!(
            [hidden_root(a, Book), hidden_root(a, Receipt)].map(frame),
            frames
        );
        assert_eq!(writes.get(), 0);
    });
}

#[test]
fn spaces_move_delete_preserves_edit_and_pair() {
    use windows::Win32::UI::Controls::{
        EM_CANUNDO, EM_GETMODIFY, EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO,
    };
    with_desk(|a, h| {
        let writes = watch_writes(a, false);
        let book = a.entry(Book).unwrap();
        let r = hidden_root(a, Receipt);
        let initial = [r, book.h].map(frame);
        click(h, 201);
        click(r, 100);
        assert!(a.paired());
        desk_from(a, Receipt);
        let paired = [r, book.h].map(frame);
        let edit = child(book.h, 105);
        let original = get_text(edit);
        send(edit, EM_SETSEL, 0, 0);
        send(edit, EM_REPLACESEL, 1, w!("Правка ").as_ptr() as isize);
        send(edit, EM_SETSEL, 1, 4);
        let selection = send(edit, EM_GETSEL, 0, 0);
        let verify_edit = || {
            assert!(a.live(&book) && child(book.h, 105) == edit);
            assert_eq!(get_text(edit), format!("Правка {original}"));
            assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
            assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
            assert_ne!(send(edit, EM_CANUNDO, 0, 0), 0);
        };
        verify_edit();
        choose_space(a, h, 4);
        send(r, WM_CLOSE, 0, 0);
        assert!(alive(r) && a.paired());
        choose_space(a, h, 0);
        assert_eq!([r, book.h].map(frame), paired);
        let b = available(h, 221);
        assert!(focus(b));
        a.menu_choice.set(Some(4));
        parity::refuse(r, 10, || shift_f10(a));
        assert!(a.paired() && shown(b), "move ignored failed pair recovery");
        assert_eq!(own_focus(a), b);
        a.menu_choice.set(Some(4));
        shift_f10(a);
        assert!(!a.paired() && !shown(b), "book did not leave first desktop");
        assert_ne!(
            send(edit, EM_GETMODIFY, 0, 0),
            0,
            "lost dirty flag on desktop move"
        );
        verify_edit();
        assert_eq!(own_focus(a), available(h, 224));
        assert_eq!([r, book.h].map(frame), initial);
        available(h, 220);
        click(h, 201);
        assert!(!a.pair_command(Receipt, false), "paired across desktops");
        desk_from(a, Receipt);
        choose_space(a, h, 1);
        available(h, 221);
        assert!(!shown(child(h, 220)));
        a.confirm.set(false);
        send(book.h, WM_CLOSE, 0, 0);
        verify_edit();
        let revision = a.space_revision();
        choose_space(a, h, 5);
        assert_eq!(a.space_number(), 2, "delete ignored cancellation");
        assert_eq!(a.space_revision(), revision);
        assert!(
            a.here(&book) && !a.here(&a.entry(Receipt).unwrap()),
            "cancel changed owners"
        );
        assert!(shown(b) && !shown(child(h, 220)));
        assert_eq!(own_focus(a), available(h, 224));
        assert_eq!(
            [hidden_root(a, Receipt), hidden_root(a, Book)].map(frame),
            initial
        );
        verify_edit();
        a.confirm.set(true);
        choose_space(a, h, 5);
        caption(h, 224, "Столы: 1");
        assert!(
            shown(b) && shown(child(h, 220)),
            "deleted desk stranded open windows"
        );
        assert_ne!(
            send(edit, EM_GETMODIFY, 0, 0),
            0,
            "lost dirty flag on desktop delete"
        );
        a.confirm.set(false);
        a.menu_choice.set(Some(2));
        mouse(a, b, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_eq!(a.menu_choice.get(), None);
        assert_eq!(own_focus(a), b);
        verify_edit();
        assert_ne!(send(edit, EM_UNDO, 0, 0), 0);
        assert_eq!(get_text(edit), original);
        assert_eq!([r, book.h].map(frame), initial);
        assert_eq!(writes.get(), 0);
    });
}

#[test]
fn spaces_remote_dirty_focus_rollback_and_retry() {
    check_remote_dirty(202);
}

#[test]
fn search_remote_dirty_focus_rollback_and_retry() {
    check_remote_dirty(226);
}

#[test]
fn notices_remote_dirty_focus_rollback_and_retry() {
    check_remote_dirty(229);
}

fn check_remote_dirty(launcher_id: i32) {
    let search = launcher_id == 226;
    let notice = launcher_id == 229;
    use windows::Win32::UI::Controls::{
        EM_CANUNDO, EM_GETMODIFY, EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO,
    };
    thread_local! {
        static OLD: Cell<WNDPROC> = const { Cell::new(None) };
        static RECEIVED: Cell<bool> = const { Cell::new(false) };
    }
    unsafe extern "system" fn reject(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let out = unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) };
        if msg == WM_SETFOCUS && unsafe { GetFocus() } == c {
            RECEIVED.set(true);
            let _ = unsafe { SetFocus(None) };
        }
        out
    }
    with_desk(|a, h| {
        let book = a.entry(Book).unwrap();
        let receipt = hidden_root(a, Receipt);
        let frames = [book.h, receipt].map(frame);
        let edit = child(book.h, 105);
        let original = get_text(edit);
        send(edit, EM_SETSEL, 0, 0);
        send(edit, EM_REPLACESEL, 1, w!("Правка ").as_ptr() as isize);
        send(edit, EM_SETSEL, 1, 4);
        let selection = send(edit, EM_GETSEL, 0, 0);
        let intact = || {
            assert!(a.live(&book) && child(book.h, 105) == edit);
            assert_eq!(get_text(edit), format!("Правка {original}"));
            assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
            assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
            assert_ne!(
                send(edit, EM_CANUNDO, 0, 0),
                0,
                "lost undo after remote focus failure"
            );
        };
        a.menu_choice.set(Some(1));
        mouse(a, available(h, 221), WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert!(a.minimized(&book));
        choose_space(a, h, 4);
        let revision = a.space_revision();
        if search {
            click(h, 225);
            type_query(a, h, "книга стол 1 ");
            assert!(result_text(h, 0).contains("Книга · стол 1"));
        } else if notice {
            a.desk.notify_review(book.epoch, 1);
            click(h, 228);
        }
        let launcher = available(h, launcher_id);
        let launch = || {
            if search || notice {
                press(a, VK_RETURN)
            } else {
                click(h, 202)
            }
        };
        let caret = if search {
            send(launcher, EM_GETSEL, 0, 0)
        } else {
            0
        };
        assert!(focus(launcher));
        intact();
        RECEIVED.set(false);
        let hook = reject as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, hook) };
        assert_ne!(old, 0);
        OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        parity::refuse(book.h, 10, launch);
        assert_eq!(unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, old) }, hook);
        OLD.set(None);
        assert!(RECEIVED.get(), "focus refusal not exercised");
        let still_waiting = || {
            assert_eq!(a.space_revision(), revision);
            assert_eq!(a.space_number(), 2);
            assert_eq!(a.active(), Some(Desk));
            assert_eq!(own_focus(a), launcher);
            if search {
                assert_eq!(get_text(launcher), "книга стол 1 ");
                assert_eq!(send(launcher, EM_GETSEL, 0, 0), caret);
            } else if notice {
                assert!(get_text(available(h, 228)).contains('1'));
                assert_eq!(send(launcher, LB_GETCURSEL, 0, 0), 0);
                assert!(list_text(launcher, 0).contains('●'));
            }
            assert!(!shown(child(h, 221)) && !a.here(&book) && a.minimized(&book));
            assert_eq!(frame(receipt), frames[1]);
            assert_ne!(frame(hidden_root(a, Book)), frames[0]);
            assert!(a.recovery_needed() && get_text(child(h, 213)).contains("возврат"));
            intact();
        };
        still_waiting();
        parity::refuse(book.h, 10, launch);
        still_waiting();
        launch();
        assert_eq!(a.space_number(), 1);
        assert!(a.here(&book) && !a.minimized(&book) && !a.recovery_needed());
        if notice {
            assert!(!shown(launcher) && get_text(child(h, 228)).contains('0'));
        }
        assert_eq!(a.active(), Some(Book));
        assert_eq!(own_focus(a), edit);
        assert_eq!(
            [hidden_root(a, Book), hidden_root(a, Receipt)].map(frame),
            frames
        );
        intact();
        assert_ne!(send(edit, EM_UNDO, 0, 0), 0);
        assert_eq!(get_text(edit), original);
    });
}

#[test]
fn spaces_reuse_slot_and_reject_old_release() {
    with_desk(|a, h| {
        let button = available(h, 221);
        send(button, WM_RBUTTONDOWN, 2, 0);
        for number in [2, 3, 4, 4] {
            choose_space(a, h, 4);
            assert_eq!(a.space_number(), number);
        }
        choose_space(a, h, 0);
        a.menu_choice.set(Some(2));
        send(button, WM_RBUTTONUP, 0, 0);
        assert_eq!(a.menu_choice.take(), Some(2));
        a.confirm.set(true);
        choose_space(a, h, 5);
        assert_eq!(a.space_number(), 1);
        send(hidden_root(a, Book), WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        choose_space(a, h, 1);
        click(h, 202);
        let book = a.entry(Book).unwrap();
        desk_from(a, Book);
        let button = available(h, 221); // A new document rotates the task HWND.
        a.menu_choice.set(Some(1));
        mouse(a, button, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert!(a.minimized(&book));
        choose_space(a, h, 5);
        assert_eq!(a.space_number(), 1, "occupied slot not removed");
        assert!(a.live(&book) && a.minimized(&book) && shown(button));
        choose_space(a, h, 1);
        assert_eq!(a.space_number(), 1, "removed slot still selectable");
        choose_space(a, h, 4);
        assert_eq!(a.space_number(), 2);
        assert!(!shown(button));
        choose_space(a, h, 0);
        assert!(a.minimized(&book));
    });
}

#[test]
fn task_menu_restore_preserves_edit() {
    use windows::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO};
    with_desk(|a, h| {
        let writes = watch_writes(a, false);
        let book = a.entry(Book).unwrap();
        let edit = child(book.h, 105);
        let original = get_text(edit);
        send(edit, EM_SETSEL, 0, 0);
        send(edit, EM_REPLACESEL, 1, w!("Правка ").as_ptr() as isize);
        send(edit, EM_SETSEL, 1, 4);
        let selection = send(edit, EM_GETSEL, 0, 0);
        let b = available(h, 221);
        mouse(a, b, WM_RBUTTONDOWN, WM_RBUTTONUP, 2); // cancel
        assert_eq!(own_focus(a), b);
        assert!(!a.minimized(&book));
        a.menu_choice.set(Some(1));
        mouse(a, b, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert!(a.minimized(&book) && a.live(&book));
        caption(h, 221, "Книга — свёрнута");
        assert_eq!(own_focus(a), b);
        a.deny_activation.set(true);
        a.menu_choice.set(Some(0));
        shift_f10(a);
        assert!(a.minimized(&book) && a.active() == Some(Desk));
        assert!(get_text(child(h, 213)).contains("Не удалось"));
        assert_eq!(own_focus(a), b);
        a.deny_activation.set(false);
        a.menu_choice.set(Some(0));
        shift_f10(a);
        assert!(a.live(&book) && !a.minimized(&book));
        assert_eq!(a.active(), Some(Book));
        assert_eq!(own_focus(a), edit);
        assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
        assert_eq!(get_text(edit), format!("Правка {original}"));
        send(edit, EM_UNDO, 0, 0);
        assert_eq!(get_text(edit), original);
        desk_from(a, Book);
        caption(h, 221, "Книга");
        assert_eq!(own_focus(a), b);
        // The F10 release after Restore was delivered to Book, not Desk.
        a.menu_choice.set(Some(1));
        key(a, VK_F10, WM_KEYDOWN, false);
        assert_eq!(a.menu_choice.take(), Some(1), "plain F10 reopened the menu");
        assert!(!a.minimized(&book));
        key(a, VK_F10, WM_KEYUP, false);
        assert_eq!(writes.get(), 0);
    });
}

#[test]
fn task_menu_close_protects_pair_and_focus() {
    use windows::Win32::UI::Controls::{
        EM_GETMODIFY, EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO,
    };
    with_desk(|a, h| {
        let r = hidden_root(a, Receipt);
        let before = frame(r);
        click(h, 201);
        click(r, 100);
        assert!(a.paired());
        desk_from(a, Receipt);
        let book = a.entry(Book).unwrap();
        let edit = child(book.h, 105);
        let receipt = a.entry(Receipt).unwrap();
        assert_eq!(send(edit, EM_GETMODIFY, 0, 0), 0);
        let b = available(h, 221);
        assert!(focus(b));
        a.menu_choice.set(Some(1)); // not offered for paired windows
        shift_f10(a);
        assert_eq!(a.menu_choice.get(), None);
        assert!(
            a.live(&book) && a.live(&receipt),
            "paired minimize closed a clean window"
        );
        assert!(!a.minimized(&book) && a.paired());
        let original = get_text(edit);
        send(edit, EM_REPLACESEL, 1, w!("Пример ").as_ptr() as isize);
        send(edit, EM_SETSEL, 1, 4);
        let selection = send(edit, EM_GETSEL, 0, 0);
        let changed = get_text(edit);
        assert_ne!(original, changed);
        a.confirm.set(false);
        a.menu_choice.set(Some(2));
        send(h, WM_CONTEXTMENU, b.0 as usize, -1);
        assert_eq!(a.menu_choice.get(), None);
        assert!(a.live(&book) && a.paired());
        assert_eq!(own_focus(a), b);
        assert_eq!(get_text(edit), changed);
        assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
        assert_ne!(send(edit, EM_UNDO, 0, 0), 0);
        assert_eq!(get_text(edit), original);
        send(edit, EM_REPLACESEL, 1, w!("Правка ").as_ptr() as isize);
        assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
        a.confirm.set(true);
        a.menu_choice.set(Some(2));
        parity::refuse(r, 10, || shift_f10(a));
        assert!(a.live(&book) && a.paired());
        assert_eq!(own_focus(a), b);
        assert!(get_text(child(h, 213)).contains("Не удалось"));
        a.menu_choice.set(Some(2));
        shift_f10(a);
        assert!(!a.paired() && a.entry(Book).is_none());
        assert_eq!(frame(r), before);
        assert!(!shown(b));
        assert_eq!(own_focus(a), available(h, 220));
        a.menu_choice.set(Some(2));
        shift_f10(a);
        assert!(a.entry(Receipt).is_none());
        assert_eq!(own_focus(a), available(h, 201));
        caption(h, PANEL_TITLE, "Нет открытых окон");
    });
}

#[test]
fn task_menu_rejects_reentry_and_replacement() {
    with_desk(|a, h| {
        let old = a.entry(Book).unwrap();
        let receipt = a.entry(Receipt).unwrap();
        a.during_task_menu.set(Some(|a| {
            let h = a.root(Desk);
            a.menu_choice.set(Some(2));
            send(h, WM_CONTEXTMENU, child(h, 220).0 as usize, -1);
            a.menu_choice.take();
            send(a.root(Book), WM_CLOSE, 0, 0);
            click(h, 202);
            click(a.root(Book), 113);
        }));
        let b = available(h, 221);
        assert!(focus(b));
        a.menu_choice.set(Some(2));
        send(b, WM_CONTEXTMENU, b.0 as usize, -1);
        assert!(!a.live(&old) && a.live(&receipt));
        let new_book = a.entry(Book).expect("stale close reached replacement");
        assert_ne!(old.epoch, new_book.epoch);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(own_focus(a), available(h, 202));
        assert!(focus(available(h, 221)));
        a.menu_choice.set(Some(0));
        shift_f10(a);
        assert!(a.live(&new_book) && a.active() == Some(Book));
    });
}

#[test]
fn task_menu_right_release_requires_matching_press() {
    with_desk(|a, h| {
        let old = a.entry(Book).unwrap();
        queue(a, available(h, 221), WM_RBUTTONDOWN, 2, INSIDE);
        send(old.h, WM_CLOSE, 0, 0);
        click(h, 202);
        desk_from(a, Book);
        let new_book = a.entry(Book).unwrap();
        assert_ne!(new_book.epoch, old.epoch);
        let b = available(h, 221);
        let before = own_focus(a);
        a.menu_choice.set(Some(2));
        queue(a, b, WM_RBUTTONUP, 0, INSIDE);
        assert!(a.live(&new_book), "old right release closed new book");
        assert_eq!(a.menu_choice.get(), Some(2));
        assert_eq!(own_focus(a), before);
        queue(a, b, WM_RBUTTONDOWN, 2, INSIDE);
        send(b, WM_CANCELMODE, 0, 0);
        queue(a, b, WM_RBUTTONUP, 0, INSIDE);
        assert!(a.live(&new_book) && a.menu_choice.get() == Some(2));
        mouse(a, b, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert!(a.entry(Book).is_none() && a.menu_choice.get().is_none());
        assert_eq!(own_focus(a), available(h, 220));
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
        if paired {
            // Fail after focus reaches the real editor, not just before activation.
            let frames = [book.h, a.root(Receipt)].map(frame);
            choose_space(a, h, 4);
            let edit = child(book.h, 105);
            let hook = reject as *const () as isize;
            let old = unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, hook) };
            assert_ne!(old, 0);
            OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
            assert!(focus(available(h, 202)));
            click(h, 202);
            assert_eq!(unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, old) }, hook);
            OLD.set(None);
            assert_eq!(a.active(), Some(Desk));
            assert_eq!(a.space_number(), 2, "late focus failure switched desktop");
            assert_eq!(own_focus(a), available(h, 202));
            assert!(a.paired() && !shown(child(h, 221)));
            assert_eq!([book.h, a.root(Receipt)].map(frame), frames);
            click(h, 202);
            assert_eq!(a.space_number(), 1);
            assert_eq!(own_focus(a), edit);
            desk_from(a, Book);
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
