//! Real, hidden Win32 controls. No global input or desktop capture.
use super::*;
use Role::*;
use windows::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL, EM_UNDO};

pub(super) fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    assert!(alive(h));
    // Synchronous dispatch only; any input buffer lives until return.
    unsafe { SendMessageW(h, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}
pub(super) fn click(h: HWND, id: i32) {
    let c = child(h, id);
    assert!(
        shown(c) && unsafe { IsWindowEnabled(c) }.as_bool(),
        "inactive {id}"
    );
    // Like native/desk_checks.hpp: activate the control before BM_CLICK.
    // Hidden top-level windows do not get the normal WM_MOUSEACTIVATE sequence.
    assert!(focus(c), "focus {id}");
    send(c, BM_CLICK, 0, 0);
}
pub(super) fn start() -> std::rc::Rc<Host> {
    let app = Host::new(true, Default::default()).expect("register");
    assert!(app.start());
    assert_eq!(app.active(), Some(Receipt));
    for r in [Receipt, Book] {
        assert!(!unsafe { IsWindowVisible(app.root(r)) }.as_bool());
    }
    app
}
#[test]
fn documents_desk_and_live_edit() {
    let app = start();
    let (a, b) = (app.root(Receipt), app.root(Book));
    assert!(get_text(child(a, 103)).contains("5 100 ₽"));
    assert!(get_text(child(a, 104)).contains("до 10 января"));
    click(a, 113);
    let desk = app.root(Desk);
    assert!(alive(desk) && !unsafe { IsWindowVisible(desk) }.as_bool());
    assert_eq!(app.active(), Some(Desk));
    app.deny_activation.set(true);
    click(desk, 202);
    assert_eq!(app.active(), Some(Desk));
    app.deny_activation.set(false);
    click(desk, 202);
    let edit = child(b, 105);
    assert_eq!(unsafe { GetFocus() }, edit);
    let before = get_text(edit);
    send(edit, EM_SETSEL, 0, 0);
    send(edit, EM_REPLACESEL, 1, w!("Правка ").as_ptr() as isize);
    let changed = get_text(edit);
    assert_ne!(before, changed);
    send(edit, EM_SETSEL, 1, 5);
    let selection = send(edit, EM_GETSEL, 0, 0);
    let frames = [frame(a), frame(b)];
    click(b, 100);
    assert!(app.paired());
    assert!(frame(b).unwrap().right <= frame(a).unwrap().left);
    click(b, 113);
    assert_eq!(app.root(Desk), desk);
    send(desk, WM_CLOSE, 0, 0);
    assert!(!alive(desk) && app.paired());
    send(b, WM_CLOSE, 0, 0);
    assert!(app.paired() && alive(b));
    click(a, 101);
    assert!(
        !app.paired(),
        "status={} actual={:?} saved={frames:?} active={:?} busy={} closing={}",
        get_text(child(a, 102)),
        [frame(a), frame(b)],
        app.active(),
        app.changing.get(),
        app.closing.get()
    );
    assert_eq!(frames, [frame(a), frame(b)]);
    assert_eq!(unsafe { GetFocus() }, edit);
    assert_eq!(child(app.root(Book), 105), edit);
    assert_eq!(get_text(edit), changed);
    assert_eq!(send(edit, EM_GETSEL, 0, 0), selection);
    assert_ne!(send(edit, EM_UNDO, 0, 0), 0);
    assert_eq!(get_text(edit), before);
    app.confirm.set(true);
    send(b, WM_CLOSE, 0, 0);
    assert!(!alive(b) && !app.quit.get());
    send(a, WM_CLOSE, 0, 0);
    assert!(app.quit.get());
}
#[test]
fn old_window_command_cannot_target_successor() {
    let app = start();
    click(app.root(Receipt), 113);
    let desk = app.root(Desk);
    let old = app.entry(Book).unwrap();
    send(old.h, WM_CLOSE, 0, 0);
    let count = app.activations.get();
    assert!(!app.switch_existing(Book, old.epoch));
    assert!(app.entry(Book).is_none());
    assert_eq!(app.activations.get(), count);
    click(desk, 202);
    let new = app.entry(Book).unwrap();
    assert_ne!(new.epoch, old.epoch);
    click(new.h, 113);
    let before = unsafe { GetFocus() };
    let count = app.activations.get();
    assert!(
        !app.switch_existing(Book, old.epoch),
        "stale task activated successor"
    );
    assert_eq!(app.activations.get(), count);
    assert_eq!(app.active(), Some(Desk));
    assert_eq!(unsafe { GetFocus() }, before);
    assert!(app.switch_existing(Book, new.epoch));
    assert_eq!(app.active(), Some(Book));
    assert_eq!(app.activations.get(), count + 1);
    app.shutdown();
}
#[test]
fn late_completion_never_crosses_book_instances() {
    let app = start();
    let b = app.root(Book);
    click(b, 107);
    click(b, 108);
    click(b, 111);
    let old = app.entry(Book).unwrap();
    let old_timer = old.doc.as_ref().unwrap().timer_id();
    assert_ne!(old_timer, 0);
    send(b, WM_CLOSE, 0, 0);
    assert!(!alive(b));
    click(app.root(Receipt), 113);
    assert!(
        alive(app.root(Desk)),
        "receipt status={} activations={} active={:?} closing={}",
        get_text(child(app.root(Receipt), 102)),
        app.activations.get(),
        app.active(),
        app.closing.get()
    );
    click(app.root(Desk), 202);
    let new = app.entry(Book).unwrap();
    assert_ne!(new.epoch, old.epoch);
    let doc = new.doc.as_ref().unwrap();
    assert_eq!(doc.timer_id(), 0);
    assert_eq!(doc.review_version(), 1);
    click(new.h, 107);
    click(new.h, 108);
    click(new.h, 111);
    let timer = doc.timer_id();
    assert_ne!(timer, 0);
    assert_ne!(timer, old_timer);
    let report = child(new.h, 109);
    let progress = get_text(report);
    send(new.h, WM_TIMER, old_timer, 0);
    assert_eq!(doc.timer_id(), timer);
    assert_eq!(get_text(report), progress);
    click(new.h, 112);
    let revoked = get_text(report);
    send(new.h, WM_TIMER, timer, 0);
    assert_eq!(get_text(report), revoked);
    assert_eq!(doc.timer_id(), 0);
    app.shutdown();
}
