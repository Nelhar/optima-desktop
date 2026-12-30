//! Test-only offscreen raster, same orientation and channels as 03. No GetDC
//! on a screen, no BitBlt and no capture of any other application.
use super::*;
#[cfg(feature = "hidden-checks")]
#[path = "composition.rs"]
pub(super) mod composition;
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODA_DRAWENTIRE, ODS_DISABLED, ODS_FLAGS, ODS_FOCUS, ODT_BUTTON,
};

struct Surface {
    dc: HDC,
    image: HBITMAP,
    previous: HGDIOBJ,
    data: *mut u8,
    len: usize,
}
impl Drop for Surface {
    fn drop(&mut self) {
        // Exclusive memory DC. Deselect the bitmap before deleting it.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.image.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
impl Surface {
    fn new(w: i32, h: i32) -> Self {
        assert!((1..=4096).contains(&w) && (1..=4096).contains(&h));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let len = (w * h * 4) as usize;
        let mut data = std::ptr::null_mut();
        // DIB rows at 32 bits are naturally DWORD aligned, no padding.
        unsafe {
            let dc = CreateCompatibleDC(None);
            assert!(!dc.0.is_null());
            let image = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut data, None, 0)
            {
                Ok(v) => v,
                Err(err) => {
                    let _ = DeleteDC(dc);
                    panic!("DIB: {err}")
                }
            };
            let previous = SelectObject(dc, image.into());
            let result = Self {
                dc,
                image,
                previous,
                data: data.cast(),
                len,
            };
            assert!(!data.is_null() && !previous.0.is_null());
            result.data.write_bytes(0, len);
            result
        }
    }
    fn rgb(&self) -> Vec<u8> {
        // GDI is idle and the result does not borrow the surface after return.
        let mut data = unsafe {
            assert!(GdiFlush().as_bool());
            std::slice::from_raw_parts(self.data, self.len).to_vec()
        };
        for p in data.as_chunks_mut::<4>().0 {
            p[3] = 0;
        }
        data
    }
}
fn client(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) }.unwrap();
    r
}
fn render_child(root: HWND, c: HWND, dc: HDC) -> bool {
    // Only direct children of the registered root. All message data lives in
    // this stack frame and no rendering message is posted asynchronously.
    unsafe {
        assert_eq!(GetParent(c).unwrap(), root);
        let id = GetDlgCtrlID(c);
        if GetWindowLongW(c, GWL_STYLE) & BS_TYPEMASK == BS_OWNERDRAW
            && matches!(id, 201..=204 | 218..=221)
        {
            let mut draw = DRAWITEMSTRUCT {
                CtlType: ODT_BUTTON,
                CtlID: id as u32,
                hwndItem: c,
                hDC: dc,
                itemAction: ODA_DRAWENTIRE,
                itemState: ODS_FLAGS::default(),
                rcItem: client(c),
                ..Default::default()
            };
            if GetFocus() == c {
                draw.itemState.0 |= ODS_FOCUS.0;
            }
            if SendMessageW(c, BM_GETSTATE, None, None).0 & BST_PUSHED as isize != 0 {
                draw.itemState.0 |= windows::Win32::UI::Controls::ODS_SELECTED.0;
            }
            if !IsWindowEnabled(c).as_bool() {
                draw.itemState.0 |= ODS_DISABLED.0;
            }
            let param = LPARAM((&mut draw as *mut DRAWITEMSTRUCT) as isize);
            SendMessageW(root, WM_DRAWITEM, Some(WPARAM(id as usize)), Some(param)).0 == 1
        } else {
            let flags = PRF_CLIENT | PRF_ERASEBKGND | PRF_NONCLIENT | PRF_CHILDREN;
            SendMessageW(
                c,
                WM_PRINT,
                Some(WPARAM(dc.0 as usize)),
                Some(LPARAM(flags as isize)),
            );
            true // Native WM_PRINT has no success result.
        }
    }
}
pub(super) fn capture(app: &Host, role: Role) -> Vec<u8> {
    let active = role == Role::Desk && !app.desk.glass_failed.get();
    let mut pixels = try_capture(app, role);
    if active && app.desk.glass_failed.get() {
        // Discard a mixed frame without spending the one GDI retry.
        // None means GDI already failed during that pass: retry only once.
        pixels = pixels.and_then(|_| try_capture(app, role));
    }
    pixels
        .or_else(|| try_capture(app, role))
        .expect("frame failed twice")
}
fn try_capture(app: &Host, role: Role) -> Option<Vec<u8>> {
    app.desk.painted.set(0);
    let root = app.root(role);
    assert!(app.hidden() && alive(root) && !unsafe { IsWindowVisible(root) }.as_bool());
    let r = client(root);
    let surface = Surface::new(r.right, r.bottom);
    let dc = surface.dc;
    // Isolate each control's viewport and clip from the other children.
    unsafe {
        // DefWindowProc does not implement WM_PRINTCLIENT for a document
        // root. Ask it to erase with the registered class brush first.
        if role != Role::Desk {
            assert_ne!(
                SendMessageW(root, WM_ERASEBKGND, Some(WPARAM(dc.0 as usize)), None).0,
                0
            );
        }
        let painted = SendMessageW(
            root,
            WM_PRINTCLIENT,
            Some(WPARAM(dc.0 as usize)),
            Some(LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize)),
        );
        if role == Role::Desk && painted.0 == -1 {
            return None;
        }
        let mut next = GetWindow(root, GW_CHILD);
        while let Ok(c) = next {
            next = GetWindow(c, GW_HWNDNEXT);
            if !shown(c) {
                continue;
            }
            let b = child_box(root, c);
            let saved = SaveDC(dc);
            assert_ne!(saved, 0);
            assert!(SetViewportOrgEx(dc, b.left, b.top, None).as_bool());
            IntersectClipRect(dc, 0, 0, b.right - b.left, b.bottom - b.top);
            let complete = render_child(root, c, dc);
            assert!(RestoreDC(dc, saved).as_bool());
            if !complete {
                return None;
            }
        }
        assert!(!IsWindowVisible(root).as_bool());
    }
    Some(surface.rgb())
}
pub(super) fn verify_backend(app: &Host, glass: bool) {
    let h = app.root(Role::Desk);
    let mut expected = 0;
    if glass {
        assert!(!app.desk.glass_failed.get(), "Direct2D fell back");
        expected = 1;
        for id in (201..=204).chain(218..=221) {
            if shown(child(h, id)) {
                expected |= 1 << (id - 200);
            }
        }
    }
    assert_eq!(
        app.desk.painted.get(),
        expected,
        "incomplete render backend"
    );
}
pub fn render_frame(editing: bool, glass: bool) -> Vec<u8> {
    let app = Host::new(true, Default::default()).unwrap();
    app.desk.glass_requested.set(glass);
    assert!(app.activate(Role::Desk));
    let h = app.root(Role::Desk);
    assert_eq!(app.desk.saved(), Default::default());
    let (width, height) = if editing { (400, 320) } else { (900, 560) };
    let mut r = frame(h).unwrap();
    let area = client(h);
    // Match the C++ fixture, including its synthetic 96-DPI notification.
    unsafe {
        SendMessageW(
            h,
            WM_DPICHANGED,
            Some(WPARAM(96 | (96 << 16))),
            Some(LPARAM((&mut r as *mut RECT) as isize)),
        );
        SetWindowPos(
            h,
            None,
            0,
            0,
            width + r.right - r.left - area.right,
            height + r.bottom - r.top - area.bottom,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
        )
        .unwrap();
        assert_eq!((client(h).right, client(h).bottom), (width, height));
        if editing {
            SendMessageW(child(h, 203), BM_CLICK, None, None);
            let c = child(h, 206);
            assert_eq!(SendMessageW(c, CB_SETCURSEL, Some(WPARAM(2)), None).0, 2);
            SendMessageW(
                h,
                WM_COMMAND,
                Some(WPARAM(206 | ((CBN_SELCHANGE as usize) << 16))),
                Some(LPARAM(c.0 as isize)),
            );
            SendMessageW(child(h, 208), BM_CLICK, None, None);
            assert!(shown(child(h, 209)) && shown(child(h, 210)));
            assert_eq!(SendMessageW(c, CB_GETCURSEL, None, None).0, 2);
        }
        assert!(focus(child(h, 201)));
        let pixels = capture(&app, Role::Desk);
        verify_backend(&app, glass);
        SendMessageW(h, WM_CLOSE, None, None);
        assert!(app.quit.get() && !alive(h));
        pixels
    }
}
#[test]
fn fallback_requires_complete_child() {
    for (lost, failures) in [(201, 1), (201, 2), (202, 1), (202, 2)] {
        let a = Host::new(true, Default::default()).unwrap();
        assert!(a.activate(Role::Desk));
        // Force 201 before 202: if 202 loses Glass, SaveDC on 201 can
        // only fail in the next, GDI-only pass. No top-level Z-order change.
        let root = a.root(Role::Desk);
        // Tile 218 would call the same GDI painter with document ID 201.
        // Settings hide it, so only the island consumes the injected error.
        unsafe {
            SendMessageW(child(root, 203), BM_CLICK, None, None);
        }
        assert!(!shown(child(root, 218)) && shown(child(root, 209)));
        let first = child(root, 201);
        unsafe {
            SetWindowPos(
                first,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .unwrap();
            assert_eq!(GetWindow(root, GW_CHILD).unwrap(), first);
        }
        let expected = capture(&a, Role::Desk);
        let before = unsafe { GetFocus() };
        a.desk.glass_requested.set(true);
        a.desk.fail_draw.set(Some(lost));
        paint::REFUSE_BUTTON.set(failures);
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| capture(&a, Role::Desk)));
        assert_eq!(paint::REFUSE_BUTTON.get(), 0);
        assert!(a.desk.glass_failed.get());
        if failures == 1 {
            assert!(
                result.expect("single GDI failure lost fallback frame") == expected,
                "single child refusal lost pixels"
            );
        } else {
            assert!(result.is_err(), "persistent child refusal produced frame");
        }
        assert_eq!(before, unsafe { GetFocus() });
        a.shutdown();
    }
}
#[test]
fn glass_retry_after_failed_background() {
    let app = Host::new(true, Default::default()).unwrap();
    app.desk.glass_requested.set(true);
    assert!(app.activate(Role::Desk));
    app.desk.fail_draw.set(Some(200));
    let expected = capture(&app, Role::Desk);
    assert!(app.desk.glass_failed.get());
    paint::REFUSE_FILL.set(1);
    let actual = capture(&app, Role::Desk);
    assert_eq!(paint::REFUSE_FILL.get(), 0);
    assert!(actual == expected, "GDI failure accepted as frame");
    paint::REFUSE_FILL.set(2);
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| capture(&app, Role::Desk)))
            .is_err(),
        "persistent refusal accepted"
    );
    assert_eq!(paint::REFUSE_FILL.get(), 0);
    app.shutdown();
}
#[test]
fn glass_workspace_and_tile_readback() {
    let pixels = render_frame(false, true);
    let pixel = |x: usize, y: usize| &pixels[(y * 900 + x) * 4..][..3];
    assert_eq!(pixel(450, 280), &[0xf5, 0xf2, 0xed], "missing glass desk");
    // Independent crops of the 96-DPI fixture. A receipt is taller than
    // wide; an open book has two pages separated by a vertical seam. Do
    // not use the renderer itself to generate the expected silhouettes.
    for (id, left, split, end) in [(218, 132, 159, 241), (219, 291, 319, 381)] {
        let dark = |x, y| pixel(x, y).iter().all(|&v| v < 130);
        let rows = 49..83;
        let cols: Vec<_> = (left..split)
            .filter(|&x| rows.clone().any(|y| dark(x, y)))
            .collect();
        let height = rows
            .clone()
            .filter(|&y| cols.iter().any(|&x| dark(x, y)))
            .count();
        assert!(height >= 11 && cols.len() >= 10, "missing glass glyph {id}");
        let width = cols[cols.len() - 1] - cols[0] + 1;
        let seam = (cols[0] + 3..cols[0] + width - 3).any(|x| rows.clone().all(|y| !dark(x, y)));
        assert!(
            if id == 218 {
                width < height && !seam
            } else {
                width > height && seam
            },
            "wrong glass glyph {id}: {width} x {height}, seam={seam}"
        );
        let letters = (split..end)
            .filter(|&x| rows.clone().any(|y| dark(x, y)))
            .count();
        assert!(
            letters >= if id == 218 { 38 } else { 20 },
            "missing glass caption {id}"
        );
    }
    // The two vertically stacked islands should not alternate icon positions.
    for top in [8, 64] {
        let bright = |x, y| pixel(x, y).iter().all(|&v| v > 200);
        assert!(
            (top + 5..top + 18).any(|y| (48..60).any(|x| bright(x, y))),
            "unaligned island icon at {top}"
        );
        assert!(
            (top + 27..top + 39).any(|y| (29..79).any(|x| bright(x, y))),
            "missing island text at {top}"
        );
    }
    let app = Host::new(true, Default::default()).unwrap();
    app.desk.glass_requested.set(true);
    assert!(app.activate(Role::Desk));
    let h = app.root(Role::Desk);
    let dst = Surface::new(8, 8);
    app.desk.painted.set(0);
    unsafe {
        IntersectClipRect(dst.dc, 0, 0, 0, 0);
        SendMessageW(
            h,
            WM_PRINTCLIENT,
            Some(WPARAM(dst.dc.0 as usize)),
            Some(LPARAM(PRF_CLIENT as isize)),
        );
        render_child(h, child(h, 218), dst.dc);
    }
    assert!(!app.desk.glass_failed.get(), "empty clip disabled glass");
    assert_eq!(app.desk.painted.get(), 0, "empty clip counted as paint");
    assert!(dst.rgb().iter().all(|&x| x == 0));
    capture(&app, Role::Desk);
    verify_backend(&app, true);
    app.shutdown();
}
#[cfg(test)]
pub(super) fn check_labelled(h: HWND, id: i32, dpi: u32) {
    let c = child(h, id);
    let id = match id {
        218 => 201,
        219 => 202,
        _ => id,
    };
    let r = client(c);
    let label = Surface::new(r.right, r.bottom);
    render_child(h, c, label.dc);
    let bytes = label.rgb();
    let pixels = bytes.as_chunks::<4>().0;
    let n = px(44, dpi);
    let sample = |mode| {
        let s = Surface::new(n, n);
        paint::button(
            s.dc,
            RECT {
                right: n,
                bottom: n,
                ..Default::default()
            },
            dpi,
            id,
            mode,
            "",
            HFONT::default(),
            0,
            false,
        );
        s.rgb()
    };
    let plain = sample(0);
    assert!(plain == sample(2), "auto/mono differ");
    assert!(plain != sample(1), "original missing");
    let ink = [0xfa, 0xf8, 0xf4, 0];
    let mask = plain.as_chunks::<4>().0;
    let points: Vec<_> = mask
        .iter()
        .enumerate()
        .filter(|(_, p)| **p == ink)
        .map(|(i, _)| (i as i32 % n, i as i32 / n))
        .collect();
    assert!(points.len() > 20);
    let (xmin, xmax, ymin, ymax) = points.iter().fold((n, 0, n, 0), |(l, r, t, b), &(x, y)| {
        (l.min(x), r.max(x), t.min(y), b.max(y))
    });
    let probe = |x| mask[((n / 2 + px(1, dpi)) * n + n / 2 + px(x, dpi)) as usize] == ink;
    assert_eq!(probe(0), id == 201, "glyph ID {id}");
    assert!(probe(-6) && probe(6));
    assert!(
        if id == 201 {
            xmax - xmin < ymax - ymin
        } else {
            xmax - xmin > ymax - ymin
        },
        "wrong proportions for {id}"
    );
    let side = px(24, dpi);
    let pad = (n - side) / 2;
    let matches = |x: i32, y: i32| {
        (0..side).all(|row| {
            let a = ((y + row) * r.right + x) as usize;
            let b = ((pad + row) * n + pad) as usize;
            pixels[a..a + side as usize] == mask[b..b + side as usize]
        })
    };
    let (ax, ay) = points[0];
    assert!(
        pixels.iter().enumerate().any(|(i, p)| {
            let x = i as i32 % r.right - ax + pad;
            let y = i as i32 / r.right - ay + pad;
            *p == ink
                && x >= 0
                && y >= 0
                && x + side <= r.right
                && y + side <= r.bottom
                && matches(x, y)
        }),
        "no matching glyph on labelled {id} {dpi} {r:?}"
    );
    assert!(
        pixels
            .iter()
            .filter(|p| p[0] > 160 && p[1] > 160 && p[2] > 160)
            .count()
            > points.len() + 10,
        "caption absent: {id}"
    );
}
#[cfg(test)]
pub(super) fn control_pixels(root: HWND, c: HWND) -> Vec<u8> {
    let r = client(c);
    let s = Surface::new(r.right, r.bottom);
    assert!(render_child(root, c, s.dc));
    s.rgb()
}
#[test]
fn high_contrast_uses_system_ink_and_preserves_dc() {
    let s = Surface::new(120, 44);
    let r = RECT {
        right: 120,
        bottom: 44,
        ..Default::default()
    };
    let draw = |mode, state| {
        let prior = unsafe { GetTextColor(s.dc) };
        paint::button(
            s.dc,
            r,
            96,
            201,
            mode,
            "Квитанция",
            HFONT::default(),
            state,
            false,
        );
        assert_eq!(unsafe { GetTextColor(s.dc) }, prior);
        s.rgb()
    };
    paint::TEST_HC.set(Some(false));
    assert!(draw(1, 0) != draw(0, 0));
    paint::TEST_HC.set(Some(true));
    let colour = draw(1, 0);
    let mono = draw(2, 0);
    let focused = draw(1, ODS_FOCUS.0);
    paint::TEST_HC.set(None);
    let [red, green, blue, _] = unsafe { GetSysColor(COLOR_WINDOWTEXT) }.to_le_bytes();
    assert!(colour == mono && mono != focused);
    assert!(
        mono.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == [blue, green, red, 0])
            .count()
            > 100
    );
}
#[cfg(test)]
pub(super) fn check_original_receipt(h: HWND) {
    for id in [201, 202] {
        let c = child(h, id);
        let r = client(c);
        let image = Surface::new(r.right, r.bottom);
        render_child(h, c, image.dc);
        let colour = image
            .rgb()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == [0xa2, 0xdb, 0xf7, 0])
            .count();
        assert_eq!(colour > 30, id == 201, "colour switched identity");
    }
}
#[test]
fn frames_include_focus_and_foreground_ink() {
    paint::TEST_HC.set(Some(false));
    for (editing, width, height) in [(true, 400, 320), (false, 900, 560)] {
        let rgb = render_frame(editing, false);
        assert_eq!(rgb.len(), width * height * 4);
        assert!(
            rgb.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == [0xd2, 0xe5, 0x8c, 0])
                .count()
                > 50
        );
        assert!(
            rgb.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| **p == [0xfa, 0xf8, 0xf4, 0])
                .count()
                > 80
        );
    }
}
