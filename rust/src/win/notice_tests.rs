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
    inject_args(c, trigger, receiver, message, (arg, 0), action);
}

fn inject_args(
    c: HWND,
    trigger: u32,
    receiver: HWND,
    message: u32,
    args: (usize, isize),
    action: impl FnOnce(),
) {
    type Event = (u32, HWND, u32, (usize, isize));
    thread_local! {
        static OLD: Cell<WNDPROC>=const{Cell::new(None)};
        static EVENT: Cell<Option<Event>>=const{Cell::new(None)};
    }
    unsafe extern "system" fn hook(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if let Some((trigger, receiver, message, (arg, param))) = EVENT.get()
            && msg == trigger
        {
            EVENT.take();
            unsafe { SendMessageW(receiver, message, Some(WPARAM(arg)), Some(LPARAM(param))) };
        }
        unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) }
    }
    assert!(alive(c) && alive(receiver) && OLD.get().is_none());
    let proc = hook as *const () as isize;
    let old = unsafe { SetWindowLongPtrW(c, GWLP_WNDPROC, proc) };
    assert_ne!(old, 0);
    OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
    EVENT.set(Some((trigger, receiver, message, args)));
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

// Synthetic nested edit inside the same EM_GETMODIFY boundary as
// search_during_close. Operate only on this fixture's hidden controls.
fn astra_book_start_dirty(a: &Host) -> Rc<host::Entry> {
    let h = hidden_root(a, Desk);
    click(h, 202);
    let book = a.entry(Book).unwrap();
    let edit = child(book.h, 105);
    assert!(focus(edit));
    send(edit, EM_SETSEL, 0, -1);
    send(edit, EM_REPLACESEL, 1, w!("Alpha").as_ptr() as isize);
    assert_eq!(get_text(edit), "Alpha");
    assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
    a.confirm.set(false);
    click(book.h, 107);
    book
}

fn astra_book_change_during_close(a: &Host, book: &host::Entry) {
    let b = book.h;
    let edit = child(b, 105);
    send(edit, EM_SETSEL, 0, -1);
    inject(edit, EM_GETMODIFY, edit, WM_CLEAR, 0, || {
        send(b, WM_CLOSE, 0, 0);
    });
    assert!(a.live(book), "expected a declined close");
    assert_eq!(get_text(edit), "", "fixture did not change the document");
    assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);
}

#[test]
fn astra_book_edit_during_declined_close_cancels_pending() {
    with_desk(|a, h| {
        let book = astra_book_start_dirty(a);
        let b = book.h;
        let doc = book.doc.as_ref().unwrap();
        let version = doc.review_version();
        let old = start_review(&book);
        astra_book_change_during_close(a, &book);
        let after = doc.review_version();
        let pending = doc.timer_id();
        let before = get_text(child(b, 109));
        send(b, WM_TIMER, old, 0);
        let report = get_text(child(b, 109));
        assert_eq!(desk_from(a, Book), h);
        let badge = get_text(available(h, NOTICE_BUTTON));
        assert!(
            after > version && pending == 0 && report == before,
            "stale review: v={version}->{after} timer={pending} report={report} badge={badge}"
        );
        assert_unread(h, "0");
        click(h, 202);
        let fresh = start_review(&book);
        assert_ne!(old, fresh);
        send(b, WM_TIMER, fresh, 0);
        assert!(get_text(child(b, 109)).contains("Пустой критерий"));
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "1");
    });
}

#[test]
fn astra_book_edit_during_declined_close_cancels_question() {
    with_desk(|a, h| {
        let book = astra_book_start_dirty(a);
        let b = book.h;
        let doc = book.doc.as_ref().unwrap();
        let version = doc.review_version();
        click(b, 108);
        assert!(shown(child(b, 111)));
        astra_book_change_during_close(a, &book);
        assert!(!shown(child(b, 111)), "old question still visible");
        assert!(doc.review_version() > version);
        assert_eq!(doc.timer_id(), 0);
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "0");
        click(h, 202);
        let fresh = start_review(&book);
        send(b, WM_TIMER, fresh, 0);
        assert!(get_text(child(b, 109)).contains("Пустой критерий"));
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "1");
    });
}

#[test]
fn declined_close_filters_book_commands() {
    for code in [EN_MAXTEXT, EN_ERRSPACE] {
        with_desk(|a, h| {
            let book = astra_book_start_dirty(a);
            let b = book.h;
            let doc = book.doc.as_ref().unwrap();
            let edit = child(b, 105);
            let timer = start_review(&book);
            let version = doc.review_version();
            let deliver = |id: usize, event: u32, src: HWND| {
                inject_args(
                    edit,
                    EM_GETMODIFY,
                    b,
                    WM_COMMAND,
                    (id | ((event as usize) << 16), src.0 as isize),
                    || {
                        send(b, WM_CLOSE, 0, 0);
                    },
                );
                assert!(a.live(&book));
                assert_eq!(get_text(edit), "Alpha");
                assert_eq!(doc.review_version(), version);
            };
            deliver(105, code, child(b, 109));
            deliver(109, EN_CHANGE, edit);
            deliver(112, BN_CLICKED, child(b, 112));
            assert_eq!(doc.timer_id(), timer, "foreign signal or button acted");
            deliver(105, code, edit);
            assert_eq!(doc.timer_id(), 0, "input fault ignored: {code}");
            let status = get_text(child(b, 109));
            send(b, WM_TIMER, timer, 0);
            assert_eq!(get_text(child(b, 109)), status);
            assert_eq!(desk_from(a, Book), h);
            assert_unread(h, "0");
        });
    }
}

fn pending_across_close(event: u32) {
    with_desk(|a, h| {
        let book = astra_book_start_dirty(a);
        let b = book.h;
        let doc = book.doc.as_ref().unwrap();
        let edit = child(b, 105);
        let timer = start_review(&book);
        let version = doc.review_version();
        let (target, args) = if event == WM_TIMER {
            (b, (timer, 0))
        } else {
            (available(b, 112), (1, INSIDE))
        };
        inject_args(edit, EM_GETMODIFY, target, event, args, || {
            send(b, WM_CLOSE, 0, 0);
        });
        assert!(a.live(&book));
        assert_eq!(get_text(edit), "Alpha");
        assert_eq!(doc.review_version(), version);
        assert_eq!(
            doc.timer_id(),
            timer,
            "nested event consumed pending review: {event}"
        );
        assert_unread(h, "0");
        for _ in 0..2 {
            send(b, WM_TIMER, timer, 0);
        }
        assert!(get_text(child(b, 109)).contains("Нет пустых критериев"));
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "1");
    });
}

#[test]
fn declined_close_blocks_nested_button() {
    pending_across_close(WM_LBUTTONDOWN);
    pending_across_close(WM_LBUTTONDBLCLK);
}

#[test]
fn declined_close_defers_nested_tick() {
    pending_across_close(WM_TIMER);
}

#[test]
fn astra_book_declined_close_without_edit_keeps_pending() {
    with_desk(|a, h| {
        let book = astra_book_start_dirty(a);
        let b = book.h;
        let doc = book.doc.as_ref().unwrap();
        let version = doc.review_version();
        let timer = start_review(&book);
        send(b, WM_CLOSE, 0, 0);
        assert!(a.live(&book));
        assert_eq!(get_text(child(b, 105)), "Alpha");
        assert_eq!(doc.review_version(), version);
        assert_eq!(doc.timer_id(), timer);
        send(b, WM_TIMER, timer, 0);
        assert!(get_text(child(b, 109)).contains("Нет пустых критериев"));
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "1");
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

// Native 13.1: neighbouring focus and keyboard cases.
#[test]
fn return_from_book_preserves_open_center() {
    with_desk(|a, h| {
        for populated in [false, true] {
            if populated {
                a.desk.notify_review(a.entry(Book).unwrap().epoch, 1);
            }
            click(h, NOTICE_BUTTON);
            let expected = available(h, if populated { NOTICE_LIST } else { 230 });
            assert_eq!(own_focus(a), expected);
            assert!(a.activate(Book));
            assert_eq!(desk_from(a, Book), h);
            let before = a.activations.get();
            assert_eq!(own_focus(a), expected, "lost center on return");
            assert_eq!(
                send(child(h, NOTICE_LIST), LB_GETCOUNT, 0, 0),
                isize::from(populated)
            );
            press(a, VK_ESCAPE);
            assert_eq!(own_focus(a), available(h, NOTICE_BUTTON));
            assert_eq!(a.activations.get(), before);
        }
        assert!(a.activate(Book));
        assert_eq!(desk_from(a, Book), h);
        assert_eq!(own_focus(a), available(h, 202));
    });
}

#[test]
fn search_reentry_during_keyboard_selection() {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "окно");
        let edit = available(h, 226);
        let list = available(h, 227);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        send(edit, EM_SETSEL, 0, -1);
        inject(list, LB_SETCURSEL, edit, WM_CLEAR, 0, || press(a, VK_DOWN));
        assert_eq!(get_text(edit), "");
        assert!(send(list, LB_GETCOUNT, 0, 0) > 2);
        assert_eq!(
            send(list, LB_GETCURSEL, 0, 0),
            0,
            "stale arrow moved selection"
        );
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Receipt));
    });
}

#[test]
fn search_reentry_during_enter_requires_new_action() {
    with_desk(|a, h| {
        let (edit, list) = astra_selected_query(a, h);
        let before = a.activations.get();
        inject(list, LB_GETCURSEL, edit, WM_CLEAR, 0, || {
            press(a, VK_RETURN)
        });
        assert_eq!(
            a.activations.get(),
            before,
            "stale enter opened a different result"
        );
        assert_eq!(get_text(edit), "");
        assert!(result_text(h, 0).starts_with("Квитанция"));
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Receipt));
    });
}

#[test]
fn search_repeated_changes_defer_and_invalidate() {
    // Two edits from the real EDIT while LISTBOX is being filled. Stop generating
    // them before dispatching the deferred update, and don't pump unrelated HWNDs.
    thread_local! {
        static OLD: Cell<WNDPROC>=const{Cell::new(None)};
        static INPUT: Cell<HWND>=const{Cell::new(HWND(std::ptr::null_mut()))};
        static COUNT: Cell<usize>=const{Cell::new(0)};
    }
    unsafe extern "system" fn hook(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == LB_RESETCONTENT
            && let Some(ch) = ['и', 'г'].get(COUNT.get())
        {
            COUNT.set(COUNT.get() + 1);
            unsafe {
                SendMessageW(
                    INPUT.get(),
                    WM_CHAR,
                    Some(WPARAM(*ch as usize)),
                    Some(LPARAM(1)),
                )
            };
        }
        unsafe { CallWindowProcW(OLD.get(), c, msg, w, l) }
    }
    with_desk(|a, h| {
        click(h, 225);
        let list = available(h, 227);
        let edit = available(h, 226);
        INPUT.set(edit);
        COUNT.set(0);
        let proc = hook as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(list, GWLP_WNDPROC, proc) };
        assert_ne!(old, 0);
        OLD.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        type_query(a, h, " ");
        assert_eq!(unsafe { SetWindowLongPtrW(list, GWLP_WNDPROC, old) }, proc);
        OLD.set(None);
        assert_eq!(get_text(edit), " иг", "repeated changes were lost");
        let before = a.activations.get();
        press(a, VK_RETURN);
        assert_eq!(a.activations.get(), before, "opened pending results");
        let mut m = MSG::default();
        let refresh = WM_APP + 0x304;
        assert!(unsafe { PeekMessageW(&mut m, Some(h), refresh, refresh, PM_REMOVE) }.as_bool());
        assert_eq!(m.hwnd, h);
        a.dispatch(&m);
        assert_eq!(
            send(list, LB_GETCOUNT, 0, 0),
            1,
            "deferred results not current"
        );
        assert!(result_text(h, 0).starts_with("Книга"));
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.activations.get(), before + 1);
    });
}

// Astra, Native 13. Reuse this module's one-shot hook and hidden windows only.
fn astra_search_nested_cancel(parent: bool) {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "книга");
        let list = available(h, 227);
        let before = a.activations.get();
        let receiver = if parent { h } else { list };
        inject(list, LB_SETCURSEL, receiver, WM_CANCELMODE, 0, || {
            queue(a, list, WM_LBUTTONDOWN, 1, INSIDE)
        });
        assert_eq!(own_focus(a), list);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "cancelled search click acted");
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(get_text(available(h, 226)), "книга");
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.activations.get(), before + 1);
        assert_eq!(a.active(), Some(Book));
    });
}

#[test]
fn astra_search_cancel_in_selection_parent() {
    astra_search_nested_cancel(true);
}

#[test]
fn astra_search_cancel_in_selection_list() {
    astra_search_nested_cancel(false);
}

fn astra_selected_query(a: &Host, h: HWND) -> (HWND, HWND) {
    click(h, 225);
    type_query(a, h, "книга");
    let edit = available(h, 226);
    let list = available(h, 227);
    assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
    assert!(result_text(h, 0).starts_with("Книга"));
    send(edit, EM_SETSEL, 0, -1);
    (edit, list)
}

#[test]
fn astra_search_change_under_mouse_does_not_redirect() {
    with_desk(|a, h| {
        let (edit, list) = astra_selected_query(a, h);
        let before = a.activations.get();
        // Clear only the selected query. No clipboard access.
        inject(list, LB_SETCURSEL, edit, WM_CLEAR, 0, || {
            queue(a, list, WM_LBUTTONDOWN, 1, INSIDE)
        });
        assert_eq!(get_text(edit), "", "fixture: query did not change");
        assert!(
            result_text(h, 0).starts_with("Квитанция"),
            "fixture: row did not change"
        );
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "release followed another row");
        assert_eq!(a.active(), Some(Desk));
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Receipt));
        assert_eq!(a.activations.get(), before + 1);
    });
}

#[test]
fn astra_search_change_during_rebuild_keeps_latest_query() {
    with_desk(|a, h| {
        let (edit, list) = astra_selected_query(a, h);
        let before = a.activations.get();
        // Trigger the normal filter path. The second change comes from the EDIT.
        inject(list, LB_RESETCONTENT, edit, WM_CLEAR, 0, || {
            send(
                h,
                WM_COMMAND,
                226 | ((EN_CHANGE as usize) << 16),
                edit.0 as isize,
            );
        });
        assert_eq!(
            get_text(edit),
            "",
            "fixture: nested change was not delivered"
        );
        assert_eq!(a.activations.get(), before);
        assert!(
            send(list, LB_GETCOUNT, 0, 0) > 1,
            "old query is still active"
        );
        assert!(result_text(h, 0).starts_with("Квитанция"));
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Receipt));
        assert_eq!(a.activations.get(), before + 1);
    });
}

#[test]
fn search_changed_while_hiding_recovers_latest_results() {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "подписи");
        let edit = available(h, 226);
        let list = available(h, 227);
        send(edit, EM_SETSEL, 0, -1);
        inject(list, WM_SHOWWINDOW, edit, WM_CLEAR, 0, || {
            parity::refuse(child(h, 201), 2, || press(a, VK_RETURN));
        });
        assert_eq!(get_text(available(h, 226)), "");
        assert_eq!(own_focus(a), edit);
        assert!(
            result_text(h, 0).starts_with("Квитанция"),
            "stale search after rollback"
        );
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Receipt));
    });
}

#[test]
fn astra_search_late_failure_hides_shortcut_flags() {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        let saved = a.desk.saved();
        click(h, 225);
        type_query(a, h, "подписи");
        let input = available(h, 226);
        assert!(FLAGS.iter().all(|&id| !shown(child(h, id))));
        let failures = parity::refused_count(child(h, 201), 2, || press(a, VK_RETURN));
        assert_eq!(failures, 2, "placement did not consume both refusals");
        assert_eq!(get_text(available(h, 226)), "подписи");
        assert_eq!(own_focus(a), input);
        assert_eq!(a.desk.saved(), saved);
        assert_eq!(writes.get(), 0);
        for id in (205..=212).chain(FLAGS) {
            assert!(!shown(child(h, id)), "editor leaked into search: {id}");
        }
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), available(h, 208));
        assert_eq!(writes.get(), 0);
    });
}

#[test]
fn astra_search_return_from_book_empty_results() {
    with_desk(|a, h| {
        click(h, 225);
        type_query(a, h, "нет совпадений");
        assert!(a.activate(Book));
        assert_eq!(desk_from(a, Book), h);
        assert_eq!(get_text(available(h, 226)), "нет совпадений");
        assert_eq!(send(available(h, 227), LB_GETCOUNT, 0, 0), 0);
        let before = a.activations.get();
        let after_return = own_focus(a);
        press(a, VK_RETURN);
        assert_eq!(
            a.activations.get(),
            before,
            "Enter opened a document with no hits"
        );
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(
            after_return,
            available(h, 226),
            "expected search edit focus"
        );
        press(a, VK_ESCAPE);
        assert_eq!(own_focus(a), available(h, 225));
    });
}

#[test]
fn search_setting_retries_one_refusal() {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        click(h, 225);
        type_query(a, h, "подписи");
        let failures = parity::refused_count(child(h, 201), 1, || press(a, VK_RETURN));
        assert_eq!(failures, 1);
        assert!(!shown(child(h, 226)), "single refusal lost retry");
        assert_eq!(own_focus(a), available(h, 208));
        assert_eq!(writes.get(), 0);
    });
}

#[test]
fn search_split_click_on_background_is_inert() {
    with_desk(|a, h| {
        let (_, list) = astra_selected_query(a, h);
        let before = a.activations.get();
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        queue(a, h, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before);
        // A second DOWN on the background could mask a lost outside UP.
        // Probe the old press immediately, before starting the reverse gesture.
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "split click opened document");
        assert_eq!(own_focus(a), list);
        queue(a, h, WM_LBUTTONDOWN, 1, INSIDE);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "reverse drag opened document");
        // Test the synchronous root handler and the queue route separately:
        // neither path should need the other to cancel an unfinished gesture.
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        send(h, WM_LBUTTONUP, 0, INSIDE);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "root release left press armed");
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        // A document window cannot cancel the press via a Desk child procedure.
        queue(a, hidden_root(a, Receipt), WM_LBUTTONUP, 0, INSIDE);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(
            a.activations.get(),
            before,
            "queued release left press armed"
        );
        for id in [226, 225] {
            queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
            send(available(h, id), WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(own_focus(a), list);
            queue(a, list, WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(
                a.activations.get(),
                before,
                "child release left search armed: {id}"
            );
        }
        // A new outside DOWN also cancels a press whose UP never arrived.
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        queue(a, h, WM_LBUTTONDOWN, 1, INSIDE);
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "outside down left press armed");
        assert_eq!(a.active(), Some(Desk));
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.activations.get(), before + 1);
    });
}

// The outer list message closes the book. Before the book EDIT reports its
// modified flag, change the query. The two hooks have separate predecessors.
fn search_during_close(trigger: u32) {
    thread_local! {
        static PREV: Cell<WNDPROC> = const { Cell::new(None) };
        static QUERY_EDIT: Cell<Option<HWND>> = const { Cell::new(None) };
    }
    unsafe extern "system" fn hook(c: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == EM_GETMODIFY
            && let Some(edit) = QUERY_EDIT.take()
        {
            unsafe { SendMessageW(edit, WM_CLEAR, None, None) };
        }
        unsafe { CallWindowProcW(PREV.get(), c, msg, w, l) }
    }
    with_desk(|a, h| {
        let book = hidden_root(a, Book);
        let b = child(book, 105);
        send(b, WM_CHAR, 'Z' as usize, 1);
        assert_ne!(send(b, EM_GETMODIFY, 0, 0), 0);
        let text = get_text(b);
        a.confirm.set(false);
        let (edit, list) = astra_selected_query(a, h);
        let before = a.activations.get();
        let proc = hook as *const () as isize;
        let old = unsafe { SetWindowLongPtrW(b, GWLP_WNDPROC, proc) };
        assert_ne!(old, 0);
        PREV.set(unsafe { std::mem::transmute::<isize, WNDPROC>(old) });
        QUERY_EDIT.set(Some(edit));
        inject(list, trigger, book, WM_CLOSE, 0, || {
            if trigger == LB_RESETCONTENT {
                send(
                    h,
                    WM_COMMAND,
                    226 | ((EN_CHANGE as usize) << 16),
                    edit.0 as isize,
                );
            } else {
                queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
            }
        });
        assert_eq!(unsafe { SetWindowLongPtrW(b, GWLP_WNDPROC, old) }, proc);
        PREV.set(None);
        assert!(QUERY_EDIT.take().is_none());
        assert_eq!(hidden_root(a, Book), book);
        assert_eq!(get_text(b), text);
        assert_ne!(send(b, EM_GETMODIFY, 0, 0), 0);
        assert_eq!(get_text(edit), "");
        if trigger == LB_SETCURSEL {
            queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        }
        assert_eq!(a.activations.get(), before, "closing redirected release");
        assert_eq!(a.active(), Some(Desk));
        assert!(
            result_text(h, 0).starts_with("Квитанция"),
            "closing swallowed query"
        );
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Receipt));
        assert_eq!(a.activations.get(), before + 1);
    });
}

#[test]
fn search_during_close_rebuild() {
    search_during_close(LB_RESETCONTENT);
}

#[test]
fn search_during_close_selection() {
    search_during_close(LB_SETCURSEL);
}

// Astra, Native 13.1. Same split gesture as the search regression, on FEED.
#[test]
fn astra_notice_split_release_requires_fresh_press() {
    with_desk(|a, h| {
        let epoch = a.entry(Book).unwrap().epoch;
        a.desk.notify_review(epoch, 1);
        let list = open_single_notice(a, h);
        let before = a.activations.get();
        queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
        queue(a, h, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(own_focus(a), list);
        assert_eq!(a.activations.get(), before);
        assert_unread(h, "1");
        // No intervening DOWN. Another DOWN could hide a stale gesture.
        queue(a, list, WM_LBUTTONUP, 0, INSIDE);
        assert_eq!(a.activations.get(), before, "orphan UP opened a notice");
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(own_focus(a), list);
        assert_unread(h, "1");
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.activations.get(), before + 1);
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "0");
    });
}

#[test]
fn notice_outside_release_routes_are_independent() {
    with_desk(|a, h| {
        a.desk.notify_review(a.entry(Book).unwrap().epoch, 1);
        let list = open_single_notice(a, h);
        let before = a.activations.get();
        let bell = available(h, NOTICE_BUTTON);
        for (route, receiver, posted) in [
            ("root", h, false),
            ("queue", hidden_root(a, Receipt), true),
            ("child", bell, false),
            ("status", direct(h, 213), false),
            ("caption", direct(h, WORKSPACE_TITLE), false),
            ("posted child", bell, true),
            ("remove", available(h, 231), false),
            ("clear", available(h, 232), false),
        ] {
            queue(a, list, WM_LBUTTONDOWN, 1, INSIDE);
            if posted {
                queue(a, receiver, WM_LBUTTONUP, 0, INSIDE);
            } else {
                send(receiver, WM_LBUTTONUP, 0, INSIDE);
            }
            assert_eq!(own_focus(a), list);
            queue(a, list, WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(a.activations.get(), before, "notice release: {route}");
            assert_eq!(a.active(), Some(Desk));
            assert_unread(h, "1");
        }
        mouse(a, list, WM_LBUTTONDOWN, WM_LBUTTONUP, 1);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.activations.get(), before + 1);
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "0");
    });
}

#[test]
fn notice_buttons_keep_direct_clicks() {
    with_desk(|a, h| {
        let epoch = a.entry(Book).unwrap().epoch;
        a.desk.notify_review(epoch, 1);
        a.desk.notify_review(epoch, 2);
        click(h, NOTICE_BUTTON);
        let list = available(h, NOTICE_LIST);
        let before = a.activations.get();
        for (id, count) in [(231, 1), (232, 0)] {
            let button = available(h, id);
            send(button, WM_LBUTTONDOWN, 1, INSIDE);
            send(button, WM_LBUTTONUP, 0, INSIDE);
            assert_eq!(
                send(list, LB_GETCOUNT, 0, 0),
                count,
                "button {id} lost click"
            );
            assert_eq!(a.activations.get(), before);
            assert_unread(h, &count.to_string());
        }
    });
}

// A local removal changes the projection without an incoming notice or a new Book.
#[test]
fn astra_notice_enter_cannot_follow_removed_row() {
    with_desk(|a, h| {
        let writes = watch_writes(a, true);
        let epoch = a.entry(Book).unwrap().epoch;
        a.desk.notify_review(epoch, 1);
        click(h, 203);
        click(h, 208);
        click(h, 209);
        assert_eq!(writes.get(), 1);
        click(h, NOTICE_BUTTON);
        let list = available(h, NOTICE_LIST);
        assert_eq!(own_focus(a), list);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        assert!(list_text(list, 0).contains("Панели"));
        assert!(list_text(list, 1).contains("Книга"));
        let before = a.activations.get();
        let remove = available(h, 231);
        inject(list, LB_GETCURSEL, remove, BM_CLICK, 0, || {
            press(a, VK_RETURN)
        });
        // Distinguish an inert injection from a successful regression test.
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1, "check nested removal");
        assert!(list_text(list, 0).contains("Книга"));
        assert_eq!(a.activations.get(), before, "Enter followed the next row");
        assert_eq!(a.active(), Some(Desk));
        assert_unread(h, "1");
        assert_eq!(own_focus(a), list, "nested removal lost list focus");
        assert_eq!(
            send(list, LB_GETCURSEL, 0, 0),
            0,
            "nested removal lost selection"
        );
        press(a, VK_RETURN);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.activations.get(), before + 1);
        assert_eq!(desk_from(a, Book), h);
        assert_unread(h, "0");
        assert_eq!(writes.get(), 1);
    });
}
