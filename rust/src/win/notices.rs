//! Optima events only. No document text, window handles, timers or persistent records.
use super::*;
use windows::{
    Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_F3},
    core::HSTRING,
};

pub(super) const BELL: i32 = 228;
pub(super) const FEED: i32 = 229;
pub(super) const QUIET: i32 = 230;
pub(super) const REMOVE: i32 = 231;
pub(super) const CLEAR: i32 = 232;
pub(super) const BACK: i32 = 233;
const LIMIT: usize = 20;

#[derive(Clone, Copy)]
enum Source {
    Settings,
    Review { epoch: u64, version: u64 },
}
#[derive(Clone, Copy)]
struct Row {
    id: u64,
    source: Source,
    unread: bool,
}
impl Row {
    fn title(self, live_book: Option<u64>) -> String {
        let mark = if self.unread { "● " } else { "" };
        match self.source {
            Source::Settings => format!("{mark}Панели настроены"),
            Source::Review { epoch, version } if Some(epoch) != live_book => {
                format!("{mark}Книга закрыта · {version}")
            }
            Source::Review { version, .. } => format!("{mark}Книга проверена · {version}"),
        }
    }
}

enum Select {
    FirstUnread,
    Keep(Option<u64>),
    AfterRemoval(usize),
}

#[derive(Default)]
pub(super) struct Notices {
    rows: RefCell<Vec<Row>>,
    // Indexes belong to the last complete projection, not the incoming queue.
    displayed: RefCell<Vec<u64>>,
    live_book: Cell<Option<u64>>,
    gesture: Cell<u64>,
    serial: Cell<u64>,
    quiet: Cell<bool>,
    width: Cell<i32>,
    pub(super) open: Cell<bool>,
    pub(super) busy: Cell<bool>,
    pressed: Cell<Option<u64>>,
}
impl Notices {
    // Both an arrival and a change of live Book invalidate a rendered list.
    fn revision(&self) -> (u64, Option<u64>) {
        (self.serial.get(), self.live_book.get())
    }

    pub(super) fn cancel_click(&self) {
        self.gesture.set(self.gesture.get().wrapping_add(1));
        self.pressed.take();
    }
    fn row_at(&self, i: usize) -> Option<Row> {
        let id = *self.displayed.borrow().get(i)?;
        self.rows.borrow().iter().find(|r| r.id == id).copied()
    }
    pub(super) fn reset_view(&self) {
        self.open.set(false);
        self.busy.set(false);
        self.cancel_click();
        self.displayed.borrow_mut().clear();
    }
    pub(super) fn hint(&self) -> &'static str {
        if self.rows.borrow().is_empty() {
            "Уведомлений пока нет"
        } else {
            "Уведомления · ● новые"
        }
    }
}

impl Desk {
    pub(super) fn sync_notice_book(&self, host: &Host) {
        let n = &self.notices;
        let epoch = host
            .entry(Role::Book)
            .filter(|e| host.live(e))
            .map(|e| e.epoch);
        if n.live_book.replace(epoch) != epoch && n.open.get() && !n.busy.replace(true) {
            self.sync_notices(self.token(), Select::Keep(self.selection()), false);
        }
    }
    pub(in super::super) fn notify_review(&self, epoch: u64, version: u64) {
        self.push_notice(Source::Review { epoch, version });
    }
    pub(super) fn notify_settings(&self) {
        self.push_notice(Source::Settings);
    }

    fn push_notice(&self, source: Source) {
        let n = &self.notices;
        let id = n.serial.get().wrapping_add(1);
        n.serial.set(id);
        n.cancel_click();
        {
            let mut rows = n.rows.borrow_mut();
            rows.truncate(LIMIT - 1);
            rows.insert(
                0,
                Row {
                    id,
                    source,
                    unread: true,
                },
            );
        }
        // A completion can arrive before the first visit to Desk or inside a
        // synchronous Win32 callback. The outer operation projects the latest state.
        if !self.ready.get() || n.busy.replace(true) {
            return;
        }
        let token = self.token();
        self.sync_notices(token, Select::Keep(self.selection()), false);
    }

    fn update_bell(&self) {
        let n = &self.notices;
        let count = n.rows.borrow().iter().filter(|r| r.unread).count();
        let label = if n.width.get() >= px(128, self.dpi.get()) {
            if n.quiet.get() {
                "Не беспокоить".to_owned()
            } else {
                format!("Уведомления: {count}")
            }
        } else if n.width.get() >= px(76, self.dpi.get()) {
            if n.quiet.get() {
                "Тихо".to_owned()
            } else {
                format!("Новых: {count}")
            }
        } else if n.quiet.get() {
            "✉".to_owned()
        } else {
            format!("●{count}")
        };
        let c = self.control(BELL);
        if alive(c) && get_text(c) != label {
            set_text(c, &label);
        }
    }

    pub(super) fn layout_bell(&self, token: (HWND, u64), editing: bool, upright: bool) -> bool {
        if !self.ready_for(token) {
            return false;
        }
        let c = self.control(BELL);
        let dip = |x| px(x, self.dpi.get());
        let (s, g) = {
            let p = self.plan.borrow();
            (p.system, p.grips[0])
        };
        let right = s.right - dip(8);
        let bottom = s.bottom - dip(8);
        let left = if upright {
            s.left + dip(8)
        } else {
            (right - dip(152)).max(g.right + dip(4))
        };
        let top = if upright {
            (bottom - dip(42)).max(g.bottom + dip(4))
        } else {
            s.top + dip(8)
        };
        let visible = !editing && right - left >= dip(30) && bottom - top >= dip(24);
        if visible {
            self.notices.width.set(right - left);
            self.update_bell();
            if !self.ready_for(token)
                || !position(
                    c,
                    RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                )
            {
                return false;
            }
        }
        if !self.ready_for(token) {
            return false;
        }
        show(c, visible);
        true
    }

    fn ensure_notices(&self, token: (HWND, u64)) -> bool {
        for (id, title, style) in [
            (FEED, "", WS_VSCROLL.0 | LBS_NOINTEGRALHEIGHT as u32),
            (QUIET, "Не беспокоить", BS_AUTOCHECKBOX as u32),
            (REMOVE, "Удалить", 0),
            (CLEAR, "Очистить", 0),
            (BACK, "Назад", 0),
        ] {
            if !self.ready_for(token) {
                return false;
            }
            if alive(self.control(id)) {
                continue;
            }
            let (class, ex) = if id == FEED {
                ("LISTBOX", WS_EX_CLIENTEDGE.0)
            } else {
                ("BUTTON", 0)
            };
            let c = make_child(token.0, id, class, title, style | WS_TABSTOP.0, ex);
            if !alive(c) {
                return false;
            }
            show(c, false);
            if !subclass(c) {
                // SAFETY: this unpublished child was just created on the UI thread.
                let _ = unsafe { DestroyWindow(c) };
                return false;
            }
            apply_font(c, self.fonts.get()[0]);
        }
        check(self.control(QUIET), self.notices.quiet.get());
        self.ready_for(token)
    }

    pub(super) fn layout_notices(&self, token: (HWND, u64)) -> bool {
        let p = self.plan.borrow().work;
        let edge = self.saved().system;
        let dip = |x| px(x, self.dpi.get());
        let pad = dip(8);
        let w = (p.right - p.left - 2 * pad).min(dip(320));
        let h = (p.bottom - p.top - 2 * pad).min(dip(256));
        if w < dip(174) || h < dip(144) {
            return false;
        }
        let x = if edge == 3 {
            p.left + pad
        } else {
            p.right - pad - w
        };
        let y = if edge == 0 {
            p.top + pad
        } else {
            p.bottom - pad - h
        };
        let gap = dip(4);
        let row = dip(30);
        let split = x + w - dip(56);
        let mid = x + w / 2;
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        for id in CHECK_RECEIPT..=SEARCH {
            if !self.ready_for(token) {
                return false;
            }
            show(self.control(id), false);
        }
        self.notices.cancel_click();
        send(self.control(FEED), LB_SETITEMHEIGHT, 0, dip(26) as isize);
        for (id, bounds) in [
            (STATUS, rect(x, y, x + w, y + row)),
            (QUIET, rect(x, y + row, split - gap, y + 2 * row)),
            (BACK, rect(split, y + row, x + w, y + 2 * row)),
            (FEED, rect(x, y + 2 * row + gap, x + w, y + h - row - gap)),
            (REMOVE, rect(x, y + h - row, mid - gap / 2, y + h)),
            (CLEAR, rect(mid + gap / 2, y + h - row, x + w, y + h)),
        ] {
            if !self.ready_for(token)
                || !position(self.control(id), bounds)
                || !self.ready_for(token)
            {
                return false;
            }
            show(self.control(id), true);
        }
        true
    }

    fn selection(&self) -> Option<u64> {
        if !self.notices.open.get() {
            return None;
        }
        let n = &self.notices;
        let revision = n.revision();
        // Local removal does not change the arrival serial or book epoch.
        // Every rebuild cancels the gesture before replacing displayed IDs.
        let gesture = n.gesture.get();
        let i = usize::try_from(send(self.control(FEED), LB_GETCURSEL, 0, 0).0).ok()?;
        if n.revision() != revision || n.gesture.get() != gesture {
            return None;
        }
        n.displayed.borrow().get(i).copied()
    }

    fn fill_notices(&self, token: (HWND, u64), selected: Select, take_focus: bool) -> bool {
        let n = &self.notices;
        let rows = n.rows.borrow().clone();
        let list = self.control(FEED);
        n.cancel_click();
        n.displayed.borrow_mut().clear();
        send(list, LB_RESETCONTENT, 0, 0);
        for (i, row) in rows.iter().enumerate() {
            let title = HSTRING::from(row.title(n.live_book.get()).as_str());
            if !self.ready_for(token)
                || send(list, LB_ADDSTRING, 0, title.as_ptr() as isize).0 != i as isize
            {
                return false;
            }
        }
        let index = match selected {
            Select::FirstUnread => rows.iter().position(|r| r.unread).or(Some(0)),
            Select::AfterRemoval(i) => Some(i.min(rows.len().saturating_sub(1))),
            Select::Keep(id) => rows.iter().position(|r| Some(r.id) == id),
        };
        if !rows.is_empty()
            && let Some(i) = index
            && send(list, LB_SETCURSEL, i, 0).0 != i as isize
        {
            return false;
        }
        n.displayed.replace(rows.iter().map(|r| r.id).collect());
        for id in [FEED, REMOVE, CLEAR] {
            if !self.ready_for(token) {
                return false;
            }
            enable(self.control(id), !rows.is_empty());
        }
        if self.layout_ok.get() {
            self.status(n.hint());
        }
        !take_focus || focus(self.control(if rows.is_empty() { QUIET } else { FEED }))
    }

    fn sync_notices(&self, token: (HWND, u64), selected: Select, take_focus: bool) {
        let n = &self.notices;
        if !self.ready_for(token) {
            return;
        }
        let revision = n.revision();
        self.update_bell();
        if n.open.get()
            && (!self.fill_notices(token, selected, take_focus) || n.revision() != revision)
            && self.ready_for(token)
        {
            // Never route input through a partial or superseded projection.
            self.close_notices(take_focus);
            self.status("Список изменился. Откройте снова.");
            self.update_bell();
        }
        if self.token() == token {
            n.busy.set(false);
        }
    }

    fn hide_notices(&self) {
        self.notices.open.set(false);
        self.notices.cancel_click();
        for id in FEED..=BACK {
            show(self.control(id), false);
        }
    }
    pub(super) fn close_notices(&self, restore: bool) {
        let token = self.token();
        let busy = self.notices.busy.replace(true);
        self.hide_notices();
        if self.ready_for(token) {
            self.preview();
            if restore && self.ready_for(token) && self.available(BELL) {
                focus(self.control(BELL));
            }
            if self.token() == token {
                self.notices.busy.set(busy);
            }
        }
    }
    pub(super) fn notice_command(&self, id: i32) {
        let token = self.token();
        let n = &self.notices;
        if self.drag.get().is_some()
            || self.workspace.menu_open.get()
            || self.search.busy.get()
            || (matches!(id, REMOVE | CLEAR)
                && (!self.layout_ok.get() || self.placing.get() || self.publishing.get()))
            || n.busy.replace(true)
        {
            return;
        }
        if id == BELL && !n.open.get() {
            self.cancel_press();
            if self.layout_ok.get() && self.ensure_notices(token) {
                n.open.set(true);
                self.preview();
                if self.layout_ok.get() {
                    self.sync_notices(token, Select::FirstUnread, true);
                    return;
                }
            }
            if self.ready_for(token) {
                self.close_notices(true);
                self.status("Уведомления недоступны.");
            }
        } else if n.open.get() {
            match id {
                BELL | BACK => self.close_notices(true),
                QUIET => {
                    let revision = n.revision();
                    let selected = self.selection();
                    n.quiet.set(checked(self.control(QUIET)));
                    self.update_bell();
                    if n.revision() != revision {
                        self.sync_notices(token, Select::Keep(selected), false);
                        return;
                    }
                }
                REMOVE | CLEAR => {
                    let selected = self.selection();
                    let mut next = Select::Keep(selected);
                    if !self.ready_for(token) {
                        return;
                    }
                    if !self.layout_ok.get() {
                        n.busy.set(false);
                        return;
                    }
                    if id == CLEAR {
                        n.rows.borrow_mut().clear();
                    } else {
                        let mut rows = n.rows.borrow_mut();
                        if let Some(i) = rows.iter().position(|r| Some(r.id) == selected) {
                            rows.remove(i);
                            next = Select::AfterRemoval(i);
                        }
                    }
                    self.sync_notices(token, next, true);
                    return;
                }
                _ => {}
            }
        }
        if self.token() == token {
            n.busy.set(false);
        }
    }

    fn open_notice(&self, host: &Host, row: Row) {
        let token = self.token();
        let n = &self.notices;
        if !n.open.get()
            || !self.layout_ok.get()
            || self.placing.get()
            || self.publishing.get()
            || host.active() != Some(Role::Desk)
            || n.busy.replace(true)
        {
            return;
        }
        n.cancel_click();
        let mut failure = "Источник недоступен. Повторите.";
        let ok = match row.source {
            Source::Review { epoch, .. } => {
                let ok = host.activate_search(Role::Book, Some(epoch));
                if ok && self.ready_for(token) {
                    self.workspace.origin.set(Some((BELL, epoch)));
                } else if !host
                    .entry(Role::Book)
                    .is_some_and(|e| e.epoch == epoch && host.live(&e))
                {
                    failure = "Окно книги закрыто";
                }
                ok
            }
            Source::Settings => {
                if self.available(SETTINGS) && enabled(self.control(SYSTEM_EDGE)) {
                    self.hide_notices();
                    self.begin_settings(token);
                    if !self.ready_for(token) {
                        return;
                    }
                    if self.layout_ok.get()
                        && self.available(SYSTEM_EDGE)
                        && focus(self.control(SYSTEM_EDGE))
                    {
                        true
                    } else {
                        self.preferences.borrow_mut().cancel();
                        n.open.set(true);
                        self.sync_editor();
                        self.preview();
                        false
                    }
                } else {
                    false
                }
            }
        };
        if !self.ready_for(token) {
            return;
        }
        if ok {
            if let Some(hit) = n.rows.borrow_mut().iter_mut().find(|r| r.id == row.id) {
                hit.unread = false;
            }
            if n.open.get() {
                self.close_notices(false);
            }
            self.update_bell();
        } else {
            self.sync_notices(token, Select::Keep(Some(row.id)), true);
            if self.ready_for(token) && n.open.get() {
                self.status(if host.recovery_needed() {
                    "Нужен возврат. Повторите."
                } else {
                    failure
                });
            }
            return;
        }
        if self.token() == token {
            n.busy.set(false);
        }
    }

    pub(super) fn notice_key(&self, host: &Host, c: HWND, msg: &MSG) -> Option<bool> {
        if msg.message != WM_KEYDOWN {
            return None;
        }
        let n = &self.notices;
        let id = self.id_of(c)?;
        if id >= BELL && (focused() != c || !self.available(id)) {
            return Some(true);
        }
        if !n.open.get() {
            return None;
        }
        if n.busy.get() || focused() != c {
            return Some(true);
        }
        let k = msg.wParam.0 as u16;
        if k == VK_ESCAPE.0 || k == VK_F3.0 {
            if !repeated(msg.lParam) {
                self.close_notices(true);
                if k == VK_F3.0 {
                    self.toggle_search(host);
                }
            }
        } else if k == VK_TAB.0 {
            let order = [FEED, REMOVE, CLEAR, QUIET, BACK];
            let mut i = order
                .iter()
                .position(|v| *v == id)
                .unwrap_or(order.len() - 1);
            self.focus_cue();
            for _ in order {
                i = (i + if host.shift() { order.len() - 1 } else { 1 }) % order.len();
                if self.available(order[i]) && focus(self.control(order[i])) {
                    break;
                }
            }
        } else if id == FEED && (k == VK_RETURN.0 || k == VK_DELETE.0) {
            if !repeated(msg.lParam) {
                if k == VK_DELETE.0 {
                    self.notice_command(REMOVE);
                } else if let Some(id) = self.selection() {
                    let row = n.rows.borrow().iter().find(|r| r.id == id).copied();
                    if let Some(row) = row {
                        self.open_notice(host, row);
                    }
                }
            }
        } else {
            return None;
        }
        Some(true)
    }

    pub(super) fn notice_mouse(
        &self,
        host: &Host,
        list: HWND,
        msg: u32,
        lp: LPARAM,
    ) -> Option<LRESULT> {
        let n = &self.notices;
        if matches!(
            msg,
            WM_CANCELMODE | WM_KILLFOCUS | WM_CAPTURECHANGED | WM_MOUSEWHEEL | WM_VSCROLL
        ) {
            n.cancel_click();
        }
        if !matches!(
            msg,
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP
        ) {
            return None;
        }
        let prior = n.pressed.take();
        n.cancel_click();
        let gesture = n.gesture.get();
        if n.open.get()
            && !n.busy.get()
            && self.layout_ok.get()
            && self.available(FEED)
            && let Some(i) = list_hit(list, lp)
            && n.gesture.get() == gesture
            && let Some(row) = n.row_at(i)
        {
            if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN)
                && focus(list)
                && n.gesture.get() == gesture
            {
                // A completion can arrive *before* LISTBOX applies this index.
                // Defer all projection changes until its window procedure returns.
                let token = self.token();
                let revision = n.revision();
                n.busy.set(true);
                let selected = send(list, LB_SETCURSEL, i, 0).0;
                if !self.ready_for(token) {
                    return Some(LRESULT(0));
                }
                if n.revision() != revision {
                    self.sync_notices(token, Select::Keep(Some(row.id)), false);
                    return Some(LRESULT(0));
                }
                n.busy.set(false);
                if msg == WM_LBUTTONDOWN && selected == i as isize && n.gesture.get() == gesture {
                    n.pressed.set(Some(row.id));
                }
            } else if msg == WM_LBUTTONUP && prior == Some(row.id) && focused() == list {
                self.open_notice(host, row);
            }
        }
        Some(LRESULT(0))
    }
}
