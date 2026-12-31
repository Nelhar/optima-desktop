//! Compensating moves for two of our own top-level windows. Keep the original
//! snapshot available for a retry if even one compensating move is rejected.
use super::*;
use crate::model::{Pair, Restore};
use Role::*;
use host::{Entry, minimum};

#[derive(Clone, Copy)]
pub(super) struct State {
    role: Role,
    epoch: u64,
    h: HWND,
    rect: RECT,
    placement: WINDOWPLACEMENT,
    minimized: bool,
    maximized: bool,
}
impl State {
    pub(super) fn capture(app: &Host, e: &Entry) -> Option<Self> {
        if !app.live(e) || unsafe { IsWindowVisible(e.h) }.as_bool() == app.hidden() {
            return None;
        }
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe { GetWindowPlacement(e.h, &mut placement) }.ok()?;
        Some(Self {
            role: e.role,
            epoch: e.epoch,
            h: e.h,
            rect: frame(e.h)?,
            placement,
            minimized: app.minimized(e),
            maximized: unsafe { IsZoomed(e.h) }.as_bool(),
        })
    }
    pub(super) fn live(&self, app: &Host) -> bool {
        app.entry(self.role)
            .is_some_and(|e| e.epoch == self.epoch && e.h == self.h && app.live(&e))
    }
    fn place(&self, app: &Host, dst: RECT) -> bool {
        if !self.live(app) {
            return false;
        }
        if self.maximized || self.minimized {
            if app.hidden() {
                if let Some(e) = app.entry(self.role) {
                    e.minimized.set(false);
                    app.desk.update_task(app, self.role);
                }
            } else {
                let _ = unsafe { ShowWindow(self.h, SW_SHOWNOACTIVATE) };
            }
        }
        self.live(app)
            && !unsafe { IsIconic(self.h) }.as_bool()
            && !unsafe { IsZoomed(self.h) }.as_bool()
            && move_to(self.h, dst)
            && self.live(app)
            && frame(self.h) == Some(dst)
    }
    pub(super) fn restore(&self, app: &Host) -> bool {
        if !self.live(app) {
            return false;
        }
        if app.hidden() {
            // Never use SetWindowPlacement in the test host: it can show a window.
            if let Some(e) = app.entry(self.role) {
                e.minimized.set(self.minimized);
                app.desk.update_task(app, self.role);
            }
            return !unsafe { IsWindowVisible(self.h) }.as_bool()
                && move_to(self.h, self.rect)
                && self.live(app)
                && frame(self.h) == Some(self.rect);
        }
        let mut p = self.placement;
        if self.minimized {
            p.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
        } else if !self.maximized {
            p.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        }
        if unsafe { SetWindowPlacement(self.h, &p) }.is_err() || !self.live(app) {
            return false;
        }
        let Some(now) = app.entry(self.role).and_then(|e| Self::capture(app, &e)) else {
            return false;
        };
        self.minimized == now.minimized
            && self.maximized == now.maximized
            && self.placement.rcNormalPosition == now.placement.rcNormalPosition
            && (self.maximized || self.minimized || now.rect == self.rect)
    }
}
impl Host {
    pub fn paired(&self) -> bool {
        self.pair.borrow().active()
    }
    pub fn refresh_pair(&self, notice: Option<&str>) {
        let open = self.entry(Receipt).is_some() && self.entry(Book).is_some();
        let both = open && self.same_space();
        let active = self.paired();
        let text = notice.unwrap_or(if active {
            "Окна временно расположены рядом."
        } else if both {
            "Окна открыты отдельно."
        } else if open {
            "Окна на разных столах."
        } else {
            "Второе окно закрыто."
        });
        for role in [Receipt, Book] {
            let Some(w) = self.entry(role) else {
                continue;
            };
            let (side, back) = (child(w.h, 100), child(w.h, 101));
            let before = unsafe { GetFocus() };
            unsafe {
                let _ = EnableWindow(back, active);
                let _ = EnableWindow(side, !active && both);
            }
            if (before == side && (active || !both)) || (before == back && !active) {
                focus(if active {
                    back
                } else if both {
                    side
                } else {
                    child(w.h, if role == Book { 105 } else { 113 })
                });
            }
            set_text(child(w.h, 102), text);
        }
    }
    fn attach(&self, origin: Role) -> Option<bool> {
        let a = self.entry(origin)?;
        let b = self.entry(if origin == Receipt { Book } else { Receipt })?;
        if self.minimized(&a) {
            return None;
        }
        let work = self.work(a.h)?;
        let mid = work.left + (work.right - work.left) / 2;
        let dst = [
            RECT {
                right: mid - 3,
                ..work
            },
            RECT {
                left: mid + 3,
                ..work
            },
        ];
        for (role, r) in [(a.role, dst[0]), (b.role, dst[1])] {
            let need = minimum(role, a.dpi.get())?;
            if r.right - r.left < need.x || r.bottom - r.top < need.y {
                return None;
            }
        }
        if origin == Book && !focus(child(a.h, 105)) {
            return None;
        }
        let states = [State::capture(self, &a)?, State::capture(self, &b)?];
        if !self.pair.borrow_mut().begin(states) {
            return None;
        }
        let placed = states[0].place(self, dst[0]) && states[1].place(self, dst[1]);
        if !placed {
            self.restore_pair(None);
        }
        Some(placed)
    }
    pub(super) fn restore_pair(&self, closing: Option<Role>) -> bool {
        // Transaction is owned locally while calls to the OS re-enter WndProc.
        let mut tx: Pair<State> = self.pair.take();
        let Some([a, b]) = tx.saved().copied() else {
            return false;
        };
        let mut right_ok = false;
        let result = tx.release(|i, s| {
            if Some(s.role) == closing {
                return true;
            }
            let ok = s.restore(self);
            if i == 1 {
                right_ok = ok;
                return ok;
            }
            if !ok || closing.is_some() || !right_ok {
                return ok;
            }
            // Restore only the pair's relative order; never inspect foreign HWNDs.
            a.live(self)
                && b.live(self)
                && unsafe {
                    SetWindowPos(
                        b.h,
                        Some(a.h),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
                    )
                }
                .is_ok()
        });
        self.pair.replace(tx);
        result == Restore::Complete
    }
    pub fn release_for_close(&self, closing: Role) -> bool {
        if self.changing.replace(true) {
            return false;
        }
        // A failed switch may still own a snapshot of the paired layout.
        // Retry it before releasing the older transaction, never afterwards.
        let ok = self.recover_frame() && self.restore_pair(Some(closing));
        if !ok {
            self.refresh_pair(Some("Не удалось вернуть окно. Повторите возврат."));
        }
        self.changing.set(false);
        ok
    }
    pub fn pair_command(&self, origin: Role, restore: bool) -> bool {
        if origin == Desk
            || self.remote_documents()
            || self.opening.get()
            || self.closing.get()
            || restore != self.paired()
            || self.changing.replace(true)
        {
            return false;
        }
        if !self.recover_frame() {
            self.refresh_pair(Some(
                "Не удалось завершить возврат окон. Повторите действие.",
            ));
            self.changing.set(false);
            return false;
        }
        let source = self.pair.borrow().saved().map(|s| s[0]);
        let ok = if restore {
            self.restore_pair(None)
        } else {
            self.attach(origin).unwrap_or(false)
        };
        let notice = if ok {
            None
        } else if self.paired() {
            Some("Не удалось вернуть оба окна. Повторите возврат.")
        } else {
            Some("Не удалось расположить окна рядом. Проверьте доступное место.")
        };
        self.refresh_pair(notice);
        let returned = if restore
            && ok
            && let Some(s) = source
            && s.live(self)
            && let Some(e) = self.entry(s.role)
        {
            let back = self.bring(&e, child(s.h, if s.role == Book { 105 } else { 100 }));
            if !back {
                self.refresh_pair(Some("Окна возвращены, но переключить фокус не удалось."));
            }
            back
        } else {
            true
        };
        self.changing.set(false);
        ok && returned
    }
}
