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
    fn start() -> Self {
        let app = Host::new(true, Default::default()).unwrap();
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
pub fn serve() -> io::Result<()> {
    let mut session = Session::start();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let (role, _, r) = session.root();
        let image = raster::capture(&session.app, role);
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
            assert!(focus(tile));
            let focused = pixels();
            at(&mut s, 218);
            assert_eq!(unsafe { GetFocus() }, tile);
            let both = pixels();
            assert!(focus(island));
            let selected = pixels();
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
