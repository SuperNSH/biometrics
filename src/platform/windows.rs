use std::{
    mem::size_of_val,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    },
    Win32::{
        Devices::BiometricFramework::{
            WINBIO_IDENTITY, WINBIO_IDENTITY_0, WINBIO_IDENTITY_0_0, WINBIO_POOL_SYSTEM,
            WinBioCancel, WinBioCloseSession, WinBioGetEnrolledFactors, WinBioOpenSession,
            WinBioVerify,
        },
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM},
        Security::{GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::{
            Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcessToken},
            WinRT::{
                IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
            },
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                EnumWindows, GW_OWNER, GetDesktopWindow, GetForegroundWindow, GetWindow,
                GetWindowThreadProcessId, IsWindowVisible, SW_SHOWNORMAL,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, factory, w},
};
use windows_future::{AsyncStatus, IAsyncOperation};

use super::{
    codes,
    prompt::{POLL, PROMPT_LIMIT, Prompts, Ticket, off_engine},
};
use crate::{
    backend::{Backend, BackendFuture, PromptDone},
    error::{BiometricsError, ErrorKind},
    options::{AuthOptions, BiometricType},
};

#[derive(Default)]
pub(crate) struct NativeBackend {
    prompts: Prompts,
}

const FACIAL_FEATURES: u32 = 0x02;
const FINGERPRINT: u32 = 0x08;
const IRIS: u32 = 0x10;
const ID_TYPE_SID: u32 = 3;
const SUBTYPE_ANY: u8 = 0xFF;
const BAD_CAPTURE: u32 = 0x8009_8008;
const VERIFY_LIMIT: Duration = Duration::from_secs(120);
const CHECK_LIMIT: Duration = Duration::from_secs(10);
const CHECK_POLL: Duration = Duration::from_millis(10);

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn new_multithreaded() -> Self {
        // SAFETY: Ok covers S_OK and S_FALSE, meaning this thread must call RoUninitialize; Err (such as RPC_E_CHANGED_MODE) means another caller owns COM.
        Self {
            should_uninit: unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: paired with the RoInitialize that set `should_uninit`.
            unsafe { RoUninitialize() };
        }
    }
}

fn windows_error(error: windows::core::Error) -> BiometricsError {
    BiometricsError::new(ErrorKind::Backend).with_status(i64::from(error.code().0))
}

fn availability() -> Result<UserConsentVerifierAvailability, BiometricsError> {
    let _com = ComGuard::new_multithreaded();
    let operation = UserConsentVerifier::CheckAvailabilityAsync().map_err(windows_error)?;
    let deadline = Instant::now() + CHECK_LIMIT;
    while operation.Status().map_err(windows_error)? == AsyncStatus::Started {
        if Instant::now() >= deadline {
            let _ = operation.Cancel();
            return Err(BiometricsError::new(ErrorKind::Timeout));
        }
        thread::sleep(CHECK_POLL);
    }
    operation.GetResults().map_err(windows_error)
}

fn ready() -> Result<bool, BiometricsError> {
    Ok(availability()? == UserConsentVerifierAvailability::Available)
}

fn current_user() -> Option<WINBIO_IDENTITY> {
    let mut token = HANDLE::default();
    // SAFETY: the process handle is the current one and `token` is a valid place for the result.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let mut buffer = [0_u64; 32];
    let mut length = 0;
    // SAFETY: the buffer is writable for the size given, and aligned for TOKEN_USER.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    };
    // SAFETY: the token was opened above and is closed once.
    let _ = unsafe { CloseHandle(token) };
    read.ok()?;
    // SAFETY: a successful TokenUser query wrote a TOKEN_USER at the start of the buffer.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    // SAFETY: the SID points into the buffer, which is still alive.
    let size = unsafe { GetLengthSid(sid) };
    let mut data = [0_u8; 68];
    if size as usize > data.len() {
        return None;
    }
    // SAFETY: the SID is `size` bytes long, and `data` holds at least that many.
    unsafe { ptr::copy_nonoverlapping(sid.0.cast::<u8>(), data.as_mut_ptr(), size as usize) };
    Some(WINBIO_IDENTITY {
        Type: ID_TYPE_SID,
        Value: WINBIO_IDENTITY_0 {
            AccountSid: WINBIO_IDENTITY_0_0 {
                Size: size,
                Data: data,
            },
        },
    })
}

fn enrolled_factors() -> u32 {
    let Some(user) = current_user() else {
        return 0;
    };
    // SAFETY: `user` is a SID identity built above. why: the call fails without the biometric service, which means nothing is enrolled.
    unsafe { WinBioGetEnrolledFactors(&user) }.unwrap_or(0)
}

fn biometric_types() -> Result<Vec<BiometricType>, BiometricsError> {
    if !ready()? {
        return Ok(Vec::new());
    }
    let factors = enrolled_factors();
    let mut types: Vec<_> = [
        (FINGERPRINT, BiometricType::Fingerprint),
        (FACIAL_FEATURES, BiometricType::Face),
        (IRIS, BiometricType::Iris),
    ]
    .into_iter()
    .filter(|(factor, _)| factors & factor != 0)
    .map(|(_, kind)| kind)
    .collect();
    if !types.is_empty() {
        types.push(BiometricType::Strong);
    }
    Ok(types)
}

struct Window {
    process: u32,
    found: Option<HWND>,
}

unsafe extern "system" fn own_window(window: HWND, state: LPARAM) -> BOOL {
    // SAFETY: `state` is the `Window` that `app_window` lends for the length of EnumWindows.
    let state = unsafe { &mut *(state.0 as *mut Window) };
    let mut process = 0;
    // SAFETY: the handle comes from the enumeration.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    // SAFETY: as above.
    let shown = unsafe { IsWindowVisible(window) }.as_bool();
    // SAFETY: as above.
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok();
    if process == state.process && shown && !owned {
        state.found = Some(window);
        return false.into();
    }
    true.into()
}

fn app_window() -> HWND {
    // SAFETY: takes no arguments.
    let process = unsafe { GetCurrentProcessId() };
    let mut state = Window {
        process,
        found: None,
    };
    // SAFETY: the callback only uses `state` while this call runs. why: stopping the enumeration early is reported as an error.
    let _ = unsafe { EnumWindows(Some(own_window), LPARAM(&raw mut state as isize)) };
    state.found.unwrap_or_else(|| {
        // SAFETY: take no arguments.
        let front = unsafe { GetForegroundWindow() };
        if front.is_invalid() {
            unsafe { GetDesktopWindow() }
        } else {
            front
        }
    })
}

fn hello(ticket: &Ticket, reason: &str) -> Result<bool, BiometricsError> {
    let _com = ComGuard::new_multithreaded();
    match availability()? {
        UserConsentVerifierAvailability::Available => {}
        UserConsentVerifierAvailability::NotConfiguredForUser => {
            return Err(BiometricsError::new(ErrorKind::NotEnrolled));
        }
        _ => return Err(BiometricsError::new(ErrorKind::NotAvailable)),
    }
    let interop =
        factory::<UserConsentVerifier, IUserConsentVerifierInterop>().map_err(windows_error)?;
    // SAFETY: the window handle is a live window or the desktop, and the message outlives the call.
    let operation: IAsyncOperation<UserConsentVerificationResult> =
        unsafe { interop.RequestVerificationForWindowAsync(app_window(), &HSTRING::from(reason)) }
            .map_err(windows_error)?;
    let deadline = Instant::now() + PROMPT_LIMIT;
    loop {
        match operation.Status().map_err(windows_error)? {
            AsyncStatus::Started => {}
            AsyncStatus::Canceled => return Err(BiometricsError::new(ErrorKind::Cancelled)),
            _ => {
                let result = operation.GetResults().map_err(windows_error)?;
                return codes::windows_verification(result.0);
            }
        }
        if ticket.is_cancelled() {
            let _ = operation.Cancel();
            return Err(BiometricsError::new(ErrorKind::Cancelled));
        }
        if Instant::now() >= deadline {
            let _ = operation.Cancel();
            return Err(BiometricsError::new(ErrorKind::Timeout));
        }
        thread::sleep(POLL);
    }
}

fn fingerprint(ticket: &Ticket) -> Result<bool, BiometricsError> {
    let user = current_user().ok_or(BiometricsError::new(ErrorKind::Backend))?;
    // SAFETY: a system pool session takes no unit list and no database.
    let session = unsafe { WinBioOpenSession(FINGERPRINT, WINBIO_POOL_SYSTEM, 0, None, None) }
        .map_err(|error| biometric_error(&error))?;
    let answer = verify(ticket, session, &user);
    // SAFETY: the session was opened above and is closed once.
    let _ = unsafe { WinBioCloseSession(session) };
    answer
}

fn biometric_error(error: &windows::core::Error) -> BiometricsError {
    codes::windows_biometric(error.code().0)
        .err()
        .unwrap_or(BiometricsError::new(ErrorKind::Backend))
}

fn verify(ticket: &Ticket, session: u32, user: &WINBIO_IDENTITY) -> Result<bool, BiometricsError> {
    let finished = AtomicBool::new(false);
    let deadline = Instant::now() + VERIFY_LIMIT;
    thread::scope(|scope| {
        scope.spawn(|| {
            while !finished.load(Ordering::SeqCst) {
                if ticket.is_cancelled() || Instant::now() >= deadline {
                    // SAFETY: the session stays open until this thread has been joined.
                    let _ = unsafe { WinBioCancel(session) };
                }
                thread::sleep(POLL);
            }
        });
        let answer = loop {
            let mut matched = 0;
            // SAFETY: the session is open, `user` is a SID identity and `matched` is writable.
            let result =
                unsafe { WinBioVerify(session, user, SUBTYPE_ANY, None, Some(&mut matched), None) };
            match result {
                Ok(()) => break Ok(matched != 0),
                Err(error) if error.code().0 as u32 == BAD_CAPTURE => {
                    if ticket.is_cancelled() || Instant::now() >= deadline {
                        break Err(BiometricsError::new(ErrorKind::Timeout));
                    }
                }
                Err(_) if Instant::now() >= deadline => {
                    break Err(BiometricsError::new(ErrorKind::Timeout));
                }
                Err(error) => break codes::windows_biometric(error.code().0),
            }
        };
        finished.store(true, Ordering::SeqCst);
        answer
    })
}

fn open_sign_in_options() {
    // SAFETY: both strings are static and null terminated.
    let _ = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:signinoptions"),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
}

fn biometric_only_blocker() -> Result<(), BiometricsError> {
    if !ready()? {
        return Err(BiometricsError::new(ErrorKind::NotAvailable));
    }
    let factors = enrolled_factors();
    if factors & FINGERPRINT != 0 {
        Ok(())
    } else if factors & (FACIAL_FEATURES | IRIS) != 0 {
        Err(BiometricsError::new(ErrorKind::NotAvailable))
    } else {
        Err(BiometricsError::new(ErrorKind::NotEnrolled))
    }
}

impl Backend for NativeBackend {
    fn is_device_supported(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(async { off_engine(ready).await? })
    }

    fn can_check_biometrics(&self) -> BackendFuture<'_, Result<bool, BiometricsError>> {
        Box::pin(async {
            off_engine(biometric_types)
                .await?
                .map(|types| !types.is_empty())
        })
    }

    fn available_biometrics(
        &self,
    ) -> BackendFuture<'_, Result<Vec<BiometricType>, BiometricsError>> {
        Box::pin(async { off_engine(biometric_types).await? })
    }

    fn start_prompt(
        &self,
        reason: &str,
        options: &AuthOptions,
        done: PromptDone,
    ) -> Result<(), BiometricsError> {
        let reason = reason.to_owned();
        let biometric_only = options.biometric_only;
        let settings = options.use_error_dialogs;
        self.prompts.start(done, move |ticket| {
            let answer = if biometric_only {
                biometric_only_blocker().and_then(|()| fingerprint(ticket))
            } else {
                hello(ticket, &reason)
            };
            if settings && matches!(&answer, Err(error) if error.kind() == ErrorKind::NotEnrolled) {
                open_sign_in_options();
            }
            answer
        })
    }

    fn cancel_prompt(&self) {
        self.prompts.cancel();
    }
}
