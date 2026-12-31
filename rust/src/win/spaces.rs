//! Session-only desktops. Window and edit handles (including undo buffers) stay alive.
use super::*;

const DOCUMENTS: [Role; 2] = [Receipt, Book];
const NAMES: [&str; 4] = ["Стол 1", "Стол 2", "Стол 3", "Стол 4"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Spaces {
    current: u8,
    used: u8,
    owner: [u8; 2],
    revision: u64,
}
impl Default for Spaces {
    fn default() -> Self {
        Self {
            current: 0,
            used: 1,
            owner: [0; 2],
            revision: 0,
        }
    }
}
impl Spaces {
    fn contains(self, slot: u8) -> bool {
        slot < 4 && self.used & (1 << slot) != 0
    }
    fn here(self, role: Role) -> bool {
        role == Desk || self.owner[role as usize] == self.current
    }
}

impl Host {
    pub(in super::super) fn space_revision(&self) -> u64 {
        self.spaces.get().revision
    }
    pub(in super::super) fn same_space(&self) -> bool {
        let [a, b] = self.spaces.get().owner;
        a == b
    }
    pub(super) fn destination(&self, slot: u8) -> bool {
        let s = self.spaces.get();
        s.contains(slot) && s.current != slot
    }
    fn document_ids(&self) -> [Option<u64>; 2] {
        DOCUMENTS.map(|r| self.entry(r).map(|w| w.epoch))
    }
    fn commit_space(&self, mut next: Spaces) {
        next.revision = next.revision.wrapping_add(1);
        self.spaces.set(next);
    }
    pub(in super::super) fn here(&self, e: &Entry) -> bool {
        self.spaces.get().here(e.role)
    }
    pub(in super::super) fn space_number(&self) -> u8 {
        self.spaces.get().current + 1
    }
    pub(in super::super) fn document_space(&self, role: Role) -> u8 {
        assert!(matches!(role, Receipt | Book));
        self.spaces.get().owner[role as usize] + 1
    }
    pub(super) fn assign_current(&self, role: Role) {
        let mut s = self.spaces.get();
        s.owner[role as usize] = s.current;
        self.spaces.set(s);
    }
    pub(in super::super) fn remote_documents(&self) -> bool {
        DOCUMENTS
            .into_iter()
            .any(|r| self.entry(r).is_some_and(|w| !self.here(&w)))
    }

    // Run under opening/changing. Do not activate, move, restore or close windows.
    fn display(&self, state: Spaces) -> bool {
        let mut ok = true;
        for role in DOCUMENTS {
            let Some(w) = self.entry(role) else { continue };
            if !self.live(&w) {
                return false;
            }
            let want = state.here(role) && !self.hidden;
            if unsafe { IsWindowVisible(w.h) }.as_bool() != want {
                if self.hidden {
                    return false;
                }
                let flag = if want { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
                ok &= unsafe {
                    SetWindowPos(
                        w.h,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | flag,
                    )
                }
                .is_ok();
            }
            ok &= self.live(&w) && unsafe { IsWindowVisible(w.h) }.as_bool() == want;
        }
        ok
    }
    pub(super) fn restore_visibility(&self) -> bool {
        let ok = self.display(self.spaces.get());
        self.visibility_pending.set(!ok);
        ok
    }
    pub(super) fn follow(&self, w: &Entry, from: Role) -> bool {
        if self.here(w) {
            return self.bring(w, w.target(self, from));
        }
        let mut next = self.spaces.get();
        next.current = next.owner[w.role as usize];
        if self.display(next) && self.live(w) && self.bring(w, w.target(self, from)) {
            self.commit_space(next);
            true
        } else {
            self.restore_visibility();
            false
        }
    }

    // Keep ownership unchanged until both windows have reached the requested state.
    fn publish_space(&self, next: Spaces, desk: &Entry, ids: [Option<u64>; 2]) -> bool {
        if !self.display(next) || !self.live(desk) || self.document_ids() != ids {
            self.restore_visibility();
            return false;
        }
        let moved = next.owner != self.spaces.get().owner;
        self.commit_space(next);
        if moved {
            self.refresh_pair(None);
        }
        self.refresh_windows();
        true
    }

    pub(in super::super) fn move_window(&self, w: &Entry, slot: u8) -> bool {
        let Some(desk) = self.entry(Desk) else {
            return false;
        };
        if w.role == Desk
            || !self.live(w)
            || !self.here(w)
            || !self.destination(slot)
            || self.active() != Some(Desk)
            || self.opening.get()
            || self.closing.get()
            || self.changing.replace(true)
        {
            return false;
        }
        let ids = self.document_ids();
        let mut next = self.spaces.get();
        next.owner[w.role as usize] = slot;
        let paired = self.paired();
        let ok = self.recover_frame()
            && (!paired || self.restore_pair(None))
            && self.live(w)
            && self.publish_space(next, &desk, ids);
        if !ok && paired {
            self.refresh_pair(
                self.paired()
                    .then_some("Не удалось вернуть окна. Повторите возврат."),
            );
        }
        self.changing.set(false);
        ok
    }

    pub(in super::super) fn choose_space(&self, button: HWND) -> bool {
        let Some(desk) = self.entry(Desk) else {
            return false;
        };
        let old = self.spaces.get();
        let ids = self.document_ids();
        let valid = || {
            self.live(&desk)
                && self.active() == Some(Desk)
                && self.document_ids() == ids
                && self.spaces.get() == old
                && child(desk.h, 224) == button
                && shown(button)
                && !self.opening.get()
                && !self.closing.get()
                && !self.changing.get()
        };
        if !valid() {
            return false;
        }
        let free = (1..4).find(|&slot| !old.contains(slot));
        let mut items = [""; 6];
        for (i, label) in NAMES.iter().enumerate() {
            if old.contains(i as u8) {
                items[i] = label;
            }
        }
        if free.is_some() {
            items[4] = "Новый стол";
        }
        if old.current != 0 {
            items[5] = "Удалить текущий стол…";
        }
        let choice = if self.hidden {
            self.menu_choice.take()
        } else {
            let Some(r) = frame(button) else { return false };
            popup(
                desk.h,
                POINT {
                    x: r.left,
                    y: r.bottom,
                },
                &items,
                Some(old.current),
                Some(5),
            )
        };
        if !valid() {
            return false;
        }
        let mut next = old;
        match choice {
            Some(4) => {
                let Some(slot) = free else { return true };
                next.used |= 1 << slot;
                next.current = slot;
            }
            Some(5) if old.current != 0 => {
                let accepted = if self.hidden {
                    self.confirm.get()
                } else {
                    unsafe {
                        MessageBoxW(
                            Some(desk.h),
                            w!("Перенести окна на стол 1 и удалить текущий стол?"),
                            w!("Столы Optima"),
                            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                        ) == IDYES
                    }
                };
                if !valid() {
                    return false;
                }
                if !accepted {
                    return true;
                }
                for owner in &mut next.owner {
                    if *owner == old.current {
                        *owner = 0;
                    }
                }
                next.used &= !(1 << old.current);
                next.current = 0;
            }
            Some(slot) if old.contains(slot) && slot != old.current => next.current = slot,
            _ => return true,
        }
        self.changing.set(true);
        let ok = self.recover_frame() && self.publish_space(next, &desk, ids);
        self.changing.set(false);
        ok
    }
}
