//! Review notifications driven through the real hidden Book and Desk controls.
use super::*;
use windows::Win32::UI::Controls::{
    EM_CANUNDO, EM_GETMODIFY, EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO,
};

const NOTICE_BUTTON: i32 = 228;
const NOTICE_LIST: i32 = 229;

// Deliver exactly one nested message through our own hidden controls. Never
// assert or hold a borrow across CallWindowProcW in this test hook.
fn inject(c: HWND, trigger: u32, receiver: HWND, message: u32, arg: usize, action: impl FnOnce()) {
    thread_local! {
        static OLD: Cell<WNDPROC>=const{Cell::new(None)};
        static EVENT: Cell<Option<(u32,HWND,u32,usize)>>=const{Cell::new(None)};
    }
    unsafe extern "system" fn hook(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if let Some((trigger, receiver, message, arg)) = EVENT.get()
            && msg == trigger
        {
            EVENT.take();
            unsafe { SendMessageW(receiver, message, Some(WPARAM(arg)), None) };
        }
        unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) }
    }
    assert!(alive(c) && alive(receiver) && OLD.get().is_none());
    let proc = hook as *const () as isize;
    let old = unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, proc) };
    assert_ne!(old, 0);
    OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
    EVENT.set(Some((trigger, receiver, message, arg)));
    action();
    assert_eq!(unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, old) }, proc);
    OLD.set(None);
    assert!(EVENT.take().is_none(), "nested message not delivered");
}

#[test]
fn nested_review_during_quiet_keeps_source() {
    nested_review(None);
}
#[test]
fn nested_review_during_right_selection() {
    nested_review(Some((WM_RBUTTONDOWN, WM_RBUTTONUP, 2)));
}
#[test]
fn nested_review_during_left_selection() {
    nested_review(Some((WM_LBUTTONDOWN, WM_LBUTTONUP, 1)));
}
#[test]
fn nested_close_updates_quiet_list() {
    with_desk(|a, h| {
        click(h, 202);
        let book = a.entry(Book).unwrap();
        click(book.h, 107);
        let timer = start_review(&book);
        desk_from(a, Book);
        send(book.h, WM_TIMER, timer, 0);
        let list = open_single_notice(a, h);
        assert!(list_text(list, 0).contains("проверена"));
        inject(child(h, 228), WM_SETTEXT, book.h, WM_CLOSE, 0, || {
            click(h, 230)
        });
        assert!(a.entry(Book).is_none());
        assert!(
            list_text(list, 0).contains("закрыта"),
            "nested close left stale label"
        );
        assert_eq!(own_focus(a), available(h, 230));
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        assert!(focus(list));
        press(a, VK_RETURN);
        assert!(a.entry(Book).is_none());
        assert!(list_text(list, 0).contains('●'));
    });
}

fn prepare_nested_review(a: &Host, h: HWND) -> (Rc<host::Entry>, usize) {
    click(h, 202);
    let old = a.entry(Book).unwrap();
    click(old.h, 107);
    let timer = start_review(&old);
    desk_from(a, Book);
    send(old.h, WM_TIMER, timer, 0);
    send(old.h, WM_CLOSE, 0, 0);
    click(h, 202);
    let new = a.entry(Book).unwrap();
    assert_ne!(old.epoch, new.epoch);
    click(new.h, 107);
    let timer = start_review(&new);
    desk_from(a, Book);
    (new, timer)
}

#[test]
fn direct_delete_after_nested_left_selection() {
    direct_delete(WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
}

#[test]
fn direct_delete_after_nested_right_selection() {
    direct_delete(WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
}

fn direct_delete(down: u32, up: u32, mask: usize) {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        click(h, 203);
        click(h, 208);
        click(h, 209);
        let (new, timer) = prepare_nested_review(a, h);
        click(h, 228);
        let list = available(h, 229);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        assert!(list_text(list, 0).contains("закрыта"));
        press(a, VK_DOWN);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
        let setting = list_text(list, 1);
        assert!(setting.contains("Панели"));
        let before = a.activations.get();
        // Index zero is the closed Book, not the previously selected setting.
        inject(list, LB_SETCURSEL, new.h, WM_TIMER, timer, || {
            queue(a, list, down, mask, INSIDE)
        });
        queue(a, list, up, 0, INSIDE);
        assert_eq!(a.activations.get(), before);
        assert_eq!(own_focus(a), list);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 3);
        assert_eq!(
            send(list, LB_GETCURSEL, 0, 0),
            1,
            "prior selection displaced clicked row"
        );
        assert!(list_text(list, 1).contains("закрыта"));
        // No intervening Enter, refocus or projection refresh.
        if mask == 2 {
            mouse(a, available(h, 231), WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        } else {
            press(a, windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE);
        }
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        let newest = list_text(list, 0);
        assert!(
            newest.contains("проверена") && newest.contains('●'),
            "direct delete lost new notice"
        );
        assert_eq!(list_text(list, 1), setting);
        assert_unread(h, "2");
        assert_eq!(a.activations.get(), before);
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.activations.get(), before + 1);
        assert!(a.active() == Some(Book) && a.live(&new));
        assert_eq!(hidden_root(a, Book), new.h);
        desk_from(a, Book);
        assert_unread(h, "1");
        assert_eq!(writes.get(), 1);
    });
}

fn nested_review(button: Option<(u32, u32, usize)>) {
    with_desk(|a, h| {
        let (new, timer) = prepare_nested_review(a, h);
        let list = open_single_notice(a, h);
        let before = a.activations.get();
        if let Some((down, up, mask)) = button {
            inject(list, LB_SETCURSEL, new.h, WM_TIMER, timer, || {
                queue(a, list, down, mask, INSIDE)
            });
            queue(a, list, up, 0, INSIDE);
            assert_eq!(a.activations.get(), before);
            assert_eq!(
                send(list, LB_GETCURSEL, 0, 0),
                1,
                "nested selection changed source"
            );
        } else {
            inject(child(h, 228), WM_SETTEXT, new.h, WM_TIMER, timer, || {
                click(h, 230)
            });
        }
        assert_eq!(new.doc.as_ref().unwrap().timer_id(), 0);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2, "nested refresh missing");
        assert_eq!(
            send(list, LB_GETCURSEL, 0, 0),
            1,
            "selection lost after reentry"
        );
        assert!(focus(list));
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Desk), "old visible notice opened new book");
        assert_eq!(a.activations.get(), before);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
        assert_ne!(
            list_text(list, 0),
            list_text(list, 1),
            "indistinguishable books"
        );
        assert!(list_text(list, 1).contains("закрыта"));
        if let Some((_, _, mask)) = button {
            if mask == 2 {
                click(h, 231);
            } else {
                press(a, windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE);
            }
            assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
            assert!(list_text(list, 0).contains("проверена"));
            assert_unread(h, "1");
        }
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert!(a.active() == Some(Book) && a.live(&new));
    });
}

#[test]
fn nested_cancel_during_selection_disarms_release() {
    with_desk(|a, h| {
        let book = a.entry(Book).unwrap();
        a.desk.notify_review(book.epoch, 1);
        let list = open_single_notice(a, h);
        let before = a.activations.get();
        for receiver in [h, list] {
            inject(list, LB_SETCURSEL, receiver, WM_CANCELMODE, 0, || {
                queue(a, list, WM_LBUTTONDOWN, 1, INSIDE)
            });
            queue(a, list, WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(a.activations.get(), before, "nested cancel acted");
            assert_eq!(own_focus(a), list);
            assert_unread(h, "1");
        }
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
    });
}

#[test]
fn late_settings_failure_restores_only_notices() {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        click(h, 203);
        click(h, 208);
        click(h, 209);
        let list = open_single_notice(a, h);
        parity::refuse(child(h, 201), 2, || press(a, VK_RETURN));
        assert_eq!(own_focus(a), list);
        assert_unread(h, "1");
        assert!(
            [205, 206, 207, 208, 209, 210, 211, 212, 216, 217]
                .into_iter()
                .all(|id| !shown(child(h, id))),
            "editor leaked into notices"
        );
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), available(h, 205));
        assert_eq!(writes.get(), 1);
    });
}

#[test]
fn eviction_never_retargets_held_delete() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE;
    with_desk(|a, h| {
        let epoch = a.entry(Book).unwrap().epoch;
        for v in 1..=20 {
            a.desk.notify_review(epoch, v);
        }
        click(h, 228);
        let list = available(h, 229);
        send(list, LB_SETCURSEL, 19, 0);
        press(a, VK_TAB);
        assert_eq!(own_focus(a), available(h, 231));
        key(a, VK_SPACE, WM_KEYDOWN, false);
        a.desk.notify_review(epoch, 21);
        key(a, VK_SPACE, WM_KEYUP, false);
        assert_eq!(
            send(list, LB_GETCOUNT, 0, 0),
            20,
            "held delete removed neighbour"
        );
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), -1);
        assert!(focus(list));
        press(a, VK_RETURN);
        press(a, VK_DELETE);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 20);
        assert!(list_text(list, 19).ends_with('2'));
        mouse(a, list, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        press(a, VK_DELETE);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 19);
    });
}

#[test]
fn broken_layout_blocks_notice_deletion() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE;
    with_desk(|a, h| {
        a.desk.notify_review(a.entry(Book).unwrap().epoch, 1);
        let list = open_single_notice(a, h);
        parity::refuse(child(h, 201), 2, || send_size(h));
        assert!(get_text(child(h, 213)).contains("разместить"));
        press(a, VK_DELETE);
        assert_eq!(
            send(list, LB_GETCOUNT, 0, 0),
            1,
            "invalid layout allowed delete"
        );
        click(h, 232);
        assert_eq!(
            send(list, LB_GETCOUNT, 0, 0),
            1,
            "invalid layout allowed clear"
        );
        send_size(h);
        click(h, 232);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 0);
    });
    fn send_size(h: HWND) {
        send(h, WM_SIZE, SIZE_RESTORED as usize, 0);
    }
}

fn assert_unread(h: HWND, expected: &str) {
    let caption = get_text(available(h, NOTICE_BUTTON));
    assert!(
        caption
            .split(|c: char| !c.is_ascii_digit())
            .any(|n| n == expected),
        "expected unread count {expected}, got {caption:?}"
    );
}

fn start_review(book: &host::Entry) -> usize {
    let b = book.h;
    let doc = book.doc.as_ref().unwrap();
    assert_eq!(doc.timer_id(), 0);
    click(b, 108);
    click(b, 111);
    let timer = doc.timer_id();
    assert_ne!(timer, 0, "permission did not start a review");
    assert!(get_text(child(b, 109)).contains(&format!(
        "Снимок версии {} разрешён один раз",
        doc.review_version()
    )));
    timer
}

fn open_single_notice(a: &Host, h: HWND) -> HWND {
    click(h, NOTICE_BUTTON);
    let list = available(h, NOTICE_LIST);
    assert_eq!(own_focus(a), list);
    assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
    assert_eq!(send(list, LB_SETCURSEL, 0, 0), 0);
    list
}

#[test]
fn review_notice_returns_to_live_book_on_other_desk() {
    check_review_navigation(false);
}

#[test]
fn review_notice_two_clicks_to_other_desk() {
    check_review_navigation(true);
}

fn check_review_navigation(by_mouse: bool) {
    with_desk(|a, h| {
        assert_unread(h, "0");
        click(h, 202);
        let book = a.entry(Book).unwrap();
        let b = hidden_root(a, Book);
        let edit = child(b, 105);
        set_text(edit, "Критерий А\r\nКритерий Б\r\n\r\nКритерий В");
        let original = get_text(edit);
        send(edit, EM_SETSEL, 0, 0);
        send(edit, EM_REPLACESEL, 1, w!("Правка: ").as_ptr() as isize);
        send(edit, EM_SETSEL, 1, 4);
        let selection = send(edit, EM_GETSEL, 0, 0);
        assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
        assert_ne!(send(edit, EM_CANUNDO, 0, 0), 0);

        click(b, 107);
        let timer = start_review(&book);
        let doc = book.doc.as_ref().unwrap();
        let version = doc.review_version();
        let home = a.space_number();
        assert_eq!(desk_from(a, Book), h);
        choose_space(a, h, 4);
        let remote = a.space_number();
        assert_ne!(remote, home);
        assert!(!a.here(&book));
        let before_focus = available(h, 224);
        assert!(focus(before_focus));
        let activations = a.activations.get();
        assert_unread(h, "0");

        // The real handler completes the pending snapshot, without waiting for a tick.
        send(b, WM_TIMER, timer, 0);
        let report = child(b, 109);
        let result = get_text(report);
        assert!(result.contains(&format!("Результат снимка версии {version}")));
        assert!(result.contains("Пустой критерий: строка 3"), "{result}");
        assert_eq!(doc.timer_id(), 0);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.space_number(), remote);
        assert_eq!(a.activations.get(), activations);
        assert_eq!(own_focus(a), before_focus, "completion stole focus");
        assert!(!shown(child(h, NOTICE_LIST)), "completion opened the list");
        assert_unread(h, "1");

        send(b, WM_TIMER, timer, 0);
        assert_eq!(get_text(report), result);
        assert_eq!(own_focus(a), before_focus);
        assert_unread(h, "1");
        if by_mouse {
            mouse(
                a,
                available(h, NOTICE_BUTTON),
                WM_LBUTTONDOWN,
                WM_LBUTTONUP,
                1,
            );
        } else {
            press(a, VK_TAB);
            assert_eq!(own_focus(a), available(h, 225));
            press(a, VK_TAB);
            assert_eq!(own_focus(a), available(h, NOTICE_BUTTON));
            press(a, VK_RETURN);
        }
        let list = available(h, NOTICE_LIST);
        assert_eq!(own_focus(a), list);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
        assert!(list_text(list, 0).contains("Книга проверена"));
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        if by_mouse {
            mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        } else {
            press(a, VK_RETURN);
        }
        assert_eq!(a.activations.get(), activations + 1);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.space_number(), home);
        assert!(a.here(&book) && a.live(&book));
        assert_eq!(hidden_root(a, Book), b);
        assert_eq!(child(b, 105), edit);
        assert_eq!(own_focus(a), edit);
        assert_eq!(get_text(edit), format!("Правка: {original}"));
        assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
        assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
        assert_ne!(send(edit, EM_CANUNDO, 0, 0), 0);
        assert_ne!(send(edit, EM_UNDO, 0, 0), 0);
        assert_eq!(get_text(edit), original);

        assert_eq!(desk_from(a, Book), h);
        assert!(!shown(child(h, NOTICE_LIST)));
        assert_unread(h, "0");
    });
}

#[test]
fn revoked_review_does_not_post_notice() {
    with_desk(|a, h| {
        assert_unread(h, "0");
        click(h, 202);
        let book = a.entry(Book).unwrap();
        let b = hidden_root(a, Book);
        click(b, 107);
        let timer = start_review(&book);
        click(b, 112);
        assert_eq!(book.doc.as_ref().unwrap().timer_id(), 0);
        let report = child(b, 109);
        let revoked = get_text(report);
        assert!(revoked.contains("Доступ отозван"));
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "0");

        send(b, WM_TIMER, timer, 0);
        assert_eq!(get_text(report), revoked);
        assert_unread(h, "0");
        click(h, NOTICE_BUTTON);
        assert_eq!(send(direct(h, NOTICE_LIST), LB_GETCOUNT, 0, 0), 0);
        press(a, VK_ESCAPE);
        assert_unread(h, "0");
    });
}

#[test]
fn review_notice_rejects_replacement_book_and_stays_unread() {
    with_desk(|a, h| {
        click(h, 202);
        let old = a.entry(Book).unwrap();
        let b = hidden_root(a, Book);
        click(b, 107);
        let timer = start_review(&old);
        let version = old.doc.as_ref().unwrap().review_version();
        assert_eq!(desk_from(a, Book), h);
        send(b, WM_TIMER, timer, 0);
        assert_unread(h, "1");

        send(b, WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        assert_unread(h, "1");
        click(h, 202);
        let replacement = a.entry(Book).unwrap();
        assert_ne!(old.epoch, replacement.epoch);
        assert!(!a.live(&old));
        // Both clean EDITs have the same version; only the window epoch differs.
        assert_eq!(replacement.doc.as_ref().unwrap().review_version(), version);
        assert_eq!(desk_from(a, Book), h);
        assert_eq!(hidden_root(a, Book), replacement.h);
        assert_unread(h, "1");

        let list = open_single_notice(a, h);
        let activations = a.activations.get();
        let space = a.space_number();
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.space_number(), space);
        assert_eq!(
            a.activations.get(),
            activations,
            "activated a replacement Book"
        );
        assert!(a.live(&replacement));
        assert_eq!(own_focus(a), list);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
        press(a, VK_ESCAPE);
        assert!(!shown(child(h, NOTICE_LIST)));
        assert_unread(h, "1");
    });
}
