use super::*;
use crate::model::{Pair, Settings};
use Role::*;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::OnceLock,
};
use windows::Win32::UI::Controls::EM_GETMODIFY;
#[path = "spaces.rs"]
mod spaces;

// One UI owner per thread. An active callback holds an Rc even when nested
// destruction removes the entry. No registry borrow survives a callback.
thread_local! {static CURRENT:RefCell<Weak<Host>>=const{RefCell::new(Weak::new())};}
fn current() -> Option<Rc<Host>> {
    CURRENT.with(|slot| slot.borrow().upgrade())
}
const CLASS: windows::core::PCWSTR = w!("Optima.Rust.Native");
fn style() -> WINDOW_STYLE {
    WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
}
fn register() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    // Class, cursor and brush belong to this module or Windows, not an instance.
    *REGISTERED.get_or_init(|| unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return false;
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: HINSTANCE(module.0),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class) != 0
    })
}
fn outer(width: i32, height: i32, dpi: u32) -> Option<POINT> {
    let mut r = RECT {
        right: px(width, dpi),
        bottom: px(height, dpi),
        ..Default::default()
    };
    unsafe { AdjustWindowRectExForDpi(&mut r, style(), false, WINDOW_EX_STYLE::default(), dpi) }
        .ok()?;
    Some(POINT {
        x: r.right - r.left,
        y: r.bottom - r.top,
    })
}
pub(super) fn minimum(role: Role, dpi: u32) -> Option<POINT> {
    match role {
        Receipt => outer(330, 275, dpi),
        Book => outer(390, 460, dpi),
        Desk => outer(400, 320, dpi),
    }
}
pub(super) struct Entry {
    pub role: Role,
    pub h: HWND,
    pub epoch: u64,
    pub dpi: Cell<u32>,
    pub doc: Option<docs::Docs>,
    pub minimized: Cell<bool>,
    ready: Cell<bool>,
    frame_ok: Cell<bool>,
}
impl Entry {
    fn resize(&self, app: &Host) {
        if !self.ready.get() {
            return;
        }
        let (dpi, ok) = (self.dpi.get(), self.frame_ok.get());
        match &self.doc {
            Some(d) => d.resize(app, dpi, ok),
            None => app.desk.resize(app, dpi, ok),
        }
    }
    fn target(&self, app: &Host, from: Role) -> HWND {
        match &self.doc {
            Some(d) => d.return_target(),
            None => app.desk.return_target(from),
        }
    }
}
type Writer = Box<dyn Fn(Settings) -> bool>;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TaskAction {
    Show,
    Minimize,
    Close,
    Move(u8),
}

#[derive(Clone, Copy)]
enum Activation {
    Launcher,
    TaskHere(u64),
    Search(Option<u64>),
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct FolderProbe {
    pub lookup_error: Cell<Option<windows::core::HRESULT>>,
    pub requests: RefCell<Vec<windows::core::GUID>>,
    pub outcome: Cell<Option<explorer::Outcome>>,
    pub preparing: Cell<Option<fn(&Host)>>,
    pub menu: Cell<Option<fn(&Host)>>,
}

pub(super) struct Host {
    #[cfg(test)]
    pub folders: FolderProbe,
    spaces: Cell<spaces::Spaces>,
    visibility_pending: Cell<bool>,
    windows: [RefCell<Option<Rc<Entry>>>; 3],
    pub desk: desk::Desk,
    pub pair: RefCell<Pair<pair::State>>,
    pub changing: Cell<bool>,
    pub closing: Cell<bool>,
    pub(super) opening: Cell<bool>,
    pending_frame: Cell<Option<pair::State>>,
    focus_failed: Cell<bool>,
    serial: Cell<u64>,
    timer: Cell<usize>,
    held: Cell<u8>,
    caller: Cell<Option<(Role, u64)>>,
    hidden: bool,
    simulated: Cell<Option<Role>>,
    pub quit: Cell<bool>,
    pub deny_activation: Cell<bool>,
    pub confirm: Cell<bool>,
    pub control: Cell<bool>,
    pub shifted: Cell<bool>,
    pub menu_choice: Cell<Option<u8>>,
    #[cfg(test)]
    pub during_task_menu: Cell<Option<fn(&Host)>>,
    pub writer: RefCell<Option<Writer>>,
    #[cfg(test)]
    pub activations: Cell<usize>,
}
impl Host {
    pub fn new(hidden: bool, initial: Settings) -> Option<Rc<Self>> {
        if current().is_some() || !register() {
            return None;
        }
        let host = Rc::new(Self {
            #[cfg(test)]
            folders: Default::default(),
            spaces: Default::default(),
            visibility_pending: Cell::new(false),
            windows: Default::default(),
            desk: desk::Desk::new(initial, !hidden && cfg!(feature = "minimal-glass")),
            pair: Default::default(),
            changing: Cell::new(false),
            closing: Cell::new(false),
            opening: Cell::new(false),
            pending_frame: Cell::new(None),
            focus_failed: Cell::new(false),
            serial: Cell::new(0),
            timer: Cell::new(0),
            held: Cell::new(0),
            caller: Cell::new(None),
            hidden,
            simulated: Cell::new(None),
            quit: Cell::new(false),
            deny_activation: Cell::new(false),
            confirm: Cell::new(false),
            control: Cell::new(false),
            shifted: Cell::new(false),
            menu_choice: Cell::new(None),
            #[cfg(test)]
            during_task_menu: Cell::new(None),
            writer: RefCell::new(None),
            #[cfg(test)]
            activations: Cell::new(0),
        });
        CURRENT.with(|slot| slot.replace(Rc::downgrade(&host)));
        Some(host)
    }
    pub fn hidden(&self) -> bool {
        self.hidden
    }
    pub fn entry(&self, role: Role) -> Option<Rc<Entry>> {
        self.windows[role as usize].borrow().clone()
    }
    pub fn root(&self, role: Role) -> HWND {
        self.entry(role).map(|w| w.h).unwrap_or_default()
    }
    fn lookup(&self, h: HWND) -> Option<Rc<Entry>> {
        ROLES
            .into_iter()
            .filter_map(|r| self.entry(r))
            .find(|w| w.h == h)
    }
    pub fn live(&self, w: &Entry) -> bool {
        self.entry(w.role)
            .is_some_and(|e| e.epoch == w.epoch && e.h == w.h)
            && alive(w.h)
    }
    pub fn active(&self) -> Option<Role> {
        if self.hidden {
            return self.simulated.get().filter(|&r| self.entry(r).is_some());
        }
        self.lookup(unsafe { GetActiveWindow() }).map(|e| e.role)
    }
    pub fn work(&self, h: HWND) -> Option<RECT> {
        if self.hidden {
            return Some(RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            });
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) }
            .as_bool()
            .then_some(info.rcWork)
    }
    fn create(&self, role: Role, from: Role) -> Option<Rc<Entry>> {
        if self.entry(role).is_some() {
            return None;
        }
        let epoch = self.serial.get().checked_add(1)?;
        self.serial.set(epoch);
        let work = self.work(self.root(from))?;
        let dpi = if self.hidden {
            96
        } else {
            unsafe { GetDpiForSystem() }
        };
        let (title, width, height) = match role {
            Receipt => (w!("Квитанция — пример · Optima Desktop"), 430, 320),
            Book => (w!("Требования — демо-книга · Optima Desktop"), 570, 555),
            Desk => (w!("Стол Optima"), 900, 560),
        };
        let size = outer(width, height, dpi)?;
        let (cx, cy) = (
            size.x.min(work.right - work.left),
            size.y.min(work.bottom - work.top),
        );
        let x = if role == Book {
            (work.right - cx - px(24, dpi)).max(work.left)
        } else {
            (work.left + px(24, dpi)).min(work.right - cx)
        };
        let y = (work.top + px(if role == Book { 56 } else { 32 }, dpi)).min(work.bottom - cy);
        // Created hidden, without pointers into the host. Early messages take
        // DefWindowProc until the handle can safely be entered in the registry.
        let h = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CLASS,
                title,
                style(),
                x,
                y,
                cx,
                cy,
                None,
                None,
                Some(HINSTANCE(GetModuleHandleW(None).ok()?.0)),
                None,
            )
        }
        .ok()?;
        let dpi = if self.hidden {
            dpi
        } else {
            unsafe { GetDpiForWindow(h) }
        };
        let w = Rc::new(Entry {
            role,
            h,
            epoch,
            dpi: Cell::new(dpi),
            doc: (role != Desk).then(|| docs::Docs::new(role)),
            ready: Cell::new(false),
            frame_ok: Cell::new(true),
            minimized: Cell::new(false),
        });
        if role != Desk {
            self.assign_current(role);
        }
        self.windows[role as usize].replace(Some(w.clone()));
        let built = match &w.doc {
            Some(d) => d.build(self, h, dpi),
            None => self.desk.build(self, h, dpi),
        };
        if !self.live(&w) {
            return None;
        }
        if !built {
            let _ = unsafe { DestroyWindow(h) };
            return None;
        }
        w.ready.set(true);
        w.resize(self);
        if role != Desk {
            self.refresh_pair(None);
        }
        // Publish the panel entry only when activate_target commits the launch.
        self.live(&w).then_some(w)
    }
    pub fn start(&self) -> bool {
        if self.create(Receipt, Receipt).is_none() || self.create(Book, Receipt).is_none() {
            self.shutdown();
            return false;
        }
        if !self.hidden {
            unsafe {
                let _ = ShowWindow(self.root(Book), SW_SHOWNOACTIVATE);
            }
        }
        self.activate(Receipt)
    }
    pub fn minimized(&self, w: &Entry) -> bool {
        if self.hidden {
            w.minimized.get()
        } else {
            unsafe { IsIconic(w.h) }.as_bool()
        }
    }
    pub fn recovery_needed(&self) -> bool {
        self.visibility_pending.get()
            || self.pending_frame.get().is_some()
            || self.focus_failed.get()
    }
    // Called only under opening/changing. Do not retain a placement for a successor.
    pub fn recover_frame(&self) -> bool {
        if self.visibility_pending.get() && !self.restore_visibility() {
            return false;
        }
        if let Some(state) = self.pending_frame.get() {
            if state.live(self) && !state.restore(self) && state.live(self) {
                return false;
            }
            self.pending_frame.set(None);
        }
        true
    }
    pub fn bring(&self, w: &Entry, target: HWND) -> bool {
        self.focus_failed.set(false);
        if !self.live(w)
            || !w.ready.get()
            || !unsafe { IsChild(w.h, target) }.as_bool()
            || !shown(target)
            || !unsafe { IsWindowEnabled(target) }.as_bool()
        {
            return false;
        }
        if self.hidden && self.deny_activation.get() {
            return false;
        }
        let previous = self.active().and_then(|r| self.entry(r));
        let old_focus = unsafe { GetFocus() };
        let snapshot = if self.minimized(w) {
            let Some(state) = pair::State::capture(self, w) else {
                return false;
            };
            Some(state)
        } else {
            None
        };
        if self.hidden {
            w.minimized.set(false);
            self.desk.update_task(self, w.role);
            self.simulated.set(Some(w.role));
        } else {
            unsafe {
                if IsIconic(w.h).as_bool() {
                    let _ = ShowWindow(w.h, SW_RESTORE);
                } else if !IsWindowVisible(w.h).as_bool() {
                    let _ = ShowWindow(w.h, SW_SHOWNORMAL);
                }
                if self.live(w)
                    && IsWindowVisible(w.h).as_bool()
                    && !IsIconic(w.h).as_bool()
                    && GetActiveWindow() != w.h
                {
                    let _ = SetActiveWindow(w.h);
                }
            }
        }
        let active = || {
            self.live(w)
                && self.active() == Some(w.role)
                && !self.minimized(w)
                && (self.hidden || unsafe { IsWindowVisible(w.h) }.as_bool())
        };
        if active() && unsafe { IsChild(w.h, target) }.as_bool() && focus(target) && active() {
            return true;
        }

        // Restoration can succeed before focus fails. Compensate only on the
        // original instances; never turn a failed switch into a successful one.
        if let Some(state) = snapshot
            && self.live(w)
            && !self.minimized(w)
        {
            self.pending_frame.set(Some(state));
            self.recover_frame();
        }
        if self.hidden {
            self.simulated.set(None);
        }
        if let Some(source) = previous
            && self.live(&source)
            && !self.minimized(&source)
        {
            if self.hidden {
                self.simulated.set(Some(source.role));
            } else if unsafe { IsWindowVisible(source.h) }.as_bool() {
                let _ = unsafe { SetActiveWindow(source.h) };
            }
            // Retry focus immediately, not on a later gesture which could be
            // meant for a different control. Never steal it from another app.
            let restored = (0..2).any(|_| {
                self.live(&source)
                    && self.active() == Some(source.role)
                    && unsafe { IsChild(source.h, old_focus) }.as_bool()
                    && focus(old_focus)
                    && self.live(&source)
                    && self.active() == Some(source.role)
            });
            self.focus_failed.set(!restored);
        }
        false
    }
    fn refresh_windows(&self) {
        if self
            .entry(Desk)
            .is_some_and(|w| w.ready.get() && self.live(&w))
        {
            self.desk.sync_windows(self);
        }
    }
    pub fn activate(&self, role: Role) -> bool {
        self.activate_target(role, Activation::Launcher)
    }
    pub fn switch_existing(&self, role: Role, epoch: u64) -> bool {
        role != Desk && self.activate_target(role, Activation::TaskHere(epoch))
    }
    pub(super) fn activate_search(&self, role: Role, expected: Option<u64>) -> bool {
        role != Desk && self.activate_target(role, Activation::Search(expected))
    }
    fn activate_target(&self, role: Role, mode: Activation) -> bool {
        let valid = |existing: Option<&Entry>| {
            let matches_epoch = |epoch| existing.is_some_and(|w| w.epoch == epoch && self.live(w));
            match mode {
                Activation::Launcher => true,
                Activation::TaskHere(epoch) => {
                    matches_epoch(epoch) && existing.is_some_and(|w| self.here(w))
                }
                Activation::Search(Some(epoch)) => matches_epoch(epoch),
                Activation::Search(None) => existing.is_none(),
            }
        };
        if !matches!(mode, Activation::Launcher) && !valid(self.entry(role).as_deref()) {
            return false;
        }
        if self.closing.get() || self.changing.get() || self.opening.replace(true) {
            return false;
        }
        if !self.recover_frame() {
            self.opening.set(false);
            return false;
        }
        // Recovery can deliver window messages; use the revalidated entry for activation.
        let existing = self.entry(role);
        if !valid(existing.as_deref()) {
            self.opening.set(false);
            return false;
        }
        #[cfg(test)]
        self.activations.set(self.activations.get() + 1);
        let from = self.active().unwrap_or(Receipt);
        let source = self.entry(from);
        let launching = existing.is_none();
        let target = if launching && !(self.hidden && self.deny_activation.get()) {
            // Rotate the hidden task HWND before publishing a new instance.
            if self.entry(Desk).is_some() && !self.desk.prepare_task(role) {
                None
            } else {
                self.create(role, from)
            }
        } else {
            existing
        };
        let ok = target.as_ref().is_some_and(|e| self.follow(e, from));
        if !ok
            && launching
            && let Some(e) = target
            && self.live(&e)
        {
            // Only our uncommitted instance, never an existing document or successor.
            let _ = unsafe { DestroyWindow(e.h) };
            if role != Desk {
                self.refresh_pair(None);
            }
        }
        if ok && role == Desk && from != Desk {
            self.caller.set(source.map(|e| (from, e.epoch)));
        }
        self.refresh_windows();
        self.opening.set(false);
        ok
    }
    pub fn minimize_task(&self, w: &Entry) -> bool {
        if w.role == Desk
            || !self.here(w)
            || !self.live(w)
            || self.paired()
            || self.minimized(w)
            || self.pending_frame.get().is_some()
            || self.visibility_pending.get()
            || self.opening.get()
            || self.closing.get()
            || self.changing.replace(true)
        {
            return false;
        }
        if self.hidden {
            w.minimized.set(true);
            self.desk.update_task(self, w.role);
        } else {
            // Return value reports previous visibility, not success. Keep Desk active.
            let _ = unsafe { ShowWindow(w.h, SW_SHOWMINNOACTIVE) };
        }
        self.changing.set(false);
        self.live(w) && self.minimized(w)
    }

    // Cancellation is a handled choice, not a placement failure.
    pub fn close(&self, w: &Entry) -> bool {
        if !self.here(w) {
            return false;
        }
        if w.role == Desk && self.remote_documents() {
            self.desk.space_notice();
            return false;
        }
        if !self.live(w) || self.changing.get() || self.opening.get() || self.closing.replace(true)
        {
            return false;
        }
        let was_active = self.active() == Some(w.role);
        let dirty = w.role == Book
            && unsafe { SendMessageW(child(w.h, 105), EM_GETMODIFY, None, None) }.0 != 0;
        let allowed = !dirty
            || if self.hidden {
                self.confirm.get()
            } else {
                unsafe {
                    MessageBoxW(
                        Some(w.h),
                        w!("Правки существуют только в памяти. Закрыть книгу и потерять правки?"),
                        w!("Несохранённые правки"),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    ) == IDYES
                }
            };
        if allowed
            && self.live(w)
            && (w.role == Desk || !self.paired() || self.release_for_close(w.role))
            && self.live(w)
        {
            let caller = self.caller.get();
            if unsafe { DestroyWindow(w.h) }.is_ok() {
                if w.role != Desk {
                    self.refresh_pair(None);
                }
                if was_active
                    && w.role == Desk
                    && let Some((role, epoch)) = caller
                    && let Some(e) = self.entry(role)
                    && self.here(&e)
                    && e.epoch == epoch
                    && !self.minimized(&e)
                {
                    self.bring(&e, e.target(self, Desk));
                }
            }
        }
        self.closing.set(false);
        !allowed || !self.live(w)
    }
    fn remove(&self, w: &Entry) {
        self.windows[w.role as usize].take();
        if self.pending_frame.get().is_some_and(|s| !s.live(self)) {
            self.pending_frame.set(None);
        }
        w.ready.set(false);
        if w.role == Desk || self.caller.get() == Some((w.role, w.epoch)) {
            self.caller.set(None);
        }
        if self.simulated.get() == Some(w.role) {
            self.simulated.set(None);
        }
        if let Some(d) = &w.doc {
            d.cleanup();
            self.refresh_windows();
        } else {
            self.desk.cleanup();
        }
        if self.windows.iter().all(|slot| slot.borrow().is_none())
            && !self.quit.replace(true)
            && !self.hidden
        {
            unsafe { PostQuitMessage(0) };
        }
    }
    pub fn shutdown(&self) {
        self.closing.set(true);
        for role in ROLES {
            if let Some(w) = self.entry(role) {
                let _ = unsafe { DestroyWindow(w.h) };
            }
        }
    }
    pub fn ctrl(&self) -> bool {
        if self.hidden {
            self.control.get()
        } else {
            unsafe { GetKeyState(VK_CONTROL.0.into()) < 0 }
        }
    }
    pub fn shift(&self) -> bool {
        if self.hidden {
            self.shifted.get()
        } else {
            unsafe { GetKeyState(VK_SHIFT.0.into()) < 0 }
        }
    }
    pub fn next_timer(&self) -> usize {
        let Some(n) = self.timer.get().checked_add(1) else {
            return 0;
        };
        self.timer.set(n);
        n
    }
    pub fn commit(&self, s: Settings) -> bool {
        s.valid() && (!self.hidden || self.writer.borrow().as_ref().is_none_or(|write| write(s)))
    }
    pub fn folder_menu(&self, button: HWND, at: Option<POINT>) -> Option<explorer::Place> {
        let places = explorer::Place::ALL;
        let choice = if self.hidden {
            let choice = self.menu_choice.take();
            #[cfg(test)]
            if let Some(callback) = self.folders.menu.take() {
                callback(self);
            }
            choice
        } else {
            let r = frame(button)?;
            let p = at.unwrap_or(POINT {
                x: r.left,
                y: r.bottom,
            });
            let labels = places.map(|p| format!("{} · Проводник", p.title()));
            popup(
                self.root(Desk),
                p,
                &labels.each_ref().map(String::as_str),
                None,
                None,
            )
        };
        places.get(usize::from(choice?)).copied()
    }

    pub fn open_folder(
        &self,
        place: explorer::Place,
        current: impl Fn() -> bool,
    ) -> explorer::Outcome {
        use explorer::Outcome;
        let valid = || {
            current()
                && !self.quit.get()
                && !self.changing.get()
                && !self.opening.get()
                && !self.closing.get()
                && self.active() == Some(Desk)
        };
        if !valid() {
            return Outcome::Cancelled;
        }
        #[cfg(not(test))]
        if !self.hidden {
            return explorer::open(self.root(Desk), place, valid);
        }
        // A hidden process must never even resolve a real folder.
        #[cfg(test)]
        if self.hidden {
            return explorer::probe(
                self.root(Desk),
                place,
                valid,
                || {
                    if let Some(callback) = self.folders.preparing.take() {
                        callback(self);
                    }
                    self.folders.lookup_error.take().unwrap_or_default()
                },
                |id| {
                    self.folders.requests.borrow_mut().push(id);
                    self.folders.outcome.take().unwrap_or(Outcome::Accepted)
                },
            );
        }
        Outcome::Unavailable
    }

    pub fn task_menu(
        &self,
        button: HWND,
        at: Option<POINT>,
        minimized: bool,
        paired: bool,
    ) -> Option<TaskAction> {
        use TaskAction::*;
        let can_minimize = !minimized && !paired;
        // The indices are command IDs, not row positions. Omitting Minimize
        // must never turn a stale Minimize choice into Close.
        let mut labels = [""; 7];
        labels[..3].copy_from_slice(&[
            if minimized {
                "Восстановить"
            } else {
                "Показать"
            },
            if can_minimize { "Свернуть" } else { "" },
            "Закрыть",
        ]);
        for (i, label) in ["На стол 1", "На стол 2", "На стол 3", "На стол 4"]
            .into_iter()
            .enumerate()
        {
            if self.destination(i as u8) {
                labels[3 + i] = label;
            }
        }
        let choice = if self.hidden {
            let choice = self.menu_choice.take();
            #[cfg(test)]
            if let Some(callback) = self.during_task_menu.take() {
                callback(self);
            }
            choice
        } else {
            let r = frame(button)?;
            let p = at.unwrap_or(POINT {
                x: r.left,
                y: r.bottom,
            });
            popup(self.root(Desk), p, &labels, None, Some(2))
        };
        match choice? {
            0 => Some(Show),
            1 if can_minimize => Some(Minimize),
            2 => Some(Close),
            id @ 3..=6 if self.destination(id - 3) => Some(Move(id - 3)),
            _ => None,
        }
    }

    pub fn tile_menu(&self, owner: HWND, id: i32, at: Option<POINT>) -> Option<u8> {
        let role = match id {
            218 => Receipt,
            219 => Book,
            _ => return None,
        };
        let desk = self.entry(Desk)?;
        let button = child(desk.h, id);
        if (owner != desk.h && owner != button) || !shown(button) {
            return None;
        }
        let epoch = self.entry(role).map(|w| w.epoch);
        let choice = if self.hidden {
            self.menu_choice.take().filter(|&v| v <= 1)
        } else {
            let r = frame(button)?;
            let p = at.unwrap_or(POINT {
                x: r.left,
                y: r.bottom,
            });
            popup(desk.h, p, &["Открыть", "Скрыть со стола"], None, None)
        };
        // TrackPopupMenu pumps messages. Neither handle nor role alone is identity.
        if !self.live(&desk)
            || button != child(desk.h, id)
            || !shown(button)
            || epoch != self.entry(role).map(|w| w.epoch)
        {
            return None;
        }
        choice
    }
    pub fn menu(&self, owner: HWND, id: i32, checked: u8, at: Option<POINT>) -> Option<u8> {
        if !matches!(id, 201 | 202) {
            return None;
        }
        let desk = self.entry(Desk)?;
        let button = child(desk.h, id);
        if owner != desk.h && owner != button {
            return None;
        }
        if self.hidden {
            return self.menu_choice.take().filter(|&v| v <= 2);
        }
        let r = frame(button)?;
        let p = at.unwrap_or(POINT {
            x: r.left,
            y: r.bottom,
        });
        // OP03 stores auto=0, colour=1, mono=2; the reset action comes last.
        const MODES: [u8; 3] = [1, 2, 0];
        let choice = popup(
            desk.h,
            p,
            &["Оригинальный цвет", "Всегда моно", "Как у всех"],
            MODES
                .iter()
                .position(|&mode| mode == checked)
                .map(|i| i as u8),
            None,
        )
        .and_then(|i| MODES.get(i as usize).copied());
        if !self.live(&desk) || button != child(desk.h, id) {
            return None;
        }
        choice
    }
    pub fn route(&self, msg: &MSG) -> bool {
        self.desk.outside_list_edge(msg.hwnd, msg.message);
        // Native BN_CLICKED is synchronous. A posted permission notification
        // cannot establish user consent, even if its control is still alive.
        if msg.message == WM_COMMAND
            && msg.wParam.0 & 0xffff == 111
            && self.entry(Book).is_some_and(|book| book.h == msg.hwnd)
        {
            return true;
        }
        if msg.hwnd != HWND::default() && !alive(msg.hwnd) {
            return true;
        }
        // A posted BM_CLICK has no originating epoch. Only the synchronous
        // button path may bind a panel command to a live window.
        if msg.message == BM_CLICK
            && msg.hwnd != HWND::default()
            && self
                .entry(Book)
                .is_some_and(|book| child(book.h, 111) == msg.hwnd)
        {
            return true;
        }
        if msg.message == BM_CLICK
            && let Some(desk) = self.entry(Desk)
        {
            return [220, 221, 224]
                .into_iter()
                .any(|id| msg.hwnd != HWND::default() && child(desk.h, id) == msg.hwnd);
        }
        if !matches!(
            msg.message,
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
        ) {
            return false;
        }
        let Some(w) = self.lookup(unsafe { GetAncestor(msg.hwnd, GA_ROOT) }) else {
            return false;
        };
        if !self.here(&w) {
            return true;
        }
        if !w.ready.get() {
            return false;
        }
        let bit = match msg.wParam.0 {
            13 => 1,
            32 => 2,
            _ => 0,
        };
        let held = self.held.get();
        let released = msg.message == WM_KEYUP && held & bit != 0;
        if msg.message == WM_KEYUP {
            self.held.set(held & !bit);
        }
        if msg.message == WM_KEYDOWN && bit != 0 {
            if msg.lParam.0 & (1 << 30) != 0 && held & bit != 0 {
                return true;
            }
            self.held.set(held & !bit);
        }
        let used = match &w.doc {
            Some(d) => d.key(self, msg),
            None => self.desk.key(self, msg),
        };
        if used && msg.message == WM_KEYDOWN {
            self.held.set(self.held.get() | bit);
        }
        used || released
    }
    pub fn dispatch(&self, msg: &MSG) {
        if !self.route(msg) {
            unsafe {
                let _ = TranslateMessage(msg);
                DispatchMessageW(msg);
            }
        }
    }
    fn message(&self, e: &Entry, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_NCDESTROY => {
                self.remove(e);
                return None;
            }
            WM_GETMINMAXINFO if lp.0 != 0 => {
                // The system owns this output record through the synchronous call.
                let size = minimum(e.role, e.dpi.get())?;
                unsafe {
                    (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = size;
                }
            }
            WM_DPICHANGED if lp.0 != 0 => {
                // Copy the suggested frame before SetWindowPos re-enters us.
                let r = unsafe { *(lp.0 as *const RECT) };
                let dpi = ((wp.0 >> 16) & 65535) as u32;
                if dpi == 0 {
                    return None;
                }
                e.dpi.set(dpi);
                let ok = (0..2).any(|_| self.live(e) && move_to(e.h, r) && frame(e.h) == Some(r));
                e.frame_ok.set(ok);
                if self.live(e) {
                    e.resize(self);
                }
            }
            WM_SIZE => {
                if e.role != Desk && e.ready.get() {
                    self.desk.update_task(self, e.role);
                }
                if wp.0 != SIZE_MINIMIZED as usize {
                    // A fresh user size supersedes a failed DPI suggestion.
                    // For nested WM_SIZE the outer handler verifies the final frame.
                    e.frame_ok.set(true);
                    e.resize(self);
                }
            }
            WM_SETFOCUS if e.ready.get() => {
                let from = self.caller.get().map_or(Receipt, |v| v.0);
                focus(e.target(self, from));
            }
            WM_CLOSE => {
                self.close(e);
            }
            // While confirming close, only accept invalidations from the live editors.
            WM_COMMAND
                if !e.ready.get()
                    || (self.closing.get()
                        && !match &e.doc {
                            Some(doc) => doc.invalidates_review(wp, lp),
                            None => e.role == Desk && self.desk.query_changed(wp, lp),
                        })
                    || (!self.here(e) && (wp.0 >> 16) & 0xffff == 0) => {}
            _ => {
                return match &e.doc {
                    Some(d) => d.message(self, msg, wp, lp),
                    None => self.desk.message(self, msg, wp, lp),
                };
            }
        }
        Some(LRESULT(0))
    }
}
fn popup(
    h: HWND,
    p: POINT,
    labels: &[&str],
    checked: Option<u8>,
    last: Option<usize>,
) -> Option<u8> {
    // Menu belongs to this stack frame, including cancellation and append errors.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        // Put destructive commands last without renumbering native menu IDs.
        let order = (0..labels.len()).filter(|&i| Some(i) != last).chain(last);
        let built = order.into_iter().all(|i| {
            let Some(label) = labels.get(i) else {
                return false;
            };
            if label.is_empty() {
                return true;
            }
            if Some(i) == last && AppendMenuW(menu, MF_SEPARATOR, 0, None).is_err() {
                return false;
            }
            let flag = if checked == Some(i as u8) {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
            AppendMenuW(menu, MF_STRING | flag, i + 1, &HSTRING::from(*label)).is_ok()
        });
        let result = if built {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                p.x,
                p.y,
                None,
                h,
                None,
            )
            .0
        } else {
            0
        };
        let _ = DestroyMenu(menu);
        (1..=labels.len() as i32)
            .contains(&result)
            .then(|| (result - 1) as u8)
    }
}
fn boundary<T>(f: impl FnOnce() -> T) -> T {
    // Never let an unwind cross the system ABI, nor continue in a broken UI.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| std::process::abort())
}
pub(super) fn desk_event(root: HWND, c: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    boundary(|| {
        let app = current()?;
        if root != app.root(Desk) || !alive(root) || !unsafe { IsChild(root, c) }.as_bool() {
            return None;
        }
        app.desk.button_message(&app, c, msg, wp, lp)
    })
}
unsafe extern "system" fn procedure(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    boundary(|| {
        if let Some(app) = current()
            && let Some(e) = app.lookup(h)
            && let Some(result) = app.message(&e, msg, wp, lp)
        {
            return result;
        }
        // Forward the original OS parameters, including pre-registration messages.
        unsafe { DefWindowProcW(h, msg, wp, lp) }
    })
}
pub fn run() -> bool {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let Some(app) = Host::new(false, Settings::default()) else {
        return false;
    };
    if !app.start() {
        app.shutdown();
        return false;
    }
    let mut msg = MSG::default();
    loop {
        let code = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
        if code <= 0 {
            app.shutdown();
            return code == 0 && msg.wParam.0 == 0;
        }
        app.dispatch(&msg);
    }
}
