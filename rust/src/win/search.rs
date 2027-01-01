//! Search only the shell's own names. Never ask a document for its contents.
use super::*;
use windows::{
    Win32::UI::{
        Controls::{EM_EMPTYUNDOBUFFER, EM_SETLIMITTEXT},
        Input::KeyboardAndMouse::VK_F3,
    },
    core::HSTRING,
};

pub(super) const SEARCH: i32 = 225;
pub(super) const QUERY: i32 = 226;
pub(super) const RESULTS: i32 = 227;
pub(super) const WM_REFRESH_SEARCH: u32 = WM_APP + 0x304;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Document(Role, Option<u64>),
    Folder(Place),
    Setting(i32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct EscapeHint {
    epoch: u64,
    desk: u8,
    book_desk: u8,
}

impl EscapeHint {
    fn remote_book(host: &Host) -> Option<Self> {
        let book = host.entry(Role::Book)?;
        (host.live(&book) && !host.here(&book)).then(|| Self {
            epoch: book.epoch,
            desk: host.space_number(),
            book_desk: host.document_space(Role::Book),
        })
    }
}

#[derive(Default)]
pub(super) struct Search {
    pub(super) open: Cell<bool>,
    pub(super) busy: Cell<bool>,
    pub(super) reading_selection: Cell<bool>,
    folder_pending: Cell<bool>,
    pub(super) menu_press: Cell<Option<u64>>,
    revision: Cell<u64>,
    rows: RefCell<Vec<Target>>,
    pressed: Cell<Option<(usize, Target)>>,
    pub(super) gesture: Cell<u64>,
    dirty: Cell<bool>,
    posted: Cell<bool>,
    escape_hint: Cell<Option<EscapeHint>>,
}

impl Search {
    fn target(&self, index: usize) -> Option<Target> {
        // Release the borrow before the next synchronous window message.
        self.rows.borrow().get(index).copied()
    }

    pub(super) fn cancel_click(&self) {
        self.menu_press.take();
        self.gesture.set(self.gesture.get().wrapping_add(1));
        self.pressed.take();
    }

    pub(super) fn reset(&self) {
        self.open.set(false);
        self.busy.set(false);
        self.reading_selection.set(false);
        self.folder_pending.set(false);
        self.dirty.set(false);
        self.posted.set(false);
        self.clear_escape_hint();
        self.cancel_click();
        self.rows.borrow_mut().clear();
    }

    pub(super) fn clear_escape_hint(&self) {
        self.escape_hint.set(None);
    }

    pub(super) fn hint(&self) -> &'static str {
        if self.rows.borrow().is_empty() {
            "Ничего не найдено"
        } else {
            "Поиск · Enter — открыть · Esc — назад"
        }
    }
}

fn matches_query(host: &Host, query: &str) -> Vec<(String, Target)> {
    let query = query.to_lowercase();
    let mut hits = Vec::new();
    let mut add = |title: String, keywords: &str, target| {
        let name = format!("{} {keywords}", title.to_lowercase());
        if query.split_whitespace().all(|word| name.contains(word)) {
            hits.push((title, target));
        }
    };
    for (role, title, app) in [
        (Role::Receipt, "Квитанция", "просмотр"),
        (
            Role::Book,
            "Книга",
            "требования редактор проверка критериев",
        ),
    ] {
        let epoch = host.entry(role).filter(|e| host.live(e)).map(|e| e.epoch);
        let (label, kind) = if epoch.is_some() {
            (
                format!("{title} · стол {}", host.document_space(role)),
                "окно окна",
            )
        } else {
            (format!("{title} · документ"), "")
        };
        add(
            label,
            &format!("документ приложение {app} {kind}"),
            Target::Document(role, epoch),
        );
    }
    for place in Place::ALL {
        add(
            format!("{} · Проводник", place.title()),
            "папка explorer",
            Target::Folder(place),
        );
    }
    for (id, name) in [
        (SYSTEM_EDGE, "Системная полоса"),
        (ISLAND_EDGE, "Острова"),
        (SEPARATE, "Раздельные острова"),
        (CAPTIONS, "Подписи групп"),
        (CHECK_RECEIPT, "Ярлык просмотра"),
        (CHECK_BOOK, "Ярлык редактора"),
    ] {
        add(
            format!("{name} · настройки"),
            "настройка панели",
            Target::Setting(id),
        );
    }
    hits
}

impl Desk {
    fn ensure_search(&self, token: (HWND, u64)) -> bool {
        if alive(self.control(QUERY)) && alive(self.control(RESULTS)) {
            return true;
        }
        for (id, class, style) in [
            (QUERY, "EDIT", ES_AUTOHSCROLL as u32),
            (
                RESULTS,
                "LISTBOX",
                WS_VSCROLL.0 | LBS_NOINTEGRALHEIGHT as u32,
            ),
        ] {
            if !self.ready_for(token) {
                return false;
            }
            if alive(self.control(id)) {
                continue;
            }
            let c = make_child(
                token.0,
                id,
                class,
                "",
                WS_TABSTOP.0 | style,
                WS_EX_CLIENTEDGE.0,
            );
            if !alive(c) || !subclass(c) {
                for key in [QUERY, RESULTS] {
                    if self.ready_for(token) && alive(self.control(key)) {
                        // SAFETY: only our two unpublished children on the UI thread.
                        let _ = unsafe { DestroyWindow(self.control(key)) };
                    }
                }
                return false;
            }
            show(c, false);
            apply_font(c, self.fonts.get()[0]);
        }
        send(self.control(QUERY), EM_SETLIMITTEXT, 128, 0);
        self.ready_for(token)
    }

    pub(super) fn layout_search(&self, token: (HWND, u64)) -> bool {
        self.search.cancel_click();
        let p = self.plan.borrow().work;
        let dip = |n| px(n, self.dpi.get());
        let w = (p.right - p.left - dip(16)).min(dip(480));
        let h = (p.bottom - p.top - dip(16)).min(dip(288));
        if w < dip(120) || h < dip(108) {
            return false;
        }
        let x = (p.left + p.right - w) / 2;
        let y = p.top + dip(8);
        let row = dip(32);
        let gap = dip(4);
        let split = x + w - dip(64);
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        for id in CHECK_RECEIPT..=SPACES {
            if !self.ready_for(token) {
                return false;
            }
            show(self.control(id), false);
        }
        set_text(self.control(SEARCH), "Назад");
        send(self.control(RESULTS), LB_SETITEMHEIGHT, 0, row as isize);
        for (id, bounds) in [
            (QUERY, rect(x, y, split - gap, y + row)),
            (SEARCH, rect(split, y, x + w, y + row)),
            (RESULTS, rect(x, y + row + gap, x + w, y + h - row - gap)),
            (STATUS, rect(x, y + h - row, x + w, y + h)),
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

    pub(super) fn toggle_search(&self, host: &Host) {
        if self.search.busy.get()
            || self.drag.get().is_some()
            || self.workspace.menu_open.get()
            || self.placing.get()
            || self.publishing.get()
        {
            return;
        }
        if self.search.open.get() {
            self.close_search(true);
            return;
        }
        if !self.layout_ok.get() || !self.available(SEARCH) || self.view().1 {
            return;
        }
        let token = self.token();
        self.search.busy.set(true);
        self.cancel_press();
        let created = self.ensure_search(token);
        if !self.ready_for(token) {
            return;
        }
        if created {
            self.search.open.set(true);
            self.preview();
        }
        if !self.ready_for(token) {
            return;
        }
        let ok = created && self.layout_ok.get() && focus(self.control(QUERY));
        if !self.ready_for(token) {
            return;
        }
        self.search.busy.set(false);
        if ok {
            self.filter_search(host);
        } else {
            self.close_search(true);
            self.status("Поиск недоступен. Повторите.");
        }
    }

    pub(super) fn close_search(&self, restore: bool) {
        let token = self.token();
        self.search.open.set(false);
        self.search.cancel_click();
        self.search.rows.borrow_mut().clear();
        let input = self.control(QUERY);
        let list = self.control(RESULTS);
        if alive(input) {
            show(input, false);
            set_text(input, "");
            send(input, EM_EMPTYUNDOBUFFER, 0, 0);
        }
        if self.ready_for(token) && alive(list) {
            show(list, false);
            send(list, LB_RESETCONTENT, 0, 0);
        }
        if self.ready_for(token) {
            self.search.dirty.set(false);
            set_text(self.control(SEARCH), "Поиск");
            self.preview();
            if restore && self.ready_for(token) && self.available(SEARCH) {
                focus(self.control(SEARCH));
            }
        }
    }

    fn show_escape_hint(&self, host: &Host, token: (HWND, u64)) {
        let Some(hint) = EscapeHint::remote_book(host) else {
            return;
        };
        let label = self.control(STATUS);
        if !self.ready_for(token)
            || !alive(label)
            || get_text(label) != self.neutral_status()
            || !self.ready_for(token)
            || !self.layout_ok.get()
            || self.placing.get()
            || self.view().1
            || self.search.open.get()
            || self.notices.open.get()
            || !self.available(SEARCH)
            || focused() != self.control(SEARCH)
            || host.active() != Some(Role::Desk)
            || EscapeHint::remote_book(host) != Some(hint)
        {
            return;
        }
        let text = format!(
            "Книга открыта на столе {}. Найдите её через «Поиск».",
            hint.book_desk
        );
        self.status(&text);
        // WM_SETTEXT can re-enter; mark only the status that actually survived.
        if get_text(label) == text && self.ready_for(token) {
            self.search.escape_hint.set(Some(hint));
            self.sync_escape_hint(host);
        }
    }

    pub(super) fn sync_escape_hint(&self, host: &Host) {
        if let Some(hint) = self.search.escape_hint.get()
            && EscapeHint::remote_book(host) != Some(hint)
        {
            self.status("");
        }
    }

    pub(super) fn filter_search(&self, host: &Host) {
        let s = &self.search;
        if !s.open.get() {
            // While opening settings the edit is hidden, not discarded. An
            // EN_CHANGE here still matters if placement fails and we roll back.
            s.dirty.set(s.busy.get());
            return;
        }
        // EN_CHANGE may be nested inside a synchronous LISTBOX call. It must
        // invalidate the gesture even when the current projection is locked.
        s.cancel_click();
        s.dirty.set(true);
        if s.busy.replace(true) {
            return;
        }
        let token = self.token();
        for _ in 0..2 {
            s.dirty.set(false);
            self.fill_results(host, token);
            if !self.ready_for(token) {
                return;
            }
            if !s.open.get() || !s.dirty.get() {
                s.busy.set(false);
                return;
            }
        }
        // Do not recurse or activate stale rows if edits keep arriving.
        s.rows.borrow_mut().clear();
        if !s.posted.get() {
            // SAFETY: private wake-up on our live desk, no pointers or saved query.
            let posted =
                unsafe { PostMessageW(Some(token.0), WM_REFRESH_SEARCH, WPARAM(0), LPARAM(0)) }
                    .is_ok();
            s.posted.set(posted);
            if !posted {
                self.status("Не удалось обновить поиск. Измените запрос.");
            }
        }
        s.busy.set(false);
    }

    pub(super) fn resume_search(&self, host: &Host) {
        if self.search.posted.replace(false) && self.search.dirty.get() {
            self.filter_search(host);
        }
    }

    fn fill_results(&self, host: &Host, token: (HWND, u64)) {
        self.search.rows.borrow_mut().clear();
        let list = self.control(RESULTS);
        let query = get_text(self.control(QUERY));
        let revision = host.space_revision();
        let hits = matches_query(host, &query);
        send(list, LB_RESETCONTENT, 0, 0);
        let mut rows = Vec::with_capacity(hits.len());
        for (title, target) in hits {
            if !self.ready_for(token) {
                return;
            }
            let title = HSTRING::from(title.as_str());
            if send(list, LB_ADDSTRING, 0, title.as_ptr() as isize).0 != rows.len() as isize {
                send(list, LB_RESETCONTENT, 0, 0);
                self.status("Не удалось показать список.");
                return;
            }
            rows.push(target);
        }
        if !rows.is_empty() {
            send(list, LB_SETCURSEL, 0, 0);
        }
        if self.ready_for(token) && !self.search.dirty.get() {
            self.search.revision.set(revision);
            self.search.rows.replace(rows);
            self.status(self.search.hint());
        }
    }

    fn finish_search_action(&self, host: &Host, token: (HWND, u64)) {
        if self.ready_for(token) {
            self.search.busy.set(false);
            if self.search.dirty.get() {
                self.filter_search(host);
            }
        }
    }

    fn select_result(&self, host: &Host, list: HWND, index: usize) -> bool {
        let token = self.token();
        self.search.busy.set(true);
        let selected = send(list, LB_SETCURSEL, index, 0).0;
        self.finish_search_action(host, token);
        self.ready_for(token) && selected == index as isize
    }

    fn open_hit(&self, host: &Host, index: usize) {
        let token = self.token();
        let Some(target) = self.search.target(index) else {
            return;
        };
        if !self.search.open.get()
            || self.search.dirty.get()
            || !self.layout_ok.get()
            || self.placing.get()
            || self.publishing.get()
            || host.active() != Some(Role::Desk)
            || self.search.busy.replace(true)
        {
            return;
        }
        self.search.cancel_click();
        match target {
            Target::Document(role, expected) => {
                let ok = self.search.revision.get() == host.space_revision()
                    && host.activate_search(role, expected);
                if !self.ready_for(token) {
                    return;
                }
                if ok {
                    self.workspace
                        .origin
                        .set(host.entry(role).map(|w| (SEARCH, w.epoch)));
                    self.close_search(false);
                } else {
                    focus(self.control(QUERY));
                    self.status(if host.recovery_needed() {
                        "Не завершён возврат. Повторите."
                    } else {
                        "Цель недоступна. Уточните запрос."
                    });
                }
            }
            Target::Folder(place) => {
                let s = &self.search;
                let gesture = s.gesture.get();
                let from = focused();
                let list = self.control(RESULTS);
                let valid = || {
                    // LB_GETCURSEL can itself synchronously change the query.
                    self.ready_for(token)
                        && self.available(RESULTS)
                        && self.control(RESULTS) == list
                        && send(list, LB_GETCURSEL, 0, 0).0 == index as isize
                        && self.ready_for(token)
                        && self.layout_ok.get()
                        && !self.placing.get()
                        && !self.publishing.get()
                        && !self.workspace.menu_open.get()
                        && (from == list || from == self.control(QUERY))
                        && focused() == from
                        && s.open.get()
                        && !s.dirty.get()
                        && s.gesture.get() == gesture
                        && s.revision.get() == host.space_revision()
                        && s.target(index) == Some(target)
                };
                s.folder_pending.set(true);
                let outcome = host.open_folder(place, valid);
                s.folder_pending.set(false);
                if self.ready_for(token) && s.open.get() && !s.dirty.get() {
                    self.report_folder(place, outcome);
                }
            }
            Target::Setting(id) => {
                // Keep the search controls intact until the destination owns focus.
                if self.available(SETTINGS) && enabled(self.control(id)) {
                    self.search.open.set(false);
                    show(self.control(QUERY), false);
                    show(self.control(RESULTS), false);
                    self.click_command(SETTINGS, self.control(SETTINGS));
                    if !self.ready_for(token) {
                        return;
                    }
                    if self.layout_ok.get() && self.available(id) && focus(self.control(id)) {
                        self.close_search(false);
                    } else if self.ready_for(token) {
                        self.preferences.borrow_mut().cancel();
                        self.search.open.set(true);
                        self.sync_editor();
                        self.preview();
                    }
                }
                if self.ready_for(token) && self.search.open.get() {
                    focus(self.control(QUERY));
                    self.status("Настройка недоступна.");
                }
            }
        }
        self.finish_search_action(host, token);
    }

    pub(super) fn search_key(&self, host: &Host, c: HWND, msg: &MSG) -> Option<bool> {
        if msg.message != WM_KEYDOWN {
            return None;
        }
        let k = msg.wParam.0 as u16;
        if k == VK_F3.0 && !self.view().1 {
            if !repeated(msg.lParam) && focused() == c {
                if self.search.open.get() {
                    focus(self.control(QUERY));
                } else {
                    self.toggle_search(host);
                }
            }
            return Some(true);
        }
        if !self.search.open.get() {
            return None;
        }
        if c != focused() {
            return Some(true);
        }
        // Shell preparation may pump messages. Allow cancellation, not a second action.
        if self.search.busy.get() && !(k == VK_ESCAPE.0 && self.search.folder_pending.get()) {
            return Some(true);
        }
        if k == VK_ESCAPE.0 {
            if !repeated(msg.lParam) {
                let token = self.token();
                self.close_search(true);
                self.show_escape_hint(host, token);
            }
            return Some(true);
        }
        let id = self.id_of(c)?;
        if k == VK_TAB.0 {
            let order = [QUERY, RESULTS, SEARCH];
            let i = order.iter().position(|v| *v == id).unwrap_or(2);
            focus(self.control(order[(i + if host.shift() { 2 } else { 1 }) % 3]));
            return Some(true);
        }
        if !matches!(id, QUERY | RESULTS) {
            return None;
        }
        if k != VK_RETURN.0 && k != VK_DOWN.0 && k != VK_UP.0 {
            return Some(false);
        }
        // A nested repeat can arrive before Host records the initial key as held.
        // It must neither submit a second request nor invalidate the first one.
        if k == VK_RETURN.0 && repeated(msg.lParam) {
            return Some(true);
        }
        self.search.cancel_click();
        // Reading the selection is already part of the keyboard action. Unlike
        // busy, this guard must not block a nested Esc or query refresh.
        if self.search.reading_selection.replace(true) {
            return Some(true);
        }
        let gesture = self.search.gesture.get();
        let list = self.control(RESULTS);
        let selected = send(list, LB_GETCURSEL, 0, 0).0;
        self.search.reading_selection.set(false);
        if self.search.dirty.get() || self.search.gesture.get() != gesture || focused() != c {
            return Some(true);
        }
        if k == VK_RETURN.0 {
            if selected >= 0 {
                self.open_hit(host, selected as usize);
            }
        } else {
            let n = self.search.rows.borrow().len() as isize;
            if n > 0 {
                let next = (selected + if k == VK_DOWN.0 { 1 } else { -1 }).clamp(0, n - 1);
                self.select_result(host, list, next as usize);
            }
        }
        Some(true)
    }

    pub(super) fn search_mouse(
        &self,
        host: &Host,
        list: HWND,
        msg: u32,
        lp: LPARAM,
    ) -> Option<LRESULT> {
        let s = &self.search;
        if matches!(
            msg,
            WM_CANCELMODE
                | WM_KILLFOCUS
                | WM_CAPTURECHANGED
                | WM_MOUSEWHEEL
                | WM_VSCROLL
                | WM_RBUTTONDOWN
        ) {
            s.cancel_click();
        }
        if !matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK) {
            return None;
        }
        let prior = s.pressed.take();
        s.cancel_click();
        let gesture = s.gesture.get();
        if s.open.get()
            && !s.busy.get()
            && !s.dirty.get()
            && self.layout_ok.get()
            && self.available(RESULTS)
            && let Some(i) = list_hit(list, lp)
            && s.gesture.get() == gesture
            && let Some(target) = s.target(i)
        {
            if msg == WM_LBUTTONDOWN {
                if focus(list)
                    && s.gesture.get() == gesture
                    && self.select_result(host, list, i)
                    && s.gesture.get() == gesture
                    && focused() == list
                {
                    s.pressed.set(Some((i, target)));
                }
            } else if msg == WM_LBUTTONUP && prior == Some((i, target)) && focused() == list {
                self.open_hit(host, i);
            }
        }
        Some(LRESULT(0))
    }
}
