//! Software-only desk and owner-draw painter. The caller owns the HDC and fallback.
use super::layout::Plan;
use std::cell::Cell;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    ERROR, GM_COMPATIBLE, GetClipBox, GetGraphicsMode, GetLayout, GetMapMode, HDC,
    IntersectClipRect, LPtoDP, MM_TEXT, NULLREGION, RestoreDC, SaveDC, SetViewportOrgEx,
    SetWindowOrgEx,
};
use windows::Win32::UI::Controls::{
    ODS_DISABLED, ODS_FOCUS, ODS_HOTLIGHT, ODS_NOFOCUSRECT, ODS_SELECTED,
};
use windows::core::{Result, w};

const DESK: u32 = 0xedf2f5;
const NAV: u32 = 0x222c38; // #101B28 at 92% over DESK, rounded per channel.
const GROUP: u32 = 0x172a3b;
const EDGE: u32 = 0x354a5c;
const INK: u32 = 0xf4f8fa;
const DARK_FOCUS: u32 = 0x8ce5d2;
const LIGHT_FOCUS: u32 = 0x00675e;
const LIGHT_INK: u32 = 0x172634;
const WHITE: u32 = 0xffffff;
const RADIUS: f32 = 6.0;
const ICON: f32 = 18.0;

fn color(rgb: u32) -> D2D1_COLOR_F {
    let channel = |shift| ((rgb >> shift) & 255_u32) as f32 / 255.0;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

fn valid(r: RECT) -> bool {
    // Win32 regions use signed 27-bit coordinates; bound differences as well.
    const MIN: i32 = -(1 << 26);
    const MAX: i32 = (1 << 26) - 1;
    r.left >= MIN
        && r.top >= MIN
        && r.right <= MAX
        && r.bottom <= MAX
        && r.left < r.right
        && r.top < r.bottom
}

struct SavedDc(HDC, i32);

impl SavedDc {
    fn new(dc: HDC) -> Option<Self> {
        if dc.is_invalid() {
            return None;
        }
        // SAFETY: the owner passes a live HDC for synchronous drawing.
        let level = unsafe { SaveDC(dc) };
        if level == 0 {
            return None;
        }
        Some(Self(dc, level))
    }

    fn restore(&mut self) -> bool {
        let level = std::mem::take(&mut self.1);
        // SAFETY: restore the exact stack level saved on this HDC.
        level == 0 || unsafe { RestoreDC(self.0, level) }.as_bool()
    }
}

impl Drop for SavedDc {
    fn drop(&mut self) {
        self.restore();
    }
}

struct Area {
    dc: SavedDc,
    logical: RECT,
    device: RECT,
}

impl Area {
    fn new(dc: HDC, rect: RECT) -> Option<Self> {
        let saved = SavedDc::new(dc)?;
        let mut logical = RECT::default();
        // SAFETY: the DC is saved; all output pointers refer to local storage.
        let device = unsafe {
            // Owner draw (including raster.rs) can translate MM_TEXT through
            // its viewport. Keep the exact device clip but bind in device pixels
            // so that Direct2D's final GDI blit cannot apply that offset twice.
            if GetMapMode(dc) != MM_TEXT
                || GetGraphicsMode(dc) != GM_COMPATIBLE.0
                || GetLayout(dc) != 0
            {
                return None;
            }
            let clip = IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
            if clip.0 == ERROR || clip == NULLREGION {
                return None;
            }
            let clip = GetClipBox(dc, &mut logical);
            if clip.0 == ERROR || clip == NULLREGION || !valid(logical) {
                return None;
            }
            let mut corners = [
                POINT {
                    x: logical.left,
                    y: logical.top,
                },
                POINT {
                    x: logical.right,
                    y: logical.bottom,
                },
            ];
            if !LPtoDP(dc, &mut corners).as_bool() {
                return None;
            }
            let [a, b] = corners;
            let device = RECT {
                left: a.x,
                top: a.y,
                right: b.x,
                bottom: b.y,
            };
            if !valid(device)
                || device.right - device.left != logical.right - logical.left
                || device.bottom - device.top != logical.bottom - logical.top
            {
                return None;
            }
            if !SetWindowOrgEx(dc, 0, 0, None).as_bool()
                || !SetViewportOrgEx(dc, 0, 0, None).as_bool()
            {
                return None;
            }
            device
        };
        Some(Self {
            dc: saved,
            logical,
            device,
        })
    }
}

struct Target {
    ink: ID2D1SolidColorBrush,
    rt: ID2D1DCRenderTarget,
}

impl Target {
    fn new(factory: &ID2D1Factory) -> Result<Self> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        // SAFETY: properties and colour live through synchronous creation.
        unsafe {
            let rt = factory.CreateDCRenderTarget(&props)?;
            let ink = rt.CreateSolidColorBrush(&color(INK), None)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self { ink, rt })
        }
    }
}

struct Renderer {
    desk: Option<Target>,
    controls: Option<Target>,
    glyphs: Glyphs,
    captions: Vec<CachedContent>,
    format: IDWriteTextFormat,
    write: IDWriteFactory,
    d2d: ID2D1Factory,
}

impl Renderer {
    fn new() -> Result<Self> {
        // SAFETY: all interfaces stay on the creating thread; literal strings
        // are NUL-terminated, and None selects the system font collection.
        unsafe {
            let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let format = write.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                14.0,
                w!("ru-RU"),
            )?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let glyphs = Glyphs::new(&d2d)?;
            Ok(Self {
                desk: None,
                controls: None,
                glyphs,
                captions: Vec::new(),
                format,
                write,
                d2d,
            })
        }
    }
}

#[derive(Default)]
enum Cache {
    #[default]
    Cold,
    Busy,
    Nested,
    Ready(Renderer),
}

// Drop COM interfaces with their UI host, never in the main thread TLS
// destructor during process teardown (loader lock).
#[derive(Default)]
pub(super) struct Resources(Cell<Cache>);

#[test]
fn nested_draw_preserves_renderer() {
    let app = super::Host::new(true, Default::default()).unwrap();
    app.desk.glass_requested.set(true);
    assert!(app.activate(super::Role::Desk));
    let root = app.root(super::Role::Desk);
    let render = || super::raster::control_pixels(root, super::child(root, 201));
    let expected = render();
    assert!(
        with_renderer(&app.desk.graphics, |_| render() == expected),
        "busy renderer rejected nested paint"
    );
    assert!(!app.desk.glass_failed.get());
    app.shutdown();
}

fn with_renderer(resources: &Resources, draw: impl FnOnce(&mut Renderer) -> bool) -> bool {
    // One reentrant paint may use a private target. Bound deeper recursion.
    let cached = resources.0.replace(Cache::Busy);
    let mut renderer = match cached {
        Cache::Cold => Renderer::new().ok(),
        Cache::Busy => {
            resources.0.set(Cache::Nested);
            let ok = Renderer::new().ok().as_mut().is_some_and(draw);
            resources.0.set(Cache::Busy);
            return ok;
        }
        Cache::Nested => {
            resources.0.set(Cache::Nested);
            return false;
        }
        Cache::Ready(renderer) => Some(renderer),
    };
    let drawn = renderer.as_mut().is_some_and(draw);
    resources.0.set(if drawn {
        renderer.map_or(Cache::Cold, Cache::Ready)
    } else {
        Cache::Cold
    });
    drawn
}

fn render(
    factory: &ID2D1Factory,
    slot: &mut Option<Target>,
    area: &mut Area,
    dpi: f32,
    draw: impl FnOnce(&Canvas<'_>),
) -> bool {
    if slot.is_none() {
        *slot = Target::new(factory).ok();
    }
    let Some(target) = slot else { return false };
    let rt = &target.rt;
    // SAFETY: the live DC stays saved and bound until the paired EndDraw.
    if unsafe { rt.BindDC(area.dc.0, &area.device) }.is_err() {
        *slot = None;
        return false;
    }
    // SAFETY: no other drawing session owns this target or its brush.
    unsafe {
        rt.SetDpi(dpi, dpi);
        rt.BeginDraw();
    }
    draw(&Canvas {
        target,
        origin: area.logical,
        dip: 96.0 / dpi,
    });
    // SAFETY: the session above is active and the HDC is still normalized.
    let drawn = unsafe { rt.EndDraw(None, None) }.is_ok();
    let restored = area.dc.restore();
    if !drawn {
        *slot = None; // Drop the failed target and brush; recreate on the next paint.
    }
    drawn && restored
}

fn checked_dpi(value: u32) -> Option<f32> {
    u16::try_from(if value == 0 { 96 } else { value })
        .ok()
        .map(f32::from)
}

#[derive(Clone, Copy)]
struct BoxDip(f32, f32, f32, f32);

impl BoxDip {
    fn width(self) -> f32 {
        self.2 - self.0
    }
    fn height(self) -> f32 {
        self.3 - self.1
    }
    fn inset(self, n: f32) -> Self {
        Self(self.0 + n, self.1 + n, self.2 - n, self.3 - n)
    }
    fn rect(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.0,
            top: self.1,
            right: self.2,
            bottom: self.3,
        }
    }
    fn round(self, radius: f32) -> D2D1_ROUNDED_RECT {
        let radius = radius.min(self.width().min(self.height()) * 0.5);
        D2D1_ROUNDED_RECT {
            rect: self.rect(),
            radiusX: radius,
            radiusY: radius,
        }
    }
}

fn ellipse(x: f32, y: f32, radius: f32) -> D2D1_ELLIPSE {
    let mut e = D2D1_ELLIPSE {
        radiusX: radius,
        radiusY: radius,
        ..Default::default()
    };
    e.point.X = x;
    e.point.Y = y;
    e
}

struct Canvas<'a> {
    target: &'a Target,
    origin: RECT,
    dip: f32,
}

impl Canvas<'_> {
    fn rect(&self, r: RECT) -> BoxDip {
        let x = |v| (i64::from(v) - i64::from(self.origin.left)) as f32 * self.dip;
        let y = |v| (i64::from(v) - i64::from(self.origin.top)) as f32 * self.dip;
        BoxDip(x(r.left), y(r.top), x(r.right), y(r.bottom))
    }

    fn clear(&self, rgb: u32) {
        // SAFETY: live drawing session; Direct2D reads the colour immediately.
        unsafe { self.target.rt.Clear(Some(&color(rgb))) };
    }

    fn fill(&self, r: BoxDip, rgb: u32) {
        if r.width() > 0.0 && r.height() > 0.0 {
            // SAFETY: local rectangle and live brush from the current target.
            unsafe {
                self.target.ink.SetColor(&color(rgb));
                self.target.rt.FillRectangle(&r.rect(), &self.target.ink);
            }
        }
    }

    fn round(&self, r: BoxDip, radius: f32, rgb: u32) {
        if r.width() > 0.0 && r.height() > 0.0 {
            // SAFETY: local rounded rectangle and brush from this live target.
            unsafe {
                self.target.ink.SetColor(&color(rgb));
                self.target
                    .rt
                    .FillRoundedRectangle(&r.round(radius), &self.target.ink);
            }
        }
    }

    fn stroke(&self, r: BoxDip, radius: f32, width: f32, rgb: u32) {
        if r.width() > 0.0 && r.height() > 0.0 {
            // SAFETY: local rounded rectangle; None selects the default stroke.
            unsafe {
                self.target.ink.SetColor(&color(rgb));
                self.target.rt.DrawRoundedRectangle(
                    &r.round(radius),
                    &self.target.ink,
                    width,
                    None,
                );
            }
        }
    }

    fn dot(&self, x: f32, y: f32, radius: f32, rgb: u32) {
        // SAFETY: local ellipse, positive radius and live target-owned brush.
        unsafe {
            self.target.ink.SetColor(&color(rgb));
            self.target
                .rt
                .FillEllipse(&ellipse(x, y, radius), &self.target.ink);
        }
    }

    fn label(&self, label: &Label, r: BoxDip, rgb: u32) {
        let origin = ellipse(r.0 + label.x, r.1 + label.y, 0.0).point;
        // SAFETY: live layout and brush; both are used only by this draw session.
        unsafe {
            self.target.ink.SetColor(&color(rgb));
            self.target.rt.DrawTextLayout(
                origin,
                &label.layout,
                &self.target.ink,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    }
}

pub(super) fn background(
    resources: &Resources,
    dc: HDC,
    client: RECT,
    plan: &Plan,
    dpi: u32,
    editing: bool,
    marker: Option<RECT>,
) -> bool {
    let Some(dpi) = checked_dpi(dpi) else {
        return false;
    };
    valid(client)
        && with_renderer(resources, |renderer| {
            let Some(mut area) = Area::new(dc, client) else {
                return false;
            };
            render(
                &renderer.d2d,
                &mut renderer.desk,
                &mut area,
                dpi,
                |canvas| {
                    canvas.clear(DESK);
                    for band in [plan.system, plan.islands] {
                        let r = canvas.rect(band);
                        canvas.round(r, RADIUS, NAV);
                        canvas.stroke(r.inset(0.5), RADIUS - 0.5, 1.0, EDGE);
                    }
                    for frame in plan.frames {
                        let r = canvas.rect(frame);
                        canvas.round(r, RADIUS, GROUP);
                        canvas.stroke(r.inset(0.5), RADIUS - 0.5, 1.0, EDGE);
                    }
                    if editing {
                        let upright = [
                            plan.system.top == client.top && plan.system.bottom == client.bottom,
                            plan.islands.top == plan.work.top
                                && plan.islands.bottom == plan.work.bottom,
                        ];
                        for (grip, upright) in plan.grips.into_iter().zip(upright) {
                            let r = canvas.rect(grip);
                            if (r.width().min(r.height()) + 0.5 * canvas.dip) >= 18.0 {
                                canvas.stroke(r.inset(0.5), RADIUS - 0.5, 1.0, INK);
                                let (x, y) = ((r.0 + r.2) * 0.5, (r.1 + r.3) * 0.5);
                                for along in [-5.0, 0.0, 5.0] {
                                    for across in [-2.5, 2.5] {
                                        let (dx, dy) = if upright {
                                            (across, along)
                                        } else {
                                            (along, across)
                                        };
                                        canvas.dot(x + dx, y + dy, 1.0, INK);
                                    }
                                }
                            }
                        }
                        if let Some(marker) = marker.filter(|r| valid(*r)) {
                            canvas.fill(canvas.rect(marker), LIGHT_FOCUS);
                            canvas.stroke(canvas.rect(marker).inset(0.5), 1.0, 1.0, DARK_FOCUS);
                        }
                    }
                },
            )
        })
}

struct Glyphs {
    receipt: ID2D1PathGeometry,
    receipt_lines: ID2D1PathGeometry,
    book_left: ID2D1PathGeometry,
    book_right: ID2D1PathGeometry,
    book_lines: ID2D1PathGeometry,
}

fn path(factory: &ID2D1Factory, figures: &[&[(f32, f32)]]) -> Result<ID2D1PathGeometry> {
    // SAFETY: a new sink per path; each nonempty figure is closed before Close.
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        for &figure in figures {
            if let Some((&(x, y), tail)) = figure.split_first() {
                sink.BeginFigure(ellipse(x, y, 0.0).point, D2D1_FIGURE_BEGIN_FILLED);
                for &(x, y) in tail {
                    sink.AddLine(ellipse(x, y, 0.0).point);
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        }
        sink.Close()?;
        Ok(path)
    }
}

impl Glyphs {
    fn new(factory: &ID2D1Factory) -> Result<Self> {
        // Preserve the receipt/book shapes and original colours on a 24-unit grid.
        Ok(Self {
            receipt: path(
                factory,
                &[&[
                    (4., 3.),
                    (6., 1.),
                    (18., 1.),
                    (20., 3.),
                    (20., 23.),
                    (18., 21.),
                    (16., 23.),
                    (14., 21.),
                    (12., 23.),
                    (10., 21.),
                    (8., 23.),
                    (6., 21.),
                    (4., 23.),
                ]],
            )?,
            receipt_lines: path(
                factory,
                &[
                    &[(7., 6.), (17., 6.), (17., 8.), (7., 8.)],
                    &[(7., 10.), (17., 10.), (17., 12.), (7., 12.)],
                    &[(11., 15.), (17., 15.), (17., 17.), (11., 17.)],
                ],
            )?,
            book_left: path(
                factory,
                &[&[
                    (1., 4.),
                    (4., 3.),
                    (8., 3.),
                    (11., 5.),
                    (11., 21.),
                    (8., 19.),
                    (4., 19.),
                    (1., 20.),
                ]],
            )?,
            book_right: path(
                factory,
                &[&[
                    (13., 5.),
                    (16., 3.),
                    (20., 3.),
                    (23., 4.),
                    (23., 20.),
                    (20., 19.),
                    (16., 19.),
                    (13., 21.),
                ]],
            )?,
            book_lines: path(
                factory,
                &[
                    &[
                        (3., 8.),
                        (7., 8.),
                        (9., 9.),
                        (9., 11.),
                        (7., 10.),
                        (3., 10.),
                    ],
                    &[
                        (15., 9.),
                        (17., 8.),
                        (21., 8.),
                        (21., 10.),
                        (17., 10.),
                        (15., 11.),
                    ],
                ],
            )?,
        })
    }

    fn draw(
        &self,
        canvas: &Canvas<'_>,
        pos: (f32, f32),
        receipt: bool,
        original: bool,
        style: Style,
    ) {
        let Target { rt, ink } = canvas.target;
        // SAFETY: paths share the target's factory. The temporary transform is
        // restored before any other drawing, including text pixel snapping.
        unsafe {
            let mut saved = Default::default();
            rt.GetTransform(&mut saved);
            let mut transform = saved;
            transform.M11 = ICON / 24.0;
            transform.M22 = ICON / 24.0;
            transform.M31 = pos.0;
            transform.M32 = pos.1;
            rt.SetTransform(&transform);
            let fill = |geometry: &ID2D1PathGeometry, rgb| {
                ink.SetColor(&color(rgb));
                rt.FillGeometry(geometry, ink, None);
            };
            if receipt {
                fill(&self.receipt, if original { 0xf7dba2 } else { style.ink });
                fill(
                    &self.receipt_lines,
                    if original { 0x533925 } else { style.face },
                );
            } else {
                fill(
                    &self.book_left,
                    if original { DARK_FOCUS } else { style.ink },
                );
                fill(
                    &self.book_right,
                    if original { 0xa5caf4 } else { style.ink },
                );
                fill(
                    &self.book_lines,
                    if original { 0x1b4654 } else { style.face },
                );
            }
            rt.SetTransform(&saved);
        }
    }
}

struct Label {
    layout: IDWriteTextLayout,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Default)]
struct Content {
    glyph: Option<(f32, f32)>,
    label: Option<Label>,
}

struct CachedContent {
    id: i32,
    size: (f32, f32),
    text: String,
    content: Content,
}

fn label(
    renderer: &Renderer,
    text: &[u16],
    area: BoxDip,
    size: f32,
    wrap: bool,
) -> Result<Option<Label>> {
    if area.width() <= 0.0 || area.height() <= 0.0 {
        return Ok(None);
    }
    // SAFETY: DirectWrite receives a bounded UTF-16 slice (no terminator needed)
    // and writes metrics into a local structure. No trimming is requested.
    unsafe {
        let layout =
            renderer
                .write
                .CreateTextLayout(text, &renderer.format, area.width(), area.height())?;
        layout.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WHOLE_WORD
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        })?;
        if size < 14.0 {
            layout.SetFontSize(
                size,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: text.len() as u32,
                },
            )?;
        }
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        Ok((metrics.widthIncludingTrailingWhitespace <= area.width()
            && metrics.height <= area.height())
        .then_some(Label {
            layout,
            x: area.0,
            y: area.1 + (area.height() - metrics.height) * 0.5,
            width: metrics.width,
            height: metrics.height,
        }))
    }
}

fn is_doc(id: i32) -> bool {
    matches!(id, 201 | 202 | 218 | 219)
}
fn is_window(id: i32) -> bool {
    matches!(id, 220 | 221)
}

fn content(renderer: &Renderer, id: i32, (w, h): (f32, f32), text: &str) -> Option<Content> {
    const GAP: f32 = 2.0;
    let pad = if id >= 218 { 6.0 } else { 5.0 };
    let area = BoxDip(pad, 3.0, w - pad, h - if is_window(id) { 8.0 } else { 3.0 });
    let icon_fits = is_doc(id) && area.width() >= ICON && area.height() >= ICON;
    if text.is_empty() {
        return Some(Content {
            glyph: icon_fits.then_some(((w - ICON) * 0.5, (h - ICON) * 0.5)),
            label: None,
        });
    }
    let utf16: Vec<_> = text.encode_utf16().collect();
    for size in (8..=14).rev().map(|n| n as f32) {
        if icon_fits {
            let beside = BoxDip(area.0 + ICON + GAP, area.1, area.2, area.3);
            // Vertical islands share one alignment irrespective of caption length.
            if !(matches!(id, 201 | 202) && w <= 100.0 && h >= 44.0)
                && let Some(label) = label(renderer, &utf16, beside, size, false).ok()?
            {
                // Center the whole icon+caption row, not just the caption box.
                return Some(Content {
                    glyph: Some(((w - ICON - GAP - label.width) * 0.5, (h - ICON) * 0.5)),
                    label: Some(label),
                });
            }
            let below = BoxDip(area.0, area.1 + ICON + GAP, area.2, area.3);
            if let Some(label) = label(renderer, &utf16, below, size, true).ok()? {
                let top = (h - ICON - GAP - label.height) * 0.5;
                return Some(Content {
                    glyph: Some(((w - ICON) * 0.5, top)),
                    label: Some(label),
                });
            }
        } else if let Some(label) = label(renderer, &utf16, area, size, true).ok()? {
            return Some(Content {
                glyph: None,
                label: Some(label),
            });
        }
    }
    // Below the normal layout minimum, prefer a complete caption to a cut-off icon.
    if icon_fits {
        for size in (8..=14).rev().map(|n| n as f32) {
            if let Some(label) = label(renderer, &utf16, area, size, true).ok()? {
                return Some(Content {
                    glyph: None,
                    label: Some(label),
                });
            }
        }
    }
    None
}

#[derive(Clone, Copy)]
struct Style {
    face: u32,
    ink: u32,
    edge: u32,
    focus: u32,
    underlay: u32,
}

fn style(id: i32, disabled: bool, down: bool, hot: bool, selected: bool) -> Style {
    if id >= 218 {
        Style {
            face: if disabled {
                0xe9eef1
            } else if down {
                0xbddcd6
            } else if hot {
                0xe3ebf1
            } else if selected {
                0xd8ede9
            } else {
                WHITE
            },
            ink: if disabled { 0x596a76 } else { LIGHT_INK },
            edge: 0xc3cfd8,
            focus: LIGHT_FOCUS,
            underlay: DESK,
        }
    } else {
        Style {
            face: if disabled {
                0x1c2b38
            } else if down {
                0x365468
            } else if hot {
                0x263d50
            } else {
                GROUP
            },
            ink: if disabled { 0xa3b3bf } else { INK },
            edge: EDGE,
            focus: DARK_FOCUS,
            underlay: if is_doc(id) { GROUP } else { NAV },
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn button(
    resources: &Resources,
    dc: HDC,
    rect: RECT,
    dpi: u32,
    id: i32,
    mode: u8,
    text: &str,
    state: u32,
    hot: bool,
    selected: bool,
    minimized: bool,
) -> bool {
    let Some(dpi) = checked_dpi(dpi) else {
        return false;
    };
    if !matches!(id, 201..=204 | 218..=221) || !valid(rect) || text.len() > u16::MAX as usize {
        return false;
    }
    let disabled = state & ODS_DISABLED.0 != 0;
    let down = !disabled && state & ODS_SELECTED.0 != 0;
    let hot = !disabled && (hot || state & ODS_HOTLIGHT.0 != 0);
    let focus = !disabled && state & ODS_FOCUS.0 != 0 && state & ODS_NOFOCUSRECT.0 == 0;
    let style = style(id, disabled, down, hot, selected);
    let size = (
        (rect.right - rect.left) as f32 * (96.0 / dpi),
        (rect.bottom - rect.top) as f32 * (96.0 / dpi),
    );
    with_renderer(resources, |renderer| {
        let Some(mut area) = Area::new(dc, rect) else {
            return false;
        };
        // One layout per ID, replaced on resize, DPI change or label change.
        let index = renderer
            .captions
            .iter()
            .position(|entry| entry.id == id)
            .unwrap_or(renderer.captions.len());
        if !renderer
            .captions
            .get(index)
            .is_some_and(|entry| entry.size == size && entry.text == text)
        {
            let Some(content) = content(renderer, id, size, text) else {
                return false;
            };
            let entry = CachedContent {
                id,
                size,
                text: text.to_owned(),
                content,
            };
            if let Some(slot) = renderer.captions.get_mut(index) {
                *slot = entry;
            } else {
                renderer.captions.push(entry);
            }
        }
        let content = &renderer.captions[index].content;
        let glyphs = &renderer.glyphs;
        render(
            &renderer.d2d,
            &mut renderer.controls,
            &mut area,
            dpi,
            |canvas| {
                let r = canvas.rect(rect);
                // A DC target copies a rectangle. Recreate the known opaque
                // underlay in the corners instead of reading destination pixels.
                canvas.clear(style.underlay);
                canvas.round(r, RADIUS, style.face);
                canvas.stroke(r.inset(0.5), RADIUS - 0.5, 1.0, style.edge);
                if selected && id >= 218 && r.height() >= 16.0 && r.width() >= 18.0 {
                    let y = (r.1 + r.3) * 0.5;
                    canvas.round(
                        BoxDip(r.0 + 6.0, y - 5.0, r.0 + 8.0, y + 5.0),
                        1.0,
                        style.focus,
                    );
                }
                if let Some((x, y)) = content.glyph {
                    glyphs.draw(
                        canvas,
                        (r.0 + x, r.1 + y),
                        matches!(id, 201 | 218),
                        mode == 1 && !disabled,
                        style,
                    );
                }
                if let Some(label) = &content.label {
                    canvas.label(label, r, style.ink);
                }
                if is_window(id) && r.width() >= 16.0 && r.height() >= 16.0 {
                    let (x, y) = ((r.0 + r.2) * 0.5, r.3 - 6.0);
                    if minimized {
                        canvas.round(BoxDip(x - 3.0, y - 1.0, x + 3.0, y + 1.0), 1.0, style.focus);
                    } else {
                        canvas.dot(x, y, 1.75, style.focus);
                    }
                }
                if focus {
                    canvas.stroke(r.inset(3.0), RADIUS - 3.0, 2.0, style.focus);
                }
            },
        )
    })
}
