//! Isolated checks process only. No app-side GPU device, shaders or display DC.
//! Transfer the actual desk background below its HWND controls. This checks
//! acceptance by the compositor, not visibility or output pixels on a monitor.
use super::*;
use std::io::{self, Write};
use windows::{Win32::Graphics::DirectComposition::*, core::IUnknown};

fn stage<T>(name: &str, result: windows::core::Result<T>) -> io::Result<T> {
    let value = result.map_err(|e| io::Error::other(format!("{name}: {:?}", e.code())))?;
    // Trace an actual successful API return. A broken pipe must not bypass cleanup.
    if !cfg!(test) {
        let _ = write!(io::stdout(), "{name} ");
    }
    Ok(value)
}

fn checked_stage(name: &str, result: windows::core::Result<()>, inject: &str) -> io::Result<()> {
    stage(name, result)?;
    if name == inject {
        // Never replace a real HRESULT. Simulate losing a successful reply.
        return Err(io::Error::new(io::ErrorKind::Interrupted, name.to_owned()));
    }
    Ok(())
}
// Outer failure: removal not confirmed; inner failure: safe to use the GDI host.
fn transaction(
    mut call: impl FnMut(&'static str) -> windows::core::Result<()>,
    inject: &str,
) -> io::Result<io::Result<()>> {
    let mut run = |name| checked_stage(name, call(name), inject);
    let submitted = run("commit").and_then(|_| run("wait"));
    let detached = run("detach");
    let cleared = run("clear");
    let removed = run("remove").and_then(|_| run("removed"));
    detached?;
    cleared?;
    removed?;
    Ok(submitted)
}

#[test]
fn rejected_hresult_requires_verified_cleanup() {
    let stages = ["commit", "wait", "detach", "clear", "remove", "removed"];
    for rejected in stages {
        let mut calls = Vec::new();
        let result = transaction(
            |name| {
                calls.push(name);
                if name == rejected {
                    Err(windows::core::Error::from_hresult(
                        windows::Win32::Foundation::E_FAIL,
                    ))
                } else {
                    Ok(())
                }
            },
            "",
        );
        let expected = stages
            .into_iter()
            .filter(|&name| !matches!((rejected, name), ("commit", "wait") | ("remove", "removed")))
            .collect::<Vec<_>>();
        assert_eq!(calls, expected);
        let error = if matches!(rejected, "commit" | "wait") {
            result.unwrap().unwrap_err()
        } else {
            result.expect_err("unsafe GDI after cleanup failure")
        };
        assert!(
            error.to_string().starts_with(&format!("{rejected}:"))
                && error.to_string().contains("80004005"),
            "{error}"
        );
    }
}
struct Producer(HWND);
impl Drop for Producer {
    fn drop(&mut self) {
        // Never show this private, unowned source or give it the input focus.
        if alive(self.0) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
}
impl Producer {
    fn new() -> io::Result<Self> {
        // Built-in class. No application pointers or caller-supplied HWNDs.
        let h = stage("source", unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        })?;
        Ok(Self(h))
    }
    fn upload(&self, dc: HDC, size: SIZE) -> io::Result<()> {
        let zero = POINT::default();
        assert!(!shown(self.0));
        // A 32-bit software DIB. Pass a private palette DC too. ULW_OPAQUE
        // ignores the unused fourth byte; neither DC reads display pixels.
        stage("upload", unsafe {
            UpdateLayeredWindow(
                self.0,
                Some(dc),
                Some(&zero),
                Some(&size),
                Some(dc),
                Some(&zero),
                COLORREF(0),
                None,
                ULW_OPAQUE,
            )
        })?;
        assert!(!shown(self.0));
        let r = client(self.0);
        assert_eq!((r.right, r.bottom), (size.cx, size.cy));
        Ok(())
    }
}
fn transfer(app: &Host, root: HWND, w: i32, h: i32, dpi: u32, inject: &str) -> io::Result<()> {
    assert!(app.hidden() && alive(root) && root == app.root(Role::Desk) && !shown(root));
    let source = Producer::new()?;
    let mut bounds = frame(root).unwrap();
    let old = client(root);
    // Same local DPI message and nonclient compensation as the geometry bench.
    unsafe {
        SendMessageW(
            root,
            WM_DPICHANGED,
            Some(WPARAM((dpi | (dpi << 16)) as usize)),
            Some(LPARAM((&raw mut bounds) as isize)),
        );
        stage(
            "resize",
            SetWindowPos(
                root,
                None,
                0,
                0,
                w + bounds.right - bounds.left - old.right,
                h + bounds.bottom - bounds.top - old.bottom,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING,
            ),
        )?;
    }
    let r = client(root);
    assert_eq!((r.right, r.bottom), (w, h));
    let surface = Surface::new(w, h);
    app.desk.painted.set(0);
    unsafe {
        SendMessageW(
            root,
            WM_PRINTCLIENT,
            Some(WPARAM(surface.dc.0 as usize)),
            Some(LPARAM(PRF_CLIENT as isize)),
        );
    }
    assert_ne!(app.desk.painted.get() & 1, 0, "missing software background");
    let bitmap = surface.rgb();
    let pixels = bitmap.as_chunks::<4>().0;
    assert!(pixels.iter().filter(|p| **p == [245, 242, 237, 0]).count() > pixels.len() / 4);
    assert!(pixels.iter().filter(|p| p[2] < 70 && p[0] > 30).count() > pixels.len() / 12);
    source.upload(surface.dc, SIZE { cx: w, cy: h })?;
    // Only the two live private roots. The device has no DXGI rendering
    // device; DWM receives the layered source via a HWND surface, not a
    // blank visual or a texture allocated by a hardware/WARP context.
    let submitted = unsafe {
        let device: IDCompositionDesktopDevice =
            stage("device", DCompositionCreateDevice2(None::<&IUnknown>))?;
        let target = stage("target", device.CreateTargetForHwnd(root, false))?;
        let content = stage("surface", device.CreateSurfaceFromHwnd(source.0))?;
        let visual = stage("visual", device.CreateVisual())?;
        stage("content", visual.SetContent(&content))?;
        stage("attach", target.SetRoot(&visual))?;
        transaction(
            |name| match name {
                "commit" | "remove" => device.Commit(),
                "wait" | "removed" => device.WaitForCommitCompletion(),
                "detach" => target.SetRoot(None::<&IDCompositionVisual>),
                "clear" => visual.SetContent(None::<&IUnknown>),
                _ => unreachable!(),
            },
            inject,
        )?
    };
    assert!(!shown(root) && !shown(source.0));
    let handle = source.0;
    drop(source);
    assert!(!alive(handle));
    if let Err(error) = submitted {
        // Only a confirmed detach permits drawing on this target again.
        app.desk.reject_glass();
        return Err(error);
    }
    println!("DComp: {w}x{h} {dpi}");
    Ok(())
}
/// Run only from the console companion, bounded by frames.py's process timeout.
pub fn probe() -> io::Result<()> {
    for inject in ["", "commit", "wait", "detach"] {
        exercise(inject)?;
    }
    Ok(())
}
fn exercise(inject: &str) -> io::Result<()> {
    let app = Host::new(true, Default::default()).ok_or_else(|| io::Error::other("host"))?;
    app.desk.glass_requested.set(true);
    assert!(app.activate(Role::Desk));
    let h = app.root(Role::Desk);
    let tile = child(h, 218);
    assert!(focus(tile));
    let result = if inject.is_empty() {
        transfer(&app, h, 900, 560, 96, inject)
            .and_then(|_| transfer(&app, h, 600, 480, 144, inject))
    } else {
        transfer(&app, h, 600, 480, 144, inject)
    };
    let recovered = app.desk.glass_failed.get();
    if recovered {
        let image = capture(&app, Role::Desk);
        verify_backend(&app, false);
        assert!(image.as_chunks::<4>().0.contains(&[0xfa, 0xf8, 0xf4, 0]));
        assert!(app.root(Role::Desk) == h && child(h, 218) == tile && !shown(h));
        assert_eq!(unsafe { GetFocus() }, tile);
    }
    app.shutdown();
    if alive(h) || alive(tile) {
        return Err(io::Error::other("composition target survived shutdown"));
    }
    match result {
        Err(e) if e.kind() == io::ErrorKind::Interrupted && e.to_string() == inject => {
            assert_eq!(recovered, inject != "detach");
            let outcome = if recovered {
                "GDI; focus preserved"
            } else {
                "stop"
            };
            println!("Injected {inject}: {outcome}");
            Ok(())
        }
        Err(e) => Err(e),
        Ok(()) if inject.is_empty() && !recovered => Ok(()),
        Ok(()) => Err(io::Error::other("unexpected composition outcome")),
    }
}
