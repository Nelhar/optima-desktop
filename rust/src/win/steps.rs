//! Bounded synthetic navigation. Never routes a caller-supplied HWND/message.
use super::*;
use std::{
    io::{self, BufRead, Read, Write},
    rc::Rc,
};

struct Session {
    app: Rc<Host>,
    id: String,
    revision: u32,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.app.shutdown();
    }
}
impl Session {
    #[cfg(test)]
    fn start() -> Self {
        Self::with_renderer(false)
    }
    fn with_renderer(glass: bool) -> Self {
        let app = Host::new(true, Default::default()).unwrap();
        app.desk.glass_requested.set(glass);
        let id = format!(
            "{:x}-{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let session = Self {
            app,
            id,
            revision: 0,
        };
        assert!(session.app.start() && session.app.activate(Role::Desk));
        session
    }
    fn root(&self) -> (Role, HWND, RECT) {
        let role = self.app.active().expect("missing active window");
        let h = self.app.root(role);
        assert!(self.app.hidden() && alive(h) && !shown(h));
        let mut r = RECT::default();
        unsafe { GetClientRect(h, &mut r) }.unwrap();
        (role, h, r)
    }
    fn deliver(&self, h: HWND, c: HWND, message: u32, wp: usize, lp: isize) {
        // Never pump unrelated messages. The target is a child hit-tested on
        // our own hidden root (or its keyboard focus), not a wire parameter.
        let mut m = MSG::default();
        let owned = || {
            alive(h)
                && !shown(h)
                && ROLES.iter().any(|&r| self.app.root(r) == h)
                && (c == h || (shown(c) && unsafe { IsChild(h, c) }.as_bool()))
        };
        assert!(owned());
        unsafe {
            PostMessageW(Some(c), message, WPARAM(wp), LPARAM(lp)).unwrap();
            assert!(PeekMessageW(&mut m, Some(c), message, message, PM_REMOVE).as_bool());
        }
        assert!(owned());
        assert_eq!(
            (m.hwnd, m.message, m.wParam.0, m.lParam.0),
            (c, message, wp, lp)
        );
        self.app.dispatch(&m);
    }
    fn key(&self, name: &str) -> bool {
        let k = match name {
            "tab" | "backtab" => VK_TAB,
            "enter" => VK_RETURN,
            "space" => VK_SPACE,
            "esc" => VK_ESCAPE,
            "left" => VK_LEFT,
            "right" => VK_RIGHT,
            "up" => VK_UP,
            "down" => VK_DOWN,
            _ => return false,
        };
        let (role, _, _) = self.root();
        let target = unsafe { GetFocus() };
        // This is a navigation fixture, not a text editor, popup or timer loop.
        if role == Role::Book && target == child(self.app.root(role), 105) && k != VK_TAB {
            return false;
        }
        self.app.shifted.set(name == "backtab");
        for message in [WM_KEYDOWN, WM_KEYUP] {
            let (_, h, _) = self.root();
            let c = unsafe { GetFocus() };
            self.deliver(
                h,
                c,
                message,
                k.0 as usize,
                if message == WM_KEYDOWN { 1 } else { 0xc0000001 },
            );
        }
        self.app.shifted.set(false);
        true
    }
    fn click(&self, x: i32, y: i32, double: bool) -> bool {
        let (role, h, r) = self.root();
        if !(0..r.right).contains(&x) || !(0..r.bottom).contains(&y) {
            return false;
        }
        let c = unsafe {
            ChildWindowFromPointEx(
                h,
                POINT { x, y },
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            )
        };
        if !alive(c) {
            return false;
        }
        let id = if c == h {
            0
        } else {
            unsafe { GetDlgCtrlID(c) }
        };
        if (role == Role::Desk && matches!(id, 205 | 206)) || (role == Role::Book && id == 105) {
            return false;
        }
        // ChildWindowFromPointEx returns plain STATICs even though normal
        // mouse dispatch passes through non-notifying labels to the parent.
        let c = if role == Role::Desk && matches!(id, 211..=215 | 222 | 223) {
            h
        } else {
            c
        };
        let mut point = [POINT { x, y }];
        if c != h {
            unsafe { MapWindowPoints(Some(h), Some(c), &mut point) };
        }
        let packed = ((point[0].y as u16 as isize) << 16) | point[0].x as u16 as isize;
        for down in [WM_LBUTTONDOWN, WM_LBUTTONDBLCLK]
            .into_iter()
            .take(if double { 2 } else { 1 })
        {
            // Never send the second click to a different window after navigation.
            if self.app.active() != Some(role) || self.app.root(role) != h || (c != h && !shown(c))
            {
                break;
            }
            self.deliver(h, c, down, 1, packed);
            let capture = unsafe { GetCapture() };
            if capture == h && c != h {
                self.deliver(h, h, WM_LBUTTONUP, 0, ((y as isize) << 16) | x as isize);
            } else if c == h || shown(c) {
                self.deliver(h, c, WM_LBUTTONUP, 0, packed);
            }
        }
        true
    }
    fn step(&mut self, line: &str) -> bool {
        if self.revision >= 64 || line.len() > 128 || !line.is_ascii() {
            return false;
        }
        let mut parts = line.split_ascii_whitespace();
        if parts.next() != Some(self.id.as_str())
            || parts.next().and_then(|s| s.parse::<u32>().ok()) != Some(self.revision)
        {
            return false;
        }
        let rest: Vec<_> = parts.collect();
        let valid = match rest.as_slice() {
            ["key", name] => self.key(name),
            [op @ ("click" | "double"), x, y] => match (x.parse(), y.parse()) {
                (Ok(x), Ok(y)) => self.click(x, y, *op == "double"),
                _ => false,
            },
            _ => false,
        };
        if valid {
            self.revision += 1;
        }
        valid
    }
}
#[cfg(feature = "hidden-checks")]
pub fn serve(glass: bool) -> io::Result<()> {
    let mut session = Session::with_renderer(glass);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let (role, _, r) = session.root();
        let image = raster::capture(&session.app, role);
        if role == Role::Desk {
            raster::verify_backend(&session.app, glass);
        }
        assert_eq!(image.len(), (r.right * r.bottom * 4) as usize);
        writeln!(
            output,
            "OP04 {} {} {} {}",
            session.id, session.revision, r.right, r.bottom
        )?;
        output.write_all(&image)?;
        output.flush()?;
        let mut line = String::new();
        if session.revision >= 64 || input.by_ref().take(129).read_line(&mut line)? == 0 {
            break;
        }
        if !line.ends_with('\n') || !session.step(&line) {
            return Err(io::Error::other("invalid or stale frame input"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;
    fn act(s: &mut Session, input: &str) {
        let revision = s.revision;
        assert!(s.step(&format!("{} {revision} {input}", s.id)), "{input}");
        assert_eq!(s.revision, revision + 1);
        assert!(ROLES.iter().all(|&r| !shown(s.app.root(r))));
    }
    fn at(s: &mut Session, id: i32) {
        let h = s.app.root(s.app.active().unwrap());
        let c = child(h, id);
        assert!(shown(c));
        let b = child_box(h, c);
        act(
            s,
            &format!(
                "click {} {}",
                (b.left + b.right) / 2,
                (b.top + b.bottom) / 2
            ),
        );
    }
    #[test]
    fn return_to_launch_control() {
        for glass in [false, true] {
            let mut s = Session::with_renderer(glass);
            let h = s.app.root(Desk);
            at(&mut s, 218);
            act(&mut s, "key enter");
            for id in [218, 220, 201] {
                if id != 218 {
                    at(&mut s, id);
                }
                assert_eq!(s.app.active(), Some(Receipt));
                at(&mut s, 113);
                assert_eq!(
                    unsafe { GetFocus() },
                    child(h, id),
                    "lost launch control {id}"
                );
            }
        }
    }
    #[test]
    fn selected_tile_name() {
        let mut s = Session::start();
        let h = s.app.root(Desk);
        at(&mut s, 218);
        assert_eq!(get_text(child(h, 218)), "Квитанция — выбрано");
        at(&mut s, 219);
        assert_eq!(get_text(child(h, 218)), "Квитанция");
        assert_eq!(get_text(child(h, 219)), "Книга — выбрано");
        act(&mut s, "click 450 250");
        assert_eq!(get_text(child(h, 219)), "Книга");
    }
    #[test]
    fn glass_refresh_includes_settings() {
        let mut s = Session::with_renderer(true);
        let h = s.app.root(Desk);
        at(&mut s, 203);
        raster::capture(&s.app, Desk);
        let label = child(h, 211);
        assert!(shown(label));
        s.app.desk.invalidated.set(0);
        s.app.desk.fail_draw.set(Some(201));
        raster::control_pixels(h, child(h, 201));
        assert!(s.app.desk.glass_failed.get());
        let accepted = s.app.desk.invalidated.get();
        assert_ne!(accepted & (1 << 11), 0, "settings label not invalidated");
        for id in 201..=225 {
            assert_ne!(
                accepted & (1 << (id - 200)),
                0,
                "missing invalidation for {id}"
            );
        }
    }
    #[test]
    fn glass_selection_survives_cancel() {
        for glass in [true, false] {
            let mut s = Session::with_renderer(glass);
            let h = s.app.root(Desk);
            let tile = child(h, 218);
            at(&mut s, 218);
            assert!(focus(child(h, 203)));
            let selected = raster::control_pixels(h, tile);
            at(&mut s, 203);
            act(&mut s, "key esc");
            assert_eq!(unsafe { GetFocus() }, child(h, 203));
            assert!(
                selected == raster::control_pixels(h, tile),
                "settings cancelled selection"
            );
        }
    }
    #[test]
    fn glass_task_menu_round_trip() {
        let s = Session::with_renderer(true);
        let app = &s.app;
        let h = app.root(Desk);
        let task = child(h, 220);
        assert!(focus(task));
        let original = raster::capture(app, Desk);
        raster::verify_backend(app, true);
        let receipt = app.entry(Receipt).unwrap();
        for _ in 0..3 {
            app.menu_choice.set(Some(1));
            checks::send(h, WM_CONTEXTMENU, task.0 as usize, -1);
            assert!(app.minimized(&receipt) && app.live(&receipt));
            assert_eq!(get_text(task), "Квитанция — свёрнута");
            assert!(raster::capture(app, Desk) != original);
            raster::verify_backend(app, true);
            app.menu_choice.set(Some(0));
            checks::send(h, WM_CONTEXTMENU, task.0 as usize, -1);
            assert_eq!(app.active(), Some(Receipt));
            assert!(app.live(&receipt) && !app.minimized(&receipt));
            checks::click(receipt.h, 113);
            assert_eq!(unsafe { GetFocus() }, task);
            assert!(raster::capture(app, Desk) == original);
            raster::verify_backend(app, true);
        }
    }
    #[test]
    fn glass_task_fallback() {
        let s = Session::with_renderer(true);
        let h = s.app.root(Desk);
        let task = child(h, 221);
        s.app.desk.fail_draw.set(Some(221));
        let open = raster::control_pixels(h, task);
        assert!(s.app.desk.glass_failed.get());
        s.app.entry(Book).unwrap().minimized.set(true);
        s.app.desk.sync_windows(&s.app);
        assert!(
            open != raster::control_pixels(h, task),
            "missing GDI minimized cue"
        );
        assert_eq!(get_text(task), "Книга — свёрнута");
        assert!(s.app.activate(Book));
        assert_eq!(get_text(task), "Книга");
        assert!(open == raster::control_pixels(h, task));
    }
    #[test]
    fn glass_refusal_preserves_context() {
        use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL, EM_UNDO};
        for id in [200, 201, 218, 221] {
            let mut s = Session::with_renderer(true);
            let h = s.app.root(Desk);
            let book = s.app.root(Book);
            let edit = child(book, 105);
            let before = get_text(edit);
            checks::send(edit, EM_SETSEL, 0, 0);
            checks::send(edit, EM_REPLACESEL, 1, w!("контроль ").as_ptr() as isize);
            at(&mut s, 218);
            let focused = unsafe { GetFocus() };
            assert_eq!(focused, child(h, 218));
            let original = raster::capture(&s.app, Desk);
            raster::verify_backend(&s.app, true);
            s.app.desk.fail_draw.set(Some(id));
            let fallback = raster::capture(&s.app, Desk);
            assert!(s.app.desk.glass_failed.get(), "missing breaker at {id}");
            raster::verify_backend(&s.app, false);
            assert!(fallback != original);
            s.app.desk.fail_draw.set(None);
            assert!(
                fallback == raster::capture(&s.app, Desk),
                "mixed fallback frame"
            );
            assert_eq!(unsafe { GetFocus() }, focused);
            assert_eq!(s.app.root(Desk), h);
            act(&mut s, "key enter");
            assert_eq!(s.app.active(), Some(Receipt));
            at(&mut s, 113);
            at(&mut s, 221);
            assert_eq!(s.app.active(), Some(Book));
            assert_eq!(child(s.app.root(Book), 105), edit);
            assert_eq!(get_text(edit), format!("контроль {before}"));
            assert_ne!(checks::send(edit, EM_UNDO, 0, 0), 0);
            assert_eq!(get_text(edit), before);
        }
    }
    #[test]
    fn glass_states_and_system_contrast() {
        let mut s = Session::with_renderer(true);
        let h = s.app.root(Desk);
        let tile = child(h, 218);
        let pixels = || raster::control_pixels(h, tile);
        let normal = pixels();
        let count =
            |p: &[u8], ink: [u8; 4]| p.as_chunks::<4>().0.iter().filter(|v| **v == ink).count();
        assert!(count(&normal, [255, 255, 255, 0]) > 500, "tile not light");
        checks::send(tile, WM_MOUSEMOVE, 0, 0x50005);
        assert!(
            count(&pixels(), [0xf1, 0xeb, 0xe3, 0]) > 500,
            "hover missing"
        );
        checks::send(tile, windows::Win32::UI::Controls::WM_MOUSELEAVE, 0, 0);
        checks::send(tile, BM_SETSTATE, 1, 0);
        assert!(
            count(&pixels(), [0xd6, 0xdc, 0xbd, 0]) > 500,
            "press missing"
        );
        checks::send(tile, BM_SETSTATE, 0, 0);
        assert!(normal == pixels());
        at(&mut s, 218);
        let both = pixels();
        assert!(
            count(&both, [0xe9, 0xed, 0xd8, 0]) > 500,
            "selection missing"
        );
        assert!(count(&both, [0x5e, 0x67, 0, 0]) > 60, "light focus missing");
        let mid = &both[32 * 136 * 4..];
        assert_eq!(
            &mid[4 * 4..5 * 4],
            &[0xe9, 0xed, 0xd8, 0],
            "focus touches selection"
        );
        assert_eq!(
            &mid[6 * 4..7 * 4],
            &[0x5e, 0x67, 0, 0],
            "selection notch missing"
        );
        assert!(focus(child(h, 201)));
        let selected = pixels();
        assert!(selected != both && selected != normal);
        let button = child(h, 221);
        let open = raster::control_pixels(h, button);
        s.app.entry(Book).unwrap().minimized.set(true);
        assert!(
            open != raster::control_pixels(h, button),
            "minimized cue lost"
        );
        paint::TEST_HC.set(Some(true));
        let hc = raster::capture(&s.app, Desk);
        raster::verify_backend(&s.app, false);
        assert!(!s.app.desk.glass_failed.get());
        paint::TEST_HC.set(Some(false));
        assert!(raster::capture(&s.app, Desk) != hc);
        raster::verify_backend(&s.app, true);
        at(&mut s, 221);
        assert_eq!(s.app.active(), Some(Book));
        assert!(!s.app.minimized(&s.app.entry(Book).unwrap()));
        paint::TEST_HC.set(None);
    }
    #[test]
    fn step_session_rejects_replay_and_foreign_input() {
        let mut s = Session::start();
        let desk = s.app.root(Desk);
        let focus = unsafe { GetFocus() };
        let count = s.app.activations.get();
        let first = format!("{} 0 key enter", s.id);
        assert!(!s.step("other 0 key enter"));
        for bad in [
            "click -1 0",
            "click 900 0",
            "click 0 560",
            "click 2 3 extra",
            "key win",
            "key f4",
            "open receipt",
            "key enter click",
        ] {
            assert!(!s.step(&format!("{} 0 {bad}", s.id)), "{bad}");
        }
        assert_eq!(s.app.activations.get(), count);
        assert_eq!(unsafe { GetFocus() }, focus);
        assert_eq!(focus, child(desk, 201));
        act(&mut s, "key enter");
        assert_eq!(s.app.active(), Some(Receipt));
        assert_eq!(s.app.activations.get(), count + 1);
        assert!(!s.step(&first), "replayed input");
        assert!(!s.app.paired());
        act(&mut s, "key tab");
        assert_eq!(unsafe { GetFocus() }, child(s.app.root(Receipt), 113));
        act(&mut s, "key space");
        assert_eq!(s.app.active(), Some(Desk));
        assert_eq!(s.app.activations.get(), count + 2);
    }
    #[test]
    fn tile_selection_is_independent_of_focus() {
        for hc in [false, true] {
            paint::TEST_HC.set(Some(hc));
            let mut s = Session::start();
            let h = s.app.root(Desk);
            let tile = child(h, 218);
            let island = child(h, 201);
            if !hc {
                for id in [218, 219] {
                    raster::check_labelled(h, id, 96);
                }
            }
            let pixels = || raster::control_pixels(h, tile);
            let initial = pixels();
            checks::send(tile, BM_SETSTATE, 1, 0);
            let down = pixels();
            checks::send(tile, BM_SETSTATE, 0, 0);
            assert!(focus(tile));
            let focused = pixels();
            at(&mut s, 218);
            assert_eq!(unsafe { GetFocus() }, tile);
            let both = pixels();
            assert!(focus(island));
            let selected = pixels();
            assert!(selected != down, "selection indistinguishable from press");
            let states = [initial, focused, both, selected];
            for (i, p) in states.iter().enumerate() {
                assert!(
                    !states[..i].contains(p),
                    "tile state collapsed: hc={hc}, state={i}"
                );
            }
            act(&mut s, "click 450 250");
            assert!(focus(island));
            assert!(pixels() == states[0], "background did not clear selection");
            for label in [222, 223] {
                at(&mut s, 218);
                assert!(focus(island));
                assert!(pixels() == states[3]);
                at(&mut s, label);
                assert!(focus(island));
                assert!(
                    pixels() == states[0],
                    "caption swallowed background click: {label}"
                );
            }
            assert_eq!(s.app.active(), Some(Desk));
            paint::TEST_HC.set(None);
        }
    }
    #[test]
    fn coordinates_reach_receipt_and_return() {
        let mut s = Session::start();
        let count = s.app.activations.get();
        let first = raster::capture(&s.app, Desk);
        at(&mut s, 201);
        assert_eq!(s.app.active(), Some(Receipt));
        let h = s.app.root(Receipt);
        assert!(
            get_text(child(h, 103)).contains("5 100 ₽")
                && get_text(child(h, 104)).contains("до 10 января")
        );
        let receipt = raster::capture(&s.app, Receipt);
        let (_, _, area) = s.root();
        assert_eq!(
            get_text(child(h, 109)),
            "Демонстрационная квитанция. Это пример, не счёт к оплате."
        );
        for id in [103, 104, 109] {
            let c = child(h, id);
            let b = child_box(h, c);
            assert!(
                shown(c)
                    && b.left >= 0
                    && b.top >= 0
                    && b.right <= area.right
                    && b.bottom <= area.bottom
            );
            let crop = |pixels: &[u8]| {
                (b.top..b.bottom)
                    .flat_map(|y| {
                        let row = y * area.right;
                        pixels[((row + b.left) * 4) as usize..((row + b.right) * 4) as usize]
                            .iter()
                            .copied()
                    })
                    .collect::<Vec<_>>()
            };
            let actual = crop(&receipt);
            let expected = raster::control_pixels(h, c);
            assert!(actual == expected, "receipt ink mismatch: {id}");
            let bg = &actual[..4];
            assert!(
                actual
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| *p != bg)
                    .count()
                    > 65,
                "receipt ink missing: {id}"
            );
        }
        assert_ne!(receipt.len(), first.len());
        let [red, green, blue, _] = unsafe { GetSysColor(COLOR_WINDOW) }.to_le_bytes();
        assert_eq!(
            &receipt[..3],
            &[blue, green, red],
            "document background not erased"
        );
        at(&mut s, 113);
        assert_eq!(s.app.active(), Some(Desk));
        assert_eq!(s.app.activations.get(), count + 2);
        assert_eq!(unsafe { GetFocus() }, child(s.app.root(Desk), 201));
    }
}
