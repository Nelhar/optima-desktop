use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem,
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, COLOR_WINDOW, COLOR_WINDOWTEXT, ClientToScreen, DEFAULT_GUI_FONT,
            DeleteObject, EndPaint, GetStockObject, GetSysColor, GetSysColorBrush, HDC, HFONT,
            HGDIOBJ, IntersectClipRect, InvalidateRect, NULL_BRUSH, OPAQUE, OffsetViewportOrgEx,
            PAINTSTRUCT, RectVisible, RestoreDC, SaveDC, ScreenToClient, SetBkColor, SetBkMode,
            SetTextColor, TRANSPARENT,
        },
        UI::{
            Controls::{
                BST_CHECKED, BST_UNCHECKED, DRAWITEMSTRUCT, ODS_SELECTED, ODT_BUTTON, WM_MOUSELEAVE,
            },
            Input::KeyboardAndMouse::{
                EnableWindow, GetCapture, GetFocus, IsWindowEnabled, ReleaseCapture, SetCapture,
                TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_F4, VK_F10,
                VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
            },
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

use super::{
    Host, Role, alive, apply_font, child, child_box, desk_event,
    explorer::{Outcome, Place},
    focus, font, get_text,
    layout::{Plan, plan},
    make_child, paint, position, px, set_text, shown,
};
use crate::model::{Preferences, Settings};

#[path = "notices.rs"]
mod notices;
use notices::{BACK, BELL, CLEAR, FEED, Notices, QUIET, REMOVE};
#[path = "search.rs"]
mod search;
use search::{QUERY, RESULTS, SEARCH, Search};
#[path = "workspace.rs"]
mod workspace;
use workspace::{
    CHECK_BOOK, CHECK_RECEIPT, SPACES, TILE_BOOK, TILE_RECEIPT, WINDOW_BOOK, WINDOW_RECEIPT,
    WINDOWS_LABEL, WORKSPACE_LABEL, Workspace, tile_index, window_index,
};

const RECEIPT: i32 = 201;
const BOOK: i32 = 202;
const SETTINGS: i32 = 203;
const UNDO: i32 = 204;
const SYSTEM_EDGE: i32 = 205;
const ISLAND_EDGE: i32 = 206;
const SEPARATE: i32 = 207;
const CAPTIONS: i32 = 208;
const APPLY: i32 = 209;
const CANCEL: i32 = 210;
const SYSTEM_LABEL: i32 = 211;
const ISLAND_LABEL: i32 = 212;
const STATUS: i32 = 213;
const FIRST_CAPTION: i32 = 214;
const SECOND_CAPTION: i32 = 215;
const TAB_ORDER: [i32; 23] = [
    RECEIPT,
    BOOK,
    SETTINGS,
    UNDO,
    TILE_RECEIPT,
    TILE_BOOK,
    WINDOW_RECEIPT,
    WINDOW_BOOK,
    SPACES,
    SEARCH,
    BELL,
    QUIET,
    REMOVE,
    CLEAR,
    BACK,
    SYSTEM_EDGE,
    ISLAND_EDGE,
    SEPARATE,
    CAPTIONS,
    CHECK_RECEIPT,
    CHECK_BOOK,
    APPLY,
    CANCEL,
];
const EDITOR: [i32; 8] = [
    SYSTEM_LABEL,
    SYSTEM_EDGE,
    ISLAND_LABEL,
    ISLAND_EDGE,
    SEPARATE,
    CAPTIONS,
    APPLY,
    CANCEL,
];
const PREVIEW: &str = "Предпросмотр — не применён";
const BAD_LAYOUT: &str = "Не удалось разместить панели. Измените размер окна.";
const PREVIOUS_PROC: windows::core::PCWSTR = w!("OptimaDesktop.Desk03.NativeControlProc");

// STATIC style bits from Win32; the generated constants need an extra feature.
const SS_NOPREFIX: u32 = 0x0080;
const SS_CENTERIMAGE: u32 = 0x0200;
const ENTER_KEY: u8 = 1;
const SPACE_KEY: u8 = 2;
const ESCAPE_KEY: u8 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    System,
    Islands,
}

impl Panel {
    fn index(self) -> usize {
        if self == Self::System { 0 } else { 1 }
    }
    fn field(self) -> i32 {
        if self == Self::System {
            SYSTEM_EDGE
        } else {
            ISLAND_EDGE
        }
    }
    fn edge(self, s: Settings) -> u8 {
        if self == Self::System {
            s.system
        } else {
            s.islands
        }
    }
    fn set_edge(self, s: &mut Settings, edge: u8) {
        if self == Self::System {
            s.system = edge;
        } else {
            s.islands = edge;
        }
    }
}

#[derive(Clone, Copy)]
enum DragKind {
    Shortcut(i32),
    Panel(Panel),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Shortcut(i32),
    Edge(u8),
}

#[derive(Clone, Copy)]
struct Drag {
    kind: DragKind,
    start: POINT,
    moved: bool,
    target: Option<Target>,
}

enum Publish {
    Apply,
    Undo,
    Appearance(Settings),
    Hide(usize),
}

pub(super) struct Desk {
    root: Cell<HWND>,
    generation: Cell<u64>,
    ready: Cell<bool>,
    preferences: RefCell<Preferences>,
    plan: RefCell<Plan>,
    dpi: Cell<u32>,
    frame_ok: Cell<bool>,
    layout_ok: Cell<bool>,
    placing: Cell<bool>,
    publishing: Cell<bool>,
    fonts: Cell<[HFONT; 2]>,
    font_dpi: Cell<u32>,
    last_setting: Cell<i32>,
    pressed: Cell<HWND>,
    keys: Cell<u8>,
    context_key: Cell<bool>,
    open_lists: Cell<u8>,
    cancelled_lists: Cell<u8>,
    hot: Cell<[bool; 21]>,
    pub(super) glass_requested: Cell<bool>,
    pub(super) graphics: super::glass::Resources,
    pub(super) glass_failed: Cell<bool>,
    paint_retry: Cell<bool>,
    #[cfg(test)]
    pub(super) invalidated: Cell<u64>,
    #[cfg(any(test, feature = "hidden-checks"))]
    pub(super) painted: Cell<u32>,
    #[cfg(any(test, feature = "hidden-checks"))]
    pub(super) static_failed: Cell<bool>,
    #[cfg(test)]
    pub(super) fail_draw: Cell<Option<i32>>,
    #[cfg(test)]
    pub(super) refuse_caption: Cell<u8>,
    drag: Cell<Option<Drag>>,
    workspace: Workspace,
    search: Search,
    notices: Notices,
}

impl Desk {
    pub(super) fn new(initial: Settings, glass: bool) -> Self {
        Self {
            glass_requested: Cell::new(glass),
            graphics: Default::default(),
            glass_failed: Cell::new(false),
            paint_retry: Cell::new(false),
            #[cfg(test)]
            invalidated: Cell::new(0),
            #[cfg(any(test, feature = "hidden-checks"))]
            painted: Cell::new(0),
            #[cfg(any(test, feature = "hidden-checks"))]
            static_failed: Cell::new(false),
            #[cfg(test)]
            fail_draw: Cell::new(None),
            #[cfg(test)]
            refuse_caption: Cell::new(0),
            root: Cell::default(),
            generation: Cell::default(),
            ready: Cell::default(),
            preferences: RefCell::new(Preferences::new(initial)),
            plan: RefCell::default(),
            dpi: Cell::new(96),
            frame_ok: Cell::new(true),
            layout_ok: Cell::new(true),
            placing: Cell::default(),
            publishing: Cell::default(),
            fonts: Cell::default(),
            font_dpi: Cell::default(),
            last_setting: Cell::new(SYSTEM_EDGE),
            pressed: Cell::default(),
            keys: Cell::default(),
            context_key: Cell::default(),
            open_lists: Cell::default(),
            cancelled_lists: Cell::default(),
            hot: Cell::default(),
            drag: Cell::default(),
            workspace: Workspace::default(),
            search: Search::default(),
            notices: Notices::default(),
        }
    }

    pub(super) fn saved(&self) -> Settings {
        self.preferences.borrow().saved()
    }

    fn view(&self) -> (Settings, bool) {
        let prefs = self.preferences.borrow();
        (prefs.current(), prefs.editing())
    }

    fn update_draft(&self, edit: impl FnOnce(&mut Settings)) {
        if let Some(draft) = self.preferences.borrow_mut().draft_mut() {
            edit(draft);
        }
    }

    fn token(&self) -> (HWND, u64) {
        (self.root.get(), self.generation.get())
    }

    fn ready_for(&self, token: (HWND, u64)) -> bool {
        self.ready.get() && self.token() == token && alive(token.0)
    }

    fn control(&self, id: i32) -> HWND {
        let root = self.root.get();
        if alive(root) {
            child(root, id)
        } else {
            HWND::default()
        }
    }

    fn id_of(&self, hwnd: HWND) -> Option<i32> {
        if !alive(hwnd) {
            return None;
        }
        // SAFETY: hwnd is a live UI-thread window; the match below checks its identity.
        let id = unsafe { GetDlgCtrlID(hwnd) };
        ((RECEIPT..=BACK).contains(&id) && self.control(id) == hwnd).then_some(id)
    }

    fn available(&self, id: i32) -> bool {
        let hwnd = self.control(id);
        alive(hwnd) && shown(hwnd) && enabled(hwnd)
    }

    pub(super) fn return_target(&self, from: Role) -> HWND {
        if self.search.open.get() {
            self.control(QUERY)
        } else if self.notices.open.get() {
            self.control(if self.available(FEED) { FEED } else { QUIET })
        } else if self.view().1 {
            let id = self.last_setting.get();
            self.control(if self.available(id) { id } else { SYSTEM_EDGE })
        } else {
            let index = usize::from(from == Role::Book);
            if let Some((id, epoch)) = self.workspace.origin.get()
                && (matches!(id, SEARCH | BELL)
                    || tile_index(id).or_else(|| window_index(id)) == Some(index))
                && self.workspace.epochs.get()[index] == Some(epoch)
                && self.available(id)
            {
                return self.control(id);
            }
            self.control(RECEIPT + index as i32)
        }
    }

    pub(super) fn build(&self, host: &Host, root: HWND, dpi: u32) -> bool {
        if !alive(root) || self.root.get() != HWND::default() {
            return false;
        }
        self.root.set(root);
        self.generation.set(self.generation.get().wrapping_add(1));
        self.dpi.set(nonzero_dpi(dpi));
        let drawn = WS_TABSTOP.0 | (BS_OWNERDRAW | BS_NOTIFY) as u32;
        let button = WS_TABSTOP.0 | (BS_PUSHBUTTON | BS_MULTILINE | BS_NOTIFY) as u32;
        let check = WS_TABSTOP.0 | (BS_AUTOCHECKBOX | BS_NOTIFY) as u32;
        let combo = WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32;
        for (id, class, title, style) in [
            (RECEIPT, "BUTTON", "Квитанция", drawn),
            (BOOK, "BUTTON", "Книга", drawn),
            (SETTINGS, "BUTTON", "Панели и острова", drawn),
            (UNDO, "BUTTON", "Отменить настройку", drawn),
            (BELL, "BUTTON", "Уведомления", button),
            (SYSTEM_LABEL, "STATIC", "Системная полоса", SS_NOPREFIX),
            (SYSTEM_EDGE, "COMBOBOX", "", combo),
            (ISLAND_LABEL, "STATIC", "Острова", SS_NOPREFIX),
            (ISLAND_EDGE, "COMBOBOX", "", combo),
            (SEPARATE, "BUTTON", "Раздельные острова", check),
            (CAPTIONS, "BUTTON", "Подписи групп", check),
            (APPLY, "BUTTON", "Применить", button),
            (CANCEL, "BUTTON", "Отмена", button),
            (FIRST_CAPTION, "STATIC", "", SS_NOPREFIX | SS_CENTERIMAGE),
            (
                SECOND_CAPTION,
                "STATIC",
                "Книги",
                SS_NOPREFIX | SS_CENTERIMAGE,
            ),
            (STATUS, "STATIC", "", SS_NOPREFIX),
        ] {
            let c = make_child(root, id, class, title, style, 0);
            if !alive(c) {
                return false;
            }
            if EDITOR.contains(&id) || id >= FIRST_CAPTION {
                show(c, false);
            }
            if !subclass(c) {
                return false;
            }
        }
        if !self.build_workspace(root, drawn, drawn, check) {
            return false;
        }
        for id in [SYSTEM_EDGE, ISLAND_EDGE] {
            let c = self.control(id);
            for name in [w!("Верх"), w!("Право"), w!("Низ"), w!("Лево")] {
                // CB_ADDSTRING for this string combo copies the NUL-terminated static text.
                if send(c, CB_ADDSTRING, 0, name.as_ptr() as isize).0 < 0 {
                    return false;
                }
            }
        }
        self.ready.set(true);
        self.scale_fonts();
        self.sync_editor();
        self.sync_windows(host);
        self.ready.get()
    }

    pub(super) fn space_notice(&self) {
        self.status("На других столах есть окна. Вернитесь к ним через «Столы».");
    }

    pub(super) fn sync_windows(&self, host: &Host) {
        let token = self.token();
        self.sync_document_windows(host);
        if self.ready.get() {
            self.sync_notice_book(host);
        }
        if self.ready_for(token) {
            self.sync_escape_hint(host);
        }
    }

    pub(super) fn resize(&self, _host: &Host, dpi: u32, frame_ok: bool) {
        self.frame_ok.set(frame_ok);
        self.dpi.set(nonzero_dpi(dpi));
        let token = self.token();
        if !self.ready_for(token) {
            return;
        }
        self.cancel_drag();
        if !self.ready_for(token) {
            return;
        }
        self.scale_fonts();
        if self.ready_for(token) {
            self.preview();
        }
    }

    fn scale_fonts(&self) {
        let dpi = self.dpi.get();
        let token = self.token();
        if self.font_dpi.get() == dpi || !self.ready_for(token) {
            return;
        }
        self.font_dpi.set(dpi);
        let next = [font(14, 400, dpi), font(10, 400, dpi)];
        let old = self.fonts.replace(next);
        // SAFETY: stock GUI font is a borrowed process-lifetime object, never deleted here.
        let stock = unsafe { HFONT(GetStockObject(DEFAULT_GUI_FONT).0) };
        let regular = if next[0].0.is_null() { stock } else { next[0] };
        let caption = if next[1].0.is_null() {
            regular
        } else {
            next[1]
        };
        for id in RECEIPT..=BACK {
            if !self.ready_for(token) || self.font_dpi.get() != dpi {
                break;
            }
            apply_font(
                self.control(id),
                if matches!(id, FIRST_CAPTION | SECOND_CAPTION) {
                    caption
                } else {
                    regular
                },
            );
        }
        delete_fonts(old);
    }

    fn preview(&self) {
        let (view, editing, shortcuts) = {
            let prefs = self.preferences.borrow();
            (prefs.current(), prefs.editing(), prefs.shortcuts())
        };
        self.place_view(view, editing, shortcuts);
    }

    fn place_view(&self, view: Settings, editing: bool, shortcuts: [bool; 2]) -> bool {
        let token = self.token();
        if !self.ready_for(token) || self.placing.replace(true) {
            return false;
        }
        // A child can synchronously resize its parent. Keep the same tentative
        // settings, but replan against the final client instead of recursing.
        let mut ok = false;
        for _ in 0..2 {
            let dpi = self.dpi.get();
            let before = client_rect(token.0);
            let placed = self.place_controls(token, view, editing, dpi, shortcuts);
            if !self.ready_for(token) {
                return false;
            }
            // Enable, focus, status text and panel updates can all re-enter
            // WM_SIZE. Keep them inside the transaction, before validation.
            self.layout_feedback(placed, editing, token);
            if !self.ready_for(token) {
                return false;
            }
            self.present_windows(token);
            if !self.ready_for(token) {
                return false;
            }
            if self.dpi.get() == dpi && before == client_rect(token.0) {
                ok = placed;
                break;
            }
        }
        if !ok && self.layout_ok.get() {
            self.layout_feedback(false, editing, token);
        }
        if !self.ready_for(token) {
            return false;
        }
        self.placing.set(false);
        self.refresh();
        ok
    }

    fn layout_feedback(&self, ok: bool, editing: bool, token: (HWND, u64)) {
        self.layout_ok.set(ok);
        let apply = self.control(APPLY);
        let cancel = self.control(CANCEL);
        if !ok && focused() == apply && self.available(CANCEL) {
            focus(cancel);
        }
        if !self.ready_for(token) {
            return;
        }
        enable(apply, ok);
        if !self.ready_for(token) {
            return;
        }
        self.status(if !ok {
            BAD_LAYOUT
        } else if self.search.open.get() {
            self.search.hint()
        } else if self.notices.open.get() {
            self.notices.hint()
        } else if editing {
            PREVIEW
        } else {
            ""
        });
    }

    fn place_controls(
        &self,
        token: (HWND, u64),
        view: Settings,
        editing: bool,
        dpi: u32,
        shortcuts: [bool; 2],
    ) -> bool {
        let Some(client) = client_rect(token.0) else {
            return false;
        };
        let arrangement = plan(client, dpi, view, editing);
        self.plan.replace(arrangement.clone());
        let upright = vertical(view.system);
        let (first, second) = if view.book_first {
            ("Книги", "Квитанции")
        } else {
            ("Квитанции", "Книги")
        };
        for (id, text) in [
            (
                SETTINGS,
                if upright {
                    "Панели"
                } else {
                    "Панели и острова"
                },
            ),
            (
                UNDO,
                if upright {
                    "Отменить\nнастройку"
                } else {
                    "Отменить настройку"
                },
            ),
            (
                SYSTEM_LABEL,
                if arrangement.short_label {
                    "Полоса"
                } else {
                    "Системная полоса"
                },
            ),
            (
                FIRST_CAPTION,
                if view.separate {
                    first
                } else {
                    "Документы"
                },
            ),
            (SECOND_CAPTION, second),
        ] {
            if !self.ready_for(token) {
                return false;
            }
            set_text(self.control(id), text);
        }
        let mut ok = self.frame_ok.get();
        for (slot, &rect) in arrangement.cells.iter().enumerate() {
            if !self.ready_for(token) {
                return false;
            }
            let id = RECEIPT + slot as i32;
            let visible = match id {
                FIRST_CAPTION => view.captions,
                SECOND_CAPTION => view.captions && view.separate,
                _ => editing || !EDITOR.contains(&id),
            };
            let c = self.control(id);
            if visible || nonempty(rect) {
                let placed = alive(c)
                    && nonempty(rect)
                    && if is_combo(id) {
                        (0..2).any(|_| self.ready_for(token) && place_combo(token.0, c, rect, dpi))
                    } else {
                        position(c, rect) // The host helper already retries once.
                    };
                ok &= placed;
            }
            if id >= FIRST_CAPTION && self.ready_for(token) {
                show(c, visible);
            }
        }
        ok &= self.layout_bell(token, editing, upright);
        self.layout_workspace(token, arrangement.extra, editing, shortcuts) && ok
    }

    fn sync_editor(&self) {
        let token = self.token();
        self.cancel_press();
        self.cancel_drag();
        if !self.ready_for(token) {
            return;
        }
        let (view, editing) = self.view();
        let can_undo = self.preferences.borrow().can_undo();
        self.open_lists.set(0);
        self.cancelled_lists.set(0);
        if !editing {
            enable(self.control(SETTINGS), true);
            if self
                .id_of(focused())
                .is_some_and(|id| is_editor_input(id) || (id == UNDO && !can_undo))
            {
                focus(self.control(SETTINGS));
            }
        }
        send(
            self.control(SYSTEM_EDGE),
            CB_SETCURSEL,
            view.system as usize,
            0,
        );
        send(
            self.control(ISLAND_EDGE),
            CB_SETCURSEL,
            view.islands as usize,
            0,
        );
        check(self.control(SEPARATE), view.separate);
        check(self.control(CAPTIONS), view.captions);
        for id in EDITOR {
            show(self.control(id), editing);
        }
        if editing {
            focus(self.control(SYSTEM_EDGE));
        }
        enable(self.control(SETTINGS), !editing);
        enable(self.control(UNDO), can_undo);
        self.refresh();
    }

    fn publish(&self, host: &Host, operation: Publish) -> bool {
        let token = self.token();
        if !self.ready_for(token) || self.placing.get() || self.publishing.replace(true) {
            return false;
        }
        let accepted = self.publish_inner(host, token, operation);
        if self.ready_for(token) {
            self.publishing.set(false);
        }
        accepted
    }

    fn publish_inner(&self, host: &Host, token: (HWND, u64), operation: Publish) -> bool {
        let mut next = self.preferences.borrow().clone();
        let notify = matches!(operation, Publish::Apply) && next.changed();
        match operation {
            Publish::Appearance(s) => {
                if !next.begin() {
                    return false;
                }
                let Some(draft) = next.draft_mut() else {
                    return false;
                };
                *draft = s;
            }
            Publish::Hide(index) => {
                if !next.begin() || !next.set_shortcut(index, false) {
                    return false;
                }
            }
            Publish::Apply | Publish::Undo => {}
        }
        // Stage the entire transaction on a copy. The model decides whether OP03
        // needs writing; the writer runs only after the final snapshot is placed.
        let mut write = None;
        let record_write = |settings| {
            write = Some(settings);
            true
        };
        let staged = if matches!(operation, Publish::Undo) {
            next.undo(record_write)
        } else {
            next.apply(record_write)
        };
        if !staged {
            return false;
        }
        let selection = self.workspace.selected.get();
        let placed = self.place_view(next.current(), false, next.shortcuts());
        if !self.ready_for(token) {
            return false;
        }
        let accepted = placed && write.is_none_or(|s| host.commit(s));
        if !self.ready_for(token) {
            return false;
        }
        if accepted {
            self.preferences.replace(next);
            self.sync_editor();
            if notify && self.ready_for(token) {
                self.notify_settings();
            }
        } else {
            self.preview();
            if self.ready_for(token) {
                self.select_tile(selection.filter(|&id| self.available(id)));
            }
        }
        accepted
    }

    fn neutral_status(&self) -> &'static str {
        if self.available(TILE_BOOK) || self.available(TILE_RECEIPT) {
            "Щёлкните дважды или нажмите Enter, чтобы открыть."
        } else {
            ""
        }
    }

    fn status(&self, text: &str) {
        self.search.clear_escape_hint();
        let status = self.control(STATUS);
        if alive(status) {
            let text = if text.is_empty() {
                self.neutral_status()
            } else {
                text
            };
            set_text(status, text);
            invalidate(status);
        }
    }

    pub(super) fn update_task(&self, host: &Host, role: Role) {
        if !self.ready.get() || role == Role::Desk {
            return;
        }
        let Some(entry) = host.entry(role).filter(|e| host.live(e)) else {
            return;
        };
        let (id, name) = if role == Role::Book {
            (WINDOW_BOOK, "Книга")
        } else {
            (WINDOW_RECEIPT, "Квитанция")
        };
        let task = self.control(id);
        let title = if host.minimized(&entry) {
            format!("{name} — свёрнута")
        } else {
            name.to_owned()
        };
        if alive(task) && get_text(task) != title && self.control(id) == task && host.live(&entry) {
            set_text(task, &title);
            if self.control(id) == task {
                invalidate(task);
            }
        }
    }

    fn refresh(&self) {
        invalidate(self.root.get());
        // WS_CLIPCHILDREN: labels, checkboxes and selectors need their own
        // invalidations when the background or the system palette changes.
        for id in RECEIPT..=BACK {
            let c = self.control(id);
            if alive(c) {
                // Invalidate only our own control. Hidden HWNDs can accept
                // this request without retaining a nonempty update region.
                let accepted = unsafe { InvalidateRect(Some(c), None, false) }.as_bool();
                if !accepted {
                    invalidate(c);
                }
                #[cfg(test)]
                if accepted {
                    self.invalidated
                        .set(self.invalidated.get() | (1 << (id - 200)));
                }
            }
        }
    }

    pub(super) fn query_changed(&self, wp: WPARAM, lp: LPARAM) -> bool {
        let c = HWND(lp.0 as *mut c_void);
        (wp.0 & 0xffff) as i32 == QUERY
            && high_word(wp.0) == EN_CHANGE
            && c == self.control(QUERY)
            && alive(c)
    }

    fn command(&self, host: &Host, wp: WPARAM, lp: LPARAM) {
        if !self.ready.get() {
            return;
        }
        let id = (wp.0 & 0xffff) as i32;
        let c = HWND(lp.0 as *mut c_void);
        if self.query_changed(wp, lp) {
            self.filter_search(host);
            return;
        }
        if (!(RECEIPT..=CANCEL).contains(&id)
            && !(CHECK_RECEIPT..=WINDOW_BOOK).contains(&id)
            && !matches!(id, SPACES | SEARCH | BELL | QUIET..=BACK))
            || !alive(c)
            || c != self.control(id)
        {
            return;
        }
        let code = high_word(wp.0);
        if c == self.pressed.get() && code == BN_KILLFOCUS {
            self.cancel_press();
        }
        if !self.available(id) {
            return;
        }
        let editing = self.view().1;
        if editing
            && is_editor_input(id)
            && code
                == if is_combo(id) {
                    CBN_SETFOCUS
                } else {
                    BN_SETFOCUS
                }
        {
            self.last_setting.set(id);
            return;
        }
        if self.placing.get() || self.publishing.get() {
            return;
        }
        if tile_index(id).is_some() {
            self.tile_command(host, id, code);
            return;
        }
        if let Some(index) = window_index(id) {
            if code == BN_CLICKED {
                self.panel_command(host, index, c);
            }
            return;
        }
        if is_combo(id) {
            if editing {
                let panel = if id == SYSTEM_EDGE {
                    Panel::System
                } else {
                    Panel::Islands
                };
                self.combo_command(panel, c, code);
            }
            return;
        }
        if code != BN_CLICKED {
            return;
        }
        let token = self.token();
        if self.notices.busy.get() {
            return;
        }
        if self.notices.open.get() && id < BELL {
            self.close_notices(false);
            if !self.ready_for(token) {
                return;
            }
        }
        if self.search.open.get() && id != SEARCH {
            if self.search.busy.get() {
                return;
            }
            self.close_search(false);
            if !self.ready_for(token) {
                return;
            }
        }
        match id {
            BELL | QUIET..=BACK if !editing => self.notice_command(id),
            SEARCH if !editing => self.toggle_search(host),
            SPACES if !editing && self.drag.get().is_none() => {
                if self.workspace.menu_open.get() || !self.layout_ok.get() {
                    return;
                }
                self.workspace.menu_open.set(true);
                self.cancel_press();
                if self.ready_for(token) && focus(c) && self.ready_for(token) {
                    let ok = host.choose_space(c);
                    if self.ready_for(token) && !self.view().1 {
                        self.status(if ok {
                            ""
                        } else {
                            "Не удалось сменить стол. Повторите действие."
                        });
                    }
                }
                if self.token() == token {
                    self.workspace.menu_open.set(false);
                }
            }
            RECEIPT | BOOK if self.drag.get().is_none() => {
                self.open_document(host, (id - RECEIPT) as usize, id);
            }
            SETTINGS => {
                self.begin_settings(token);
            }
            UNDO => {
                if !self.publish(host, Publish::Undo) && self.ready_for(token) {
                    self.status("Не удалось отменить настройку. Повторите отмену.");
                }
            }
            SEPARATE | CAPTIONS if editing => {
                let value = checked(c);
                self.update_draft(|s| {
                    if id == SEPARATE {
                        s.separate = value;
                    } else {
                        s.captions = value;
                    }
                });
                self.preview();
            }
            CHECK_RECEIPT | CHECK_BOOK if editing => {
                let value = checked(c);
                if self.ready_for(token) {
                    self.preferences
                        .borrow_mut()
                        .set_shortcut((id - CHECK_RECEIPT) as usize, value);
                    self.preview();
                }
            }
            APPLY if editing => {
                if !self.publish(host, Publish::Apply) && self.ready_for(token) {
                    self.status(if self.layout_ok.get() {
                        "Не удалось применить. Повторите или отмените."
                    } else {
                        BAD_LAYOUT
                    });
                    focus(self.control(CANCEL));
                } else if self.ready_for(token) {
                    focus(self.control(SETTINGS));
                }
            }
            CANCEL if editing => {
                self.preferences.borrow_mut().cancel();
                self.preview();
                if self.ready_for(token) {
                    self.sync_editor();
                    focus(self.control(SETTINGS));
                }
            }
            _ => {}
        }
    }

    fn open_document(&self, host: &Host, index: usize, source: i32) {
        let token = self.token();
        let role = if index == 0 {
            Role::Receipt
        } else {
            Role::Book
        };
        let opened = host.activate(role);
        if opened && self.ready_for(token) {
            self.workspace
                .origin
                .set(host.entry(role).map(|w| (source, w.epoch)));
        }
        if self.ready_for(token) && self.layout_ok.get() {
            self.status(if opened {
                if self.view().1 { PREVIEW } else { "" }
            } else if host.recovery_needed() {
                "Не удалось завершить возврат. Повторите действие."
            } else if index == 0 {
                "Не удалось открыть квитанцию."
            } else {
                "Не удалось открыть книгу."
            });
        }
    }

    fn combo_command(&self, panel: Panel, c: HWND, code: u32) {
        let mask = 1u8 << panel.index();
        match code {
            CBN_DROPDOWN => {
                self.open_lists.set(self.open_lists.get() | mask);
                self.cancelled_lists.set(self.cancelled_lists.get() & !mask);
            }
            CBN_SELENDCANCEL if self.open_lists.get() & mask != 0 => {
                self.cancelled_lists.set(self.cancelled_lists.get() | mask);
            }
            CBN_CLOSEUP => {
                self.open_lists.set(self.open_lists.get() & !mask);
                if self.cancelled_lists.get() & mask != 0 {
                    self.cancelled_lists.set(self.cancelled_lists.get() & !mask);
                    let edge = panel.edge(self.view().0);
                    send(c, CB_SETCURSEL, edge as usize, 0);
                    return;
                }
                self.select_edge(panel, c);
            }
            CBN_SELCHANGE if self.open_lists.get() & mask == 0 && !dropped(c) => {
                self.select_edge(panel, c);
            }
            _ => {}
        }
    }

    fn select_edge(&self, panel: Panel, c: HWND) {
        let selection = send(c, CB_GETCURSEL, 0, 0).0;
        if (0..=3).contains(&selection) && panel.edge(self.view().0) != selection as u8 {
            self.update_draft(|s| panel.set_edge(s, selection as u8));
            self.preview();
        }
    }

    fn begin_settings(&self, token: (HWND, u64)) {
        let started = self.preferences.borrow_mut().begin();
        if started {
            self.last_setting.set(SYSTEM_EDGE);
            self.preview();
            if self.ready_for(token) {
                self.sync_editor();
            }
        }
    }

    fn report_folder(&self, place: Place, outcome: Outcome) {
        let message = match outcome {
            Outcome::Accepted => "запрос передан",
            Outcome::Denied => "доступ запрещён",
            Outcome::Unavailable => "недоступно",
            Outcome::Unconfirmed => "нет подтверждения",
            Outcome::Cancelled => return,
        };
        self.status(&format!("{}: {message}", place.title()));
    }

    fn folder_menu(&self, host: &Host, button: HWND, screen: Option<POINT>) {
        let token = self.token();
        let revision = host.space_revision();
        let valid = || {
            self.ready_for(token)
                && self.layout_ok.get()
                && !self.placing.get()
                && !self.publishing.get()
                && self.drag.get().is_none()
                && !self.view().1
                && !self.search.open.get()
                && !self.search.busy.get()
                && !self.notices.open.get()
                && self.available(SEARCH)
                && self.control(SEARCH) == button
                && host.active() == Some(Role::Desk)
                && host.space_revision() == revision
        };
        if !valid() {
            return;
        }
        if screen.is_none() {
            if focused() != button {
                return;
            }
            self.focus_cue();
        } else if !focus(button) {
            return;
        }
        let gesture = self.search.gesture.get();
        if valid()
            && focused() == button
            && let Some(place) = host.folder_menu(button, screen)
        {
            let outcome = host.open_folder(place, || {
                valid() && focused() == button && self.search.gesture.get() == gesture
            });
            if valid() && focused() == button {
                self.report_folder(place, outcome);
            }
        }
    }

    fn context_menu(&self, host: &Host, source: HWND, screen: Option<POINT>) {
        if self.notices.open.get() {
            if self.notices.busy.get() || self.id_of(source).is_some_and(|id| id >= BELL) {
                return;
            }
            self.close_notices(true);
        }
        if self.search.open.get() {
            return;
        }
        let token = self.token();
        if self.workspace.menu_open.replace(true) {
            return;
        }
        self.show_context_menu(host, source, screen);
        if self.token() == token {
            self.workspace.menu_open.set(false);
        }
    }

    fn show_context_menu(&self, host: &Host, mut source: HWND, screen: Option<POINT>) {
        let token = self.token();
        let owner = token.0;
        if !self.ready_for(token)
            || self.placing.get()
            || self.publishing.get()
            || self.drag.get().is_some()
        {
            return;
        }
        if source == owner {
            source = match screen {
                None => focused(),
                Some(mut local) => {
                    // SAFETY: owner is our live root and local is an initialized POINT.
                    if !unsafe { ScreenToClient(owner, &mut local).as_bool() } {
                        return;
                    }
                    let Some(id) = self.workspace_at(local).or_else(|| self.shortcut_at(local))
                    else {
                        return;
                    };
                    self.control(id)
                }
            };
        }
        let Some(id) = self.id_of(source) else {
            return;
        };
        if id == SEARCH {
            self.folder_menu(host, source, screen);
            return;
        }
        if let Some(index) = window_index(id) {
            self.panel_menu(host, source, index, screen);
            return;
        }
        if tile_index(id).is_some() {
            self.tile_menu(host, source, id, screen);
            return;
        }
        if !matches!(id, RECEIPT | BOOK) {
            return;
        }
        if !self.available(id) {
            return;
        }
        if screen.is_none() {
            self.focus_cue();
        }
        focus(source);
        if !self.ready_for(token) {
            return;
        }
        let before = self.view();
        let mode = glyph(before.0, id);
        // The host substitutes the selection on the hidden bench; Desk never creates a popup.
        let Some(choice) = host.menu(owner, id, mode, screen) else {
            return;
        };
        if !self.ready_for(token)
            || self.control(id) != source
            || !self.available(id)
            || self.drag.get().is_some()
            || self.view() != before
            || choice >= 3
            || choice == mode
        {
            return;
        }
        let set_mode = |s: &mut Settings| {
            if id == BOOK {
                s.book_mode = choice;
            } else {
                s.receipt_mode = choice;
            }
        };
        if before.1 {
            self.update_draft(set_mode);
            invalidate(source);
        } else {
            let mut next = before.0;
            set_mode(&mut next);
            if !self.publish(host, Publish::Appearance(next)) && self.ready_for(token) {
                self.status("Не удалось изменить вид. Повторите выбор.");
            }
        }
    }

    fn focus_cue(&self) {
        send(
            self.root.get(),
            WM_CHANGEUISTATE,
            (UIS_CLEAR | (UISF_HIDEFOCUS << 16)) as usize,
            0,
        );
    }

    fn cancel_press(&self) {
        self.notices.cancel_click();
        self.search.cancel_click();
        self.cancel_panel_key();
        let c = self.pressed.take();
        if self.id_of(c).is_some() {
            send(c, BM_SETSTATE, 0, 0);
        }
        // Keep the key's consumed bit until release, even when focus has moved.
    }

    fn shortcut_key(&self, host: &Host, c: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
        let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
        let up = matches!(msg, WM_KEYUP | WM_SYSKEYUP);
        if !down && !up {
            return false;
        }
        let key = wp.0;
        if down && key != VK_SPACE.0 as usize {
            self.cancel_press();
        }
        if key == VK_ESCAPE.0 as usize && down && self.drag.get().is_some() {
            self.keys.set(self.keys.get() | ESCAPE_KEY);
            self.cancel_drag();
            return true;
        }
        if self.drag.get().is_some() && (key == VK_RETURN.0 as usize || key == VK_SPACE.0 as usize)
        {
            let bit = if key == VK_RETURN.0 as usize {
                ENTER_KEY
            } else {
                SPACE_KEY
            };
            let keys = self.keys.get();
            self.keys.set(if down { keys | bit } else { keys & !bit });
            return true;
        }
        if key == VK_F10.0 as usize && up && self.context_key.replace(false) {
            return true;
        }
        let Some(id) = self.id_of(c) else {
            return false;
        };
        let tile = tile_index(id).is_some();
        let task = window_index(id).is_some();
        if !tile && !task && !matches!(id, RECEIPT | BOOK | SEARCH) {
            return false;
        }
        let repeat = repeated(lp);
        if key == VK_F10.0 as usize && down && (self.context_key.get() || host.shift()) {
            self.context_key.set(true);
            if !repeat {
                self.context_menu(host, c, None);
            }
            return true;
        }
        if task || id == SEARCH {
            return false;
        }
        let (view, editing) = self.view();
        if tile {
            if !editing
                && msg == WM_KEYDOWN
                && self.available(id)
                && [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN]
                    .into_iter()
                    .any(|arrow| arrow.0 as usize == key)
            {
                if !repeat {
                    self.move_tile_selection(id, key);
                }
                return true;
            }
            return false;
        }
        if !editing || msg != WM_KEYDOWN || self.drag.get().is_some() || !self.available(id) {
            return false;
        }
        let (back, forward) = if vertical(view.islands) {
            (VK_UP, VK_DOWN)
        } else {
            (VK_LEFT, VK_RIGHT)
        };
        if (key != back.0 as usize && key != forward.0 as usize) || !host.ctrl() {
            return false;
        }
        let first = (id == BOOK) == view.book_first;
        if !repeat && key == (if first { forward } else { back }).0 as usize {
            self.update_draft(|s| s.book_first = !s.book_first);
            self.focus_cue();
            self.preview();
        }
        true
    }

    pub(super) fn key(&self, host: &Host, msg: &MSG) -> bool {
        let token = self.token();
        let root = token.0;
        if !self.ready.get() || !alive(msg.hwnd) {
            return false;
        }
        // SAFETY: msg.hwnd is live; only route keys for this desk's existing window tree.
        if unsafe { GetAncestor(msg.hwnd, GA_ROOT) } != root {
            return false;
        }
        let raw_focus = if msg.hwnd == root {
            focused()
        } else {
            msg.hwnd
        };
        let c = self.direct_control(raw_focus);
        if let Some(handled) = self.notice_key(host, c, msg) {
            return handled;
        }
        if let Some(handled) = self.search_key(host, c, msg) {
            return handled;
        }
        if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)
            && self.id_of(c).and_then(window_index).is_some()
            && (msg.hwnd != c || focused() != c)
        {
            return true;
        }
        if self.shortcut_key(host, c, msg.message, msg.wParam, msg.lParam) {
            return true;
        }
        if !self.ready_for(token) {
            return false;
        }
        let key = msg.wParam.0;
        if msg.message == WM_KEYDOWN && key == VK_TAB.0 as usize {
            self.tab(c, host.shift());
            return true;
        }
        let bit = if key == VK_RETURN.0 as usize {
            ENTER_KEY
        } else if key == VK_SPACE.0 as usize {
            SPACE_KEY
        } else if key == VK_ESCAPE.0 as usize {
            ESCAPE_KEY
        } else {
            return false;
        };
        let repeat = repeated(msg.lParam);
        if msg.message == WM_KEYUP {
            let swallowed = self.keys.get() & bit != 0;
            self.keys.set(self.keys.get() & !bit);
            if bit == SPACE_KEY {
                let pressed = self.pressed.get();
                let epoch = self.release_panel_key(pressed);
                self.cancel_press();
                if swallowed
                    && self.ready_for(token)
                    && pressed == c
                    && focused() == c
                    && let Some(id) = self.id_of(pressed).filter(|&id| self.available(id))
                {
                    if window_index(id).is_some() {
                        if let Some(epoch) = epoch {
                            self.panel_key_click(id, c, epoch);
                        }
                    } else {
                        self.activate_key_button(id, c);
                    }
                }
            }
            return swallowed;
        }
        if msg.message != WM_KEYDOWN {
            return false;
        }
        if !repeat {
            self.keys.set(self.keys.get() & !bit);
        }
        if self.keys.get() & bit != 0 {
            return true;
        }
        if bit == ESCAPE_KEY {
            if !self.view().1 {
                return false;
            }
            self.keys.set(self.keys.get() | bit);
            if repeat {
                return true;
            }
            for panel in [Panel::System, Panel::Islands] {
                let combo = self.control(panel.field());
                if self.available(panel.field()) && dropped(combo) {
                    let mask = 1u8 << panel.index();
                    let before = panel.edge(self.view().0);
                    self.cancelled_lists.set(self.cancelled_lists.get() | mask);
                    send(combo, WM_KEYDOWN, key, msg.lParam.0);
                    if !self.ready_for(token) {
                        return true;
                    }
                    if dropped(combo) {
                        send(combo, CB_SHOWDROPDOWN, 0, 0);
                    }
                    if !self.ready_for(token) {
                        return true;
                    }
                    if self.cancelled_lists.get() & mask != 0 && !dropped(combo) {
                        self.cancelled_lists.set(self.cancelled_lists.get() & !mask);
                        self.open_lists.set(self.open_lists.get() & !mask);
                        send(combo, CB_SETCURSEL, before as usize, 0);
                    }
                    return true;
                }
            }
            self.focus_cue();
            if self.ready_for(token) {
                self.click_command(CANCEL, self.control(CANCEL));
            }
            return true;
        }
        let Some(id) = self
            .id_of(c)
            .filter(|id| TAB_ORDER.contains(id) && !is_combo(*id))
        else {
            return false;
        };
        self.keys.set(self.keys.get() | bit);
        if !repeat && self.available(id) {
            let epoch = self.panel_epoch(id, c);
            self.focus_cue();
            if !self.ready_for(token) || self.control(id) != c {
                return true;
            }
            if bit == SPACE_KEY {
                if window_index(id).is_some() {
                    if epoch.is_none() || epoch != self.panel_epoch(id, c) {
                        return true;
                    }
                    self.arm_panel_key(id, c);
                }
                self.pressed.set(c);
                send(c, BM_SETSTATE, 1, 0);
            } else if tile_index(id).is_some() {
                self.open_tile(host, id);
            } else if window_index(id).is_some() {
                if let Some(epoch) = epoch {
                    self.panel_key_click(id, c, epoch);
                }
            } else {
                self.activate_key_button(id, c);
            }
        }
        true
    }

    fn direct_control(&self, mut hwnd: HWND) -> HWND {
        while alive(hwnd) && hwnd != self.root.get() {
            if self.id_of(hwnd).is_some() {
                return hwnd;
            }
            // SAFETY: only walk the live ancestor chain of this UI-thread window.
            let Ok(parent) = (unsafe { GetParent(hwnd) }) else {
                break;
            };
            hwnd = parent;
        }
        HWND::default()
    }

    fn tab(&self, c: HWND, reverse: bool) {
        let mut order = TAB_ORDER;
        if self.view().0.book_first {
            order.swap(0, 1);
        }
        let step = if reverse { order.len() - 1 } else { 1 };
        let mut index = order
            .iter()
            .position(|&id| self.control(id) == c && alive(c))
            .unwrap_or(if reverse { 0 } else { order.len() - 1 });
        for _ in order {
            index = (index + step) % order.len();
            let id = order[index];
            if self.available(id) {
                self.focus_cue();
                if focus(self.control(id)) {
                    break;
                }
            }
        }
    }

    fn activate_key_button(&self, id: i32, c: HWND) {
        if matches!(id, SEPARATE | CAPTIONS | CHECK_RECEIPT | CHECK_BOOK | QUIET) {
            check(c, !checked(c));
        }
        self.click_command(id, c);
    }

    fn click_command(&self, id: i32, c: HWND) {
        if alive(c) {
            send(
                self.root.get(),
                WM_COMMAND,
                (id as u32 | (BN_CLICKED << 16)) as usize,
                c.0 as isize,
            );
        }
    }

    fn shortcut_at(&self, p: POINT) -> Option<i32> {
        let root = self.root.get();
        if !contains(client_rect(root)?, p) {
            return None;
        }
        [RECEIPT, BOOK]
            .into_iter()
            .find(|&id| self.available(id) && contains(child_box(root, self.control(id)), p))
    }

    fn docking_area(&self, panel: Panel, mut client: RECT) -> RECT {
        if panel == Panel::Islands {
            let (view, editing) = self.view();
            if editing {
                let system = self.plan.borrow().system;
                match view.system {
                    0 => client.top = system.bottom,
                    1 => client.right = system.left,
                    2 => client.bottom = system.top,
                    3 => client.left = system.right,
                    _ => {}
                }
            }
        }
        client
    }

    fn docking_edge(&self, panel: Panel, p: POINT) -> Option<u8> {
        let client = client_rect(self.root.get())?;
        if !contains(client, p) {
            return None;
        }
        let area = self.docking_area(panel, client);
        if !contains(area, p) {
            return None;
        }
        let distances = [
            p.y - area.top,
            area.right - 1 - p.x,
            area.bottom - 1 - p.y,
            p.x - area.left,
        ];
        let mut nearest = px(40, self.dpi.get());
        let mut edge = None;
        for (i, d) in distances.into_iter().enumerate() {
            if d < nearest {
                nearest = d;
                edge = Some(i as u8);
            }
        }
        edge
    }

    fn start_drag(&self, kind: DragKind, point: POINT) {
        let token = self.token();
        let root = token.0;
        if !self.ready_for(token)
            || !self.view().1
            || self.drag.get().is_some()
            || self.open_lists.get() != 0
        {
            return;
        }
        self.cancel_press();
        let target = match kind {
            DragKind::Shortcut(id) => {
                focus(self.control(id));
                Some(Target::Shortcut(id))
            }
            DragKind::Panel(_) => None,
        };
        if !self.ready_for(token) || !self.view().1 {
            return;
        }
        // SAFETY: root is the live UI-thread desk; capture is checked before arming.
        unsafe {
            SetCapture(root);
        }
        if capture() != root || !self.ready_for(token) {
            return;
        }
        self.drag.set(Some(Drag {
            kind,
            start: point,
            moved: false,
            target,
        }));
        if let DragKind::Shortcut(id) = kind {
            invalidate(self.control(id));
        }
    }

    fn move_drag(&self, point: POINT) {
        let Some(mut drag) = self.drag.get() else {
            return;
        };
        let threshold = px(4, self.dpi.get()).max(1) as u32;
        let crossed = !drag.moved
            && (point.x.abs_diff(drag.start.x) >= threshold
                || point.y.abs_diff(drag.start.y) >= threshold);
        drag.moved |= crossed;
        let target = match drag.kind {
            DragKind::Shortcut(_) => self.shortcut_at(point).map(Target::Shortcut),
            DragKind::Panel(panel) if drag.moved => {
                self.docking_edge(panel, point).map(Target::Edge)
            }
            _ => None,
        };
        let changed = drag.target != target || crossed;
        drag.target = target;
        self.drag.set(Some(drag));
        if changed {
            match drag.kind {
                DragKind::Shortcut(_) => {
                    invalidate(self.control(RECEIPT));
                    invalidate(self.control(BOOK));
                }
                DragKind::Panel(_) => invalidate(self.root.get()),
            }
        }
    }

    fn cancel_drag(&self) {
        if self.drag.take().is_none() {
            return;
        }
        let mut hot = self.hot.get();
        hot[..2].fill(false);
        self.hot.set(hot);
        release_if_owned(self.root.get());
        self.refresh();
    }

    fn finish_drag(&self, p: POINT) {
        if self.drag.get().is_none() {
            return;
        }
        let token = self.token();
        if capture() != token.0 {
            self.cancel_drag();
            return;
        }
        self.move_drag(p); // The up point, not the last move, determines the target.
        let drag = self.drag.get();
        self.cancel_drag();
        if !self.ready_for(token) || !self.view().1 {
            return;
        }
        let Some(Drag {
            kind,
            moved,
            target: Some(target),
            ..
        }) = drag
        else {
            return;
        };
        match (kind, target) {
            (DragKind::Shortcut(source), Target::Shortcut(hit)) if moved && source != hit => {
                self.update_draft(|s| s.book_first = !s.book_first);
                self.preview();
            }
            (DragKind::Shortcut(source), Target::Shortcut(hit)) if !moved && source == hit => {
                self.click_command(source, self.control(source));
            }
            (DragKind::Panel(panel), Target::Edge(edge))
                if moved && edge != panel.edge(self.view().0) =>
            {
                self.update_draft(|s| panel.set_edge(s, edge));
                send(self.control(panel.field()), CB_SETCURSEL, edge as usize, 0);
                self.preview();
            }
            _ => {}
        }
    }

    pub(super) fn reject_glass(&self) {
        if !self.glass_failed.replace(true) {
            self.refresh();
        }
    }

    fn using_glass(&self) -> bool {
        self.glass_requested.get() && !self.glass_failed.get() && !paint::high_contrast()
    }

    // Fail closed once per host. Never recreate the desk, the controls or a
    // document on a paint failure. Repaint the entire scene, not just this item.
    fn try_glass(&self, _id: i32, draw: impl FnOnce() -> bool) -> bool {
        if !self.using_glass() {
            return false;
        }
        #[cfg(test)]
        let refuse = self.fail_draw.get() == Some(_id);
        #[cfg(not(test))]
        let refuse = false;
        if refuse || !draw() || self.glass_failed.get() {
            self.reject_glass();
            return false;
        }
        #[cfg(any(test, feature = "hidden-checks"))]
        self.painted.set(self.painted.get() | (1 << (_id - 200)));
        true
    }

    fn background(&self, dc: HDC) -> bool {
        if dc.0.is_null() {
            return false;
        }
        let Some(client) = client_rect(self.root.get()) else {
            return false;
        };
        // A valid but empty update region is not a failed renderer.
        if !unsafe { RectVisible(dc, &client) }.as_bool() {
            return true;
        }
        let arrangement = self.plan.borrow().clone();
        let dpi = self.dpi.get();
        let marker = match self.drag.get() {
            Some(Drag {
                kind: DragKind::Panel(panel),
                target: Some(Target::Edge(edge)),
                ..
            }) => edge_marker(self.docking_area(panel, client), edge, px(3, dpi)),
            _ => None,
        };
        let editing = self.view().1;
        if !self.try_glass(200, || {
            super::glass::background(
                &self.graphics,
                dc,
                client,
                &arrangement,
                dpi,
                editing,
                marker,
            )
        }) {
            return paint::background(dc, client, &arrangement, dpi, editing, marker);
        }
        true
    }

    fn draw_button(&self, host: &Host, item: DRAWITEMSTRUCT) -> bool {
        let id = item.CtlID as i32;
        if item.CtlType != ODT_BUTTON
            || !matches!(id,RECEIPT..=UNDO | TILE_RECEIPT..=WINDOW_BOOK)
            || item.hDC.0.is_null()
            || !alive(item.hwndItem)
            || item.hwndItem != self.control(id)
        {
            return false;
        }
        if !unsafe { RectVisible(item.hDC, &item.rcItem) }.as_bool() {
            return true;
        }
        let mut state = item.itemState.0;
        let hot = match self.drag.get() {
            Some(Drag {
                kind: DragKind::Shortcut(source),
                moved,
                target,
                ..
            }) if id <= BOOK => {
                if id == source && !moved && target == Some(Target::Shortcut(id)) {
                    state |= ODS_SELECTED.0;
                }
                target == Some(Target::Shortcut(id))
            }
            _ => self.hot.get()[(id - RECEIPT) as usize],
        };
        let mut text = get_text(item.hwndItem);
        if tile_index(id).is_some()
            && let Some(base) = text.strip_suffix(" — выбрано")
        {
            text.truncate(base.len());
        }
        if window_index(id).is_some()
            && let Some(base) = text.strip_suffix(" — свёрнута")
        {
            text.truncate(base.len());
        }
        let doc = tile_index(id).map_or(id, |i| RECEIPT + i as i32);
        let mode = glyph(self.view().0, doc);
        let minimized = window_index(id).is_some_and(|index| {
            host.entry([Role::Receipt, Role::Book][index])
                .is_some_and(|e| host.minimized(&e))
        });
        if self.try_glass(id, || {
            super::glass::button(
                &self.graphics,
                item.hDC,
                item.rcItem,
                self.dpi.get(),
                id,
                mode,
                &text,
                state,
                hot,
                self.workspace.selected.get() == Some(id),
                minimized,
            )
        }) {
            return true;
        }
        if let Some(index) = tile_index(id) {
            return self.draw_tile(item, index, &text);
        }
        let text_font = HFONT(send(item.hwndItem, WM_GETFONT, 0, 0).0 as *mut c_void);
        paint::button(
            item.hDC,
            item.rcItem,
            self.dpi.get(),
            id,
            if window_index(id).is_some() {
                u8::from(minimized)
            } else {
                mode
            },
            &text,
            text_font,
            state,
            hot,
        )
    }

    fn static_failure(&self) -> Option<LRESULT> {
        // WM_PRINT does not forward errors from a nested WM_CTLCOLORSTATIC.
        #[cfg(any(test, feature = "hidden-checks"))]
        self.static_failed.set(true);
        None
    }

    fn static_color(&self, dc: HDC, c: HWND) -> Option<LRESULT> {
        let id = self.id_of(c)?;
        if dc.0.is_null() {
            return self.static_failure();
        }
        let caption = matches!(id, FIRST_CAPTION | SECOND_CAPTION);
        if self.using_glass()
            && (caption
                || matches!(
                    id,
                    SYSTEM_LABEL
                        | ISLAND_LABEL
                        | STATUS
                        | WORKSPACE_LABEL
                        | WINDOWS_LABEL
                        | SEPARATE
                        | CAPTIONS
                        | CHECK_RECEIPT
                        | CHECK_BOOK
                ))
        {
            use windows::Win32::Graphics::Gdi::{DC_BRUSH, SetDCBrushColor};
            // COLORREF is BGR. Use a stock brush on this control's DC rather
            // than allocating and rebinding the entire desk surface per label.
            let paper = COLORREF(if caption { 0x3b2a17 } else { 0xf5f2ed });
            let ink = COLORREF(if caption {
                0xfaf8f4
            } else if id == STATUS {
                0x736251
            } else {
                0x342617
            });
            return Some(unsafe {
                SetTextColor(dc, ink);
                SetBkColor(dc, paper);
                SetBkMode(dc, OPAQUE);
                SetDCBrushColor(dc, paper);
                LRESULT(GetStockObject(DC_BRUSH).0 as isize)
            });
        }
        if caption || (!self.view().1 && matches!(id, STATUS | WORKSPACE_LABEL | WINDOWS_LABEL)) {
            let origin = child_box(self.root.get(), c);
            let Some(r) = client_rect(c) else {
                return self.static_failure();
            };
            // SAFETY: the STATIC's borrowed DC is valid in WM_CTLCOLORSTATIC only.
            // Delegate the background using a clipped and rebased DC, then restore it.
            let saved = unsafe { SaveDC(dc) };
            if saved == 0 {
                return self.static_failure();
            }
            let prepared = unsafe {
                IntersectClipRect(dc, r.left, r.top, r.right, r.bottom).0 != 0
                    && OffsetViewportOrgEx(
                        dc,
                        origin.left.saturating_neg(),
                        origin.top.saturating_neg(),
                        None,
                    )
                    .as_bool()
            };
            // Only inject on a clean GDI pass, never on a mixed Glass pass.
            #[cfg(test)]
            if id == FIRST_CAPTION && self.painted.get() == 0 && self.refuse_caption.get() > 0 {
                self.refuse_caption.set(self.refuse_caption.get() - 1);
                paint::REFUSE_FRAMES.set((true, 1));
            }
            let ok = prepared && self.background(dc);
            if !unsafe { RestoreDC(dc, saved) }.as_bool() || !ok {
                return self.static_failure();
            }
            return Some(unsafe {
                SetTextColor(
                    dc,
                    if caption {
                        paint::ink()
                    } else {
                        COLORREF(GetSysColor(COLOR_WINDOWTEXT))
                    },
                );
                SetBkColor(
                    dc,
                    if caption {
                        paint::panel()
                    } else {
                        COLORREF(GetSysColor(COLOR_WINDOW))
                    },
                );
                SetBkMode(dc, TRANSPARENT);
                LRESULT(GetStockObject(NULL_BRUSH).0 as isize)
            });
        }
        if matches!(
            id,
            SYSTEM_LABEL | ISLAND_LABEL | STATUS | WORKSPACE_LABEL | WINDOWS_LABEL
        ) {
            // SAFETY: system-owned brush and colors, with the control's borrowed DC.
            return Some(unsafe {
                SetTextColor(dc, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
                SetBkColor(dc, COLORREF(GetSysColor(COLOR_WINDOW)));
                SetBkMode(dc, OPAQUE);
                LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
            });
        }
        None
    }

    // Neither list captures the mouse. An outside edge ends the gesture
    // even if the list retains keyboard focus. Do not consume the event.
    pub(super) fn outside_list_edge(&self, receiver: HWND, msg: u32) {
        if matches!(
            msg,
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK
        ) || (msg == WM_RBUTTONUP && receiver != self.control(SEARCH))
        {
            self.search.menu_press.take();
        }
        if !matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP) {
            return;
        }
        if self.search.open.get() && receiver != self.control(RESULTS) {
            self.search.cancel_click();
        }
        if self.notices.open.get() && receiver != self.control(FEED) {
            self.notices.cancel_click();
        }
    }

    pub(super) fn message(&self, host: &Host, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let root = self.root.get();
        if !alive(root) {
            return None;
        }
        self.outside_list_edge(root, msg);
        match msg {
            search::WM_REFRESH_SEARCH => self.resume_search(host),
            WM_COMMAND => {
                self.command(host, wp, lp);
            }
            WM_CONTEXTMENU => {
                self.context_menu(host, HWND(wp.0 as *mut c_void), menu_point(lp));
            }
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                if !self.ready.get() || !self.shortcut_key(host, focused(), msg, wp, lp) {
                    return None;
                }
            }
            WM_LBUTTONDOWN if self.view().1 => {
                let p = point(lp);
                let grips = self.plan.borrow().grips;
                let minimum = px(18, self.dpi.get());
                for panel in [Panel::System, Panel::Islands] {
                    let r = grips[panel.index()];
                    if r.right.saturating_sub(r.left) >= minimum
                        && r.bottom.saturating_sub(r.top) >= minimum
                        && contains(r, p)
                    {
                        self.start_drag(DragKind::Panel(panel), p);
                        break;
                    }
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if self.notices.open.get() && !self.notices.busy.get() {
                    self.close_notices(true);
                }
                self.select_tile(None);
            }
            WM_MOUSEMOVE => self.move_drag(point(lp)),
            WM_LBUTTONUP => self.finish_drag(point(lp)),
            WM_CAPTURECHANGED => self.cancel_drag(),
            WM_SYSCOMMAND
                if host.hidden() && matches!((wp.0 & 0xfff0) as u32, SC_KEYMENU | SC_MOUSEMENU) => {
            }
            WM_CANCELMODE | WM_CLOSE => {
                self.cancel_press();
                self.cancel_drag();
                return None;
            }
            WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE => {
                self.cancel_press();
                self.cancel_drag();
                self.context_key.set(false);
                return None;
            }
            WM_DRAWITEM if lp.0 != 0 => {
                // SAFETY: a synchronous WM_DRAWITEM carries a live DRAWITEMSTRUCT.
                let item = unsafe { (lp.0 as *const DRAWITEMSTRUCT).read_unaligned() };
                return Some(LRESULT(isize::from(self.draw_button(host, item))));
            }
            WM_CTLCOLORSTATIC => {
                return self.static_color(HDC(wp.0 as *mut c_void), HWND(lp.0 as *mut c_void));
            }
            WM_SYSCOLORCHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED => {
                self.refresh();
                return None;
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                // SAFETY: paired paint calls on the live receiving window; ps is local storage.
                let dc = unsafe { BeginPaint(root, &mut ps) };
                let ok = self.background(dc);
                let ended = unsafe { EndPaint(root, &ps) }.as_bool();
                if ok && ended {
                    self.paint_retry.set(false);
                } else if !self.paint_retry.replace(true) && self.root.get() == root {
                    // Retry at most once on a fresh paint DC. Don't spin if
                    // GDI itself is unavailable.
                    self.refresh();
                }
            }
            WM_PRINTCLIENT => {
                if !self.background(HDC(wp.0 as *mut c_void)) {
                    return Some(LRESULT(-1));
                }
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    pub(super) fn button_message(
        &self,
        host: &Host,
        c: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> Option<LRESULT> {
        if !self.ready.get() {
            return None;
        }
        let id = self.id_of(c)?;
        // SendMessage to a child bypasses both the queue and the root.
        self.outside_list_edge(c, msg);
        if id == SEARCH
            && matches!(
                msg,
                WM_KILLFOCUS | WM_SHOWWINDOW | WM_CAPTURECHANGED | WM_ENABLE | WM_CONTEXTMENU
            )
        {
            self.search.cancel_click();
        }
        // A nested message loop can deliver Esc without passing through Host::dispatch.
        if matches!(id, QUERY | RESULTS) && msg == WM_KEYDOWN && wp.0 == VK_ESCAPE.0 as usize {
            let key = MSG {
                hwnd: c,
                message: msg,
                wParam: wp,
                lParam: lp,
                ..Default::default()
            };
            if self.search_key(host, c, &key) == Some(true) {
                return Some(LRESULT(0));
            }
        }
        // A normal click moves focus from QUERY to RESULTS before selecting the row.
        // A focus change during a keyboard read or submission invalidates the action.
        if id == QUERY
            && (msg == WM_CANCELMODE
                || (msg == WM_KILLFOCUS
                    && (self.search.busy.get() || self.search.reading_selection.get())))
        {
            self.search.cancel_click();
        }
        if id == FEED {
            return self.notice_mouse(host, c, msg, lp);
        }
        if id == RESULTS {
            return self.search_mouse(host, c, msg, lp);
        }
        if !TAB_ORDER.contains(&id) {
            // EDIT and static labels keep their native procedures for remaining input.
            return None;
        }
        let owner_drawn =
            (RECEIPT..=UNDO).contains(&id) || (TILE_RECEIPT..=WINDOW_BOOK).contains(&id);
        let tile = tile_index(id).is_some();
        if let Some(result) = self.panel_button_message(id, c, msg, wp, lp) {
            return Some(result);
        }
        let shortcut = id <= BOOK;
        let root = self.root.get();
        match msg {
            WM_MOUSEMOVE if owner_drawn => {
                if self.drag.get().is_some() {
                    if let Some(p) = to_root(c, root, point(lp)) {
                        self.move_drag(p);
                    }
                    return Some(LRESULT(0));
                }
                let hot = enabled(c) && client_rect(c).is_some_and(|r| contains(r, point(lp)));
                if self.set_hot(id, hot) {
                    if hot {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: c,
                            dwHoverTime: 0,
                        };
                        // SAFETY: registration copies this initialized tracking request for the live child.
                        if !host.hidden() {
                            let _ = unsafe { TrackMouseEvent(&mut track) };
                        }
                    }
                    invalidate(c);
                }
            }
            WM_SHOWWINDOW if owner_drawn && wp.0 == 0 => {
                self.set_hot(id, false);
            }
            WM_MOUSELEAVE if owner_drawn => {
                self.set_hot(id, false);
                invalidate(c);
            }
            WM_ENABLE => {
                if wp.0 == 0 {
                    if self.pressed.get() == c {
                        self.cancel_press();
                    }
                    if owner_drawn {
                        self.set_hot(id, false);
                    }
                }
                if owner_drawn {
                    invalidate(c);
                }
            }
            WM_SETFOCUS => {
                if is_editor_input(id) && self.view().1 {
                    self.last_setting.set(id);
                }
                if owner_drawn || tile {
                    invalidate(c);
                }
            }
            WM_KILLFOCUS => {
                if self.pressed.get() == c {
                    self.cancel_press();
                }
                if owner_drawn || tile {
                    invalidate(c);
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
                if shortcut && self.view().1 && self.available(id) =>
            {
                if let Some(p) = to_root(c, root, point(lp)) {
                    self.start_drag(DragKind::Shortcut(id), p);
                }
                return Some(LRESULT(0));
            }
            WM_LBUTTONUP if owner_drawn && self.drag.get().is_some() => {
                if let Some(p) = to_root(c, root, point(lp)) {
                    self.finish_drag(p);
                } else {
                    self.cancel_drag();
                }
                return Some(LRESULT(0));
            }
            WM_RBUTTONDOWN if id == SEARCH => {
                if !self.workspace.menu_open.get()
                    && !self.search.open.get()
                    && self.available(id)
                    && client_rect(c).is_some_and(|r| contains(r, point(lp)))
                {
                    self.search.menu_press.set(Some(host.space_revision()));
                }
                return Some(LRESULT(0));
            }
            WM_RBUTTONUP if shortcut || tile || id == SEARCH || window_index(id).is_some() => {
                if id == SEARCH
                    && (self.search.menu_press.take() != Some(host.space_revision())
                        || !client_rect(c).is_some_and(|r| contains(r, point(lp))))
                {
                    return Some(LRESULT(0));
                }
                let mut screen = point(lp);
                // SAFETY: c is the live receiving child; POINT is stack storage.
                if unsafe { ClientToScreen(c, &mut screen).as_bool() } {
                    self.context_menu(host, c, Some(screen));
                }
                return Some(LRESULT(0));
            }
            WM_CONTEXTMENU if shortcut || tile || id == SEARCH || window_index(id).is_some() => {
                self.context_menu(host, c, menu_point(lp));
                return Some(LRESULT(0));
            }
            WM_CANCELMODE => {
                self.cancel_press();
                self.cancel_drag();
            }
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP if id >= CHECK_RECEIPT => {
                let message = MSG {
                    hwnd: c,
                    message: msg,
                    wParam: wp,
                    lParam: lp,
                    ..MSG::default()
                };
                if self.key(host, &message) {
                    return Some(LRESULT(0));
                }
            }
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP if !is_combo(id) => {
                if self.shortcut_key(host, c, msg, wp, lp) {
                    return Some(LRESULT(0));
                }
            }
            // Closed-list arrows and synthetic notifications still use the real COMBOBOX.
            // On the hidden bench, never hand it a request to show a native drop-down.
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if is_combo(id) && host.hidden() => {
                if self.available(id) {
                    focus(c);
                }
                return Some(LRESULT(0));
            }
            CB_SHOWDROPDOWN if is_combo(id) && host.hidden() && wp.0 != 0 => {
                return Some(LRESULT(0));
            }
            WM_KEYDOWN | WM_SYSKEYDOWN
                if is_combo(id) && host.hidden() && opens_combo(msg, wp, lp) =>
            {
                return Some(LRESULT(0));
            }
            _ => {}
        }
        None
    }

    fn set_hot(&self, id: i32, value: bool) -> bool {
        let mut hot = self.hot.get();
        let Some(slot) = hot.get_mut((id - RECEIPT) as usize) else {
            return false;
        };
        let changed = *slot != value;
        *slot = value;
        self.hot.set(hot);
        changed
    }

    pub(super) fn cleanup(&self) {
        self.ready.set(false);
        let root = self.root.take();
        self.generation.set(self.generation.get().wrapping_add(1));
        self.pressed.take();
        self.keys.set(0);
        self.context_key.set(false);
        self.open_lists.set(0);
        self.cancelled_lists.set(0);
        self.hot.set([false; 21]);
        self.last_setting.set(SYSTEM_EDGE);
        self.placing.set(false);
        self.publishing.set(false);
        self.frame_ok.set(true);
        self.layout_ok.set(true);
        self.plan.replace(Plan::default());
        self.preferences.borrow_mut().cancel();
        self.workspace.reset();
        self.search.reset();
        self.notices.reset_view();
        self.drag.take();
        release_if_owned(root);
        self.font_dpi.set(0);
        delete_fonts(self.fonts.take());
    }
}

fn subclass(c: HWND) -> bool {
    // SAFETY: c was created by this UI thread. Save the original procedure in
    // a private property before installing a callback with the WNDPROC ABI.
    unsafe {
        let original = GetWindowLongPtrW(c, GWLP_WNDPROC);
        if original == 0
            || SetPropW(c, PREVIOUS_PROC, Some(HANDLE(original as *mut c_void))).is_err()
        {
            return false;
        }
        if SetWindowLongPtrW(c, GWLP_WNDPROC, control_proc as *const () as isize) == 0 {
            let _ = RemovePropW(c, PREVIOUS_PROC);
            return false;
        }
        true
    }
}

unsafe extern "system" fn control_proc(c: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: this is the live callback HWND; the property holds only the native
    // previous procedure, usable through CallWindowProcW (not called as a Rust fn).
    let previous = unsafe {
        if msg == WM_NCDESTROY {
            RemovePropW(c, PREVIOUS_PROC).unwrap_or_default()
        } else {
            GetPropW(c, PREVIOUS_PROC)
        }
    };
    if previous.0.is_null() {
        return unsafe { DefWindowProcW(c, msg, wp, lp) };
    }
    // On destruction, detach before chaining so no later event can enter the adapter.
    if msg != WM_NCDESTROY {
        // SAFETY: GetParent just queries the control's owner on the same thread.
        if let Ok(root) = unsafe { GetParent(c) }
            && let Some(value) = desk_event(root, c, msg, wp, lp)
        {
            return value;
        }
        if !alive(c) {
            return LRESULT(0);
        }
    }
    call_previous(previous, c, msg, wp, lp)
}

fn native_control(c: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: c is the subclassed child currently processing this message.
    let previous = unsafe { GetPropW(c, PREVIOUS_PROC) };
    if previous.0.is_null() {
        return LRESULT(0);
    }
    call_previous(previous, c, msg, wp, lp)
}

fn call_previous(previous: HANDLE, c: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Windows supplied the nonzero WNDPROC value captured at installation.
    let previous = unsafe { mem::transmute::<*mut c_void, WNDPROC>(previous.0) };
    unsafe { CallWindowProcW(previous, c, msg, wp, lp) }
}

fn send(c: HWND, msg: u32, wp: usize, lp: isize) -> LRESULT {
    if !alive(c) {
        return LRESULT(0);
    }
    // SAFETY: all callers use synchronous, typed native-control messages on a
    // live UI-thread HWND; any non-handle pointer payload outlives this call.
    unsafe { SendMessageW(c, msg, Some(WPARAM(wp)), Some(LPARAM(lp))) }
}

fn show(c: HWND, visible: bool) {
    if alive(c) && shown(c) != visible {
        // SAFETY: only direct children, never the top-level desk or documents.
        unsafe {
            let _ = ShowWindow(c, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
}
fn enable(c: HWND, value: bool) {
    if alive(c) && enabled(c) != value {
        // SAFETY: the live child is owned by this UI thread.
        unsafe {
            let _ = EnableWindow(c, value);
        }
    }
}
fn enabled(c: HWND) -> bool {
    // SAFETY: window query on the UI thread, no pointer payload.
    unsafe { IsWindowEnabled(c).as_bool() }
}
fn invalidate(c: HWND) {
    if alive(c) {
        // SAFETY: Some(c) restricts invalidation to the live specified window.
        unsafe {
            let _ = InvalidateRect(Some(c), None, false);
        }
    }
}
fn focused() -> HWND {
    // SAFETY: thread-local focus query.
    unsafe { GetFocus() }
}
fn capture() -> HWND {
    // SAFETY: thread-local capture query.
    unsafe { GetCapture() }
}
fn release_if_owned(root: HWND) {
    if root != HWND::default() && capture() == root {
        // SAFETY: capture is ours on this UI thread; state is cleared before the callback.
        let _ = unsafe { ReleaseCapture() };
    }
}
fn delete_fonts(fonts: [HFONT; 2]) {
    for font in fonts {
        if !font.0.is_null() {
            // SAFETY: owns these fonts; controls have switched fonts or been destroyed.
            unsafe {
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
        }
    }
}
fn client_rect(hwnd: HWND) -> Option<RECT> {
    if !alive(hwnd) {
        return None;
    }
    let mut r = RECT::default();
    // SAFETY: hwnd is live, and r is writable for the duration of the call.
    unsafe { GetClientRect(hwnd, &mut r) }.ok().map(|()| r)
}
fn to_root(child: HWND, root: HWND, mut p: POINT) -> Option<POINT> {
    // SAFETY: both windows are live on this UI thread; p is writable POINT storage.
    unsafe {
        (ClientToScreen(child, &mut p).as_bool() && ScreenToClient(root, &mut p).as_bool())
            .then_some(p)
    }
}
fn place_combo(root: HWND, c: HWND, r: RECT, dpi: u32) -> bool {
    // SAFETY: c is a live direct child; requested height includes the dropdown.
    if unsafe {
        SetWindowPos(
            c,
            None,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .is_err()
    {
        return false;
    }
    let actual = child_box(root, c);
    actual.left == r.left
        && actual.right == r.right
        && actual.top == r.top
        && actual.bottom > actual.top
        && actual.bottom <= actual.top.saturating_add(px(30, dpi))
}
fn edge_marker(mut r: RECT, edge: u8, size: i32) -> Option<RECT> {
    let span = if vertical(edge) {
        r.right.saturating_sub(r.left)
    } else {
        r.bottom.saturating_sub(r.top)
    };
    let size = size.min(span / 2);
    if size <= 0 {
        return None;
    }
    match edge {
        0 => r.bottom = r.top + size,
        1 => r.left = r.right - size,
        2 => r.top = r.bottom - size,
        3 => r.right = r.left + size,
        _ => return None,
    }
    nonempty(r).then_some(r)
}
fn nonempty(r: RECT) -> bool {
    r.left < r.right && r.top < r.bottom
}
fn contains(r: RECT, p: POINT) -> bool {
    r.left <= p.x && p.x < r.right && r.top <= p.y && p.y < r.bottom
}
fn nonzero_dpi(dpi: u32) -> u32 {
    if dpi == 0 { 96 } else { dpi }
}
fn list_hit(list: HWND, lp: LPARAM) -> Option<usize> {
    // LB_ITEMFROMPOINT returns the nearest item even below the final row.
    let hit = send(list, LB_ITEMFROMPOINT, 0, lp.0).0;
    let i = hit as usize & 0xffff;
    let mut rect = RECT::default();
    (hit >> 16 == 0
        && send(list, LB_GETITEMRECT, i, (&mut rect as *mut RECT) as isize).0 >= 0
        && contains(rect, point(lp)))
    .then_some(i)
}

fn vertical(edge: u8) -> bool {
    matches!(edge, 1 | 3)
}
fn is_combo(id: i32) -> bool {
    matches!(id, SYSTEM_EDGE | ISLAND_EDGE)
}
fn is_editor_input(id: i32) -> bool {
    matches!(id, SYSTEM_EDGE..=CANCEL | CHECK_RECEIPT | CHECK_BOOK)
}
fn glyph(view: Settings, id: i32) -> u8 {
    match id {
        RECEIPT => view.receipt_mode,
        BOOK => view.book_mode,
        _ => 0,
    }
}
fn point(lp: LPARAM) -> POINT {
    POINT {
        x: lp.0 as i16 as i32,
        y: (lp.0 >> 16) as i16 as i32,
    }
}
fn menu_point(lp: LPARAM) -> Option<POINT> {
    let p = point(lp);
    (p.x != -1 || p.y != -1).then_some(p)
}
fn high_word(value: usize) -> u32 {
    ((value >> 16) & 0xffff) as u32
}
fn repeated(lp: LPARAM) -> bool {
    lp.0 & (1 << 30) != 0
}
fn checked(c: HWND) -> bool {
    send(c, BM_GETCHECK, 0, 0).0 == BST_CHECKED.0 as isize
}
fn check(c: HWND, value: bool) {
    send(
        c,
        BM_SETCHECK,
        (if value { BST_CHECKED } else { BST_UNCHECKED }).0 as usize,
        0,
    );
}
fn dropped(c: HWND) -> bool {
    send(c, CB_GETDROPPEDSTATE, 0, 0).0 != 0
}
fn opens_combo(msg: u32, key: WPARAM, lp: LPARAM) -> bool {
    (msg == WM_KEYDOWN && key.0 == VK_F4.0 as usize)
        || ((msg == WM_SYSKEYDOWN || lp.0 & (1 << 29) != 0)
            && (key.0 == VK_UP.0 as usize || key.0 == VK_DOWN.0 as usize))
}
