//! Docked bands, settings and live workspace share the same client geometry.
use crate::model::Settings;
use windows::Win32::Foundation::RECT;

#[derive(Clone, Default)]
pub(super) struct Plan {
    pub(super) system: RECT,
    pub(super) islands: RECT,
    pub(super) work: RECT,
    pub(super) frames: [RECT; 2],
    pub(super) grips: [RECT; 2],
    pub(super) cells: [RECT; 15], // Child ID minus 201.
    pub(super) extra: [RECT; 10], // Child ID minus 216.
    pub(super) short_label: bool,
}

// Keep differences and DPI products wide even for synthetic, extreme RECTs.
// A cell or band only narrows after its endpoints are inside the client.
#[derive(Clone, Copy)]
struct Pixels {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Pixels {
    fn client(r: RECT) -> Self {
        Self {
            left: i64::from(r.left),
            top: i64::from(r.top),
            right: i64::from(r.right.max(r.left)),
            bottom: i64::from(r.bottom.max(r.top)),
        }
    }

    fn rect(self) -> RECT {
        RECT {
            left: self.left as i32,
            top: self.top as i32,
            right: self.right as i32,
            bottom: self.bottom as i32,
        }
    }

    fn width(self) -> i64 {
        self.right - self.left
    }
    fn height(self) -> i64 {
        self.bottom - self.top
    }

    fn take_band(&mut self, edge: u8, size: i64) -> Self {
        let mut band = *self;
        let span = if vertical(edge) {
            self.width()
        } else {
            self.height()
        };
        let size = size.clamp(0, span / 2);
        match edge {
            0 => {
                band.bottom = self.top + size;
                self.top = band.bottom;
            }
            1 => {
                band.left = self.right - size;
                self.right = band.left;
            }
            2 => {
                band.top = self.bottom - size;
                self.bottom = band.top;
            }
            _ => {
                band.right = self.left + size;
                self.left = band.right;
            }
        }
        band
    }

    fn cell(self, x: i64, y: i64, w: i64, h: i64) -> Self {
        let x = x.clamp(0, self.width());
        let y = y.clamp(0, self.height());
        let left = self.left + x;
        let top = self.top + y;
        Self {
            left,
            top,
            right: left + w.clamp(0, self.right - left),
            bottom: top + h.clamp(0, self.bottom - top),
        }
    }

    fn inset(self, margin: i64) -> Self {
        self.cell(
            margin.min(self.width() / 2),
            margin.min(self.height() / 2),
            self.width() - 2 * margin,
            self.height() - 2 * margin,
        )
    }

    fn grip(self, upright: bool, after: i64, along: i64, across: i64) -> Self {
        if upright {
            self.cell(
                (self.width() - across.min(self.width())) / 2,
                after,
                across,
                along,
            )
        } else {
            self.cell(
                after,
                (self.height() - across.min(self.height())) / 2,
                along,
                across,
            )
        }
    }
}

fn vertical(edge: u8) -> bool {
    matches!(edge, 1 | 3)
}

pub(super) fn plan(client: RECT, dpi: u32, view: Settings, editing: bool) -> Plan {
    let dpi = i64::from(if dpi == 0 { 96 } else { dpi });
    // All layout metrics are nonnegative; match MulDiv's rounding to nearest.
    let px = |dip: i64| (dip * dpi + 48) / 96;
    let system_edge = if view.system < 4 { view.system } else { 2 };
    let island_edge = if view.islands < 4 { view.islands } else { 3 };
    let system_upright = vertical(system_edge);
    let islands_upright = vertical(island_edge);
    let mut work = Pixels::client(client);
    let system = work.take_band(system_edge, px(if system_upright { 92 } else { 48 }));
    let islands = work.take_band(island_edge, px(if islands_upright { 108 } else { 72 }));
    let mut p = Plan {
        system: system.rect(),
        islands: islands.rect(),
        work: work.rect(),
        ..Plan::default()
    };

    let strip = system.inset(px(8));
    let gap = px(6);
    let button_w = if system_upright {
        strip.width()
    } else {
        px(148).min((strip.width() - gap) / 2)
    };
    let button_h = px(if system_upright { 42 } else { 32 });
    p.cells[2] = strip.cell(0, 0, button_w, button_h).rect();
    let (x, y, after) = if system_upright {
        (0, button_h + gap, 2 * button_h + gap)
    } else {
        (button_w + gap, 0, 2 * button_w + gap)
    };
    p.cells[3] = strip.cell(x, y, button_w, button_h).rect();
    p.grips[0] = strip
        .grip(system_upright, after + px(8), px(36), px(24))
        .rect();

    let area = islands.inset(px(4));
    let (pad, island_gap, row) = (px(4), px(4), px(44));
    let heading = if view.captions { px(16) } else { 0 };
    let padding = if islands_upright { 2 * pad } else { px(4) };
    let group_h = row + heading + padding;
    let group_w = if islands_upright {
        area.width()
    } else {
        px(108).min((area.width() - island_gap) / 2)
    };
    let content = |frame: Pixels| {
        // Split a single rounded margin: at 125%, 4 DIP is 5 px, not 6.
        frame.cell(
            pad,
            padding / 2,
            frame.width() - 2 * pad,
            frame.height() - padding,
        )
    };
    let (first, last, buttons) = if view.separate {
        let a = area.cell(0, 0, group_w, group_h);
        let (x, y) = if islands_upright {
            (0, group_h + island_gap)
        } else {
            (group_w + island_gap, 0)
        };
        let b = area.cell(x, y, group_w, group_h);
        p.frames[1] = b.rect();
        let buttons = [a, b].map(|frame| {
            let inner = content(frame);
            inner.cell(0, heading, inner.width(), row).rect()
        });
        (a, b, buttons)
    } else {
        let (w, h) = if islands_upright {
            (group_w, group_h + row + island_gap)
        } else {
            (2 * group_w + island_gap, group_h)
        };
        let frame = area.cell(0, 0, w, h);
        let inner = content(frame);
        let w = if islands_upright {
            inner.width()
        } else {
            (inner.width() - island_gap) / 2
        };
        let (x, y) = if islands_upright {
            (0, heading + row + island_gap)
        } else {
            (w + island_gap, heading)
        };
        (
            frame,
            frame,
            [
                inner.cell(0, heading, w, row).rect(),
                inner.cell(x, y, w, row).rect(),
            ],
        )
    };
    p.frames[0] = first.rect();
    let [a, b] = if view.book_first {
        [buttons[1], buttons[0]]
    } else {
        buttons
    };
    p.cells[0] = a;
    p.cells[1] = b;
    let after = if islands_upright {
        last.bottom - area.top
    } else {
        last.right - area.left
    };
    p.grips[1] = area
        .grip(islands_upright, after + px(8), px(36), px(24))
        .rect();
    if view.captions {
        let inner = content(first);
        p.cells[13] = inner.cell(0, 0, inner.width(), heading).rect();
        if view.separate {
            let inner = content(last);
            p.cells[14] = inner.cell(0, 0, inner.width(), heading).rect();
        }
    }

    let editor = work.inset(px(8));
    let w = editor.width();
    let col = ((w - gap) / 2).max(0);
    let right = col + gap;
    p.short_label = col < px(124);
    // Native combo placement takes the dropdown height; HWND chooses the closed height.
    p.cells[4] = editor.cell(0, px(21), col, px(120)).rect();
    p.cells[5] = editor.cell(right, px(21), col, px(120)).rect();
    // Both horizontal bands leave only 184 DIP inside the margins. In this
    // case the four checkboxes fit in two columns without a scrollbar.
    let columns = col >= px(180);
    let check = |i: i64| {
        let (x, row, width) = if columns {
            (right * (i % 2), i / 2, col)
        } else {
            (0, i, w)
        };
        editor.cell(x, px(51 + 26 * row), width, px(24)).rect()
    };
    p.cells[6] = check(0);
    p.cells[7] = check(1);
    p.extra[0] = check(2);
    p.extra[1] = check(3);
    let actions = if columns { 105 } else { 157 };
    p.cells[8] = editor.cell(0, px(actions), col, px(30)).rect();
    p.cells[9] = editor.cell(right, px(actions), col, px(30)).rect();
    p.cells[10] = editor.cell(0, 0, col, px(21)).rect();
    p.cells[11] = editor.cell(right, 0, col, px(21)).rect();
    let h = editor.height();
    let wide = work.width() >= px(296);
    let panel_y = h - px(58);
    let compact = w < px(240);
    let switcher = px(if compact { 70 } else { 92 });
    let search = px(if compact { 56 } else { 76 });
    let left = w - switcher - px(4) - search;
    p.extra[6] = editor.cell(0, 0, left - px(4), px(22)).rect();
    p.extra[9] = editor.cell(left, 0, search, px(22)).rect();
    p.extra[8] = editor.cell(w - switcher, 0, switcher, px(22)).rect();
    p.extra[7] = editor.cell(0, panel_y, w, px(22)).rect();
    for i in 0..2 {
        let offset = i as i64;
        p.extra[2 + i] = if wide {
            editor.cell(px(144) * offset, px(26), px(136), px(64))
        } else {
            editor.cell(0, px(26 + 44 * offset), w, px(36))
        }
        .rect();
        p.extra[4 + i] = editor
            .cell(px(90) * offset, h - px(32), px(82), px(32))
            .rect();
    }
    let (top, end) = if editing {
        (px(actions + 35), h)
    } else {
        (px(if wide { 94 } else { 110 }), panel_y)
    };
    // A nonempty slot is also the visibility contract for the live window list.
    // Do not let a later sync of the panel put a button over the editor.
    if editing {
        p.extra[2..].fill(RECT::default());
    } else {
        p.extra[..2].fill(RECT::default());
    }
    p.cells[12] = editor.cell(0, top, w, px(60).min(end - top)).rect();
    p
}

#[cfg(test)]
mod tests {
    use super::{Plan, plan};
    use crate::model::Settings;
    use windows::Win32::Foundation::RECT;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn default_minimum_matches_control_03() {
        let client = r(0, 0, 400, 320);
        let p = plan(client, 96, Settings::default(), true);
        assert_eq!(p.system, r(0, 272, 400, 320));
        assert_eq!(p.islands, r(0, 0, 108, 272));
        assert_eq!(p.work, r(108, 0, 400, 272));
        assert_eq!(p.frames, [r(4, 4, 104, 56), r(4, 60, 104, 112)]);
        assert_eq!(p.grips, [r(318, 284, 354, 308), r(42, 120, 66, 156)]);
        assert_eq!(
            p.cells,
            [
                r(8, 8, 100, 52),
                r(8, 64, 100, 108),
                r(8, 280, 156, 312),
                r(162, 280, 310, 312),
                r(116, 29, 251, 149),
                r(257, 29, 392, 149),
                r(116, 59, 392, 83),
                r(116, 85, 392, 109),
                r(116, 165, 251, 195),
                r(257, 165, 392, 195),
                r(116, 8, 251, 29),
                r(257, 8, 392, 29),
                r(116, 200, 392, 260),
                RECT::default(),
                RECT::default(),
            ]
        );
        assert!(!p.short_label);
        let idle = plan(client, 96, Settings::default(), false);
        assert_eq!(idle.cells[12], r(116, 118, 392, 178));
        assert_eq!(idle.extra[2], r(116, 34, 392, 70));
        assert_eq!(idle.extra[3], r(116, 78, 392, 114));
    }

    #[test]
    fn workspace_centres_never_overlap() {
        for dpi in [96, 120, 144, 192] {
            let px = |dip: i32| (dip * dpi as i32 + 48) / 96;
            for (width, height) in [(400, 320), (403, 321), (404, 320), (840, 562), (1366, 768)] {
                for system in 0..4 {
                    for islands in 0..4 {
                        let s = Settings {
                            system,
                            islands,
                            ..Settings::default()
                        };
                        let client = r(0, 0, px(width), px(height));
                        for editing in [false, true] {
                            let p = plan(client, dpi, s, editing);
                            let mut boxes = vec![p.cells[12]];
                            if editing {
                                boxes.extend_from_slice(&p.cells[6..12]);
                                boxes.extend_from_slice(&p.extra[..2]);
                                for mut combo in p.cells[4..6].iter().copied() {
                                    combo.bottom = combo.top + px(28);
                                    boxes.push(combo);
                                }
                            } else {
                                boxes.extend_from_slice(&p.extra[2..]);
                                let tile = p.extra[2];
                                let wide = p.work.right - p.work.left >= px(296);
                                assert_eq!(tile.bottom - tile.top, px(if wide { 64 } else { 36 }));
                                if wide {
                                    assert_eq!(tile.right - tile.left, px(136));
                                    assert_eq!(p.extra[3].left - tile.right, px(8));
                                } else {
                                    assert_eq!(
                                        p.extra[3].top - tile.bottom,
                                        px(8),
                                        "narrow tile gap"
                                    );
                                }
                            }
                            for (i, &a) in boxes.iter().enumerate() {
                                assert!(inside(p.work, a) && area(a) > 0);
                                assert!(
                                    boxes[..i].iter().all(|&b| disjoint(a, b)),
                                    "overlap {boxes:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn horizontal_frame_splits_odd_padding_at_125_percent() {
        let view = Settings {
            system: 3,
            islands: 2,
            captions: true,
            ..Settings::default()
        };
        let p = plan(r(0, 0, 500, 400), 120, view, true);
        assert_eq!(p.frames, [r(120, 315, 255, 395), r(260, 315, 395, 395)]);
        assert_eq!(p.cells[13], r(125, 317, 250, 337));
        assert_eq!(p.cells[14], r(265, 317, 390, 337));
        assert_eq!(p.cells[0], r(125, 337, 250, 392));
        assert_eq!(p.cells[1], r(265, 337, 390, 392));
        assert_eq!(p.grips[1], r(405, 340, 450, 370));
    }

    fn inside(outer: RECT, inner: RECT) -> bool {
        outer.left <= inner.left
            && inner.left <= inner.right
            && inner.right <= outer.right
            && outer.top <= inner.top
            && inner.top <= inner.bottom
            && inner.bottom <= outer.bottom
    }

    fn disjoint(a: RECT, b: RECT) -> bool {
        a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
    }

    fn area(a: RECT) -> i32 {
        (a.right - a.left) * (a.bottom - a.top)
    }

    #[test]
    fn docking_matrix_keeps_targets_in_their_panels() {
        for dpi in [96, 120, 144, 192] {
            let px = |dip: i32| (dip * dpi as i32 + 48) / 96;
            for (w, h, x, y) in [(400, 320, 0, 0), (1366, 768, 0, 0), (840, 562, -137, 73)] {
                let client = r(x, y, x + px(w), y + px(h));
                for system in 0..4 {
                    for islands in 0..4 {
                        for separate in [false, true] {
                            for captions in [false, true] {
                                let view = Settings {
                                    system,
                                    islands,
                                    separate,
                                    captions,
                                    ..Settings::default()
                                };
                                let p = plan(client, dpi, view, true);
                                assert!(
                                    disjoint(p.system, p.islands)
                                        && disjoint(p.system, p.work)
                                        && disjoint(p.islands, p.work)
                                );
                                assert_eq!(
                                    area(p.system) + area(p.islands) + area(p.work),
                                    area(client)
                                );
                                for band in [p.system, p.islands, p.work] {
                                    assert!(inside(client, band) && area(band) > 0);
                                }
                                for (band, edge, wide, thin) in
                                    [(p.system, system, 92, 48), (p.islands, islands, 108, 72)]
                                {
                                    match edge {
                                        0 | 2 => assert_eq!(band.bottom - band.top, px(thin)),
                                        _ => assert_eq!(band.right - band.left, px(wide)),
                                    }
                                }
                                assert!(inside(p.islands, p.frames[0]));
                                if separate {
                                    assert!(
                                        inside(p.islands, p.frames[1])
                                            && disjoint(p.frames[0], p.frames[1])
                                    );
                                } else {
                                    assert_eq!(p.frames[1], RECT::default());
                                }
                                for (i, grip) in p.grips.into_iter().enumerate() {
                                    let (band, edge) =
                                        [(p.system, system), (p.islands, islands)][i];
                                    let (width, height) =
                                        if edge % 2 == 0 { (36, 24) } else { (24, 36) };
                                    assert!(inside(band, grip));
                                    assert_eq!(
                                        (grip.right - grip.left, grip.bottom - grip.top),
                                        (px(width), px(height))
                                    );
                                }
                                for i in 0..2 {
                                    let b = p.cells[i];
                                    let frame = p.frames[if separate { i } else { 0 }];
                                    assert!(inside(frame, b));
                                    assert!(b.right - b.left >= px(44));
                                    assert_eq!(b.bottom - b.top, px(44));
                                    if captions && (i == 0 || separate) {
                                        assert!(inside(frame, p.cells[13 + i]));
                                        assert_eq!(p.cells[13 + i].bottom, b.top);
                                    } else {
                                        assert_eq!(p.cells[13 + i], RECT::default());
                                    }
                                }
                                assert!(disjoint(p.cells[0], p.cells[1]));
                                for b in &p.cells[2..4] {
                                    assert!(inside(p.system, *b) && area(*b) > 0);
                                }
                                for b in &p.cells[4..13] {
                                    assert!(inside(p.work, *b) && area(*b) > 0);
                                }
                                assert_eq!(
                                    p.short_label,
                                    p.cells[10].right - p.cells[10].left < px(124)
                                );
                                let swapped = plan(
                                    client,
                                    dpi,
                                    Settings {
                                        book_first: true,
                                        ..view
                                    },
                                    true,
                                );
                                assert_eq!(&swapped.cells[..2], &[p.cells[1], p.cells[0]]);
                                assert_eq!(&swapped.cells[2..], &p.cells[2..]);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn empty_inverted_and_extreme_inputs_stay_bounded() {
        fn check(client: RECT, p: Plan) {
            for b in [p.system, p.islands, p.work]
                .into_iter()
                .chain(p.frames)
                .chain(p.grips)
                .chain(p.cells)
                .chain(p.extra)
            {
                assert!(b == RECT::default() || inside(client, b));
            }
        }
        let view = Settings {
            system: u8::MAX,
            islands: u8::MAX,
            captions: true,
            ..Settings::default()
        };
        let client = r(-3, 5, 1, 7);
        let tiny = plan(client, 0, view, false);
        assert_eq!(tiny.system, r(-3, 6, 1, 7));
        assert_eq!(tiny.islands, r(-3, 5, -1, 6));
        check(client, tiny);
        check(r(9, -5, 9, -5), plan(r(9, -5, -10, -15), 96, view, true));
        let extreme = r(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
        check(extreme, plan(extreme, u32::MAX, view, true));
    }
}
