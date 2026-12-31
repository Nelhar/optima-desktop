//! Native 04 controls; the Desk owns their transaction and the Host owns documents.
use super::*;
use windows::Win32::{Graphics::Gdi::DrawFocusRect, UI::Controls::ODS_FOCUS};

pub(super) const CHECK_RECEIPT: i32 = 216;
pub(super) const CHECK_BOOK: i32 = 217;
pub(super) const TILE_RECEIPT: i32 = 218;
pub(super) const TILE_BOOK: i32 = 219;
pub(super) const WINDOW_RECEIPT: i32 = 220;
pub(super) const WINDOW_BOOK: i32 = 221;
pub(super) const WORKSPACE_LABEL: i32 = 222;
pub(super) const WINDOWS_LABEL: i32 = 223;
pub(super) const SPACES: i32 = 224;

const ROLES: [Role; 2] = [Role::Receipt, Role::Book];

pub(super) fn tile_index(id: i32) -> Option<usize> {
    match id {
        TILE_RECEIPT => Some(0),
        TILE_BOOK => Some(1),
        _ => None,
    }
}

pub(super) fn window_index(id: i32) -> Option<usize> {
    match id {
        WINDOW_RECEIPT => Some(0),
        WINDOW_BOOK => Some(1),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct PanelPress {
    index: usize,
    hwnd: HWND,
    epoch: u64,
}

#[derive(Default)]
pub(super) struct Workspace {
    pub(super) selected: Cell<Option<i32>>,
    tile_visibility: Cell<[bool; 2]>,
    tile_serial: Cell<u64>,
    pub(super) menu_open: Cell<bool>,
    pub(super) epochs: Cell<[Option<u64>; 2]>,
    pub(super) origin: Cell<Option<(i32, u64)>>,
    mouse: Cell<Option<PanelPress>>,
    right: Cell<Option<PanelPress>>,
    key: Cell<Option<PanelPress>>,
    dispatch: Cell<Option<PanelPress>>,
}

impl Workspace {
    pub(super) fn reset(&self) {
        self.selected.set(None);
        self.tile_visibility.set([false; 2]);
        self.tile_serial.set(0);
        self.menu_open.set(false);
        self.epochs.set([None; 2]);
        self.origin.set(None);
        self.mouse.set(None);
        self.right.set(None);
        self.key.set(None);
        self.dispatch.set(None);
    }
}

impl Desk {
    pub(super) fn build_workspace(&self, root: HWND, drawn: u32, button: u32, check: u32) -> bool {
        for (id, class, title, style) in [
            (CHECK_RECEIPT, "BUTTON", "Квитанция на столе", check),
            (CHECK_BOOK, "BUTTON", "Книга на столе", check),
            (TILE_RECEIPT, "BUTTON", "Квитанция", drawn),
            (TILE_BOOK, "BUTTON", "Книга", drawn),
            (WINDOW_RECEIPT, "BUTTON", "Квитанция", button),
            (WINDOW_BOOK, "BUTTON", "Книга", button),
            (
                WORKSPACE_LABEL,
                "STATIC",
                "Ярлыки рабочего стола",
                SS_NOPREFIX,
            ),
            (SEARCH, "BUTTON", "Поиск", WS_TABSTOP.0 | BS_NOTIFY as u32),
            (WINDOWS_LABEL, "STATIC", "Открытые окна", SS_NOPREFIX),
            (
                SPACES,
                "BUTTON",
                "Столы: 1",
                WS_TABSTOP.0 | BS_NOTIFY as u32,
            ),
        ] {
            let c = make_child(root, id, class, title, style, 0);
            if !alive(c) || (!(WORKSPACE_LABEL..SPACES).contains(&id) && !subclass(c)) {
                return false;
            }
            show(c, false);
        }
        true
    }

    pub(super) fn layout_workspace(
        &self,
        token: (HWND, u64),
        extra: [RECT; 10],
        editing: bool,
        shortcuts: [bool; 2],
    ) -> bool {
        if self.notices.open.get() {
            return self.layout_notices(token);
        }
        if self.search.open.get() {
            return self.layout_search(token);
        }
        let mut ok = true;
        for (slot, rect) in extra.into_iter().enumerate() {
            if !self.ready_for(token) {
                return false;
            }
            if nonempty(rect) {
                ok &= position(self.control(CHECK_RECEIPT + slot as i32), rect);
            }
        }
        let has_slot = |id| nonempty(extra[(id - CHECK_RECEIPT) as usize]);
        let tiles = [TILE_RECEIPT, TILE_BOOK]
            .map(|id| !editing && shortcuts[(id - TILE_RECEIPT) as usize] && has_slot(id));
        if self.workspace.tile_visibility.replace(tiles) != tiles {
            self.workspace
                .tile_serial
                .set(self.workspace.tile_serial.get().wrapping_add(1));
        }
        if self
            .workspace
            .selected
            .get()
            .is_some_and(|id| !editing && !tiles[(id - TILE_RECEIPT) as usize])
        {
            self.select_tile(None);
        }
        for (index, id) in [CHECK_RECEIPT, CHECK_BOOK].into_iter().enumerate() {
            if !self.ready_for(token) {
                return false;
            }
            let c = self.control(id);
            check(c, shortcuts[index]);
            show(c, editing && has_slot(id));
        }
        for (index, id) in [TILE_RECEIPT, TILE_BOOK].into_iter().enumerate() {
            if !self.ready_for(token) {
                return false;
            }
            show(self.control(id), tiles[index]);
        }
        if !self.ready_for(token) {
            return false;
        }
        let label = self.control(WORKSPACE_LABEL);
        let width = extra[6].right - extra[6].left;
        set_text(
            label,
            if width < px(64, self.dpi.get()) {
                "Стол"
            } else if width < px(176, self.dpi.get()) {
                if shortcuts.contains(&true) {
                    "Ярлыки"
                } else {
                    "Пусто"
                }
            } else if shortcuts.contains(&true) {
                "Ярлыки рабочего стола"
            } else {
                "Нет ярлыков на столе"
            },
        );
        if self.ready_for(token) {
            show(label, has_slot(WORKSPACE_LABEL));
        }
        if self.ready_for(token) {
            show(self.control(SPACES), has_slot(SPACES));
            show(self.control(SEARCH), has_slot(SEARCH));
        }
        ok
    }

    pub(in super::super) fn prepare_task(&self, role: Role) -> bool {
        let id = match role {
            Role::Receipt => WINDOW_RECEIPT,
            Role::Book => WINDOW_BOOK,
            Role::Desk => return true,
        };
        let token = self.token();
        self.ready_for(token)
            && super::super::renew_button(token.0, id, subclass).is_some()
            && self.ready_for(token)
    }

    pub(super) fn sync_document_windows(&self, host: &Host) {
        let token = self.token();
        if !self.ready_for(token) {
            return;
        }
        // Minimized entries are still live. Take copies before calling any control.
        let epochs = ROLES.map(|role| {
            host.entry(role)
                .filter(|e| host.live(e) && host.here(e))
                .map(|e| e.epoch)
        });
        set_text(
            self.control(SPACES),
            &format!("Столы: {}", host.space_number()),
        );
        if !self.ready_for(token) {
            return;
        }
        if self.workspace.epochs.replace(epochs) != epochs {
            let current =
                |press: PanelPress| self.workspace.epochs.get()[press.index] == Some(press.epoch);
            if self
                .workspace
                .right
                .get()
                .is_some_and(|press| !current(press))
            {
                self.workspace.right.take();
            }
            if self
                .workspace
                .key
                .get()
                .is_some_and(|press| !current(press))
            {
                self.cancel_press();
            }
            if self
                .workspace
                .mouse
                .get()
                .is_some_and(|press| !current(press))
                && let Some(press) = self.workspace.mouse.take()
                && self.ready_for(token)
            {
                send(press.hwnd, WM_CANCELMODE, 0, 0);
            }
        }
        if !self.placing.get() {
            self.present_windows(token);
        }
        for role in [Role::Receipt, Role::Book] {
            if self.ready_for(token) {
                self.update_task(host, role);
            }
        }
    }

    pub(super) fn present_windows(&self, token: (HWND, u64)) {
        if !self.ready_for(token) || self.search.open.get() || self.notices.open.get() {
            return;
        }
        let extra = self.plan.borrow().extra;
        let epochs = self.workspace.epochs.get();
        let unchanged = || self.ready_for(token) && self.workspace.epochs.get() == epochs;
        let visible = [WINDOW_RECEIPT, WINDOW_BOOK].map(|id| {
            epochs[(id - WINDOW_RECEIPT) as usize].is_some()
                && nonempty(extra[(id - CHECK_RECEIPT) as usize])
        });
        let previous = self.id_of(focused()).and_then(window_index);
        for (index, id) in [WINDOW_RECEIPT, WINDOW_BOOK].into_iter().enumerate() {
            if !unchanged() {
                return;
            }
            show(self.control(id), visible[index]);
        }
        if !unchanged() {
            return;
        }
        let label = self.control(WINDOWS_LABEL);
        set_text(
            label,
            if epochs.iter().any(Option::is_some) {
                "Открытые окна"
            } else {
                "Нет открытых окон"
            },
        );
        if !unchanged() {
            return;
        }
        show(
            label,
            nonempty(extra[(WINDOWS_LABEL - CHECK_RECEIPT) as usize]),
        );
        if let Some(index) = previous.filter(|&index| !visible[index])
            && unchanged()
        {
            let peer = WINDOW_RECEIPT + (1 - index) as i32;
            let target = if self.available(peer) {
                peer
            } else {
                RECEIPT + index as i32
            };
            focus(self.control(target));
        }
    }

    pub(super) fn select_tile(&self, tile: Option<i32>) {
        let previous = self.workspace.selected.replace(tile);
        if previous != tile {
            let token = self.token();
            for id in previous.into_iter().chain(tile) {
                if self.token() != token || self.workspace.selected.get() != tile {
                    return;
                }
                let c = self.control(id);
                if !alive(c) {
                    continue;
                }
                let base = if id == TILE_RECEIPT {
                    "Квитанция"
                } else {
                    "Книга"
                };
                let chosen = tile == Some(id);
                let name = if chosen {
                    format!("{base} — выбрано")
                } else {
                    base.to_owned()
                };
                set_text(c, &name);
                if self.token() != token
                    || self.workspace.selected.get() != tile
                    || self.control(id) != c
                {
                    return;
                }
                invalidate(c);
                // Only a visible own control may announce a change outside the process.
                if unsafe { IsWindowVisible(c) }.as_bool() {
                    let event = if chosen {
                        EVENT_OBJECT_SELECTION
                    } else {
                        EVENT_OBJECT_SELECTIONREMOVE
                    };
                    unsafe {
                        windows::Win32::UI::Accessibility::NotifyWinEvent(
                            event,
                            c,
                            OBJID_CLIENT.0,
                            0,
                        )
                    };
                }
            }
        }
    }

    pub(super) fn workspace_at(&self, p: POINT) -> Option<i32> {
        [TILE_RECEIPT, TILE_BOOK, WINDOW_RECEIPT, WINDOW_BOOK]
            .into_iter()
            .find(|&id| {
                self.available(id) && contains(child_box(self.root.get(), self.control(id)), p)
            })
    }

    pub(super) fn tile_command(&self, host: &Host, id: i32, code: u32) {
        if self.view().1 {
            return;
        }
        if code == BN_CLICKED || code == BN_DOUBLECLICKED {
            self.select_tile(Some(id));
            if code == BN_DOUBLECLICKED {
                self.open_tile(host, id);
            }
        }
    }

    pub(super) fn open_tile(&self, host: &Host, id: i32) {
        if self.placing.get() || self.publishing.get() || self.view().1 || !self.available(id) {
            return;
        }
        let Some(index) = tile_index(id) else {
            return;
        };
        self.select_tile(Some(id));
        self.open_document(host, index, id);
    }

    pub(super) fn move_tile_selection(&self, from: i32, key: usize) {
        let peer = TILE_RECEIPT + TILE_BOOK - from;
        if !self.available(peer) {
            return;
        }
        let root = self.root.get();
        let here = child_box(root, self.control(from));
        let there = child_box(root, self.control(peer));
        let direction = if there.left >= here.right {
            VK_RIGHT
        } else if there.right <= here.left {
            VK_LEFT
        } else if there.top >= here.bottom {
            VK_DOWN
        } else if there.bottom <= here.top {
            VK_UP
        } else {
            return;
        };
        if direction.0 as usize != key {
            return;
        }
        let token = self.token();
        self.focus_cue();
        if self.ready_for(token)
            && self.available(peer)
            && focus(self.control(peer))
            && self.ready_for(token)
        {
            self.select_tile(Some(peer));
        }
    }

    pub(super) fn tile_menu(&self, host: &Host, source: HWND, id: i32, screen: Option<POINT>) {
        let token = self.token();
        let serial = self.workspace.tile_serial.get();
        let same_tile = || {
            self.ready_for(token)
                && self.control(id) == source
                && self.workspace.tile_serial.get() == serial
                && self.available(id)
                && !self.view().1
                && !self.placing.get()
                && !self.publishing.get()
        };
        if !same_tile() {
            return;
        }
        if screen.is_none() {
            self.focus_cue();
        }
        if same_tile() {
            focus(source);
        }
        let choice = if same_tile() {
            host.tile_menu(token.0, id, screen)
        } else {
            None
        };
        if !self.ready_for(token) {
            return;
        }
        if !same_tile() {
            return;
        }
        match choice {
            Some(0) => self.open_tile(host, id),
            Some(1) => {
                let Some(index) = tile_index(id) else {
                    return;
                };
                if self.publish(host, Publish::Hide(index)) {
                    if self.ready_for(token) {
                        let peer = TILE_RECEIPT + TILE_BOOK - id;
                        if self.available(peer) {
                            self.select_tile(Some(peer));
                            focus(self.control(peer));
                        } else {
                            focus(self.control(RECEIPT + index as i32));
                        }
                    }
                } else if self.ready_for(token) {
                    self.status("Не удалось скрыть ярлык. Повторите выбор.");
                    focus(source);
                }
            }
            _ => {}
        }
    }

    pub(super) fn draw_tile(&self, item: DRAWITEMSTRUCT, index: usize, text: &str) -> bool {
        let id = item.CtlID as i32;
        let mut state = item.itemState.0;
        let selected = self.workspace.selected.get() == Some(id);
        if selected {
            state |= ODS_SELECTED.0;
        }
        let text_font = HFONT(send(item.hwndItem, WM_GETFONT, 0, 0).0 as *mut c_void);
        let doc = RECEIPT + index as i32;
        let dpi = self.dpi.get();
        if !paint::button(
            item.hDC,
            item.rcItem,
            dpi,
            doc,
            glyph(self.view().0, doc),
            text,
            text_font,
            state,
            false,
        ) {
            return false;
        }
        if selected && !paint::selection_mark(item.hDC, item.rcItem, dpi) {
            return false;
        }
        // Selection changes the face; the separate inset focus rectangle remains
        // visible on both selected and unselected faces, including high contrast.
        if state & ODS_FOCUS.0 != 0 {
            let inset = px(3, dpi).max(2);
            let r = RECT {
                left: item.rcItem.left.saturating_add(inset),
                top: item.rcItem.top.saturating_add(inset),
                right: item.rcItem.right.saturating_sub(inset),
                bottom: item.rcItem.bottom.saturating_sub(inset),
            };
            if nonempty(r) {
                // SAFETY: DRAWITEM supplies the borrowed DC; r lives through the call.
                return unsafe { DrawFocusRect(item.hDC, &r) }.as_bool();
            }
        }
        true
    }

    pub(super) fn panel_menu(
        &self,
        host: &Host,
        source: HWND,
        index: usize,
        screen: Option<POINT>,
    ) {
        use super::super::host::TaskAction;
        let token = self.token();
        let id = WINDOW_RECEIPT + index as i32;
        let Some(doc) = host.entry(ROLES[index]) else {
            return;
        };
        let minimized = host.minimized(&doc);
        let paired = host.paired();
        let revision = host.space_revision();
        // Focus changes and TrackPopupMenu can both dispatch nested window messages.
        let current = || {
            self.ready_for(token)
                && !self.placing.get()
                && !self.publishing.get()
                && self.drag.get().is_none()
                && self.control(id) == source
                && self.panel_epoch(id, source) == Some(doc.epoch)
                && !host.changing.get()
                && !host.opening.get()
                && !host.closing.get()
                && host.active() == Some(Role::Desk)
                && host.live(&doc)
                && host.here(&doc)
                && host.space_revision() == revision
                && host.minimized(&doc) == minimized
                && host.paired() == paired
        };
        if !current() || self.workspace.mouse.get().is_some() {
            return;
        }
        self.cancel_press();
        if screen.is_none() {
            self.focus_cue();
        }
        if !current() || !focus(source) || !current() {
            return;
        }
        let Some(action) = host.task_menu(source, screen, minimized, paired) else {
            return;
        };
        if !current() {
            if self.ready_for(token) && !self.view().1 {
                self.status("Состояние окна изменилось. Выберите окно снова.");
            }
            return;
        }
        let ok = match action {
            TaskAction::Show => {
                self.panel_key_click(id, source, doc.epoch);
                return;
            }
            TaskAction::Minimize => host.minimize_task(&doc),
            TaskAction::Close => host.close(&doc),
            TaskAction::Move(slot) => host.move_window(&doc, slot),
        };
        if !self.ready_for(token) || host.active() != Some(Role::Desk) {
            return;
        }
        if let TaskAction::Move(slot) = action
            && ok
            && self.available(SPACES)
        {
            focus(self.control(SPACES));
            if self.ready_for(token) {
                self.status(&format!("Окно на столе {}.", slot + 1));
            }
            return;
        }
        if host.live(&doc) && self.control(id) == source && self.available(id) {
            focus(source);
        }
        if self.ready_for(token) {
            self.status(if !ok {
                match action {
                    TaskAction::Close => "Не удалось закрыть окно. Повторите действие.",
                    TaskAction::Move(_) => "Не удалось перенести окно. Повторите действие.",
                    _ => "Не удалось свернуть окно. Повторите действие.",
                }
            } else if self.view().1 {
                PREVIEW
            } else {
                ""
            });
        }
    }

    fn panel_press(&self, id: i32, c: HWND) -> Option<PanelPress> {
        let index = window_index(id)?;
        let epoch = self.workspace.epochs.get()[index]?;
        self.available(id).then_some(PanelPress {
            index,
            hwnd: c,
            epoch,
        })
    }

    pub(super) fn panel_epoch(&self, id: i32, c: HWND) -> Option<u64> {
        self.panel_press(id, c).map(|press| press.epoch)
    }

    pub(super) fn arm_panel_key(&self, id: i32, c: HWND) {
        self.workspace.key.set(self.panel_press(id, c));
    }

    pub(super) fn cancel_panel_key(&self) {
        self.workspace.key.take();
        self.workspace.right.take();
    }

    pub(super) fn release_panel_key(&self, c: HWND) -> Option<u64> {
        self.workspace
            .key
            .take()
            .filter(|press| press.hwnd == c)
            .map(|press| press.epoch)
    }

    pub(super) fn panel_key_click(&self, id: i32, c: HWND, epoch: u64) {
        if let Some(index) = window_index(id) {
            self.with_panel_dispatch(
                PanelPress {
                    index,
                    hwnd: c,
                    epoch,
                },
                || self.click_command(id, c),
            );
        }
    }

    pub(super) fn panel_command(&self, host: &Host, index: usize, c: HWND) {
        let token = self.token();
        // Never stamp an unbound or queued WM_COMMAND with today's epoch.
        let press = self
            .workspace
            .dispatch
            .get()
            .filter(|press| press.index == index && press.hwnd == c);
        let switched = press.is_some_and(|press| {
            self.workspace.dispatch.set(None);
            host.switch_existing(ROLES[index], press.epoch)
        });
        if self.ready_for(token) {
            if switched {
                self.workspace
                    .origin
                    .set(press.map(|p| (WINDOW_RECEIPT + index as i32, p.epoch)));
            }
            self.status(if switched {
                if self.view().1 { PREVIEW } else { "" }
            } else if host.recovery_needed() {
                "Не удалось завершить возврат. Повторите действие."
            } else {
                "Не удалось переключиться на окно."
            });
        }
    }

    fn with_panel_dispatch<T>(&self, press: PanelPress, dispatch: impl FnOnce() -> T) -> T {
        let token = self.token();
        let previous = self.workspace.dispatch.replace(Some(press));
        let result = dispatch();
        if self.ready_for(token) {
            self.workspace.dispatch.set(previous);
        }
        result
    }

    pub(super) fn panel_button_message(
        &self,
        id: i32,
        c: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> Option<LRESULT> {
        if matches!(
            msg,
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_LBUTTONDOWN | WM_CONTEXTMENU
        ) {
            self.workspace.right.take();
        }
        let index = window_index(id)?;
        if matches!(
            msg,
            WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS | WM_SHOWWINDOW
        ) && self.workspace.right.get().is_some_and(|p| p.hwnd == c)
        {
            self.workspace.right.take();
        }
        match msg {
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                if !self.workspace.menu_open.get() && self.workspace.mouse.get().is_none() {
                    self.workspace.right.set(self.panel_press(id, c));
                }
                return Some(LRESULT(0));
            }
            WM_RBUTTONUP => {
                // A new document can occupy the same slot between down and up.
                let matched = self.workspace.right.take().is_some_and(|p| {
                    p.index == index && p.hwnd == c && self.panel_epoch(id, c) == Some(p.epoch)
                });
                if !matched || !client_rect(c).is_some_and(|r| contains(r, point(lp))) {
                    return Some(LRESULT(0));
                }
                // Fall through to the shared screen-coordinate menu path.
            }
            BM_CLICK => {
                let Some(press) = self.panel_press(id, c) else {
                    return Some(LRESULT(0));
                };
                return Some(self.with_panel_dispatch(press, || native_control(c, msg, wp, lp)));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let Some(press) = self
                    .workspace
                    .dispatch
                    .get()
                    .or_else(|| self.panel_press(id, c))
                else {
                    return Some(LRESULT(0));
                };
                if press.hwnd != c || self.panel_epoch(id, c) != Some(press.epoch) {
                    return Some(LRESULT(0));
                }
                self.workspace.mouse.set(Some(press));
            }
            WM_LBUTTONUP => {
                let Some(press) = self.workspace.mouse.get().filter(|press| {
                    press.hwnd == c && self.workspace.epochs.get()[index] == Some(press.epoch)
                }) else {
                    return Some(LRESULT(0));
                };
                self.workspace.mouse.set(None);
                // Let the real BUTTON decide whether release generates BN_CLICKED.
                // The synchronous notification must use the epoch from mouse down.
                if self.workspace.dispatch.get().is_some() {
                    return Some(native_control(c, msg, wp, lp));
                }
                return Some(self.with_panel_dispatch(press, || native_control(c, msg, wp, lp)));
            }
            WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS
                if self
                    .workspace
                    .mouse
                    .get()
                    .is_some_and(|press| press.hwnd == c) =>
            {
                self.workspace.mouse.take();
            }
            _ => {}
        }
        None
    }
}
