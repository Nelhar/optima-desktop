//! GDI painter for desk 03. The caller retains ownership of its DC and font.
use super::layout::Plan;
use std::mem::size_of;
use windows::Win32::Foundation::{COLORREF, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::{
    ODS_DISABLED, ODS_FOCUS, ODS_HOTLIGHT, ODS_NOFOCUSRECT, ODS_SELECTED,
};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows::core::PWSTR;

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | (g << 8) | (b << 16))
}

const INK: COLORREF = rgb(0xf4, 0xf8, 0xfa);
const PANEL: COLORREF = rgb(0x17, 0x2a, 0x3b);
const BAND: COLORREF = rgb(0x10, 0x1b, 0x28);
const SHINE: COLORREF = rgb(0x35, 0x4a, 0x5c);
const HOVER: COLORREF = rgb(0x26, 0x3d, 0x50);
const PRESSED: COLORREF = rgb(0x36, 0x54, 0x68);
const FOCUS: COLORREF = rgb(0x8c, 0xe5, 0xd2);
const MUTED: COLORREF = rgb(0xa3, 0xb3, 0xbf);
const DISABLED: COLORREF = rgb(0x1c, 0x2b, 0x38);

// Local mirror of the documented HIGHCONTRASTW SPI payload.
#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    default_scheme: PWSTR,
}

#[cfg(test)]
thread_local! {pub(super) static TEST_HC:std::cell::Cell<Option<bool>>=const{std::cell::Cell::new(None)};}
pub(super) fn high_contrast() -> bool {
    #[cfg(test)]
    if let Some(value) = TEST_HC.get() {
        return value;
    }
    const ON: u32 = 1; // HCF_HIGHCONTRASTON
    let size = size_of::<HighContrast>() as u32;
    let mut hc = HighContrast {
        size,
        flags: 0,
        default_scheme: PWSTR::null(),
    };
    // SAFETY: SPI_GETHIGHCONTRAST takes a writable HIGHCONTRASTW for this call.
    // It does not retain the pointer; the optional scheme is not dereferenced.
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&raw mut hc).cast()),
            Default::default(),
        )
    };
    result.is_err() || hc.flags & ON != 0
}

fn sys_color(index: SYS_COLOR_INDEX) -> COLORREF {
    // SAFETY: the index is a system color constant; there are no pointers.
    COLORREF(unsafe { GetSysColor(index) })
}

fn ink_for(hc: bool) -> COLORREF {
    if hc { sys_color(COLOR_WINDOWTEXT) } else { INK }
}
fn panel_for(hc: bool) -> COLORREF {
    if hc { sys_color(COLOR_WINDOW) } else { PANEL }
}
fn strip_for(hc: bool) -> COLORREF {
    if hc { sys_color(COLOR_BTNFACE) } else { BAND }
}

pub(super) fn ink() -> COLORREF {
    ink_for(high_contrast())
}
pub(super) fn panel() -> COLORREF {
    panel_for(high_contrast())
}

#[derive(Clone, Copy)]
struct Scale(u16);

impl Scale {
    fn new(dpi: u32) -> Option<Self> {
        // WM_DPICHANGED carries DPI in a WORD; reject out-of-range synthetic input.
        u16::try_from(if dpi == 0 { 96 } else { dpi })
            .ok()
            .map(Self)
    }

    fn px(self, dip: i32) -> i32 {
        let n = i64::from(dip) * i64::from(self.0);
        ((n + n.signum() * 48) / 96) as i32
    }
}

struct SavedDc {
    dc: HDC,
    level: i32,
}

impl SavedDc {
    fn new(dc: HDC) -> Option<Self> {
        if dc.is_invalid() {
            return None;
        }
        // SAFETY: borrow the caller's live DC for a synchronous operation on the UI thread.
        let level = unsafe { SaveDC(dc) };
        if level == 0 {
            None
        } else {
            Some(Self { dc, level })
        }
    }

    // None is an API error; an empty intersection is a successful no-op.
    fn clip(&self, r: RECT) -> Option<bool> {
        if !drawable(r) {
            return None;
        }
        // SAFETY: successful SaveDC on this DC; validated logical RECT, no pointers.
        let kind = unsafe { IntersectClipRect(self.dc, r.left, r.top, r.right, r.bottom) };
        (kind.0 != ERROR).then_some(kind != NULLREGION)
    }

    fn clip_frames(&self, r: RECT) -> Option<bool> {
        #[cfg(test)]
        if refuse_frames(true) {
            return None;
        }
        self.clip(r)
    }

    fn restore(&mut self) -> bool {
        // SAFETY: restore only the live level saved on this DC, nested levels first.
        if self.level != 0 && !unsafe { RestoreDC(self.dc, self.level) }.as_bool() {
            return false;
        }
        self.level = 0;
        true
    }
}

impl Drop for SavedDc {
    fn drop(&mut self) {
        self.restore();
    }
}

struct OwnedObject(HGDIOBJ);

impl OwnedObject {
    fn new(handle: impl Into<HGDIOBJ>) -> Option<Self> {
        let handle = handle.into();
        if handle.is_invalid() {
            None
        } else {
            Some(Self(handle))
        }
    }
}

impl Drop for OwnedObject {
    fn drop(&mut self) {
        // SAFETY: only successful creations are owned. They are never selected, or
        // for fitted fonts have been deselected by replacement or by RestoreDC.
        let _ = unsafe { DeleteObject(self.0) };
    }
}

fn size_x(r: RECT) -> i32 {
    r.right - r.left
}
fn size_y(r: RECT) -> i32 {
    r.bottom - r.top
}

fn drawable(r: RECT) -> bool {
    // GDI region coordinates are signed 27-bit. This also bounds RECT arithmetic.
    const MIN: i32 = -(1 << 26);
    const MAX: i32 = (1 << 26) - 1;
    r.left < r.right
        && r.top < r.bottom
        && r.left >= MIN
        && r.top >= MIN
        && r.right <= MAX
        && r.bottom <= MAX
}

fn inset(r: RECT, x: i32, y: i32) -> RECT {
    RECT {
        left: r.left + x,
        top: r.top + y,
        right: r.right - x,
        bottom: r.bottom - y,
    }
}

#[cfg(test)]
thread_local! {pub(super) static REFUSE_FILL:std::cell::Cell<u8>=const{std::cell::Cell::new(0)};}
#[cfg(test)]
thread_local! {pub(super) static REFUSE_BUTTON:std::cell::Cell<u8>=const{std::cell::Cell::new(0)};}
fn save_button(dc: HDC, id: i32) -> Option<SavedDc> {
    #[cfg(test)]
    if id == 201 && REFUSE_BUTTON.get() > 0 {
        REFUSE_BUTTON.set(REFUSE_BUTTON.get() - 1);
        return None;
    }
    let _ = id;
    SavedDc::new(dc)
}
fn fill_with(dc: HDC, r: RECT, brush: HBRUSH) -> bool {
    if !drawable(r) || brush.is_invalid() {
        return false;
    }
    // SAFETY: the DC and brush are live; FillRect reads only a local RECT.
    #[cfg(test)]
    if REFUSE_FILL.get() > 0 {
        REFUSE_FILL.set(REFUSE_FILL.get() - 1);
        return false;
    }
    unsafe { FillRect(dc, &raw const r, brush) != 0 }
}

pub(super) fn fill(dc: HDC, r: RECT, color: COLORREF) -> bool {
    if !drawable(r) {
        return true;
    }
    // SAFETY: pure color argument; own the returned brush without selecting it.
    let brush = unsafe { CreateSolidBrush(color) };
    let Some(_brush) = OwnedObject::new(brush) else {
        return false;
    };
    fill_with(dc, r, brush)
}

fn round_fill(dc: HDC, r: RECT, radius: i32, color: COLORREF) -> bool {
    if !drawable(r) {
        return false;
    }
    let d = (2 * radius).min(size_x(r)).min(size_y(r));
    if d <= 1 {
        return fill(dc, r, color);
    }
    // SAFETY: representable coordinates and a positive diameter; the region and
    // brush are used only by FillRgn, never selected into the DC.
    let region = unsafe { CreateRoundRectRgn(r.left, r.top, r.right, r.bottom, d, d) };
    let Some(_region) = OwnedObject::new(region) else {
        return false;
    };
    let brush = unsafe { CreateSolidBrush(color) };
    let Some(_brush) = OwnedObject::new(brush) else {
        return false;
    };
    unsafe { FillRgn(dc, region, brush).as_bool() }
}

fn outline(dc: HDC, r: RECT, radius: i32, weight: i32, edge: COLORREF, face: COLORREF) -> bool {
    if !drawable(r) {
        return true;
    }
    if weight == 0 {
        round_fill(dc, r, radius, face)
    } else {
        round_fill(dc, r, radius, edge)
            && round_fill(dc, inset(r, weight, weight), radius - weight, face)
    }
}

pub(super) fn background(
    dc: HDC,
    client: RECT,
    plan: &Plan,
    dpi: u32,
    editing: bool,
    marker: Option<RECT>,
) -> bool {
    let Plan {
        system,
        islands,
        work,
        frames,
        grips,
        ..
    } = *plan;
    let Some(scale) = Scale::new(dpi) else {
        return false;
    };
    if !drawable(client) {
        return false;
    }
    let Some(mut saved) = SavedDc::new(dc) else {
        return false;
    };
    match saved.clip(client) {
        None => return false,
        Some(false) => return saved.restore(),
        Some(true) => (),
    }
    let hc = high_contrast();
    // SAFETY: this is an OS-owned system brush, never deleted or selected here.
    let work_brush = unsafe { GetSysColorBrush(COLOR_WINDOW) };
    let strip = strip_for(hc);
    if !fill_with(dc, client, work_brush) || !fill(dc, system, strip) || !fill(dc, islands, strip) {
        return false;
    }
    if drawable(islands) {
        let Some(mut frame_dc) = save_frames(dc) else {
            return false;
        };
        let Some(visible) = frame_dc.clip_frames(islands) else {
            return false;
        };
        if visible {
            let edge = if hc { ink_for(hc) } else { SHINE };
            let face = panel_for(hc);
            for frame in frames {
                if !outline(dc, frame, scale.px(10), scale.px(1), edge, face) {
                    return false;
                }
            }
        }
        if !frame_dc.restore() {
            return false;
        }
    }
    if !editing {
        return saved.restore();
    }
    // A vertical band spans its entire remainder before it is cut. Comparing
    // extents also works if a small client has shortened a grip along its axis.
    let upright = [
        system.top == client.top && system.bottom == client.bottom,
        islands.top == work.top && islands.bottom == work.bottom,
    ];
    // SAFETY: own an unselected solid brush shared by the grip borders, dots and marker.
    let brush = unsafe { CreateSolidBrush(ink_for(hc)) };
    let Some(_brush) = OwnedObject::new(brush) else {
        return false;
    };
    let minimum = scale.px(18);
    for (r, upright) in grips.into_iter().zip(upright) {
        if drawable(r)
            && size_x(r) >= minimum
            && size_y(r) >= minimum
            && !paint_grip(dc, r, scale, upright, brush)
        {
            return false;
        }
    }
    marker.is_none_or(|r| fill_with(dc, r, brush)) && saved.restore()
}

#[cfg(test)]
thread_local! {pub(super) static REFUSE_FRAMES:std::cell::Cell<(bool,u8)>=const{std::cell::Cell::new((false,0))};}
#[cfg(test)]
fn refuse_frames(clip: bool) -> bool {
    let (at_clip, n) = REFUSE_FRAMES.get();
    if at_clip == clip && n > 0 {
        REFUSE_FRAMES.set((clip, n - 1));
        true
    } else {
        false
    }
}
fn save_frames(dc: HDC) -> Option<SavedDc> {
    #[cfg(test)]
    if refuse_frames(false) {
        return None;
    }
    SavedDc::new(dc)
}
fn paint_grip(dc: HDC, r: RECT, scale: Scale, upright: bool, brush: HBRUSH) -> bool {
    // SAFETY: live DC and brush; the caller checked that the local RECT is drawable.
    if unsafe { FrameRect(dc, &raw const r, brush) } == 0 {
        return false;
    }
    let x = r.left + size_x(r) / 2;
    let y = r.top + size_y(r) / 2;
    let dot = scale.px(2);
    for row in 0..2 {
        for col in 0..3 {
            let along = scale.px(5 * col - 6);
            let across = scale.px(5 * row - 4);
            let (dx, dy) = if upright {
                (across, along)
            } else {
                (along, across)
            };
            let (left, top) = (x + dx, y + dy);
            if !fill_with(
                dc,
                RECT {
                    left,
                    top,
                    right: left + dot,
                    bottom: top + dot,
                },
                brush,
            ) {
                return false;
            }
        }
    }
    true
}

fn selected(dc: HDC, object: HGDIOBJ) -> bool {
    if object.is_invalid() {
        return false;
    }
    // SAFETY: borrowed live object appropriate for this DC; caller saved the DC.
    !unsafe { SelectObject(dc, object) }.is_invalid()
}

fn select_stock(dc: HDC, kind: GET_STOCK_OBJECT_FLAGS) -> bool {
    // SAFETY: returns an OS-owned stock object, never freed by the painter.
    selected(dc, unsafe { GetStockObject(kind) })
}

fn font_spec(dc: HDC, font: HFONT, color: COLORREF) -> LOGFONTW {
    if !selected(dc, font.into()) {
        select_stock(dc, DEFAULT_GUI_FONT);
    }
    let mut spec = LOGFONTW::default();
    // SAFETY: this DC is saved. GetObjectW writes at most the size of the local
    // LOGFONTW, and only the current font is queried.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, color);
        SetTextAlign(dc, TA_LEFT | TA_TOP | TA_NOUPDATECP);
        SetTextCharacterExtra(dc, 0);
        let active = GetCurrentObject(dc, OBJ_FONT);
        if !active.is_invalid() {
            GetObjectW(
                active,
                size_of::<LOGFONTW>() as i32,
                Some((&raw mut spec).cast()),
            );
        }
    }
    spec
}

fn replace_font(dc: HDC, owned: &mut Option<OwnedObject>, spec: LOGFONTW) -> bool {
    // SAFETY: CreateFontIndirectW reads a local LOGFONTW and does not retain it.
    let next = unsafe { CreateFontIndirectW(&raw const spec) };
    let Some(next) = OwnedObject::new(next) else {
        return false;
    };
    if !selected(dc, next.0) {
        return false;
    }
    // The newly selected font has displaced the previous owned font, if any.
    *owned = Some(next);
    true
}

fn measure(dc: HDC, text: &mut [u16], max_width: i32, wrap: bool) -> SIZE {
    if !wrap {
        let mut size = SIZE::default();
        // SAFETY: text is a bounded local buffer; SIZE is writable for this call.
        let success = unsafe { GetTextExtentPoint32W(dc, text, &raw mut size) };
        return if success.as_bool() {
            size
        } else {
            SIZE::default()
        };
    }
    let mut r = RECT {
        right: max_width,
        ..RECT::default()
    };
    // SAFETY: local buffer and RECT; none of these flags allow writing the text.
    let height = unsafe {
        DrawTextW(
            dc,
            text,
            &raw mut r,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        )
    };
    SIZE {
        cx: r.right.saturating_sub(r.left),
        cy: height,
    }
}

fn fits(size: SIZE, area: RECT) -> bool {
    size.cy > 0 && size.cy <= size_y(area) && size.cx >= 0 && size.cx <= size_x(area)
}

fn fit_label(
    dc: HDC,
    owned: &mut Option<OwnedObject>,
    mut spec: LOGFONTW,
    scale: Scale,
    text: &mut [u16],
    area: RECT,
    wrap: bool,
) -> SIZE {
    if !drawable(area) {
        return SIZE::default();
    }
    let mut size = measure(dc, text, size_x(area), wrap);
    if fits(size, area) {
        return size;
    }
    let nominal = spec.lfHeight.saturating_abs();
    spec.lfWidth = 0;
    let smallest = scale.px(8).max(1);
    let largest = (nominal - 1).min(scale.px(14));
    for h in (smallest..=largest).rev() {
        spec.lfHeight = -h;
        if replace_font(dc, owned, spec) {
            size = measure(dc, text, size_x(area), wrap);
            if fits(size, area) {
                return size;
            }
        }
    }
    SIZE::default()
}

fn draw_label(dc: HDC, text: &mut [u16], mut area: RECT, size: SIZE, wrap: bool) -> bool {
    if text.is_empty() || !drawable(area) {
        return false;
    }
    let format = if wrap {
        if fits(size, area) {
            area.top += (size_y(area) - size.cy) / 2;
        }
        DT_CENTER | DT_WORDBREAK | DT_NOPREFIX
    } else {
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
    };
    // SAFETY: the local bounded buffer and RECT are valid for the call, and
    // DT_MODIFYSTRING and DT_NOCLIP are not requested.
    unsafe { DrawTextW(dc, text, &raw mut area, format) > 0 }
}

fn shape<const N: usize>(dc: HDC, r: RECT, path: [(i32, i32); N], color: COLORREF) -> bool {
    let coord = |grid: i32, span: i32| ((i64::from(grid) * i64::from(span) + 12) / 24) as i32;
    let points = path.map(|(x, y)| POINT {
        x: r.left + coord(x, size_x(r)),
        y: r.top + coord(y, size_y(r)),
    });
    // SAFETY: saved DC with stock DC_BRUSH and NULL_PEN selected; Polygon only
    // reads this local (at most 13 point) array.
    unsafe { SetDCBrushColor(dc, color).0 != u32::MAX && Polygon(dc, &points).as_bool() }
}

fn glyph(dc: HDC, r: RECT, id: i32, color: bool, fg: COLORREF, face: COLORREF) -> bool {
    if !select_stock(dc, DC_BRUSH) || !select_stock(dc, NULL_PEN) {
        return false;
    }
    // SAFETY: this raster mix mode applies only to the caller's saved DC state.
    unsafe {
        SetROP2(dc, R2_COPYPEN);
    }
    if id == 201 {
        let paper = [
            (4, 3),
            (6, 1),
            (18, 1),
            (20, 3),
            (20, 23),
            (18, 21),
            (16, 23),
            (14, 21),
            (12, 23),
            (10, 21),
            (8, 23),
            (6, 21),
            (4, 23),
        ];
        let lines = if color { rgb(0x53, 0x39, 0x25) } else { face };
        shape(dc, r, paper, if color { rgb(0xf7, 0xdb, 0xa2) } else { fg })
            && shape(dc, r, [(7, 6), (17, 6), (17, 8), (7, 8)], lines)
            && shape(dc, r, [(7, 10), (17, 10), (17, 12), (7, 12)], lines)
            && shape(dc, r, [(11, 15), (17, 15), (17, 17), (11, 17)], lines)
    } else {
        let left = [
            (1, 4),
            (4, 3),
            (8, 3),
            (11, 5),
            (11, 21),
            (8, 19),
            (4, 19),
            (1, 20),
        ];
        let right = [
            (13, 5),
            (16, 3),
            (20, 3),
            (23, 4),
            (23, 20),
            (20, 19),
            (16, 19),
            (13, 21),
        ];
        let lines = if color { rgb(0x1b, 0x46, 0x54) } else { face };
        shape(dc, r, left, if color { FOCUS } else { fg })
            && shape(dc, r, right, if color { rgb(0xa5, 0xca, 0xf4) } else { fg })
            && shape(
                dc,
                r,
                [(3, 8), (7, 8), (9, 9), (9, 11), (7, 10), (3, 10)],
                lines,
            )
            && shape(
                dc,
                r,
                [(15, 9), (17, 8), (21, 8), (21, 10), (17, 10), (15, 11)],
                lines,
            )
    }
}

fn square(x: i32, y: i32, side: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + side,
        bottom: y + side,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Matches the frozen 03 drawing adapter for A/B tests"
)]
pub(super) fn button(
    dc: HDC,
    r: RECT,
    dpi: u32,
    id: i32,
    mode: u8,
    text: &str,
    font: HFONT,
    state: u32,
    hot: bool,
) -> bool {
    if !drawable(r) || !matches!(id, 201..=204 | 220 | 221) {
        return false;
    }
    let Some(scale) = Scale::new(dpi) else {
        return false;
    };
    // The 03 controls read at most 63 UTF-16 units. Do not split a surrogate
    // pair. Use the resulting length with GDI, not a scan of caller memory.
    let mut utf16 = [0u16; 63];
    let mut len = 0;
    for ch in text.chars().take_while(|&ch| ch != '\0') {
        let end = len + ch.len_utf16();
        let Some(dst) = utf16.get_mut(len..end) else {
            break;
        };
        ch.encode_utf16(dst);
        len = end;
    }
    let text = &mut utf16[..len];

    // The saved DC must drop before the final fitted font on every return path.
    let mut owned_font = None;
    let Some(saved) = save_button(dc, id) else {
        return false;
    };
    if saved.clip(r) != Some(true) {
        return false;
    }
    let hc = high_contrast();
    let doc = matches!(id, 201 | 202);
    let disabled = state & ODS_DISABLED.0 != 0;
    let down = !disabled && state & ODS_SELECTED.0 != 0;
    let over = !disabled && (hot || state & ODS_HOTLIGHT.0 != 0);
    let focused = !disabled && state & ODS_FOCUS.0 != 0 && state & ODS_NOFOCUSRECT.0 == 0;
    let base = if doc { panel_for(hc) } else { strip_for(hc) };
    let (fg, edge, face) = if hc {
        let fg = if disabled {
            sys_color(COLOR_GRAYTEXT)
        } else if down {
            sys_color(COLOR_HIGHLIGHTTEXT)
        } else if doc {
            ink_for(hc)
        } else {
            sys_color(COLOR_BTNTEXT)
        };
        let face = if down {
            sys_color(COLOR_HIGHLIGHT)
        } else {
            base
        };
        let edge = if !down && (over || focused) {
            sys_color(COLOR_HIGHLIGHT)
        } else {
            fg
        };
        (fg, edge, face)
    } else {
        (
            if disabled { MUTED } else { INK },
            if focused { FOCUS } else { SHINE },
            if disabled {
                DISABLED
            } else if down {
                PRESSED
            } else if over {
                HOVER
            } else {
                PANEL
            },
        )
    };
    let one = scale.px(1);
    let stroke = if focused {
        scale.px(2)
    } else if hc || !doc || over || down {
        one
    } else {
        0
    };
    if !fill(dc, r, base) || !outline(dc, inset(r, one, one), scale.px(7), stroke, edge, face) {
        return false;
    }

    let mut content = inset(r, scale.px(5), scale.px(3));
    if matches!(id, 220 | 221) {
        content.bottom -= scale.px(5);
        let x = r.left + size_x(r) / 2;
        let y = r.bottom - scale.px(6);
        let (dx, dy) = if mode == 1 {
            (scale.px(3), one)
        } else {
            (scale.px(2), scale.px(2))
        };
        if !round_fill(
            dc,
            RECT {
                left: x - dx,
                top: y - dy,
                right: x + dx + one,
                bottom: y + dy + one,
            },
            dy,
            fg,
        ) {
            return false;
        }
    }
    if !drawable(content) {
        return false;
    }
    let mut spec = font_spec(dc, font, fg);
    if hc && spec.lfQuality != NONANTIALIASED_QUALITY {
        spec.lfQuality = NONANTIALIASED_QUALITY;
        if spec.lfHeight != 0 {
            replace_font(dc, &mut owned_font, spec);
        }
    }
    if !doc {
        if !text.is_empty() {
            let size = fit_label(dc, &mut owned_font, spec, scale, text, content, true);
            return draw_label(dc, text, content, size, true);
        }
        return false;
    }

    let side = scale.px(24);
    let original_color = !disabled && !hc && mode == 1;
    let y = content.top + (size_y(content) - side) / 2;
    if text.is_empty() {
        if side > 0 && side <= size_x(content) && side <= size_y(content) {
            let x = content.left + (size_x(content) - side) / 2;
            return glyph(dc, square(x, y, side), id, original_color, fg, face);
        }
        return false;
    }

    let full = measure(dc, text, size_x(content), false);
    let gap = scale.px(4);
    let row = (side + gap).saturating_add(full.cx);
    if side > 0 && side <= size_y(content) && row <= size_x(content) && fits(full, content) {
        let x = content.left + (size_x(content) - row) / 2;
        if !glyph(dc, square(x, y, side), id, original_color, fg, face) {
            return false;
        }
        let label = RECT {
            left: x + side + gap,
            right: x + row,
            ..content
        };
        return draw_label(dc, text, label, full, false);
    }

    // Preserve the full glyph if a smaller label fits below it; otherwise
    // prefer the caption to a clipped glyph at sizes below the UI minimum.
    if side > 0 && side <= size_x(content) {
        let gap = scale.px(1);
        let mut below = RECT {
            top: content.top + side + gap,
            ..content
        };
        let small = fit_label(dc, &mut owned_font, spec, scale, text, below, false);
        if fits(small, below) {
            let x = content.left + (size_x(content) - side) / 2;
            let top = content.top + (size_y(content) - side - gap - small.cy) / 2;
            if !glyph(dc, square(x, top, side), id, original_color, fg, face) {
                return false;
            }
            below.top = top + side + gap;
            below.bottom = below.top + small.cy;
            return draw_label(dc, text, below, small, false);
        }
    }
    let size = fit_label(dc, &mut owned_font, spec, scale, text, content, true);
    draw_label(dc, text, content, size, true)
}

pub(super) fn selection_mark(dc: HDC, r: RECT, dpi: u32) -> bool {
    let Some(scale) = Scale::new(dpi) else {
        return false;
    };
    let y = r.top + size_y(r) / 2;
    let ink = if high_contrast() {
        sys_color(COLOR_HIGHLIGHTTEXT)
    } else {
        FOCUS
    };
    fill(
        dc,
        RECT {
            left: r.left + scale.px(6),
            right: r.left + scale.px(8),
            top: y - scale.px(5),
            bottom: y + scale.px(5),
        },
        ink,
    )
}
