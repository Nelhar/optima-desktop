//! No timers, handles or callbacks into the window system. All effects are
//! synchronous here; the adapter must not hold state borrows across Win32 calls.
use std::rc::Rc;

#[derive(Clone)]
pub struct Job(Rc<str>);

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Asking,
    Pending(Job),
}

#[derive(Default)]
pub struct Review {
    edits: u64,
    phase: Phase,
}

impl Review {
    pub fn version(&self) -> u64 {
        self.edits.saturating_add(1)
    }
    pub fn asking(&self) -> bool {
        matches!(self.phase, Phase::Asking)
    }
    pub fn pending(&self) -> bool {
        matches!(self.phase, Phase::Pending(_))
    }
    pub fn revoke(&mut self) {
        self.phase = Phase::Idle;
    }
    pub fn edit(&mut self) {
        self.revoke();
        self.edits = self.edits.saturating_add(1);
    }
    pub fn request(&mut self) -> bool {
        if !matches!(self.phase, Phase::Idle) {
            return false;
        }
        self.phase = Phase::Asking;
        true
    }
    pub fn allow(&mut self, snapshot: impl FnOnce() -> String) -> Option<Job> {
        if !self.asking() {
            return None;
        }
        self.revoke();
        let job = Job(Rc::from(snapshot()));
        self.phase = Phase::Pending(job.clone());
        Some(job)
    }
    pub fn finish(&mut self, job: &Job) -> Option<String> {
        let Phase::Pending(active) = &self.phase else {
            return None;
        };
        // Identity, not identical content or equal revision counters in two windows.
        if !Rc::ptr_eq(&active.0, &job.0) {
            return None;
        }
        self.revoke();
        let line = job
            .0
            .strip_suffix('\n')
            .unwrap_or(&job.0)
            .split('\n')
            .position(|s| s.trim().is_empty());
        Some(match line {
            Some(n) => format!("Пустой критерий: строка {}", n + 1),
            None => "Нет пустых критериев".into(),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Restore {
    Inactive,
    Incomplete,
    Complete,
}

pub struct Pair<T>(Option<[T; 2]>);
impl<T> Default for Pair<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<T> Pair<T> {
    pub fn active(&self) -> bool {
        self.0.is_some()
    }
    pub fn saved(&self) -> Option<&[T; 2]> {
        self.0.as_ref()
    }
    pub fn begin(&mut self, before: [T; 2]) -> bool {
        if self.active() {
            return false;
        }
        self.0 = Some(before);
        true
    }
    pub fn release(&mut self, mut restore: impl FnMut(usize, &T) -> bool) -> Restore {
        let Some(old) = self.saved() else {
            return Restore::Inactive;
        };
        // Both move attempts may have had effects even when a call failed.
        let right = restore(1, &old[1]);
        let left = restore(0, &old[0]);
        if !left || !right {
            return Restore::Incomplete;
        }
        self.0 = None;
        Restore::Complete
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Settings {
    pub system: u8,
    pub islands: u8,
    pub separate: bool,
    pub captions: bool,
    pub book_first: bool,
    pub receipt_mode: u8,
    pub book_mode: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            system: 2,
            islands: 3,
            separate: true,
            captions: false,
            book_first: false,
            receipt_mode: 0,
            book_mode: 0,
        }
    }
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}
impl Settings {
    pub fn valid(self) -> bool {
        self.system < 4 && self.islands < 4 && self.receipt_mode < 3 && self.book_mode < 3
    }
    pub fn encode(self) -> Option<[u8; 16]> {
        if !self.valid() {
            return None;
        }
        let mut b = *b"OP03\x01\0\0\0\0\0\0\0\0\0\0\0";
        b[5..12].copy_from_slice(&[
            self.system,
            self.islands,
            self.separate as u8,
            self.captions as u8,
            self.book_first as u8,
            self.receipt_mode,
            self.book_mode,
        ]);
        let check = crc32(&b[..12]);
        b[12..].copy_from_slice(&check.to_le_bytes());
        Some(b)
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() != 16 {
            return None;
        }
        let s = Self {
            system: b[5],
            islands: b[6],
            separate: b[7] != 0,
            captions: b[8] != 0,
            book_first: b[9] != 0,
            receipt_mode: b[10],
            book_mode: b[11],
        };
        // Only accept the exact canonical byte representation, including booleans.
        (s.encode()? == b).then_some(s)
    }
}

// Preview and Undo move one snapshot. The writer only receives OP03 settings.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Snapshot {
    settings: Settings,
    hidden: [bool; 2],
}
#[derive(Clone, Default)]
pub struct Preferences {
    saved: Snapshot,
    draft: Option<Snapshot>,
    previous: Option<Snapshot>,
}
impl Preferences {
    pub fn shortcuts(&self) -> [bool; 2] {
        self.draft
            .unwrap_or(self.saved)
            .hidden
            .map(|hidden| !hidden)
    }
    pub fn set_shortcut(&mut self, index: usize, visible: bool) -> bool {
        let Some(slot) = self.draft.as_mut().and_then(|d| d.hidden.get_mut(index)) else {
            return false;
        };
        *slot = !visible;
        true
    }
    pub fn new(saved: Settings) -> Self {
        Self {
            saved: Snapshot {
                settings: if saved.valid() {
                    saved
                } else {
                    Settings::default()
                },
                ..Snapshot::default()
            },
            ..Self::default()
        }
    }
    pub fn current(&self) -> Settings {
        self.draft.unwrap_or(self.saved).settings
    }
    pub fn saved(&self) -> Settings {
        self.saved.settings
    }
    pub fn previous(&self) -> Option<Settings> {
        self.previous.map(|snapshot| snapshot.settings)
    }
    pub fn can_undo(&self) -> bool {
        self.previous.is_some() && !self.editing()
    }
    pub fn editing(&self) -> bool {
        self.draft.is_some()
    }
    pub fn changed(&self) -> bool {
        self.draft.is_some_and(|draft| draft != self.saved)
    }
    pub fn begin(&mut self) -> bool {
        if self.editing() {
            return false;
        }
        self.draft = Some(self.saved);
        true
    }
    pub fn draft_mut(&mut self) -> Option<&mut Settings> {
        self.draft.as_mut().map(|d| &mut d.settings)
    }
    pub fn cancel(&mut self) {
        self.draft = None;
    }
    pub fn apply(&mut self, write: impl FnOnce(Settings) -> bool) -> bool {
        let Some(next) = self.draft else { return false };
        if !next.settings.valid() {
            return false;
        }
        if next != self.saved {
            if next.settings != self.saved.settings && !write(next.settings) {
                return false;
            }
            self.previous = Some(self.saved);
            self.saved = next;
        }
        self.cancel();
        true
    }
    pub fn undo(&mut self, write: impl FnOnce(Settings) -> bool) -> bool {
        let Some(next) = self.previous else {
            return false;
        };
        if self.editing() || (next.settings != self.saved.settings && !write(next.settings)) {
            return false;
        }
        self.saved = next;
        self.previous = None;
        true
    }
}
