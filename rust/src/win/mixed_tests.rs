use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE;

#[test]
fn mixed_held_enter_cannot_follow_notice_after_desk_switch() {
    const BELL_ID: i32 = 228;
    const FEED_ID: i32 = 229;
    with_desk(|a, h| {
        // Fixed trace, no seed. Both documents start on desk 1, with no notices.
        let writes = watch_writes(a, true);
        let home = a.space_number();
        let receipt = a.entry(Receipt).unwrap();
        let receipt_frame = frame(receipt.h);
        let old = a.entry(Book).unwrap();
        assert_eq!(home, 1);
        assert!(a.here(&receipt) && a.here(&old));
        a.desk.notify_review(old.epoch, 1);
        send(old.h, WM_CLOSE, 0, 0);
        assert!(a.entry(Book).is_none());
        click(h, 202);
        let book = a.entry(Book).unwrap();
        assert_ne!(book.epoch, old.epoch);
        assert_eq!(desk_from(a, Book), h);
        a.desk.notify_review(book.epoch, 2);
        a.desk.notify_review(book.epoch, 3);

        let before = a.activations.get();
        click(h, BELL_ID);
        let list = available(h, FEED_ID);
        let select_closed = || {
            assert_eq!(own_focus(a), list);
            assert_eq!(send(list, LB_GETCOUNT, 0, 0), 3);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
            press(a, VK_DOWN);
            press(a, VK_DOWN);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), 2);
            assert_eq!(list_text(list, 2), "● Книга закрыта · 1");
        };
        select_closed();
        key(a, VK_RETURN, WM_KEYDOWN, false);
        assert_eq!(
            a.activations.get(),
            before,
            "closed source opened a replacement"
        );
        assert_eq!(own_focus(a), list);

        // Keep Enter held across cancel, focus loss, desk change and removal.
        press(a, VK_ESCAPE);
        assert!(!shown(list));
        assert_eq!(own_focus(a), available(h, BELL_ID));
        choose_space(a, h, 4);
        let remote = a.space_number();
        let revision = a.space_revision();
        assert_ne!(remote, home);
        assert!(!a.here(&book) && !a.here(&receipt));
        click(h, BELL_ID);
        assert_eq!(available(h, FEED_ID), list);
        select_closed();
        press(a, VK_DELETE);

        let check_inert = || {
            assert_eq!(a.activations.get(), before, "held Enter opened another row");
            assert_eq!(a.active(), Some(Desk));
            assert_eq!((a.space_number(), a.space_revision()), (remote, revision));
            assert_eq!(own_focus(a), list);
            assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
            assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
            assert_eq!(list_text(list, 0), "● Книга проверена · 3");
            assert_eq!(list_text(list, 1), "● Книга проверена · 2");
        };
        check_inert();
        key(a, VK_RETURN, WM_KEYDOWN, true);
        check_inert();
        key(a, VK_RETURN, WM_KEYUP, false);
        check_inert();

        press(a, VK_RETURN);
        assert_eq!(a.activations.get(), before + 1);
        assert_eq!(a.active(), Some(Book));
        assert_eq!(a.space_number(), home);
        assert!(a.live(&book) && a.here(&book));
        assert_eq!(own_focus(a), child(book.h, 105));
        assert!(a.live(&receipt) && a.here(&receipt));
        assert_eq!(frame(receipt.h), receipt_frame);
        assert_eq!(desk_from(a, Book), h);
        click(h, BELL_ID);
        assert_eq!(send(list, LB_GETCOUNT, 0, 0), 2);
        assert_eq!(list_text(list, 0), "● Книга проверена · 3");
        assert_eq!(list_text(list, 1), "Книга проверена · 2");
        assert_eq!(writes.get(), 0);
        assert!(a.folders.requests.borrow().is_empty());
    });
}
