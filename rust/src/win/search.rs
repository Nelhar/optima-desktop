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

#[derive(Clone, Copy)]
enum Target {
    Document(Role, Option<u64>),
    Setting(i32),
}

#[derive(Default)]
pub(super) struct Search {
    pub(super) open: Cell<bool>,
    pub(super) busy: Cell<bool>,
    revision: Cell<u64>,
    rows: RefCell<Vec<Target>>,
    pressed: Cell<Option<usize>>,
}

impl Search {
    pub(super) fn cancel_click(&self) {
        self.pressed.take();
    }

    pub(super) fn reset(&self) {
        self.open.set(false);
        self.busy.set(false);
        self.cancel_click();
        self.rows.borrow_mut().clear();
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
            if !alive(c) || (id == RESULTS && !subclass(c)) {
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
        for id in TILE_RECEIPT..=SPACES {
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
            set_text(self.control(SEARCH), "Поиск");
            self.preview();
            if restore && self.ready_for(token) && self.available(SEARCH) {
                focus(self.control(SEARCH));
            }
        }
    }

    pub(super) fn filter_search(&self, host: &Host) {
        if !self.search.open.get() || self.search.busy.replace(true) {
            return;
        }
        let token = self.token();
        self.search.cancel_click();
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
                self.search.busy.set(false);
                return;
            }
            rows.push(target);
        }
        if !rows.is_empty() {
            send(list, LB_SETCURSEL, 0, 0);
        }
        if self.ready_for(token) {
            self.search.revision.set(revision);
            self.search.rows.replace(rows);
            self.status(self.search.hint());
            self.search.busy.set(false);
        }
    }

    fn open_hit(&self, host: &Host, index: usize) {
        let token = self.token();
        let Some(target) = self.search.rows.borrow().get(index).copied() else {
            return;
        };
        if !self.search.open.get()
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
        if self.token() == token {
            self.search.busy.set(false);
        }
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
        if c != focused() || self.search.busy.get() {
            return Some(true);
        }
        if k == VK_ESCAPE.0 {
            if !repeated(msg.lParam) {
                self.close_search(true);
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
        let list = self.control(RESULTS);
        let selected = send(list, LB_GETCURSEL, 0, 0).0;
        if k == VK_RETURN.0 {
            if !repeated(msg.lParam) && selected >= 0 {
                self.open_hit(host, selected as usize);
            }
        } else if k == VK_DOWN.0 || k == VK_UP.0 {
            let n = self.search.rows.borrow().len() as isize;
            if n > 0 {
                let next = (selected + if k == VK_DOWN.0 { 1 } else { -1 }).clamp(0, n - 1);
                send(list, LB_SETCURSEL, next as usize, 0);
            }
        } else {
            return Some(false);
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
        if matches!(msg, WM_CANCELMODE | WM_KILLFOCUS | WM_CAPTURECHANGED) {
            self.search.cancel_click();
        }
        if !matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK) {
            return None;
        }
        if !self.search.open.get() || !self.available(RESULTS) || self.search.busy.get() {
            return Some(LRESULT(0));
        }
        let prior = self.search.pressed.take();
        if let Some(i) = list_hit(list, lp).filter(|&i| i < self.search.rows.borrow().len()) {
            if msg == WM_LBUTTONDOWN {
                if focus(list) {
                    send(list, LB_SETCURSEL, i, 0);
                    self.search.pressed.set(Some(i));
                }
            } else if msg == WM_LBUTTONUP && prior == Some(i) && focused() == list {
                self.open_hit(host, i);
            }
        }
        Some(LRESULT(0))
    }
}
