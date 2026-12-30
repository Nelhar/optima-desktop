// Included only in the private diagnostic copy of win/raster.rs by profile06.py.
// The unmodified, single-frame binary remains the authority for process peaks.
use std::cell::RefCell;
use std::time::Instant;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;

struct Sample(&'static str, Instant, usize, usize);
thread_local! {
    static POINTS: RefCell<Option<Vec<Sample>>> = const { RefCell::new(None) };
}

pub(super) fn point(tag: &'static str) {
    POINTS.with_borrow_mut(|slot| {
        let Some(samples) = slot else { return };
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let len = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        m.cb = len;
        // SAFETY: our process only; EX begins with the base counters and cb is the full size.
        unsafe {
            K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), len)
                .ok()
                .unwrap();
        }
        samples.push(Sample(tag, Instant::now(), m.PrivateUsage, m.WorkingSetSize));
    });
}

fn begin_probe() -> Instant {
    if std::env::args().nth(1).unwrap().starts_with("--trace-") {
        POINTS.set(Some(Vec::with_capacity(32)));
        point("start");
    }
    Instant::now()
}

fn repeat_probe(app: &Host, glass: bool, reference: &mut Vec<u8>, setup: u128, first: u128) {
    let moving = std::env::args().nth(1).unwrap().starts_with("--move-");
    let mut other = Vec::new();
    let mut elapsed = vec![0u128; if moving { 100 } else { 28 }];
    let mut inclusive = Vec::with_capacity(elapsed.len());
    for (i,t) in elapsed.iter_mut().enumerate() {
        let switched = moving && i % 2 == 0;
        let c = child(app.root(Role::Desk), if switched { 202 } else { 201 });
        let before_focus = Instant::now();
        if moving { assert!(focus(c)); }
        let start = Instant::now();
        let frame = capture(app, Role::Desk);
        let ready = Instant::now();
        *t = (ready - start).as_nanos();
        if moving { inclusive.push((ready - before_focus).as_nanos()); }
        verify_backend(app, glass);
        if switched && other.is_empty() {
            assert!(*reference != frame, "focus did not change pixels");
            other = frame;
        } else {
            assert!(if switched { other == frame } else { *reference == frame }, "unstable repaint");
        }
        assert_eq!(unsafe { GetFocus() }, c);
    }
    // Sample after dropping the last repaint, with the same HWNDs and
    // references alive (one for static, two for moving focus).
    POINTS.set(Some(Vec::with_capacity(2)));
    point("warm");
    app.desk.graphics.reset_probe();
    point("reset");
    let m = POINTS.take().unwrap();
    eprintln!("times {setup} {first} {elapsed:?} {} {} {} {}", m[0].2, m[0].3, m[1].2, m[1].3);
    if moving { eprintln!("inclusive {inclusive:?}"); }
    reference.extend_from_slice(&other);
}

fn finish_probe() {
    point("closed");
    let samples = POINTS.take().unwrap();
    let origin = samples[0].1;
    for Sample(tag, t, private, ws) in samples {
        eprintln!("point {tag} {} {private} {ws}", (t - origin).as_nanos());
    }
}
