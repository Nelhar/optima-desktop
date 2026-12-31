use optima_desktop::model::*;

#[test]
fn blank_criteria_follow_unicode_whitespace() {
    for (middle, empty) in [
        (" ", true),
        ("\t", true),
        ("\u{a0}", true),
        ("\u{2003}", true),
        ("\u{202f}", true),
        ("\u{3000}", true),
        ("X", false),
        ("\u{200b}", false),
    ] {
        let mut r = Review::default();
        assert!(r.request());
        let job = r.allow(|| format!("a\r\n{middle}\r\nb\r\n")).unwrap();
        let message = if empty {
            "Пустой критерий: строка 2"
        } else {
            "Нет пустых критериев"
        };
        assert_eq!(r.finish(&job).as_deref(), Some(message), "{middle:?}");
    }
}

#[test]
fn review_requires_a_deliberate_choice_and_exact_job() {
    let mut a = Review::default();
    let mut b = Review::default();
    assert_eq!(a.version(), 1);
    assert!(a.allow(|| panic!("read before consent")).is_none());
    assert!(a.request() && !a.request());
    a.revoke();
    assert!(a.allow(|| panic!("read after decline")).is_none());
    assert!(a.request());
    a.edit();
    assert_eq!(a.version(), 2);
    assert!(a.allow(|| panic!("different revision")).is_none());
    assert!(a.request() && b.request());
    let j = a.allow(|| "x\r\n \t\r\ny".into()).unwrap();
    let k = b.allow(|| "x\r\n \t\r\ny".into()).unwrap();
    assert!(!a.request() && a.allow(|| panic!("duplicate")).is_none());
    assert!(a.finish(&k).is_none());
    a.revoke();
    assert_eq!(b.finish(&k).as_deref(), Some("Пустой критерий: строка 2"));
    assert!(b.finish(&k).is_none() && a.finish(&j).is_none());
    assert!(a.request());
    let stale = a.allow(|| String::from("old")).unwrap();
    a.edit();
    assert!(a.request());
    let current = a.allow(|| String::from("OK\r\n")).unwrap();
    assert!(a.finish(&stale).is_none() && a.finish(&j).is_none());
    assert_eq!(a.finish(&current).as_deref(), Some("Нет пустых критериев"));
    drop(a);
    let mut reopened = Review::default();
    assert!(reopened.request());
    let blank = reopened.allow(String::new).unwrap();
    assert!(reopened.finish(&j).is_none());
    assert_eq!(
        reopened.finish(&blank).as_deref(),
        Some("Пустой критерий: строка 1")
    );
}

#[test]
fn failed_second_placement_is_compensated_even_after_partial_effect() {
    let mut pair = Pair::<i32>::default();
    let mut pos = [3, 8];
    assert!(pair.begin(pos));
    pos = [20, 21];
    let mut seq = vec![];
    assert_eq!(
        pair.release(|i, &v| {
            seq.push(i);
            if i == 0 {
                return false;
            }
            pos[i] = v;
            true
        }),
        Restore::Incomplete
    );
    assert_eq!(seq, [1, 0]);
    assert_eq!(pos, [20, 8]);
    assert!(!pair.begin(pos));
    assert_eq!(
        pair.release(|i, &v| {
            pos[i] = v;
            true
        }),
        Restore::Complete
    );
    assert_eq!(pos, [3, 8]);
    assert_eq!(pair.release(|_, _| panic!()), Restore::Inactive);
    assert!(pair.begin(pos));
    assert_eq!(
        pair.release(|i, _| {
            seq.push(i);
            i == 0
        }),
        Restore::Incomplete
    );
    assert_eq!(seq, [1, 0, 1, 0]);
    assert!(pair.active());
}

#[test]
fn preview_and_undo_survive_write_failures_and_noops() {
    let initial = Settings::default();
    let mut prefs = Preferences::new(initial);
    let mut other = initial;
    other.system = 0;
    assert!(prefs.begin());
    *prefs.draft_mut().unwrap() = other;
    assert_eq!(prefs.current(), other);
    assert_eq!(prefs.saved(), initial);
    assert!(!prefs.apply(|_| false));
    assert!(prefs.editing() && !prefs.can_undo());
    assert!(prefs.apply(|s| s == other));
    assert!(prefs.begin() && prefs.apply(|_| panic!("no-op write")));
    assert!(prefs.can_undo());
    assert!(!prefs.undo(|_| false));
    assert_eq!(prefs.saved(), other);
    assert!(prefs.undo(|s| s == initial));
    assert!(!prefs.can_undo());
    assert!(prefs.begin());
    prefs.draft_mut().unwrap().book_first = true;
    prefs.cancel();
    assert_eq!(prefs.current(), initial);
}

#[test]
fn shortcuts_are_session_only_and_undo_is_atomic() {
    let original = Settings::default();
    let mut prefs = Preferences::new(original);
    let no_write = |_| panic!("session-only change reached OP03");
    assert_eq!(prefs.shortcuts(), [true, true]);
    assert!(!prefs.set_shortcut(0, false));
    assert!(prefs.begin() && !prefs.set_shortcut(2, false));
    assert!(prefs.set_shortcut(0, false));
    assert_eq!(prefs.shortcuts(), [false, true]);
    prefs.cancel();
    assert_eq!(prefs.shortcuts(), [true, true]);
    assert!(prefs.begin() && prefs.set_shortcut(1, false) && prefs.apply(no_write));
    assert_eq!(prefs.shortcuts(), [true, false]);
    assert!(prefs.begin() && prefs.apply(no_write) && prefs.undo(no_write));
    assert_eq!(prefs.shortcuts(), [true, true]);
    assert!(prefs.begin() && prefs.set_shortcut(0, false));
    prefs.draft_mut().unwrap().captions = true;
    assert!(!prefs.apply(|_| false));
    assert!(prefs.editing() && prefs.current().captions);
    assert_eq!(prefs.saved(), original);
    assert_eq!(prefs.shortcuts(), [false, true]);
    assert!(prefs.apply(|s| s.captions));
    assert!(!prefs.undo(|_| false));
    assert!(prefs.can_undo() && prefs.saved().captions);
    assert_eq!(prefs.shortcuts(), [false, true]);
    assert_eq!(Preferences::new(prefs.saved()).shortcuts(), [true, true]);
    assert!(prefs.undo(|s| s == original));
    assert_eq!(prefs.shortcuts(), [true, true]);
    assert_eq!(prefs.saved(), original);
}

#[test]
fn op03_exact_records_and_corruption() {
    let (a, b) = (
        Settings {
            system: 1,
            islands: 0,
            separate: false,
            captions: true,
            book_first: true,
            receipt_mode: 1,
            book_mode: 2,
        },
        Settings {
            system: 3,
            islands: 1,
            separate: true,
            captions: false,
            book_first: false,
            receipt_mode: 2,
            book_mode: 1,
        },
    );
    for (s, expected) in [
        (a, include_bytes!("fixtures/a.bin")),
        (b, include_bytes!("fixtures/b.bin")),
    ] {
        assert_eq!(&s.encode().unwrap(), expected);
        assert_eq!(Settings::decode(expected), Some(s));
        for i in 0..16 {
            let mut broken = *expected;
            broken[i] ^= 1;
            assert!(Settings::decode(&broken).is_none());
        }
        assert!(Settings::decode(&expected[1..]).is_none());
    }
    assert!(Settings { book_mode: 3, ..a }.encode().is_none());
    assert!(Settings { system: 4, ..b }.encode().is_none());
    assert!(Settings::decode(include_bytes!("fixtures/future.bin")).is_none());
}
