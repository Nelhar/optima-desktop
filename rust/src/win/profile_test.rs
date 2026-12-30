//! OP03 file adapter for this test harness only. The session gate prevents
//! accidental reuse; it is not a sandbox against another writer in the tree.
use super::{Host, Role, alive, child, child_box, focus, get_text, shown};
use crate::model::Settings;
use std::{
    cell::RefCell,
    env,
    ffi::{OsStr, OsString, c_void},
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
    process::{Command, Output},
    ptr::{null, null_mut},
    rc::Rc,
};
use windows::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, WPARAM},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetFileInformationByHandle, MOVEFILE_REPLACE_EXISTING,
    },
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
};

const MODE_ENV: &str = "OPTIMA_OP03_TEST_MODE";
const TOKEN_ENV: &str = "OPTIMA_OP03_TEST_TOKEN";
const TEST: &str = "win::profile_test::op03_file_compatibility";
const TEMP_ENV: [&str; 3] = ["TMP", "TEMP", "TMPDIR"];
const RECORD: &str = "islands.bin";
const STAGING: &str = "islands.bin.tmp";
const A_BYTES: &[u8; 16] = include_bytes!("../../tests/fixtures/a.bin");
const B_BYTES: &[u8; 16] = include_bytes!("../../tests/fixtures/b.bin");
const FUTURE: &[u8; 16] = include_bytes!("../../tests/fixtures/future.bin");
const A: Settings = Settings {
    system: 1,
    islands: 0,
    separate: false,
    captions: true,
    book_first: true,
    receipt_mode: 1,
    book_mode: 2,
};
const B: Settings = Settings {
    system: 3,
    islands: 1,
    separate: true,
    captions: false,
    book_first: false,
    receipt_mode: 2,
    book_mode: 1,
};

// The RNG and kernel handles need no extra crate or enabled Cargo feature.
#[link(name = "advapi32")]
unsafe extern "system" {
    #[link_name = "SystemFunction036"]
    fn system_random(buffer: *mut u8, size: u32) -> u8;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "QueryDosDeviceW"]
    fn query_device(name: *const u16, buffer: *mut u16, cap: u32) -> u32;
    #[link_name = "GetDriveTypeW"]
    fn drive_type(root: *const u16) -> u32;
    #[link_name = "GetVolumeInformationByHandleW"]
    fn volume_info(
        h: RawHandle,
        name: *mut u16,
        name_size: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        fs_name: *mut u16,
        fs_size: u32,
    ) -> i32;
    #[link_name = "GetFinalPathNameByHandleW"]
    fn final_path(h: RawHandle, buffer: *mut u16, cap: u32, flags: u32) -> u32;
    #[link_name = "CreateMutexW"]
    fn create_mutex(attrs: *const c_void, initial_owner: i32, name: *const u16) -> RawHandle;
    #[link_name = "OpenMutexW"]
    fn open_mutex(access: u32, inherit: i32, name: *const u16) -> RawHandle;
    #[link_name = "WaitForSingleObject"]
    fn wait_for_object(h: RawHandle, millis: u32) -> u32;
    #[link_name = "ReleaseMutex"]
    fn release_mutex(h: RawHandle) -> i32;
    #[link_name = "SetFileInformationByHandle"]
    fn set_file_info(h: RawHandle, class: i32, info: *const c_void, size: u32) -> i32;
    #[link_name = "MoveFileExW"]
    fn move_file(from: *const u16, to: *const u16, flags: u32) -> i32;
}

fn check(ok: bool, message: &'static str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(message))
    }
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

fn dos(path: &Path) -> io::Result<PathBuf> {
    let mut parts = path.components();
    check(
        matches!(parts.next(), Some(Component::Prefix(p)) if matches!(
            p.kind(), Prefix::Disk(b'F' | b'f') | Prefix::VerbatimDisk(b'F' | b'f')
        )) && parts.next() == Some(Component::RootDir),
        "expected absolute F: path",
    )?;
    let mut clean = PathBuf::from(r"F:\");
    for component in parts {
        let Component::Normal(name) = component else {
            return Err(io::Error::other("non-normal path component"));
        };
        let units: Vec<_> = name.encode_wide().collect();
        check(
            !matches!(units.last().copied(), None | Some(32 | 46))
                && !units
                    .iter()
                    .any(|&u| u < 32 || [34, 42, 47, 58, 60, 62, 63, 92, 124].contains(&u)),
            "unsafe path component",
        )?;
        clean.push(name);
    }
    Ok(clean)
}

fn env_path(name: &str) -> io::Result<PathBuf> {
    let value = env::var_os(name).ok_or_else(|| io::Error::other("missing build environment"))?;
    dos(Path::new(&value))
}

fn check_temp(expected: &Path) -> io::Result<()> {
    for name in TEMP_ENV {
        check(
            env_path(name)? == expected,
            "TMP, TEMP and TMPDIR must match the test scope",
        )?;
    }
    Ok(())
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn device_is_local() -> io::Result<()> {
    let (drive, root) = (wide(OsStr::new("F:")), wide(OsStr::new(r"F:\")));
    let mut buf = [0; 256];
    // SAFETY: NUL-terminated inputs and a bounded, writable buffer.
    let count = unsafe { query_device(drive.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    let name = String::from_utf16_lossy(buf.split(|&u| u == 0).next().unwrap_or_default());
    check(
        count != 0
            && name
                .strip_prefix(r"\Device\HarddiskVolume")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            && unsafe { drive_type(root.as_ptr()) } == 3,
        "F: must be a local fixed volume",
    )
}

fn info(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns this handle and the output is valid for this query.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(|_| io::Error::last_os_error())?;
    Ok(info)
}

fn final_name(file: &File) -> io::Result<PathBuf> {
    let mut buf = [0; 1024];
    // SAFETY: writable buffer; 1 requests a normalized volume-GUID path.
    let n =
        unsafe { final_path(file.as_raw_handle(), buf.as_mut_ptr(), buf.len() as u32, 1) } as usize;
    check(
        n > 0 && n < buf.len(),
        "cannot resolve handle on the local volume",
    )?;
    Ok(PathBuf::from(OsString::from_wide(&buf[..n])))
}

fn dir_info(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let info = info(file)?;
    check(
        info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT).0
            == FILE_ATTRIBUTE_DIRECTORY.0,
        "not a plain directory",
    )?;
    Ok(info)
}

fn plain_file(file: &File, expected: &Path) -> io::Result<()> {
    let info = info(file)?;
    check(
        info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT).0 == 0
            && info.nNumberOfLinks == 1
            && final_name(file)? == expected,
        "not a single-link regular file at the expected path",
    )
}

fn open_dir(path: &Path) -> io::Result<File> {
    // No delete share: hold the whole checked chain against rename/removal.
    OpenOptions::new()
        .access_mode((FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES).0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS).0)
        .open(path)
}

struct Pinned {
    physical: PathBuf,
    chain: Vec<File>,
}

impl Pinned {
    fn open(path: &Path) -> io::Result<Self> {
        let path = dos(path)?;
        device_is_local()?;
        let root = open_dir(Path::new(r"\\?\F:\"))?;
        dir_info(&root)?;
        let mut fs_name = [0; 16];
        // SAFETY: root is pinned; only the filesystem-name output is requested.
        let ok = unsafe {
            volume_info(
                root.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };
        check(
            ok != 0 && fs_name[..5] == [78, 84, 70, 83, 0],
            "expected NTFS",
        )?;
        let mut physical = final_name(&root)?;
        check(
            physical
                .to_str()
                .is_some_and(|p| p.starts_with(r"\\?\Volume{")),
            "expected local volume root",
        )?;
        let mut chain = vec![root];
        for part in path.components().skip(2) {
            physical.push(part.as_os_str());
            let dir = open_dir(&physical)?;
            dir_info(&dir)?;
            check(
                final_name(&dir)? == physical,
                "directory resolved elsewhere",
            )?;
            chain.push(dir);
        }
        Ok(Self { physical, chain })
    }

    fn recheck(&self) -> io::Result<()> {
        for dir in &self.chain {
            dir_info(dir)?;
        }
        Ok(())
    }

    fn identity(&self) -> io::Result<(u32, u32, u32)> {
        let i = dir_info(self.chain.last().expect("pinned root"))?;
        Ok((i.dwVolumeSerialNumber, i.nFileIndexHigh, i.nFileIndexLow))
    }
}

fn existing(path: &Path) -> io::Result<Option<File>> {
    let file = match OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS).0)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.raw_os_error() == Some(2) => return Ok(None), // ERROR_FILE_NOT_FOUND only
        Err(e) => return Err(e),
    };
    plain_file(&file, path)?;
    Ok(Some(file))
}

struct Build {
    dir: PathBuf,
    out: PathBuf,
    exe: PathBuf,
    _pins: Pinned,
    _image: File,
}

impl Build {
    fn verify() -> io::Result<Self> {
        let manifest = dos(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let target = manifest
            .parent()
            .ok_or_else(|| io::Error::other("missing project root"))?
            .join("target");
        let out = env_path("CARGO_TARGET_DIR")?;
        let dir = out
            .parent()
            .ok_or_else(|| io::Error::other("missing build folder"))?
            .to_path_buf();
        check(
            out.file_name() == Some(OsStr::new("out"))
                && dir.parent() == Some(target.as_path())
                && dir
                    .file_name()
                    .and_then(OsStr::to_str)
                    .and_then(|s| s.strip_prefix("rust-"))
                    .is_some_and(|s| hex(s, 12)),
            "expected rust/build.py target/rust-<12hex>/out",
        )?;
        let exe = dos(&env::current_exe()?)?;
        let hash = exe
            .file_name()
            .and_then(OsStr::to_str)
            .and_then(|s| s.strip_prefix("optima_desktop-"))
            .and_then(|s| s.strip_suffix(".exe"))
            .filter(|s| hex(s, 16))
            .ok_or_else(|| io::Error::other("expected a hashed library test harness"))?;
        let deps = out
            .join("release/build/optima-desktop")
            .join(hash)
            .join("out");
        check(
            exe.parent() == Some(deps.as_path()),
            "wrong library test harness directory",
        )?;
        let pins = Pinned::open(&deps)?;
        let image = existing(&pins.physical.join(exe.file_name().expect("validated exe")))?
            .ok_or_else(|| io::Error::other("test harness missing"))?;
        Ok(Self {
            dir,
            out,
            exe,
            _pins: pins,
            _image: image,
        })
    }

    fn spawn(&self, session: &Path, token: &str, mode: &str) -> Output {
        let mut cmd = Command::new(&self.exe);
        cmd.args(["--exact", TEST, "--test-threads=1", "--nocapture"])
            .current_dir(session)
            .env(MODE_ENV, mode)
            .env(TOKEN_ENV, token)
            .env("CARGO_TARGET_DIR", &self.out);
        for key in TEMP_ENV.into_iter().chain([
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "XDG_CACHE_HOME",
        ]) {
            cmd.env(key, session);
        }
        cmd.output().expect("spawn the same test harness")
    }
}

fn random_token() -> io::Result<String> {
    let mut bytes = [0; 16];
    // SAFETY: the OS writes at most bytes.len() bytes to this stack buffer.
    check(
        unsafe { system_random(bytes.as_mut_ptr(), bytes.len() as u32) } != 0,
        "OS RNG failed",
    )?;
    let mut result = String::with_capacity(32);
    for byte in bytes {
        write!(result, "{byte:02x}").expect("writing into String");
    }
    Ok(result)
}

fn mutex_name(dir: &Pinned, token: &str) -> io::Result<Vec<u16>> {
    let (volume, hi, lo) = dir.identity()?;
    Ok(wide(OsStr::new(&format!(
        r"Local\Optima.OP03.{volume:08x}{hi:08x}{lo:08x}.{token}"
    ))))
}

struct Lease(OwnedHandle);
impl Lease {
    fn acquire(name: &[u16]) -> io::Result<Self> {
        // SAFETY: name is NUL terminated; no inheritable security attributes.
        unsafe {
            windows::Win32::Foundation::SetLastError(windows::Win32::Foundation::WIN32_ERROR(0))
        };
        let raw = unsafe { create_mutex(null(), 1, name.as_ptr()) };
        let err = io::Error::last_os_error();
        if raw.is_null() {
            return Err(err);
        }
        // SAFETY: a successful CreateMutexW returns a newly owned reference.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        check(
            err.raw_os_error() != Some(183),
            "session mutex already exists",
        )?;
        Ok(Self(handle))
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        // SAFETY: this lease was acquired and is dropped on the parent test thread.
        unsafe { release_mutex(self.0.as_raw_handle()) };
    }
}

fn require_live_parent(name: &[u16]) -> io::Result<()> {
    // SAFETY: the name is NUL terminated; SYNCHRONIZE | MUTEX_MODIFY_STATE.
    let raw = unsafe { open_mutex(0x0010_0001, 0, name.as_ptr()) };
    check(!raw.is_null(), "no live OP03 parent lease")?;
    // SAFETY: OpenMutexW returned an owned reference; the wait is nonblocking.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    let status = unsafe { wait_for_object(handle.as_raw_handle(), 0) };
    if matches!(status, 0 | 0x80) {
        // Acquired an unowned/abandoned mutex: refuse it.
        unsafe { release_mutex(handle.as_raw_handle()) };
    }
    check(status == 0x102, "no live OP03 parent lease") // WAIT_TIMEOUT: parent still owns it.
}

enum Authority {
    Parent { _lease: Lease },
    Child(Vec<u16>),
}

struct Profile {
    dir: Pinned,
    session: PathBuf,
    authority: Authority,
}

impl Profile {
    fn ready(&self) -> io::Result<()> {
        self.dir.recheck()?;
        if let Authority::Child(name) = &self.authority {
            require_live_parent(name)?;
            check(
                dos(&env::current_dir()?)? == self.session,
                "wrong OP03 child working directory",
            )?;
        }
        Ok(())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.physical.join(name)
    }

    fn load(&self) -> io::Result<Settings> {
        self.ready()?;
        match existing(&self.path(RECORD))? {
            None => Ok(Settings::default()),
            Some(file) => decode_file(&file),
        }
    }

    fn commit(&self, settings: Settings) -> CommitResult {
        let data = settings.encode().ok_or(CommitError::InvalidSettings)?;
        self.ready().map_err(|_| CommitError::Unsafe)?;
        let record = self.path(RECORD);
        let staging = self.path(STAGING);
        let before = existing(&record).map_err(|_| CommitError::InvalidExisting)?;
        if let Some(file) = &before {
            decode_file(file).map_err(|_| CommitError::InvalidExisting)?;
        }
        let mut tmp = Temp {
            file: create_new(&staging).map_err(|_| CommitError::CreateTemp)?,
            renamed: false,
        };
        plain_file(&tmp.file, &staging).map_err(|_| CommitError::Unsafe)?;
        tmp.file
            .write_all(&data)
            .and_then(|()| tmp.file.sync_all())
            .map_err(|_| CommitError::Stage)?;
        self.ready().map_err(|_| CommitError::Unsafe)?;
        plain_file(&tmp.file, &staging).map_err(|_| CommitError::Unsafe)?;
        let flags = if let Some(file) = &before {
            plain_file(file, &record).map_err(|_| CommitError::InvalidExisting)?;
            MOVEFILE_REPLACE_EXISTING.0
        } else {
            0 // A first write may not overwrite a competing creator.
        };
        let from = wide(staging.as_os_str());
        let to = wide(record.as_os_str());
        // Windows retains any independent reader's deny-delete lock. Only our
        // validation handle is released for the synchronous rename on one volume.
        drop(before);
        // SAFETY: same pinned parent; both UTF-16 paths outlive the call.
        if unsafe { move_file(from.as_ptr(), to.as_ptr(), flags) } == 0 {
            return Err(CommitError::Replace(
                io::Error::last_os_error().raw_os_error(),
            ));
        }
        tmp.renamed = true;
        Ok(())
    }
}

fn bytes(file: &File) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    file.take(17).read_to_end(&mut data)?;
    Ok(data)
}
fn decode_file(file: &File) -> io::Result<Settings> {
    Settings::decode(&bytes(file)?)
        .ok_or_else(|| io::Error::other("invalid or unknown OP03 record"))
}

fn create_new(path: &Path) -> io::Result<File> {
    // GENERIC_WRITE | DELETE | FILE_READ_ATTRIBUTES; no name reuse, even if a link exists.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .access_mode(0x4001_0080)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
}

struct Temp {
    file: File,
    renamed: bool,
}
impl Drop for Temp {
    fn drop(&mut self) {
        if !self.renamed {
            // SAFETY: FileDispositionInfo (4) takes a BOOL. Delete by the owned
            // handle, never by name, and never touch a CREATE_NEW collision.
            let delete = 1i32;
            unsafe { set_file_info(self.file.as_raw_handle(), 4, (&raw const delete).cast(), 4) };
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CommitError {
    InvalidSettings,
    Unsafe,
    InvalidExisting,
    CreateTemp,
    Stage,
    Replace(Option<i32>),
}
type CommitResult = Result<(), CommitError>;
type Writes = Rc<RefCell<Vec<(Settings, CommitResult)>>>;

fn send(h: HWND, message: u32, wp: usize, lp: isize) -> isize {
    assert!(alive(h));
    // SAFETY: synchronous, to one of this Desk's own controls or its root.
    unsafe { SendMessageW(h, message, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
}
fn enabled(root: HWND, id: i32) -> bool {
    let c = child(root, id);
    assert!(alive(c));
    // SAFETY: live child of our hidden test window.
    unsafe { IsWindowEnabled(c).as_bool() }
}
fn click(root: HWND, id: i32) {
    let c = child(root, id);
    assert!(
        shown(c) && enabled(root, id) && focus(c),
        "inactive control {id}"
    );
    send(c, BM_CLICK, 0, 0);
}
fn choose(root: HWND, id: i32, value: u8) {
    let c = child(root, id);
    assert!(shown(c) && enabled(root, id));
    assert_eq!(send(c, CB_SETCURSEL, value.into(), 0), isize::from(value));
    send(
        root,
        WM_COMMAND,
        (id as usize) | ((CBN_SELCHANGE as usize) << 16),
        c.0 as isize,
    );
}
fn mode(app: &Host, root: HWND, id: i32, value: u8) {
    let c = child(root, id);
    assert!(shown(c));
    app.menu_choice.set(Some(value));
    send(root, WM_CONTEXTMENU, c.0 as usize, -1);
    assert_eq!(
        app.menu_choice.get(),
        None,
        "context menu selection not consumed"
    );
}
fn start(profile: &Rc<Profile>, initial: Settings) -> (Rc<Host>, HWND, Writes) {
    let app = Host::new(true, initial).unwrap();
    assert!(app.activate(Role::Desk));
    let root = app.root(Role::Desk);
    assert!(alive(root) && !unsafe { IsWindowVisible(root) }.as_bool());
    for id in 201..=215 {
        assert!(alive(child(root, id)), "missing Desk control {id}");
    }
    let writes = Writes::default();
    let (sink, profile) = (Rc::clone(&writes), Rc::clone(profile));
    app.writer.replace(Some(Box::new(move |s| {
        let result = profile.commit(s);
        sink.borrow_mut().push((s, result));
        result.is_ok()
    })));
    assert_eq!(app.desk.saved(), initial);
    assert!(!enabled(root, 204), "initial Undo must not persist");
    (app, root, writes)
}
fn finish(app: &Host, root: HWND) {
    assert!(!unsafe { IsWindowVisible(root) }.as_bool());
    app.shutdown();
    assert!(!alive(root));
}
fn arrange(app: &Host, root: HWND, from: Settings, to: Settings) {
    click(root, 203);
    choose(root, 205, to.system);
    choose(root, 206, to.islands);
    if from.separate != to.separate {
        click(root, 207);
    }
    if from.captions != to.captions {
        click(root, 208);
    }
    if from.book_first != to.book_first {
        let receipt = child(root, 201);
        assert!(focus(receipt));
        app.control.set(true);
        // The receipt moves forward when first, backward when second.
        let key = match (to.islands % 2, from.book_first) {
            (0, false) => 0x27,
            (0, true) => 0x25,
            (1, false) => 0x28,
            _ => 0x26,
        };
        let msg = MSG {
            hwnd: receipt,
            message: WM_KEYDOWN,
            wParam: WPARAM(key),
            lParam: LPARAM(1),
            ..Default::default()
        };
        assert!(app.route(&msg));
        app.control.set(false);
    }
    mode(app, root, 201, to.receipt_mode);
    mode(app, root, 202, to.book_mode);
    editor_is(root, to);
}
fn editor_is(root: HWND, s: Settings) {
    for (id, value) in [(205, s.system), (206, s.islands)] {
        let c = child(root, id);
        assert!(shown(c));
        assert_eq!(send(c, CB_GETCURSEL, 0, 0), isize::from(value));
    }
    for (id, value) in [(207, s.separate), (208, s.captions)] {
        assert_eq!(
            send(child(root, id), BM_GETCHECK, 0, 0),
            isize::from(u8::from(value))
        );
    }
    appearance_is(root, s);
}
fn appearance_is(root: HWND, s: Settings) {
    let (r, b) = (
        child_box(root, child(root, 201)),
        child_box(root, child(root, 202)),
    );
    let (first, last) = if s.book_first { (b, r) } else { (r, b) };
    assert!(if s.islands % 2 == 0 {
        first.right <= last.left
    } else {
        first.bottom <= last.top
    });
    assert_eq!(shown(child(root, 214)), s.captions);
    assert_eq!(shown(child(root, 215)), s.captions && s.separate);
}

fn assert_bytes(profile: &Profile, name: &str, expected: &[u8]) {
    let file = existing(&profile.path(name))
        .unwrap()
        .expect("expected file");
    assert_eq!(bytes(&file).unwrap(), expected);
}
fn assert_absent(profile: &Profile, name: &str) {
    assert!(
        matches!(fs::symlink_metadata(profile.path(name)), Err(e) if e.raw_os_error() == Some(2)),
        "unexpected entry: {name}"
    );
}
fn seed(profile: &Profile, name: &str, data: &[u8]) {
    let path = profile.path(name);
    let mut file = create_new(&path).unwrap();
    plain_file(&file, &path).unwrap();
    file.write_all(data).unwrap();
    file.sync_all().unwrap();
}
fn assert_replace_failed(writes: &Writes, count: usize, candidate: Settings) {
    let writes = writes.borrow();
    assert_eq!(writes.len(), count);
    assert!(
        matches!(writes[count - 1], (s, Err(CommitError::Replace(Some(5 | 32)))) if s == candidate),
        "expected the OS to refuse MoveFileExW, got {:?}",
        writes[count - 1]
    );
}

fn opened_child(build: &Build, token: &str) -> io::Result<Profile> {
    check(hex(token, 32), "invalid session token")?;
    let session = build.dir.join(format!("op03-{token}"));
    check_temp(&session)?;
    check(
        dos(&env::current_dir()?)? == session,
        "wrong OP03 child working directory",
    )?;
    let dir = Pinned::open(&session)?;
    let name = mutex_name(&dir, token)?;
    require_live_parent(&name)?;
    Ok(Profile {
        dir,
        session,
        authority: Authority::Child(name),
    })
}

fn child_run(child_mode: &str) {
    let (expected, fixture) = match child_mode {
        "read-a" => (A, A_BYTES),
        "read-b" => (B, B_BYTES),
        _ => panic!("unknown OP03 child mode"),
    };
    let token = env::var(TOKEN_ENV).expect("missing OP03 session token");
    let build = Build::verify().expect("invalid OP03 child build");
    let profile = Rc::new(opened_child(&build, &token).expect("OP03 child authorization"));
    let initial = profile.load().expect("restore OP03 in the new process");
    assert_eq!(initial, expected);
    assert_bytes(&profile, RECORD, fixture);
    let (app, root, writes) = start(&profile, initial);
    click(root, 203);
    editor_is(root, expected);
    // Selecting the already-restored modes and applying must be a true no-op.
    mode(&app, root, 201, expected.receipt_mode);
    mode(&app, root, 202, expected.book_mode);
    click(root, 209);
    assert!(!shown(child(root, 210)) && !enabled(root, 204));
    assert!(writes.borrow().is_empty());
    assert_eq!(app.desk.saved(), expected);
    finish(&app, root);
    assert_bytes(&profile, RECORD, fixture);
    assert_absent(&profile, STAGING);
    println!("\nOP03 completed {child_mode}");
}

fn restart(build: &Build, profile: &Profile, token: &str, mode: &str) {
    let output = build.spawn(&profile.session, token, mode);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let receipt = format!("OP03 completed {mode}");
    assert!(
        output.status.success() && stdout.lines().any(|s| s == receipt.as_str()),
        "{mode}: {}\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn snapshots(build: &Build, token: &str, profile: &Rc<Profile>) {
    let initial = profile.load().unwrap();
    assert_eq!(initial, Settings::default());
    assert_absent(profile, RECORD);
    assert_absent(profile, STAGING);
    let (app, root, writes) = start(profile, initial);
    arrange(&app, root, initial, A);
    assert!(writes.borrow().is_empty());
    assert_absent(profile, RECORD);
    click(root, 209);
    assert_eq!(app.desk.saved(), A);
    assert_eq!(writes.borrow().as_slice(), &[(A, Ok(()))]);
    assert_bytes(profile, RECORD, A_BYTES);
    assert_absent(profile, STAGING);
    restart(build, profile, token, "read-a");

    arrange(&app, root, A, B);
    assert_eq!(writes.borrow().len(), 1);
    let lock = existing(&profile.path(RECORD)).unwrap().unwrap();
    click(root, 209);
    assert_replace_failed(&writes, 2, B);
    assert!(shown(child(root, 210)) && enabled(root, 209) && !enabled(root, 204));
    assert_eq!(app.desk.saved(), A);
    assert!(get_text(child(root, 213)).contains("Не удалось применить"));
    editor_is(root, B);
    assert_bytes(profile, RECORD, A_BYTES);
    assert_absent(profile, STAGING);
    drop(lock);
    click(root, 209); // Retry the same draft, with no new edits.
    assert_eq!(writes.borrow().len(), 3);
    assert_eq!(writes.borrow()[2], (B, Ok(())));
    assert_eq!(app.desk.saved(), B);
    assert!(!shown(child(root, 210)) && enabled(root, 204));
    assert_bytes(profile, RECORD, B_BYTES);
    assert_absent(profile, STAGING);
    restart(build, profile, token, "read-b");

    let lock = existing(&profile.path(RECORD)).unwrap().unwrap();
    click(root, 204);
    assert_replace_failed(&writes, 4, A);
    assert_eq!(app.desk.saved(), B);
    assert!(enabled(root, 204));
    assert!(get_text(child(root, 213)).contains("Не удалось отменить"));
    appearance_is(root, B);
    assert_bytes(profile, RECORD, B_BYTES);
    assert_absent(profile, STAGING);
    drop(lock);
    click(root, 204);
    assert_eq!(writes.borrow().len(), 5);
    assert_eq!(writes.borrow()[4], (A, Ok(())));
    assert_eq!(app.desk.saved(), A);
    assert!(!enabled(root, 204));
    assert_bytes(profile, RECORD, A_BYTES);
    assert_absent(profile, STAGING);
    finish(&app, root);
    assert_eq!(writes.borrow().len(), 5);
}

fn blocked_records(profile: &Rc<Profile>) {
    const ALIAS: &str = "islands.link-test";
    let record = profile.path(RECORD);
    let alias = profile.path(ALIAS);
    fs::hard_link(&record, &alias).unwrap();
    assert!(profile.load().is_err());
    assert_eq!(profile.commit(B), Err(CommitError::InvalidExisting));
    assert_absent(profile, STAGING);
    fs::remove_file(alias).unwrap();
    assert_bytes(profile, RECORD, A_BYTES);

    seed(profile, STAGING, b"occupied");
    assert_eq!(profile.commit(B), Err(CommitError::CreateTemp));
    assert_bytes(profile, STAGING, b"occupied");
    assert_bytes(profile, RECORD, A_BYTES);
    fs::remove_file(profile.path(STAGING)).unwrap();
    fs::remove_file(&record).unwrap();

    let mut damaged = *A_BYTES;
    damaged[15] ^= 1;
    for fixture in [FUTURE.as_slice(), damaged.as_slice(), &A_BYTES[..1]] {
        seed(profile, RECORD, fixture);
        let loaded = profile.load();
        assert!(loaded.is_err());
        let initial = loaded.unwrap_or_default();
        let (app, root, writes) = start(profile, initial);
        click(root, 203);
        editor_is(root, initial);
        choose(root, 205, 0);
        click(root, 209);
        assert_eq!(
            writes.borrow().as_slice(),
            &[(
                Settings {
                    system: 0,
                    ..initial
                },
                Err(CommitError::InvalidExisting)
            )]
        );
        assert_eq!(app.desk.saved(), Settings::default());
        assert!(shown(child(root, 210)) && !enabled(root, 204));
        assert_absent(profile, STAGING);
        assert_bytes(profile, RECORD, fixture);
        finish(&app, root);
        assert_eq!(writes.borrow().len(), 1);
        fs::remove_file(&record).unwrap();
    }
}

#[test]
fn op03_file_compatibility() {
    if let Some(mode) = env::var_os(MODE_ENV) {
        child_run(mode.to_str().expect("OP03 mode must be ASCII"));
        return;
    }
    assert!(
        env::var_os(TOKEN_ENV).is_none(),
        "OP03 token without child mode"
    );
    let build = Build::verify().expect("run via rust/build.py --mode test on F:");
    check_temp(&build.dir).expect("unsafe builder temporary directory");
    let token = random_token().unwrap();
    let leaf = format!("op03-{token}");
    let session = build.dir.join(&leaf);
    let base = Pinned::open(&build.dir).unwrap();
    let physical = base.physical.join(leaf);
    fs::create_dir(&physical).expect("exclusively create the private OP03 test directory");
    let dir = Pinned::open(&session).unwrap();
    assert_eq!(dir.physical, physical);
    let lease = Lease::acquire(&mutex_name(&dir, &token).unwrap()).unwrap();
    let profile = Rc::new(Profile {
        dir,
        session: session.clone(),
        authority: Authority::Parent { _lease: lease },
    });
    snapshots(&build, &token, &profile);
    blocked_records(&profile);
    assert_absent(&profile, RECORD);
    assert_absent(&profile, STAGING);
    drop(profile);
    let denied = build.spawn(&session, &token, "read-a");
    let transcript = format!(
        "{}\n{}",
        String::from_utf8_lossy(&denied.stdout),
        String::from_utf8_lossy(&denied.stderr)
    );
    assert!(
        !denied.status.success()
            && transcript.contains("no live OP03 parent lease")
            && !transcript.contains("OP03 completed"),
        "stale session was not rejected by the lease gate: {transcript}"
    );
    // No recursive cleanup or deletion of contents we did not create.
    fs::remove_dir(physical).expect("empty private OP03 directory");
}
