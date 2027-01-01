//! Win32 adapters for the two 03 documents; top-level windows belong to Host.
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{size_of, transmute};

use windows::Win32::Foundation::{
    COLORREF, ERROR_SUCCESS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, RECT, SetLastError,
    WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontIndirectW, DEFAULT_GUI_FONT, DeleteObject,
    FW_SEMIBOLD, GetStockObject, GetSysColor, GetSysColorBrush, HDC, HFONT, HGDIOBJ, LOGFONTW,
    SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETMODIFY};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::{Host, Role, alive, apply_font, focus, make_child, position, px, set_text, shown};
use crate::model::{Job, Review};

const SIDE: i32 = 100;
const RESTORE: i32 = 101;
const PLACEMENT: i32 = 102;
const HEADING: i32 = 103;
const HINT: i32 = 104;
const DOCUMENT: i32 = 105;
const VERSION: i32 = 106;
const TOOL: i32 = 107;
const CHECK: i32 = 108;
#[cfg(test)]
thread_local! {
    pub(super) static NOTICE: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    pub(super) static READS: Cell<u32> = const { Cell::new(0) };
    pub(super) static FAIL_REPLACE: Cell<bool> = const { Cell::new(false) };
    pub(super) static REDIRECT_BUTTON_FOCUS: Cell<Option<HWND>> = const { Cell::new(None) };
}
const REPORT: i32 = 109;
const DENY: i32 = 110;
const ALLOW: i32 = 111;
const WITHDRAW: i32 = 112;
const DESKTOP: i32 = 113;
const COUNT: usize = (DESKTOP - SIDE + 1) as usize;
const BUTTONS: [i32; 8] = [SIDE, RESTORE, DESKTOP, TOOL, CHECK, DENY, ALLOW, WITHDRAW];
const SS_NOPREFIX: u32 = 0x0080;
const EDIT_STYLE: u32 =
    WS_TABSTOP.0 | WS_VSCROLL.0 | (ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32;
const BUTTON_STYLE: u32 = WS_TABSTOP.0 | (BS_PUSHBUTTON | BS_MULTILINE) as u32;
const WM_DOC_BUTTON: u32 = WM_APP + 0x303;
const ORIGINAL_BUTTON: PCWSTR = w!("OptimaDesktop.Docs03.OriginalButtonProc");
const ORIGINAL_EDITOR: PCWSTR = w!("OptimaDesktop.Docs.OriginalEditorProc");
thread_local! {
    // Outermost synchronous EDIT operation. A fault poisons its remaining
    // notifications (including nested messages), not the next operation.
    static EDIT_OPERATION: Cell<Option<HWND>> = const { Cell::new(None) };
}
const KEY_ENTER: u8 = 1;
const KEY_SPACE: u8 = 2;
const KEY_ESCAPE: u8 = 4;

const EXAMPLE: &str =
    "Видна сумма квитанции\r\n\r\nВиден срок оплаты\r\n\r\nКвитанция помечена как демонстрационная";
const OFFLINE: &str = "Проверка отключена. Она ищет пустые критерии локально, без агента и сети.";
const READY: &str =
    "Проверка подключена. Разрешение на чтение требуется отдельно для каждого запуска.";
const ATTACH: &str = "Подключить проверку";
const DETACH: &str = "Снять проверку";
const LIMIT: &str = "Часть текста не вошла. Лимит — 16 000 единиц UTF-16.";
const NO_SPACE: &str = "Не хватило памяти. Текст мог сохраниться не полностью.";

struct Run {
    id: usize,
    version: u64,
    job: Job,
}

#[derive(Default)]
struct ReviewState {
    review: Review,
    // No editor reads: a later EN_CHANGE permits confirmation, not review.
    input_fault: Option<&'static str>,
    amended: bool,
    connected: bool,
    run: Option<Run>,
}

impl ReviewState {
    fn take_timer(&mut self) -> usize {
        self.run.take().map_or(0, |run| run.id)
    }
}

pub(super) struct Docs {
    role: Role,
    root: Cell<HWND>,
    controls: Cell<[HWND; COUNT]>,
    ready: Cell<bool>,
    font_dpi: Cell<Option<u32>>,
    requested_font_dpi: Cell<Option<u32>>,
    scaling_fonts: Cell<bool>,
    fonts: Cell<[HFONT; 3]>,
    last_focus: Cell<HWND>,
    held_keys: Cell<u8>,
    edit_keys: Cell<u8>,
    space_target: Cell<HWND>,
    state: RefCell<ReviewState>,
    reading: Cell<bool>,
}

impl Docs {
    pub(super) fn new(role: Role) -> Self {
        Self {
            role,
            root: Cell::new(HWND::default()),
            controls: Cell::new([HWND::default(); COUNT]),
            ready: Cell::new(false),
            font_dpi: Cell::new(None),
            requested_font_dpi: Cell::new(None),
            scaling_fonts: Cell::new(false),
            fonts: Cell::new([HFONT::default(); 3]),
            last_focus: Cell::new(HWND::default()),
            held_keys: Cell::new(0),
            edit_keys: Cell::new(0),
            space_target: Cell::new(HWND::default()),
            state: RefCell::new(ReviewState::default()),
            reading: Cell::new(false),
        }
    }

    fn book(&self) -> bool {
        self.role == Role::Book
    }

    fn control(&self, id: i32) -> HWND {
        self.controls.get()[(id - SIDE) as usize]
    }

    fn owns(&self, hwnd: HWND) -> bool {
        hwnd != HWND::default() && self.controls.get().contains(&hwnd)
    }

    pub(super) fn return_target(&self) -> HWND {
        let current = current_focus();
        let remembered = if self.owns(current) {
            current
        } else {
            self.last_focus.get()
        };
        if self.owns(remembered)
            && remembered != self.control(DESKTOP)
            && remembered != self.control(ALLOW)
            && available(remembered)
        {
            return remembered;
        }
        if self.book() {
            return self.control(DOCUMENT);
        }
        [RESTORE, SIDE, DESKTOP]
            .into_iter()
            .map(|id| self.control(id))
            .find(|&hwnd| available(hwnd))
            .unwrap_or_default()
    }

    pub(super) fn review_version(&self) -> u64 {
        self.state.borrow().review.version()
    }

    pub(super) fn timer_id(&self) -> usize {
        self.state.borrow().run.as_ref().map_or(0, |run| run.id)
    }

    fn add(&self, id: i32, class: &str, text: &str, style: u32, ex_style: u32) -> bool {
        let root = self.root.get();
        let hwnd = make_child(root, id, class, text, style, ex_style);
        if hwnd == HWND::default() || self.root.get() != root {
            return false;
        }
        let mut controls = self.controls.get();
        controls[(id - SIDE) as usize] = hwnd;
        self.controls.set(controls);
        class != "BUTTON" || subclass_button(hwnd)
    }

    fn button(&self, id: i32, text: &str) -> bool {
        self.add(id, "BUTTON", text, BUTTON_STYLE, 0)
    }

    fn label(&self, id: i32, text: &str) -> bool {
        self.add(id, "STATIC", text, SS_NOPREFIX, 0)
    }

    pub(super) fn build(&self, _host: &Host, root: HWND, dpi: u32) -> bool {
        if self.role == Role::Desk || !alive(root) || self.root.get() != HWND::default() {
            return false;
        }
        self.root.set(root);
        // Creation order is Tab order, not numeric ID order.
        if !(self.button(SIDE, "Рядом")
            && self.button(RESTORE, "Вернуть как было")
            && self.button(DESKTOP, "Стол Optima")
            && self.label(PLACEMENT, ""))
        {
            return false;
        }
        if self.book() {
            let edge = WS_EX_CLIENTEDGE.0;
            if !(self.label(HEADING, "Критерии приёмки")
                && self.label(
                    HINT,
                    "Одна строка — один критерий. Ctrl+Z — отменить правку.",
                )
                && self.add(
                    DOCUMENT,
                    "EDIT",
                    EXAMPLE,
                    EDIT_STYLE | ES_WANTRETURN as u32,
                    edge,
                )
                && self.label(VERSION, "")
                && self.button(TOOL, ATTACH)
                && self.button(CHECK, "Проверить требования")
                && self.add(
                    REPORT,
                    "EDIT",
                    OFFLINE,
                    EDIT_STYLE | ES_READONLY as u32,
                    edge,
                )
                && self.button(DENY, "Не разрешать")
                && self.button(ALLOW, "Разрешить один раз")
                && self.button(WITHDRAW, "Отозвать доступ"))
            {
                return false;
            }
            let editor = self.control(DOCUMENT);
            if !subclass(editor, ORIGINAL_EDITOR, editor_proc as *const () as isize) {
                return false;
            }
            send(editor, EM_SETLIMITTEXT, 16_000, 0);
            send(editor, EM_SETMODIFY, 0, 0);
            self.last_focus.set(editor);
            self.refresh_review(OFFLINE);
        } else {
            if !(self.label(HEADING, "К оплате: 5 100 ₽")
                && self.label(HINT, "Срок оплаты: до 10 января")
                && self.label(
                    REPORT,
                    "Демонстрационная квитанция. Это пример, не счёт к оплате.",
                ))
            {
                return false;
            }
            self.last_focus.set(self.control(SIDE));
        }
        self.scale_fonts(dpi);
        let ok = self.root.get() == root;
        self.ready.set(ok);
        ok
    }

    pub(super) fn resize(&self, _host: &Host, dpi: u32, _frame_ok: bool) {
        if !self.ready.get() {
            return;
        }
        self.scale_fonts(dpi);
        let root = self.root.get();
        if !alive(root) {
            return;
        }
        let mut client = RECT::default();
        // SAFETY: root is our UI-thread window; client is a writable RECT for the call.
        if unsafe { IsIconic(root).as_bool() || GetClientRect(root, &mut client).is_err() } {
            return;
        }
        // Measure the actual client even if Host could not apply the proposed DPI frame.
        let p = |dip| px(dip, dpi);
        let (margin, gap, row) = (p(16), p(8), p(32));
        let width = (client.right - 2 * margin).max(0);
        let half = ((width - gap) / 2).max(0);
        let place = |id, x, y, w: i32, h: i32| {
            position(
                self.control(id),
                RECT {
                    left: x,
                    top: y,
                    right: x + w.max(0),
                    bottom: y + h.max(0),
                },
            );
        };
        let full = |id, y, h| place(id, margin, y, width, h);
        let split = |left, right, y| {
            place(left, margin, y, half, row);
            place(right, margin + half + gap, y, width - half - gap, row);
        };
        let unit = (width - 2 * gap).max(0);
        let (primary, back) = (unit / 4, unit * 41 / 100);
        place(SIDE, margin, margin, primary, row);
        place(RESTORE, margin + primary + gap, margin, back, row);
        place(
            DESKTOP,
            margin + primary + back + 2 * gap,
            margin,
            unit - primary - back,
            row,
        );
        full(PLACEMENT, p(53), p(37));
        if !self.book() {
            full(HEADING, p(98), p(48));
            full(HINT, p(151), p(34));
            full(REPORT, p(199), p(64));
            return;
        }
        let height = client.bottom;
        let compact = height < p(460);
        let heading = p(if compact { 90 } else { 98 });
        full(HEADING, heading, p(29));
        full(HINT, heading + p(30), p(37));
        let action = p(310).max(height - margin) - row;
        let report_height = if compact {
            p(63)
        } else {
            (height / 6).max(p(76)).min(p(122))
        };
        let report = action - gap - report_height;
        let tool = report - row - gap;
        let version = tool - p(27);
        let edit = heading + p(68);
        full(DOCUMENT, edit, version - gap - edit);
        full(VERSION, version, p(23));
        split(TOOL, CHECK, tool);
        full(REPORT, report, report_height);
        split(DENY, ALLOW, action);
        place(WITHDRAW, margin, action, half, row);
    }

    fn scale_fonts(&self, dpi: u32) {
        self.requested_font_dpi.set(Some(dpi));
        if self.scaling_fonts.replace(true) {
            return;
        }
        // WM_SETFONT is synchronous. Finish rebinding every child before a nested DPI
        // change can retire any of the fonts currently being installed.
        while let Some(dpi) = self.requested_font_dpi.take() {
            if self.font_dpi.get() != Some(dpi) && self.root.get() != HWND::default() {
                self.scale_fonts_once(dpi);
            }
        }
        self.scaling_fonts.set(false);
    }

    fn scale_fonts_once(&self, dpi: u32) {
        let root = self.root.get();
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: SPI_GETNONCLIENTMETRICS fills the writable structure of exactly cbSize bytes.
        let mut spec = if unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&mut metrics as *mut NONCLIENTMETRICSW).cast::<c_void>()),
                0,
                dpi,
            )
        }
        .is_ok()
        {
            metrics.lfMessageFont
        } else {
            let mut fallback = LOGFONTW::default();
            for (dst, code) in fallback
                .lfFaceName
                .iter_mut()
                .zip("Segoe UI".encode_utf16())
            {
                *dst = code;
            }
            fallback
        };
        spec.lfHeight = -px(15, dpi);
        // SAFETY: each LOGFONTW is initialized and read only for the duration of the call.
        let fonts = unsafe {
            let body = CreateFontIndirectW(&spec);
            spec.lfWeight = FW_SEMIBOLD.0 as i32;
            spec.lfHeight = -px(22, dpi);
            let title = CreateFontIndirectW(&spec);
            spec.lfHeight = -px(34, dpi);
            let amount = if self.book() {
                HFONT::default()
            } else {
                CreateFontIndirectW(&spec)
            };
            [body, title, amount]
        };
        // SAFETY: DEFAULT_GUI_FONT is system-owned; never pass it to delete_fonts.
        let stock = unsafe { HFONT(GetStockObject(DEFAULT_GUI_FONT).0) };
        for id in SIDE..=DESKTOP {
            if self.root.get() != root {
                delete_fonts(fonts);
                return;
            }
            let hwnd = self.control(id);
            if hwnd == HWND::default() {
                continue;
            }
            let chosen = match id {
                HEADING if self.book() => fonts[1],
                HEADING => fonts[2],
                HINT if !self.book() => fonts[1],
                _ => fonts[0],
            };
            apply_font(
                hwnd,
                if chosen == HFONT::default() {
                    stock
                } else {
                    chosen
                },
            );
        }
        if self.root.get() != root {
            delete_fonts(fonts);
            return;
        }
        delete_fonts(self.fonts.replace(fonts));
        self.font_dpi.set(Some(dpi));
        if self.book() {
            let margin = px(6, dpi) as u16 as usize;
            for id in [DOCUMENT, REPORT] {
                send(
                    self.control(id),
                    EM_SETMARGINS,
                    (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                    (margin | (margin << 16)) as isize,
                );
            }
        }
    }

    fn refresh_review(&self, status: &str) {
        if self.root.get() == HWND::default() {
            return;
        }
        let (version, connected, asking, pending, fault, amended) = {
            let state = self.state.borrow();
            (
                state.review.version(),
                state.connected,
                state.review.asking(),
                state.review.pending(),
                state.input_fault,
                state.amended,
            )
        };
        let focused = current_focus();
        let check = self.control(CHECK);
        let deny = self.control(DENY);
        let allow = self.control(ALLOW);
        let withdraw = self.control(WITHDRAW);
        let report = self.control(REPORT);
        let can_check = connected && !asking && !pending && (fault.is_none() || amended);
        set_text(
            check,
            if fault.is_some() {
                "Список исправлен"
            } else {
                "Проверить требования"
            },
        );
        set_text(
            self.control(VERSION),
            &format!("Версия {version} · Правки только в памяти"),
        );
        set_text(self.control(TOOL), if connected { DETACH } else { ATTACH });
        // SAFETY: these are our direct child controls, never the top-level window.
        unsafe {
            let _ = EnableWindow(check, can_check);
        }
        if (!asking && (focused == deny || focused == allow))
            || (!pending && focused == withdraw)
            || (!can_check && focused == check)
        {
            focus(if can_check { check } else { report });
        }
        if let Some(reason) = fault {
            let action = if connected {
                "Исправьте список и нажмите «Список исправлен»."
            } else {
                "Исправьте список и подключите проверку."
            };
            set_text(report, &format!("{reason} {action}"));
        } else {
            set_text(report, status);
        }
        // SAFETY: only our own action buttons are shown/hidden, without activation.
        unsafe {
            for (hwnd, visible) in [(deny, asking), (allow, asking), (withdraw, pending)] {
                let _ = ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    fn cancel_review(&self, status: &str) {
        let timer = {
            let mut state = self.state.borrow_mut();
            state.review.revoke();
            state.take_timer()
        };
        stop_timer(self.root.get(), timer);
        self.refresh_review(status);
    }

    fn edited(&self) {
        let (connected, interrupted, timer) = {
            let mut state = self.state.borrow_mut();
            let interrupted = state.review.asking() || state.review.pending();
            state.review.edit();
            state.amended =
                state.input_fault.is_some() && EDIT_OPERATION.get() == Some(self.control(DOCUMENT));
            (state.connected, interrupted, state.take_timer())
        };
        stop_timer(self.root.get(), timer);
        self.refresh_review(if !connected {
            OFFLINE
        } else if interrupted {
            "Книга изменена. Старый запрос отменён. Для новой версии запросите проверку снова."
        } else {
            "Книга изменена. Проверку текущей версии можно запросить заново."
        });
    }

    fn may_read(&self, version: u64) -> bool {
        let state = self.state.borrow();
        self.ready.get()
            && state.connected
            && state.input_fault.is_none()
            && state.review.asking()
            && state.review.version() == version
    }

    // Only the explicit Allow action reaches this function, never EDIT notifications.
    fn read_editor(&self, version: u64) -> Option<String> {
        let editor = self.control(DOCUMENT);
        if !alive(editor) || !self.may_read(version) {
            return None;
        }
        // SAFETY: editor is our live Unicode EDIT on the UI thread; no model borrow is held.
        #[cfg(test)]
        READS.set(READS.get() + 1);
        let length = unsafe {
            SetLastError(ERROR_SUCCESS);
            let n = GetWindowTextLengthW(editor);
            if n < 0 || (n == 0 && GetLastError() != ERROR_SUCCESS) {
                return None;
            }
            n.checked_add(1)? as usize
        };
        let mut buffer = Vec::new();
        buffer.try_reserve_exact(length).ok()?;
        buffer.resize(length, 0u16);
        if self.control(DOCUMENT) != editor || !self.may_read(version) {
            return None;
        }
        // SAFETY: size includes NUL, fits Win32's i32 count and the buffer stays writable.
        let copied = unsafe {
            SetLastError(ERROR_SUCCESS);
            let n = GetWindowTextW(editor, &mut buffer);
            if n < 0 || (n == 0 && (length != 1 || GetLastError() != ERROR_SUCCESS)) {
                return None;
            }
            n as usize
        };
        if copied + 1 != length || copied > 16_000 {
            return None;
        }
        String::from_utf16(buffer.get(..copied)?).ok()
    }

    fn permit(&self, host: &Host) {
        let version = self.review_version();
        if !self.may_read(version) || self.reading.replace(true) {
            return;
        }
        let text = self.read_editor(version);
        self.reading.set(false);
        if !self.may_read(version) {
            return; // A reentrant edit, revoke or destruction already invalidated consent.
        }
        let Some(text) = text else {
            self.cancel_review(
                "Не удалось прочитать редактор. Снимок не создан; запросите проверку заново.",
            );
            return;
        };
        let job = self.state.borrow_mut().review.allow(|| text);
        let Some(job) = job else {
            self.cancel_review("Снимок не создан. Запросите проверку текущей версии заново.");
            return;
        };
        let id = host.next_timer();
        let root = self.root.get();
        if id == 0 || !alive(root) {
            self.cancel_review(
                "Не удалось отложить проверку. Разрешение отозвано; можно повторить.",
            );
            return;
        }
        self.state.borrow_mut().run = Some(Run { id, version, job });
        // SAFETY: non-null document HWND and a Host-issued unique ID; no callback, only WM_TIMER.
        let installed = unsafe { SetTimer(Some(root), id, 1600, None) };
        if installed == 0 || installed != id {
            stop_timer(root, installed);
            if self.timer_id() == id {
                self.cancel_review(
                    "Не удалось отложить проверку. Разрешение отозвано; можно повторить.",
                );
            }
        } else if self.timer_id() == id {
            self.refresh_review(&format!(
                "Снимок версии {version} разрешён один раз. До ответа доступ можно отозвать."
            ));
        } else {
            stop_timer(root, installed);
        }
    }

    fn finish_review(&self, host: &Host, id: usize) {
        let (text, version) = {
            let mut state = self.state.borrow_mut();
            if id == 0 || state.run.as_ref().is_none_or(|run| run.id != id) {
                return;
            }
            let Some(run) = state.run.take() else { return };
            if run.version != state.review.version() {
                state.review.revoke();
                (
                    "Снимок устарел. Запросите проверку текущей версии заново.".into(),
                    None,
                )
            } else if let Some(result) = state.review.finish(&run.job) {
                (
                    format!(
                        "Результат снимка версии {} · Разовый доступ завершён.\r\n{result}",
                        run.version
                    ),
                    Some(run.version),
                )
            } else {
                state.review.revoke();
                (
                    "Ответ не принят. Запросите проверку текущей версии заново.".into(),
                    None,
                )
            }
        };
        let root = self.root.get();
        // Refresh can reenter Win32. Bind the result to this instance before that.
        let notice = version.and_then(|version| {
            let entry = host.entry(Role::Book)?;
            (entry.h == root
                && entry
                    .doc
                    .as_ref()
                    .is_some_and(|doc| std::ptr::eq(doc, self))
                && host.live(&entry))
            .then_some((entry.epoch, version))
        });
        stop_timer(root, id);
        self.refresh_review(&text);
        if let Some((epoch, version)) = notice {
            host.desk.notify_review(epoch, version);
        }
    }

    fn invoke(&self, host: &Host, id: i32) {
        // Both press-time commands and keyboard shortcuts can bypass WM_COMMAND
        // while EM_GETMODIFY is still on the stack, before modal disablement.
        if host.closing.get() {
            return;
        }
        if !self.ready.get() || !enabled(self.root.get()) {
            return;
        }
        match id {
            DESKTOP => {
                self.last_focus.set(current_focus());
                if !host.activate(Role::Desk) && self.ready.get() {
                    set_text(
                        self.control(PLACEMENT),
                        "Не удалось активировать стол Optima.",
                    );
                }
            }
            SIDE if !host.paired() => {
                host.pair_command(self.role, false);
            }
            RESTORE if host.paired() => {
                host.pair_command(self.role, true);
            }
            TOOL if self.book() => {
                let connected = {
                    let mut state = self.state.borrow_mut();
                    state.connected = !state.connected;
                    state.connected
                };
                if connected {
                    self.refresh_review(READY);
                } else {
                    self.cancel_review("Проверка снята, доступ отозван. Книга не изменена.");
                }
            }
            CHECK if self.book() && !self.reading.get() => {
                let requested = {
                    let mut state = self.state.borrow_mut();
                    if !state.connected || state.review.asking() || state.review.pending() {
                        return;
                    }
                    if state.input_fault.is_some() {
                        if !state.amended {
                            return;
                        }
                        state.input_fault = None;
                        state.amended = false;
                        drop(state);
                        self.refresh_review(READY);
                        return;
                    }
                    state.review.request()
                };
                if requested {
                    let version = self.review_version();
                    let Some(button) = super::renew_button(self.root.get(), ALLOW, subclass_button)
                    else {
                        self.cancel_review("Не удалось подготовить согласие. Текст не прочитан.");
                        return;
                    };
                    let mut controls = self.controls.get();
                    controls[(ALLOW - SIDE) as usize] = button;
                    self.controls.set(controls);
                    if !self.may_read(version) {
                        return;
                    }
                    self.refresh_review(&format!("Разрешить только снимок текущей версии {version}? Текст будет прочитан только после отдельного согласия."));
                    let deny = self.control(DENY);
                    if available(deny) {
                        focus(deny);
                    }
                } else {
                    self.refresh_review("Запрос не принят. Попробуйте снова.");
                }
            }
            DENY => {
                let asking = self.state.borrow().review.asking();
                if asking {
                    self.cancel_review("Разрешение не выдано. Текст не прочитан.");
                }
            }
            ALLOW if self.book() => self.permit(host),
            WITHDRAW => {
                let pending = self.state.borrow().review.pending();
                if pending {
                    self.cancel_review("Доступ отозван. Ответ этого запуска не будет показан.");
                }
            }
            _ => {}
        }
    }

    fn button_id(&self, hwnd: HWND) -> Option<i32> {
        if hwnd == HWND::default() {
            return None;
        }
        BUTTONS
            .into_iter()
            .find(|&id| self.control(id) == hwnd && available(hwnd))
    }

    fn cancel_space(&self) -> HWND {
        let target = self.space_target.replace(HWND::default());
        if target != HWND::default() {
            send(target, BM_SETSTATE, 0, 0);
        }
        target
    }

    fn mouse_press(&self, host: &Host, from: HWND) -> bool {
        self.cancel_space();
        // Revoke on the initial press, not the later BN_CLICKED: the timer can expire
        // while the mouse is held. Space also revokes on press, never on repeat.
        let pending = self.state.borrow().review.pending();
        if pending && let Some(id @ (TOOL | WITHDRAW)) = self.button_id(from) {
            self.invoke(host, id);
            return true;
        }
        false
    }

    // Close confirmation suppresses commands, not revocation of a stale review.
    pub(super) fn invalidates_review(&self, wp: WPARAM, lp: LPARAM) -> bool {
        self.book()
            && (wp.0 & 0xffff) as i32 == DOCUMENT
            && matches!(
                ((wp.0 >> 16) & 0xffff) as u32,
                EN_CHANGE | EN_MAXTEXT | EN_ERRSPACE
            )
            && lp.0 != 0
            && HWND(lp.0 as *mut c_void) == self.control(DOCUMENT)
    }

    pub(super) fn message(&self, host: &Host, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_COMMAND => {
                let id = (wp.0 & 0xffff) as i32;
                let code = ((wp.0 >> 16) & 0xffff) as u32;
                let from = HWND(lp.0 as *mut c_void);
                if self.ready.get()
                    && (SIDE..=DESKTOP).contains(&id)
                    && from != HWND::default()
                    && from == self.control(id)
                {
                    if id == DOCUMENT && self.book() {
                        #[cfg(test)]
                        NOTICE.with_borrow_mut(|v| v.push(code));
                        match code {
                            EN_MAXTEXT | EN_ERRSPACE => {
                                if EDIT_OPERATION.get().is_some() {
                                    EDIT_OPERATION.set(Some(HWND::default()));
                                }
                                {
                                    let mut state = self.state.borrow_mut();
                                    state.input_fault =
                                        Some(if code == EN_MAXTEXT { LIMIT } else { NO_SPACE });
                                    state.amended = false;
                                }
                                self.cancel_review(READY);
                                self.cancel_space();
                            }
                            EN_CHANGE => self.edited(),
                            EN_KILLFOCUS => self.edit_keys.set(0),
                            _ => {}
                        }
                    } else if code == BN_CLICKED && self.button_id(from) == Some(id) {
                        self.cancel_space();
                        self.invoke(host, id);
                    }
                }
                Some(LRESULT(0))
            }
            WM_DOC_BUTTON => {
                let from = HWND(lp.0 as *mut c_void);
                if !self.ready.get() || !self.owns(from) {
                    return Some(LRESULT(0));
                }
                let event = wp.0 as u32;
                if matches!(event, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
                    return Some(LRESULT(if self.mouse_press(host, from) { 1 } else { 0 }));
                }
                if self.space_target.get() == from {
                    self.cancel_space();
                }
                Some(LRESULT(0))
            }
            WM_TIMER => {
                // A modal close confirmation disables its owner. Leave the live run intact
                // until the user declines (next tick) or Host destroys the document (cleanup).
                if !host.closing.get()
                    && self.ready.get()
                    && self.book()
                    && enabled(self.root.get())
                {
                    self.finish_review(host, wp.0);
                }
                Some(LRESULT(0))
            }
            WM_CANCELMODE | WM_CAPTURECHANGED => {
                self.cancel_space();
                self.edit_keys.set(0);
                None
            }
            WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE => {
                let hwnd = current_focus();
                if self.owns(hwnd) {
                    self.last_focus.set(hwnd);
                }
                self.cancel_space();
                self.edit_keys.set(0);
                None // activation itself belongs to Host
            }
            WM_ACTIVATEAPP if wp.0 == 0 => {
                self.cancel_space();
                self.edit_keys.set(0);
                None
            }
            WM_CTLCOLORSTATIC if self.owns(HWND(lp.0 as *mut c_void)) && wp.0 != 0 => {
                let dc = HDC(wp.0 as *mut c_void);
                // SAFETY: WM_CTLCOLORSTATIC supplies this HDC for the duration of the message.
                // The returned system brush is borrowed from Windows, not owned by Docs.
                unsafe {
                    SetTextColor(dc, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
                    SetBkColor(dc, COLORREF(GetSysColor(COLOR_WINDOW)));
                    Some(LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize))
                }
            }
            _ => None,
        }
    }

    pub(super) fn key(&self, host: &Host, msg: &MSG) -> bool {
        if !self.ready.get() {
            return false;
        }
        if matches!(msg.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) && self.owns(msg.hwnd) {
            return self.mouse_press(host, msg.hwnd);
        }
        let key = msg.wParam.0;
        let bit = if key == VK_RETURN.0 as usize {
            KEY_ENTER
        } else if key == VK_SPACE.0 as usize {
            KEY_SPACE
        } else if key == VK_ESCAPE.0 as usize {
            KEY_ESCAPE
        } else {
            0
        };
        match msg.message {
            WM_KEYUP | WM_SYSKEYUP => {
                self.edit_keys.set(self.edit_keys.get() & !bit);
                let held = self.held_keys.get();
                self.held_keys.set(held & !bit);
                if held & bit == 0 {
                    return false;
                }
                if bit == KEY_SPACE {
                    let target = self.cancel_space();
                    if msg.message == WM_KEYUP
                        && target == msg.hwnd
                        && target == current_focus()
                        && let Some(id) = self.button_id(target)
                    {
                        self.invoke(host, id);
                    }
                }
                return true;
            }
            WM_SYSKEYDOWN => {
                self.cancel_space();
                return false;
            }
            WM_KEYDOWN => {}
            _ => return false,
        }
        let root = self.root.get();
        if bit != KEY_SPACE {
            self.cancel_space();
        }
        if key == VK_TAB.0 as usize {
            self.edit_keys.set(0);
            show_focus(root);
            let current = self.owns(msg.hwnd).then_some(msg.hwnd);
            // SAFETY: root and optional current are this document and its direct UI-thread child.
            if let Ok(next) = unsafe { GetNextDlgTabItem(root, current, host.shift()) } {
                focus(next);
            }
            return true;
        }
        if bit == 0 {
            return false;
        }
        let repeat = msg.lParam.0 & 0x4000_0000 != 0;
        if !repeat {
            self.held_keys.set(self.held_keys.get() & !bit);
            self.edit_keys.set(self.edit_keys.get() & !bit);
            if bit == KEY_SPACE {
                self.cancel_space();
            }
        }
        if self.held_keys.get() & bit != 0 {
            return true;
        }
        let asking = self.book() && self.state.borrow().review.asking();
        if bit == KEY_ESCAPE {
            if !asking {
                return false;
            }
            self.held_keys.set(self.held_keys.get() | bit);
            if !repeat {
                self.invoke(host, DENY);
            }
            return true;
        }
        if let Some(id) = self.button_id(msg.hwnd) {
            self.held_keys.set(self.held_keys.get() | bit);
            if !repeat {
                show_focus(root);
                let revoke_now =
                    matches!(id, TOOL | WITHDRAW) && self.state.borrow().review.pending();
                if bit == KEY_SPACE && !revoke_now {
                    self.space_target.set(msg.hwnd);
                    send(msg.hwnd, BM_SETSTATE, 1, 0);
                } else {
                    self.invoke(host, id);
                }
            }
            return true;
        }
        if msg.hwnd == self.control(DOCUMENT) {
            // An activation key held in another control/window must not start editing here.
            // A key that genuinely began in the EDIT still autorepeats natively.
            if repeat && self.edit_keys.get() & bit == 0 {
                return true;
            }
            self.edit_keys.set(self.edit_keys.get() | bit);
        }
        false
    }

    pub(super) fn cleanup(&self) {
        self.ready.set(false);
        let root = self.root.replace(HWND::default());
        let timer = {
            let mut state = self.state.borrow_mut();
            state.connected = false;
            state.review.revoke();
            state.take_timer()
        };
        self.reading.set(false);
        self.controls.set([HWND::default(); COUNT]);
        self.last_focus.set(HWND::default());
        self.space_target.set(HWND::default());
        self.held_keys.set(0);
        self.edit_keys.set(0);
        self.font_dpi.set(None);
        self.requested_font_dpi.set(None);
        stop_timer(root, timer);
        // The children have been destroyed before the parent's WM_NCDESTROY.
        delete_fonts(self.fonts.replace([HFONT::default(); 3]));
    }
}

fn current_focus() -> HWND {
    // SAFETY: queries only the current UI thread's input queue.
    unsafe { GetFocus() }
}

fn enabled(hwnd: HWND) -> bool {
    // SAFETY: IsWindowEnabled only queries the HWND, on our UI thread.
    alive(hwnd) && unsafe { IsWindowEnabled(hwnd).as_bool() }
}

fn available(hwnd: HWND) -> bool {
    shown(hwnd) && enabled(hwnd)
}

fn send(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> LRESULT {
    if hwnd == HWND::default() {
        return LRESULT(0);
    }
    // SAFETY: callers send to their own UI-thread controls with scalar message parameters.
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wp)), Some(LPARAM(lp))) }
}

fn show_focus(root: HWND) {
    send(
        root,
        WM_CHANGEUISTATE,
        (UIS_CLEAR | (UISF_HIDEFOCUS << 16)) as usize,
        0,
    );
}

fn stop_timer(root: HWND, id: usize) {
    if root != HWND::default() && id != 0 {
        // SAFETY: kills only the unique ID allocated for this document HWND, never a thread timer.
        unsafe {
            let _ = KillTimer(Some(root), id);
        }
    }
}

fn delete_fonts(fonts: [HFONT; 3]) {
    for font in fonts {
        if font != HFONT::default() {
            // SAFETY: these owned fonts were replaced on all live controls or the controls died.
            unsafe {
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
        }
    }
}

fn subclass_button(hwnd: HWND) -> bool {
    subclass(hwnd, ORIGINAL_BUTTON, button_proc as *const () as isize)
}

fn subclass(hwnd: HWND, key: PCWSTR, procedure: isize) -> bool {
    // SAFETY: hwnd is a freshly created Unicode control on this thread. Keep the opaque former
    // WNDPROC as a property before installing ours; it is only ever used with CallWindowProcW.
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if old == 0 || SetPropW(hwnd, key, Some(HANDLE(old as *mut c_void))).is_err() {
            return false;
        }
        if SetWindowLongPtrW(hwnd, GWLP_WNDPROC, procedure) == 0 {
            let _ = RemovePropW(hwnd, key);
            return false;
        }
    }
    true
}

unsafe extern "system" fn editor_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: this token belongs to this EDIT and is forwarded only via CallWindowProcW.
    unsafe {
        let old = GetPropW(hwnd, ORIGINAL_EDITOR);
        if old.0.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, old.0 as isize);
            let _ = RemovePropW(hwnd, ORIGINAL_EDITOR);
        }
        let outer = EDIT_OPERATION.get().is_none();
        if outer {
            EDIT_OPERATION.set(Some(hwnd));
        }
        // Inject the error inside EDIT; the real replacement emits the trailing change.
        #[cfg(test)]
        if outer
            && msg == windows::Win32::UI::Controls::EM_REPLACESEL
            && FAIL_REPLACE.replace(false)
            && let Ok(parent) = GetParent(hwnd)
        {
            SendMessageW(
                parent,
                WM_COMMAND,
                Some(WPARAM(DOCUMENT as usize | (EN_ERRSPACE as usize) << 16)),
                Some(LPARAM(hwnd.0 as isize)),
            );
        }
        let result = CallWindowProcW(transmute::<*mut c_void, WNDPROC>(old.0), hwnd, msg, wp, lp);
        if outer {
            EDIT_OPERATION.set(None);
        }
        result
    }
}

unsafe extern "system" fn button_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Windows entered this procedure for the subclassed BUTTON. The non-null property
    // is a same-width Win32 WNDPROC token; never invoke it as a Rust function pointer.
    let old = unsafe { GetPropW(hwnd, ORIGINAL_BUTTON) };
    if old.0.is_null() {
        // SAFETY: all parameters are the original Windows message for this window.
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    // SAFETY: the stored token is non-null and came from GWLP_WNDPROC of this very window.
    let original = unsafe { transmute::<*mut c_void, WNDPROC>(old.0) };
    if msg == WM_NCDESTROY {
        // SAFETY: the token restores the former procedure of this HWND; the property is ours.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, old.0 as isize);
            let _ = RemovePropW(hwnd, ORIGINAL_BUTTON);
        }
    } else if matches!(
        msg,
        WM_KILLFOCUS | WM_CANCELMODE | WM_CAPTURECHANGED | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK
    ) || (matches!(msg, WM_ENABLE | WM_SHOWWINDOW) && wp.0 == 0)
    {
        // SAFETY: only direct children were subclassed. The private synchronous message passes
        // only a message number and HWND; parent routing keeps Docs alive without a raw self.
        if let Ok(root) = unsafe { GetParent(hwnd) }
            && (send(root, WM_DOC_BUTTON, msg as usize, hwnd.0 as isize).0 != 0 || !alive(hwnd))
        {
            return LRESULT(0);
        }
    }
    // SAFETY: delegate unchanged parameters to the original Win32 procedure of this button.
    let result = unsafe { CallWindowProcW(original, hwnd, msg, wp, lp) };
    #[cfg(test)]
    if msg == WM_SETFOCUS
        && current_focus() == hwnd
        && let Some(control) = REDIRECT_BUTTON_FOCUS.take()
        && !focus(control)
    {
        REDIRECT_BUTTON_FOCUS.set(Some(control));
    }
    result
}
