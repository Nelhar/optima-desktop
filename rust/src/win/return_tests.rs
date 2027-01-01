//! O1: a folder action must not strand the user's live Book.
use super::*;
use windows::{
    Win32::{
        System::Threading::GetCurrentThreadId,
        UI::Controls::{EM_CANUNDO, EM_GETMODIFY, EM_GETSEL, EM_REPLACESEL, EM_SETSEL},
    },
    core::BOOL,
};

const SPACE_BUTTON: i32 = 224;
const SEARCH_BUTTON: i32 = 225;
const QUERY_EDIT: i32 = 226;
const RESULT_LIST: i32 = 227;
const STATUS: i32 = 213;
const BOOK_EDIT: i32 = 105;
const RECEIPT_FIELDS: [i32; 3] = [103, 104, 109];
const DRAFT: &str = "O1-7E91: несохранённая строка";
const FOLDER_QUERY: &str = "проводник ";

#[derive(Clone, Copy, Debug)]
enum Input {
    Keyboard,
    Mouse,
}

struct Documents {
    book: Rc<host::Entry>,
    receipt: Rc<host::Entry>,
    edit: HWND,
    original: String,
    caret: usize,
    receipt_fields: [(HWND, String); 3],
    receipt_frame: RECT,
}

impl Documents {
    fn prepare(a: &Host, h: HWND) -> Self {
        assert_eq!(a.space_number(), 1);
        // The harness starts both documents. Close its clean Receipt so the
        // subsequent open really creates it after the unsaved Book edit.
        let old_receipt = a.entry(Receipt).unwrap();
        send(hidden_root(a, Receipt), WM_CLOSE, 0, 0);
        assert!(!alive(old_receipt.h) && a.entry(Receipt).is_none());
        click(h, 202);
        assert_eq!(a.active(), Some(Book));
        let book = a.entry(Book).unwrap();
        let edit = available(hidden_root(a, Book), BOOK_EDIT);
        assert_eq!(own_focus(a), edit);
        assert_eq!(send(edit, EM_GETMODIFY, 0, 0), 0);
        let original = get_text(edit);
        assert!(!original.is_empty() && !original.contains(DRAFT));
        let line = format!("{DRAFT}\r\n");
        let wide = HSTRING::from(line.as_str());
        send(edit, EM_SETSEL, 0, 0);
        send(edit, EM_REPLACESEL, 1, wide.as_ptr() as isize);
        let caret = DRAFT.encode_utf16().count();
        send(edit, EM_SETSEL, caret, caret as isize);
        assert_eq!(get_text(edit), format!("{line}{original}"));
        assert_ne!(send(edit, EM_GETMODIFY, 0, 0), 0);

        assert_eq!(desk_from(a, Book), h);
        let before = a.activations.get();
        click(h, 201);
        assert_eq!(a.active(), Some(Receipt));
        assert_eq!(a.activations.get(), before + 1);
        let receipt = a.entry(Receipt).unwrap();
        assert_ne!(receipt.epoch, old_receipt.epoch);
        let receipt_fields = RECEIPT_FIELDS.map(|id| {
            let c = available(receipt.h, id);
            let text = get_text(c);
            assert!(!text.is_empty());
            (c, text)
        });
        assert!(receipt_fields[0].1.contains("5 100 ₽"));
        assert!(receipt_fields[1].1.contains("до 10 января"));
        let docs = Self {
            book,
            receipt_frame: frame(receipt.h).expect("Receipt frame"),
            receipt,
            edit,
            original,
            caret,
            receipt_fields,
        };
        docs.check(a, h, 1, false);
        assert_eq!(desk_from(a, Receipt), h);
        choose_space(a, h, 4); // create and visit Desk 2
        caption(h, SPACE_BUTTON, "Столы: 2");
        assert_eq!(a.space_number(), 2);
        choose_space(a, h, 0);
        docs.on_first(a, h, 1);

        let before = a.activations.get();
        a.menu_choice.set(Some(4)); // live Book task: «На стол 2»
        mouse(a, available(h, 221), WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert_eq!(a.menu_choice.get(), None);
        docs.on_first(a, h, 2);
        assert_eq!(a.activations.get(), before, "moving the Book activated it");
        docs
    }

    fn check(&self, a: &Host, h: HWND, book_space: u8, continued: bool) {
        assert!(a.live(&self.book) && a.live(&self.receipt));
        assert_eq!(hidden_root(a, Book), self.book.h);
        assert_eq!(hidden_root(a, Receipt), self.receipt.h);
        assert_eq!(hidden_root(a, Desk), h);
        assert_unique_roots([h, self.book.h, self.receipt.h]);
        assert_eq!(a.document_space(Book), book_space);
        assert_eq!(a.document_space(Receipt), 1);
        assert_eq!(a.here(&self.book), a.space_number() == book_space);
        assert_eq!(a.here(&self.receipt), a.space_number() == 1);
        assert!(!a.minimized(&self.book) && !a.minimized(&self.receipt));
        assert_eq!(available(self.book.h, BOOK_EDIT), self.edit);
        assert_ne!(send(self.edit, EM_GETMODIFY, 0, 0), 0, "lost dirty Book");
        assert_ne!(send(self.edit, EM_CANUNDO, 0, 0), 0, "lost Book undo");
        let suffix = if continued { "!" } else { "" };
        assert_eq!(
            get_text(self.edit),
            format!("{DRAFT}{suffix}\r\n{}", self.original),
            "lost or replaced Book text"
        );
        let caret = (self.caret + suffix.len()) as isize;
        assert_eq!(send(self.edit, EM_GETSEL, 0, 0), caret | (caret << 16));

        assert_eq!(frame(self.receipt.h), Some(self.receipt_frame));
        for (id, (handle, text)) in RECEIPT_FIELDS.into_iter().zip(&self.receipt_fields) {
            assert_eq!(available(self.receipt.h, id), *handle);
            assert_eq!(&get_text(*handle), text, "Receipt field {id} changed");
        }
    }

    fn on_first(&self, a: &Host, h: HWND, book_space: u8) {
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.space_number(), 1);
        caption(h, SPACE_BUTTON, "Столы: 1");
        caption(h, 220, "Квитанция");
        if book_space == 1 {
            caption(h, 221, "Книга");
        } else {
            assert!(!shown(child(h, 221)), "remote Book in local tasks");
        }
        self.check(a, h, book_space, false);
    }
}

fn assert_unique_roots(expected: [HWND; 3]) {
    // Independently of Host's registry, count Optima top-level HWNDs only on
    // this dedicated test thread. Other threads/desktops are not enumerated.
    unsafe extern "system" fn collect(h: HWND, arg: LPARAM) -> BOOL {
        let mut class = [0u16; 32];
        let len = unsafe { GetClassNameW(h, &mut class) }.max(0) as usize;
        if "Optima.Rust.Native"
            .encode_utf16()
            .eq(class[..len].iter().copied())
        {
            // SAFETY: EnumThreadWindows invokes synchronously on this thread.
            unsafe { &mut *(arg.0 as *mut Vec<HWND>) }.push(h);
        }
        BOOL(1)
    }
    let mut actual = Vec::new();
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(collect),
            LPARAM((&raw mut actual) as isize),
        );
    }
    assert_eq!(
        actual.len(),
        expected.len(),
        "duplicate or missing Optima HWND: {actual:?}"
    );
    assert!(
        expected.into_iter().all(|h| actual.contains(&h)),
        "wrong Optima HWNDs: {actual:?}"
    );
}

fn assert_requests(a: &Host, count: usize) {
    let downloads = windows::core::GUID::from_u128(FOLDERS[1].1);
    assert_eq!(
        *a.folders.requests.borrow(),
        vec![downloads; count],
        "Fake folder handoffs (including any retry or substitution)"
    );
}

fn assert_search_closed(h: HWND) {
    assert!(!shown(child(h, QUERY_EDIT)) && !shown(child(h, RESULT_LIST)));
}

fn close_search(a: &Host, h: HWND) {
    press(a, VK_ESCAPE);
    assert_search_closed(h);
    assert_eq!(own_focus(a), available(h, SEARCH_BUTTON));
}

fn return_to_book(a: &Host, h: HWND, docs: &Documents, input: Input, space: u8, requests: usize) {
    docs.on_first(a, h, space);
    let before = a.activations.get();
    match input {
        Input::Keyboard => press(a, VK_F3),
        Input::Mouse => mouse(
            a,
            available(h, SEARCH_BUTTON),
            WM_LBUTTONDOWN,
            WM_LBUTTONUP,
            1,
        ),
    }
    type_query(a, h, "книга");
    let list = available(h, RESULT_LIST);
    assert_eq!(send(list, LB_GETCOUNT, 0, 0), 1);
    assert_eq!(result_text(h, 0), format!("Книга · стол {space}"));
    assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
    assert_eq!(a.space_number(), 1);
    assert_eq!(a.active(), Some(Desk));
    assert_eq!(a.activations.get(), before);
    assert_requests(a, requests);
    match input {
        Input::Keyboard => press(a, VK_RETURN),
        Input::Mouse => {
            let mut item = RECT::default();
            let mut bounds = RECT::default();
            assert!(send(list, LB_GETITEMRECT, 0, (&raw mut item) as isize) >= 0);
            unsafe { GetClientRect(list, &mut bounds) }.unwrap();
            let x = item.left + 4;
            let y = item.top + (item.bottom - item.top) / 2;
            assert!(x >= 0 && x < item.right && x < bounds.right);
            assert!(y >= 0 && y < item.bottom && y < bounds.bottom);
            let point = x as isize | ((y as isize) << 16);
            queue(a, list, WM_LBUTTONDOWN, 1, point);
            assert_eq!(
                a.activations.get(),
                before,
                "mouse down acted before release"
            );
            assert_eq!(own_focus(a), list);
            assert_requests(a, requests);
            queue(a, list, WM_LBUTTONUP, 0, point);
        }
    }
    assert_eq!(
        a.activations.get(),
        before + 1,
        "Book activations via {input:?}"
    );
    assert_eq!(a.active(), Some(Book), "Book activation via {input:?}");
    assert_eq!(a.space_number(), space);
    assert_search_closed(h);
    assert_eq!(own_focus(a), docs.edit, "wrong return focus via {input:?}");
    docs.check(a, h, space, false);

    // No focus repair or selection reset: type into the actual focused HWND.
    queue(a, own_focus(a), WM_CHAR, '!' as usize, 1);
    assert_eq!(own_focus(a), docs.edit);
    assert_eq!(a.active(), Some(Book));
    assert_eq!(a.space_number(), space);
    assert_eq!(a.activations.get(), before + 1);
    docs.check(a, h, space, true);
    assert_requests(a, requests);
}

fn for_each_input(test: impl Fn(&Host, HWND, &Documents) -> (u8, usize)) {
    // Start from scratch for each input route so one return cannot repair the other.
    for input in [Input::Keyboard, Input::Mouse] {
        with_desk(|a, h| {
            assert!(a.hidden());
            let writes = watch_writes(a, false);
            let docs = Documents::prepare(a, h);
            assert_requests(a, 0);
            let before = a.activations.get();
            let (space, requests) = test(a, h, &docs);
            assert_eq!(
                a.activations.get(),
                before,
                "interruption activated a document"
            );
            return_to_book(a, h, &docs, input, space, requests);
            assert_eq!(writes.get(), 0, "session actions attempted an OP03 write");
        });
    }
}

fn select_downloads(a: &Host, h: HWND) -> (HWND, HWND) {
    press(a, VK_F3);
    type_query(a, h, FOLDER_QUERY);
    let input = available(h, QUERY_EDIT);
    let list = available(h, RESULT_LIST);
    assert_eq!(own_focus(a), input);
    assert_eq!(send(list, LB_GETCOUNT, 0, 0), 4);
    assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
    press(a, VK_DOWN);
    assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
    assert_eq!(result_text(h, 1), "Загрузки · Проводник");
    assert_requests(a, 0);
    (input, list)
}

fn check_folder_context(a: &Host, h: HWND, input: HWND, list: HWND) {
    assert_eq!(available(h, QUERY_EDIT), input);
    assert_eq!(available(h, RESULT_LIST), list);
    assert_eq!(own_focus(a), input);
    assert_eq!(get_text(input), FOLDER_QUERY);
    assert_eq!(send(input, EM_GETSEL, 0, 0), 1 | (5 << 16));
    assert_eq!(send(list, LB_GETCOUNT, 0, 0), 4);
    assert_eq!(send(list, LB_GETCURSEL, 0, 0), 1);
    assert_eq!(result_text(h, 1), "Загрузки · Проводник");
}

#[test]
fn o1_return_after_query_roundtrip() {
    for_each_input(|a, h, _| {
        press(a, VK_F3);
        type_query(a, h, "загрузки ");
        let list = available(h, RESULT_LIST);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        assert_eq!(result_text(h, 0), "Загрузки · Проводник");
        a.folders.preparing.set(Some(|a| {
            let input = own_focus(a);
            for value in ["документы ", "загрузки "] {
                send(input, EM_SETSEL, 0, -1);
                let text = HSTRING::from(value);
                send(input, EM_REPLACESEL, 1, text.as_ptr() as isize);
                assert_eq!(get_text(input), value, "nested query replacement failed");
            }
        }));
        press(a, VK_RETURN);
        assert!(a.folders.preparing.get().is_none());
        assert_requests(a, 0);
        assert_eq!(send(list, LB_GETCURSEL, 0, 0), 0);
        assert_eq!(result_text(h, 0), "Загрузки · Проводник");
        press(a, VK_RETURN);
        assert_requests(a, 1);
        close_search(a, h);
        (2, 1)
    });
}

#[test]
fn o1_return_after_preparing_escape() {
    for_each_input(|a, h, _| {
        let status_before = get_text(direct(h, STATUS));
        let revision = a.space_revision();
        select_downloads(a, h);
        assert_ne!(get_text(direct(h, STATUS)), status_before);
        a.folders.preparing.set(Some(|a| press(a, VK_ESCAPE)));
        press(a, VK_RETURN);
        assert!(
            a.folders.preparing.get().is_none(),
            "preparing hook not reached"
        );
        assert_requests(a, 0);
        assert_search_closed(h);
        assert_eq!(own_focus(a), available(h, SEARCH_BUTTON));
        // The return hint names the live Book, never claims an external outcome.
        caption(
            h,
            STATUS,
            "Книга открыта на столе 2. Найдите её через «Поиск».",
        );
        assert_eq!(a.space_revision(), revision);
        (2, 0)
    });
}

#[test]
fn o1_escape_hint_follows_only_a_live_remote_book() {
    with_desk(|a, h| {
        let neutral = "Щёлкните дважды или нажмите Enter, чтобы открыть.";
        let escape = || {
            press(a, VK_F3);
            assert_eq!(own_focus(a), available(h, QUERY_EDIT));
            close_search(a, h);
        };
        escape();
        caption(h, STATUS, neutral);
        choose_space(a, h, 4);
        escape();
        caption(
            h,
            STATUS,
            "Книга открыта на столе 1. Найдите её через «Поиск».",
        );
        press(a, VK_RETURN);
        assert_eq!(own_focus(a), available(h, QUERY_EDIT));
        close_search(a, h);
        let book = hidden_root(a, Book);
        send(book, WM_CLOSE, 0, 0);
        assert_eq!(hidden_root(a, Book), book);
        caption(
            h,
            STATUS,
            "Книга открыта на столе 1. Найдите её через «Поиск».",
        );
        // A remote close is blocked. Simulate loss of the clean fixture on its owner thread.
        assert_eq!(send(child(book, 105), EM_GETMODIFY, 0, 0), 0);
        unsafe { DestroyWindow(book) }.unwrap();
        assert!(a.entry(Book).is_none());
        caption(h, STATUS, neutral);
        escape();
        caption(h, STATUS, neutral);
        assert_requests(a, 0);
    });
}

#[test]
fn o1_return_after_search_menu_cancel() {
    for_each_input(|a, h, _| {
        let button = available(h, SEARCH_BUTTON);
        let status_before = get_text(direct(h, STATUS));
        let revision = a.space_revision();
        // Cancel from inside the Fake menu callback. A stale Downloads choice
        // returned by that callback must not escape to the handoff recorder.
        a.menu_choice.set(Some(1));
        a.folders.menu.set(Some(|a| {
            send(a.root(Desk), WM_CANCELMODE, 0, 0);
        }));
        mouse(a, button, WM_RBUTTONDOWN, WM_RBUTTONUP, 2);
        assert!(
            a.folders.menu.get().is_none(),
            "search folder menu not entered"
        );
        assert_eq!(a.menu_choice.get(), None);
        assert_requests(a, 0);
        assert_search_closed(h);
        assert_eq!(own_focus(a), button);
        assert_eq!(
            get_text(direct(h, STATUS)),
            status_before,
            "menu cancellation changed status"
        );
        assert_eq!(a.space_revision(), revision);
        (2, 0)
    });
}

#[test]
fn o1_return_after_downloads_denied_then_accepted() {
    for_each_input(|a, h, docs| {
        let revision = a.space_revision();
        let (input, list) = select_downloads(a, h);
        send(input, EM_SETSEL, 1, 5);
        check_folder_context(a, h, input, list);
        a.folders.outcome.set(Some(explorer::Outcome::Denied));
        press(a, VK_RETURN);
        assert_requests(a, 1);
        caption(h, STATUS, "Загрузки: доступ запрещён");
        check_folder_context(a, h, input, list);
        assert_eq!(a.space_number(), 1);
        assert_eq!(a.active(), Some(Desk));
        assert_eq!(a.space_revision(), revision);
        docs.check(a, h, 2, false);

        // No reselect or retype: only a new Enter may submit again.
        a.folders.outcome.set(Some(explorer::Outcome::Accepted));
        press(a, VK_RETURN);
        assert_requests(a, 2);
        caption(h, STATUS, "Загрузки: запрос передан");
        check_folder_context(a, h, input, list);
        close_search(a, h);
        assert_eq!(a.space_revision(), revision);
        (2, 2)
    });
}

#[test]
fn o1_return_after_unconfirmed_downloads_without_retry() {
    for_each_input(|a, h, _| {
        let revision = a.space_revision();
        let (input, list) = select_downloads(a, h);
        send(input, EM_SETSEL, 1, 5);
        a.folders.outcome.set(Some(explorer::Outcome::Unconfirmed));
        for (message, repeat) in [(WM_KEYDOWN, false), (WM_KEYDOWN, true), (WM_KEYUP, false)] {
            key(a, VK_RETURN, message, repeat);
            assert_requests(a, 1);
            caption(h, STATUS, "Загрузки: нет подтверждения");
            check_folder_context(a, h, input, list);
        }
        close_search(a, h);
        assert_eq!(a.space_revision(), revision);
        (2, 1)
    });
}

#[test]
fn o1_return_after_confirmed_desk_two_deletion() {
    for_each_input(|a, h, docs| {
        choose_space(a, h, 1);
        assert_eq!(a.space_number(), 2);
        caption(h, SPACE_BUTTON, "Столы: 2");
        caption(h, 221, "Книга");
        assert!(!shown(child(h, 220)));
        docs.check(a, h, 2, false);
        let revision = a.space_revision();
        a.confirm.set(false);
        choose_space(a, h, 5);
        assert_eq!(a.space_number(), 2);
        assert_eq!(a.space_revision(), revision, "deletion ignored refusal");
        docs.check(a, h, 2, false);

        a.confirm.set(true);
        choose_space(a, h, 5);
        a.confirm.set(false);
        docs.on_first(a, h, 1);
        let after = a.space_revision();
        assert_ne!(after, revision);
        choose_space(a, h, 1);
        assert_eq!(a.space_revision(), after, "removed Desk 2 still selectable");
        docs.on_first(a, h, 1);
        (1, 0)
    });
}
