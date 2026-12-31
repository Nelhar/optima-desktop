use windows::{
    Win32::UI::Shell::{
        FOLDERID_ComputerFolder, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_NetworkFolder,
    },
    core::GUID,
};

use windows::{
    Win32::{
        Foundation::HWND,
        UI::{
            Shell::{
                Common::ITEMIDLIST, SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST, SEE_MASK_NOASYNC,
                SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::w,
};

use windows::{
    Win32::{
        Foundation::{
            E_ACCESSDENIED, E_INVALIDARG, ERROR_ACCESS_DISABLED_BY_POLICY,
            ERROR_ELEVATION_REQUIRED, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_NOT_FOUND,
            ERROR_PATH_NOT_FOUND, HANDLE, RPC_E_CHANGED_MODE,
        },
        UI::Shell::KF_FLAG_DEFAULT,
    },
    core::HRESULT,
};

#[cfg(not(test))]
use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, GetLastError, SetLastError},
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
            CoUninitialize,
        },
        UI::Shell::{SE_ERR_ACCESSDENIED, SE_ERR_FNF, SE_ERR_NOASSOC, SE_ERR_PNF},
    },
    core::BOOL,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Place {
    Computer,
    Downloads,
    Documents,
    Network,
}

impl Place {
    pub(super) const ALL: [Self; 4] = [
        Self::Computer,
        Self::Downloads,
        Self::Documents,
        Self::Network,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Computer => "Этот компьютер",
            Self::Downloads => "Загрузки",
            Self::Documents => "Документы",
            Self::Network => "Сеть",
        }
    }

    fn id(self) -> GUID {
        match self {
            Self::Computer => FOLDERID_ComputerFolder,
            Self::Downloads => FOLDERID_Downloads,
            Self::Documents => FOLDERID_Documents,
            Self::Network => FOLDERID_NetworkFolder,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Outcome {
    Cancelled,
    Accepted,
    Denied,
    Unavailable,
    Unconfirmed,
}

#[cfg(not(test))]
#[link(name = "shell32")]
unsafe extern "system" {
    // Keep ownership of any PIDL returned on failure; the Result binding discards it.
    #[link_name = "SHGetKnownFolderIDList"]
    fn sh_get_known_folder_id_list(
        id: *const GUID,
        flags: u32,
        token: HANDLE,
        pidl: *mut *mut ITEMIDLIST,
    ) -> HRESULT;

    // Read the Win32 error directly, before any error conversion or cleanup.
    #[link_name = "ShellExecuteExW"]
    fn shell_execute_ex(info: *mut SHELLEXECUTEINFOW) -> BOOL;
}

#[cfg(not(test))]
struct Sta;

#[cfg(not(test))]
impl Drop for Sta {
    fn drop(&mut self) {
        // SAFETY: this guard balances one successful CoInitializeEx on this thread.
        unsafe { CoUninitialize() };
    }
}

#[cfg(not(test))]
struct Pidl(*mut ITEMIDLIST);

#[cfg(not(test))]
impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: the PIDL output is either null or uniquely owned task memory from the Shell.
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

fn failure(code: HRESULT) -> Outcome {
    const POLICY: HRESULT = HRESULT::from_win32(ERROR_ACCESS_DISABLED_BY_POLICY.0);
    const ELEVATION: HRESULT = HRESULT::from_win32(ERROR_ELEVATION_REQUIRED.0);
    const FILE: HRESULT = HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0);
    const PATH: HRESULT = HRESULT::from_win32(ERROR_PATH_NOT_FOUND.0);
    const NOT_FOUND: HRESULT = HRESULT::from_win32(ERROR_NOT_FOUND.0);
    const ASSOCIATION: HRESULT = HRESULT::from_win32(ERROR_NO_ASSOCIATION.0);

    match code {
        E_ACCESSDENIED | POLICY | ELEVATION => Outcome::Denied,
        RPC_E_CHANGED_MODE | E_INVALIDARG | FILE | PATH | NOT_FOUND | ASSOCIATION => {
            Outcome::Unavailable
        }
        _ => Outcome::Unconfirmed,
    }
}

#[cfg(not(test))]
pub(super) fn open(owner: HWND, place: Place, valid: impl Fn() -> bool) -> Outcome {
    // SAFETY: no reserved pointer; this initializes COM only on the current UI thread.
    let status = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    if status.is_err() {
        return failure(status);
    }
    // Both S_OK and S_FALSE need a matching CoUninitialize, after the PIDL is freed.
    let _sta = Sta;

    let mut pidl = Pidl(std::ptr::null_mut());
    handoff(
        owner,
        place,
        &mut pidl.0,
        valid,
        |id, flags, token, out| {
            // SAFETY: id and the writable output live through the synchronous call.
            unsafe { sh_get_known_folder_id_list(id, flags, token, out) }
        },
        |info| {
            // SAFETY: the absolute PIDL remains owned here through the synchronous handoff.
            unsafe { execute(info) }
        },
    )
}

fn handoff(
    owner: HWND,
    place: Place,
    out: &mut *mut ITEMIDLIST,
    valid: impl Fn() -> bool,
    lookup: impl FnOnce(&GUID, u32, HANDLE, &mut *mut ITEMIDLIST) -> HRESULT,
    submit: impl FnOnce(&mut SHELLEXECUTEINFOW) -> Outcome,
) -> Outcome {
    // Both paths use the same GUID, no creation flags, and the current user's token.
    let status = lookup(
        &place.id(),
        KF_FLAG_DEFAULT.0 as u32,
        HANDLE::default(),
        out,
    );
    let pidl = *out;
    if status.is_err() || pidl.is_null() {
        return if valid() {
            failure(status)
        } else {
            Outcome::Cancelled
        };
    }
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_IDLIST | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        hwnd: owner,
        lpVerb: w!("open"),
        nShow: SW_SHOWNORMAL.0,
        lpIDList: pidl.cast(),
        ..Default::default()
    };

    // Resolving the PIDL can re-enter the host. The caller must not hold any host-state borrow.
    if !valid() {
        return Outcome::Cancelled;
    }
    submit(&mut info)
}

#[cfg(test)]
pub(super) fn probe(
    owner: HWND,
    place: Place,
    valid: impl Fn() -> bool,
    prepare: impl FnOnce() -> HRESULT,
    record: impl FnOnce(GUID) -> Outcome,
) -> Outcome {
    // Opaque token only. Nothing here resolves a folder or calls the Shell.
    let mut token = ITEMIDLIST::default();
    let ptr = &raw mut token;
    let resolved = std::cell::Cell::new(None);
    let mut output = std::ptr::null_mut();
    handoff(
        owner,
        place,
        &mut output,
        valid,
        |id, flags, user, out| {
            if flags != 0 || !user.0.is_null() {
                return E_INVALIDARG;
            }
            resolved.set(Some(*id));
            *out = ptr;
            prepare()
        },
        |info| {
            // A malformed request must not reach the recorder. Assert outside WndProc.
            if info.hwnd != owner || info.lpIDList != ptr.cast()
            || info.fMask != (SEE_MASK_IDLIST | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC)
            || !info.lpFile.is_null() || !info.lpParameters.is_null() || !info.lpDirectory.is_null()
            || info.lpVerb.is_null()
            // SAFETY: handoff supplies a static nul-terminated literal.
            || !unsafe { info.lpVerb.as_wide() }.iter().copied().eq("open".encode_utf16())
            {
                return Outcome::Unavailable;
            }
            resolved.take().map_or(Outcome::Unavailable, record)
        },
    )
}

#[cfg(not(test))]
unsafe fn execute(info: &mut SHELLEXECUTEINFOW) -> Outcome {
    // SAFETY: caller supplies a writable structure, static verb and live absolute PIDL.
    let error = unsafe {
        SetLastError(ERROR_SUCCESS);
        if shell_execute_ex(info).as_bool() {
            // Shell accepted the request; this does not prove that a window appeared.
            return Outcome::Accepted;
        }
        GetLastError()
    };
    if error != ERROR_SUCCESS {
        return failure(HRESULT::from_win32(error.0));
    }

    // hInstApp is a legacy status value, not a handle to dereference or close.
    match u32::try_from(info.hInstApp.0 as usize) {
        Ok(SE_ERR_ACCESSDENIED) => Outcome::Denied,
        Ok(SE_ERR_FNF | SE_ERR_PNF | SE_ERR_NOASSOC) => Outcome::Unavailable,
        _ => Outcome::Unconfirmed,
    }
}
