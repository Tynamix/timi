//! The small, local-only Windows boundary, equivalent to `native/platform.m`.
//! A hidden top-level window on the main (Tauri) thread receives session, power
//! and shutdown messages through Tauri's own message loop. Activity is read from
//! the system's last-input time, without recording key presses, applications,
//! or window titles. Rust owns all tracking state.

use super::{Activity, Event};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{tray::TrayIcon, WebviewWindow};
use windows_sys::{
    w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Globalization::GetUserDefaultUILanguage,
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND},
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::RegisterSuspendResumeNotification,
            Registry::{
                RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
                RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
            },
            RemoteDesktop::{
                WTSActive, WTSFreeMemory, WTSQuerySessionInformationW,
                WTSRegisterSessionNotification, WTSSessionInfoEx, NOTIFY_FOR_THIS_SESSION,
                WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
            },
            SystemInformation::GetTickCount,
        },
        UI::{
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, MessageBoxW, PostMessageW, RegisterClassExW,
                SetWindowPos, DEVICE_NOTIFY_WINDOW_HANDLE, HWND_TOPMOST, IDRETRY, MB_DEFBUTTON2,
                MB_ICONERROR, MB_OK, MB_RETRYCANCEL, MB_SETFOREGROUND, MB_TASKMODAL, MB_TOPMOST,
                PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNORMAL, WM_APP, WM_POWERBROADCAST,
                WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
                WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT,
                WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
            },
        },
    },
};

/// Must equal the bundle identifier: the installer assigns it to the Start menu
/// shortcut, which Windows requires before it shows toast notifications.
const APP_ID: &str = "work.timi.app";
const RUN_KEY: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const STARTUP_APPROVED_KEY: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const RUN_VALUE: *const u16 = w!("timi");
const WM_TIMI_EVENT: u32 = WM_APP + 0x71;

type Callback = Box<dyn Fn(Event) + Send + Sync>;
static CALLBACK: OnceLock<Callback> = OnceLock::new();
static WINDOW: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static QUEUE: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
static SCREEN_LOCKED: AtomicBool = AtomicBool::new(false);
static SESSION_INACTIVE: AtomicBool = AtomicBool::new(false);
static SLEEPING: AtomicBool = AtomicBool::new(false);
static ACTIVITY_INITIALIZED: AtomicBool = AtomicBool::new(false);
static TERMINATION_ALLOWED: AtomicBool = AtomicBool::new(false);
static TERMINATION_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static ENTRY_DISMISSED: Mutex<Option<Instant>> = Mutex::new(None);

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn emit(event: Event) {
    // Never let a Rust panic unwind through the Win32 window procedure.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(callback) = CALLBACK.get() {
            callback(event);
        }
    }));
}

/// Deliver an event later from the message loop, outside every locked section.
pub fn defer(event: Event) {
    if let Ok(mut queue) = QUEUE.lock() {
        queue.push_back(event);
    }
    let window = WINDOW.load(Ordering::Acquire);
    if !window.is_null() {
        unsafe { PostMessageW(window, WM_TIMI_EVENT, 0, 0) };
    }
}

fn set_presence(flag: &AtomicBool, value: bool) {
    if flag.swap(value, Ordering::AcqRel) != value {
        // Synchronous: before the system sleeps, the callback samples and commits
        // its checkpoint before this window procedure returns.
        emit(Event::Presence);
    }
}

fn request_shutdown() {
    if TERMINATION_ALLOWED.load(Ordering::Acquire) {
        return;
    }
    // A failed save shows a modal retry dialog with its own message loop. A
    // second shutdown query meanwhile must neither re-enter nor show another one.
    if TERMINATION_IN_PROGRESS.swap(true, Ordering::AcqRel) {
        return;
    }
    emit(Event::Shutdown);
    TERMINATION_IN_PROGRESS.store(false, Ordering::Release);
}

/// Called only after the tracking engine has durably completed quit().
pub fn allow_termination() {
    TERMINATION_ALLOWED.store(true, Ordering::Release);
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_WTSSESSION_CHANGE => {
            match wparam as u32 {
                WTS_SESSION_LOCK => set_presence(&SCREEN_LOCKED, true),
                WTS_SESSION_UNLOCK => set_presence(&SCREEN_LOCKED, false),
                // Fast user switching and remote sessions leave this session inactive.
                WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => {
                    set_presence(&SESSION_INACTIVE, true)
                }
                WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => set_presence(&SESSION_INACTIVE, false),
                _ => (),
            }
            0
        }
        WM_POWERBROADCAST => {
            match wparam as u32 {
                PBT_APMSUSPEND => set_presence(&SLEEPING, true),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => set_presence(&SLEEPING, false),
                _ => (),
            }
            1
        }
        // Logging off, shutting down or a Restart Manager request. Returning FALSE
        // keeps timi running (Windows shows it as blocking) until quit() is saved.
        WM_QUERYENDSESSION => {
            request_shutdown();
            LRESULT::from(TERMINATION_ALLOWED.load(Ordering::Acquire))
        }
        WM_TIMI_EVENT => {
            loop {
                let next = QUEUE.lock().ok().and_then(|mut queue| queue.pop_front());
                let Some(event) = next else { break };
                if matches!(event, Event::Shutdown) {
                    request_shutdown();
                } else {
                    emit(event);
                }
            }
            0
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

fn initialize_activity() -> bool {
    if ACTIVITY_INITIALIZED.load(Ordering::Acquire) {
        return true;
    }
    unsafe {
        let mut buffer = std::ptr::null_mut();
        let mut bytes = 0;
        if WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        ) == 0
            || buffer.is_null()
        {
            return false;
        }
        let info = &*(buffer as *const WTSINFOEXW);
        if info.Level == 1 {
            let session = info.Data.WTSInfoExLevel1;
            SCREEN_LOCKED.store(
                session.SessionFlags as u32 == WTS_SESSIONSTATE_LOCK,
                Ordering::Release,
            );
            SESSION_INACTIVE.store(session.SessionState != WTSActive, Ordering::Release);
        }
        WTSFreeMemory(buffer.cast());
    }
    ACTIVITY_INITIALIZED.store(true, Ordering::Release);
    true
}

pub fn activity() -> Result<Activity, &'static str> {
    // Starting while locked is detected once; later transitions arrive natively.
    // A temporarily unavailable session query remains retryable.
    initialize_activity();
    let mut input = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut input) } == 0 {
        return Err("ACTIVITY_ERROR");
    }
    // Both values are 32-bit millisecond tick counts; wrapping subtraction stays
    // exact across the 49.7-day tick rollover.
    let idle_ms = u64::from(unsafe { GetTickCount() }.wrapping_sub(input.dwTime));
    Ok(Activity {
        idle_ms,
        locked: SCREEN_LOCKED.load(Ordering::Acquire) || SESSION_INACTIVE.load(Ordering::Acquire),
        sleeping: SLEEPING.load(Ordering::Acquire),
    })
}

/// Install once on the main thread, after the tracking application is ready.
pub fn install(callback: impl Fn(Event) + Send + Sync + 'static) -> Result<(), &'static str> {
    if !WINDOW.load(Ordering::Acquire).is_null() {
        return Err("ACTIVITY_ERROR");
    }
    CALLBACK
        .set(Box::new(callback))
        .map_err(|_| "ACTIVITY_ERROR")?;
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = w!("timi-platform");
        let definition = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..std::mem::zeroed()
        };
        if RegisterClassExW(&definition) == 0 {
            return Err("ACTIVITY_ERROR");
        }
        // A hidden top-level window, never shown: unlike message-only windows it
        // receives the broadcast power and end-session messages.
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!("timi"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if window.is_null() {
            return Err("ACTIVITY_ERROR");
        }
        WINDOW.store(window, Ordering::Release);
        if WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) == 0 {
            return Err("ACTIVITY_ERROR");
        }
        // Also delivers suspend and resume on Modern Standby devices.
        RegisterSuspendResumeNotification(window, DEVICE_NOTIFY_WINDOW_HANDLE);
        if is_packaged() {
            let id = wide(APP_ID);
            SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
        }
    }
    initialize_activity();
    Ok(())
}

pub fn locale() -> &'static str {
    // The primary language of the Windows display language.
    const LANG_GERMAN: u16 = 0x07;
    if unsafe { GetUserDefaultUILanguage() } & 0x3ff == LANG_GERMAN {
        "de"
    } else {
        "en"
    }
}

/// Release builds installed by the timi installer, next to its uninstaller.
pub fn is_packaged() -> bool {
    static PACKAGED: OnceLock<bool> = OnceLock::new();
    *PACKAGED.get_or_init(|| {
        !cfg!(debug_assertions)
            && std::env::current_exe()
                .ok()
                .and_then(|path| {
                    path.parent()
                        .map(|directory| directory.join("uninstall.exe"))
                })
                .is_some_and(|uninstaller| uninstaller.is_file())
    })
}

fn launch_command() -> Option<String> {
    let executable = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", executable.display()))
}

fn registered_command() -> Option<String> {
    let mut buffer = vec![0u16; 2048];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// Users can switch startup apps off in Task Manager or Settings. That choice is
/// theirs: report it as needing approval instead of overriding it.
fn disabled_by_user() -> bool {
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            STARTUP_APPROVED_KEY,
            RUN_VALUE,
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == 0 && size > 0 && data[0] & 1 == 1
}

pub fn login_status() -> &'static str {
    if !is_packaged() {
        return "not-found";
    }
    match (registered_command(), launch_command()) {
        (Some(registered), Some(expected)) if registered.eq_ignore_ascii_case(&expected) => {
            if disabled_by_user() {
                "requires-approval"
            } else {
                "enabled"
            }
        }
        _ => "not-registered",
    }
}

pub fn set_login(enabled: bool) -> Result<bool, &'static str> {
    if !is_packaged() {
        return Err("LOGIN_ERROR");
    }
    let status = unsafe {
        if enabled {
            let command = wide(&launch_command().ok_or("LOGIN_ERROR")?);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) {
                // ERROR_FILE_NOT_FOUND: already not registered.
                2 => 0,
                status => status,
            }
        }
    };
    if status != 0 {
        return Err("LOGIN_ERROR");
    }
    Ok(login_status() == "enabled")
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn show_toast(id: &str, title: &str, body: &str) -> windows::core::Result<()> {
    use windows::{
        core::{IInspectable, HSTRING},
        Data::Xml::Dom::XmlDocument,
        Foundation::TypedEventHandler,
        UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
    };
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?;
    // Equivalent to the macOS authorization check: notifications switched off by
    // the user, policy or a missing registration are failures, never receipts.
    if notifier.Setting()? != NotificationSetting::Enabled {
        return Err(windows::core::Error::empty());
    }
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape_xml(title),
        escape_xml(body)
    )))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetTag(&HSTRING::from(id))?;
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        |_, _| {
            defer(Event::NotificationClicked);
            Ok(())
        },
    ))?;
    notifier.Show(&toast)
}

/// Success means submitted. Persist a goal receipt only on the matching
/// NotificationAccepted event; retry on NotificationFailed. Both arrive later
/// from the message loop, never inside the caller's locked section.
pub fn notify(id: &str, title: &str, body: &str) -> Result<(), &'static str> {
    if !is_packaged() || WINDOW.load(Ordering::Acquire).is_null() || id.is_empty() {
        return Err("NOTIFICATION_ERROR");
    }
    let key = id.to_owned();
    defer(match show_toast(id, title, body) {
        Ok(()) => Event::NotificationAccepted(key),
        Err(_) => Event::NotificationFailed(key),
    });
    Ok(())
}

/// Modal dialog. `true` requests another attempt. Windows labels the buttons in
/// the system language; Escape and Return keep the application running.
pub fn error_dialog(message: &str, _retry: &str, _cancel: &str) -> bool {
    let (message, title) = (wide(message), wide("timi"));
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_RETRYCANCEL
                | MB_DEFBUTTON2
                | MB_ICONERROR
                | MB_TASKMODAL
                | MB_SETFOREGROUND
                | MB_TOPMOST,
        ) == IDRETRY
    }
}

/// Startup failure dialog with a single close button.
pub fn startup_error(message: &str, _close: &str) {
    let (message, title) = (wide(message), wide("timi"));
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_TASKMODAL | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

fn hwnd(window: &WebviewWindow) -> tauri::Result<HWND> {
    Ok(window.hwnd()?.0 as HWND)
}

/// Round the borderless entry window like other Windows 11 flyouts. Earlier
/// Windows versions ignore the attribute.
pub fn configure_window(window: &WebviewWindow, _clarification: bool) -> tauri::Result<()> {
    if !window.is_decorated()? {
        let preference = DWMWCP_ROUND;
        unsafe {
            DwmSetWindowAttribute(
                hwnd(window)?,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&preference as *const i32).cast(),
                std::mem::size_of_val(&preference) as u32,
            );
        }
    }
    Ok(())
}

pub fn prepare_tray(_tray: &TrayIcon) -> tauri::Result<()> {
    Ok(())
}

/// Open the entry beside the notification-area icon, inside the work area of its
/// monitor. An icon hidden in the overflow flyout falls back to the corner.
pub fn position_entry(window: &WebviewWindow, tray: &TrayIcon) {
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    let Ok(size) = window.outer_size() else {
        return;
    };
    let icon = tray.rect().ok().flatten().map(|rect| {
        let position = rect.position.to_physical::<f64>(scale);
        let size = rect.size.to_physical::<f64>(scale);
        (position.x, position.y, size.width, size.height)
    });
    let monitor = match icon {
        Some((x, y, width, height)) => window
            .monitor_from_point(x + width / 2.0, y + height / 2.0)
            .ok()
            .flatten(),
        None => window.primary_monitor().ok().flatten(),
    };
    let Some(monitor) = monitor else { return };
    let area = monitor.work_area();
    let area = (
        f64::from(area.position.x),
        f64::from(area.position.y),
        f64::from(area.size.width),
        f64::from(area.size.height),
    );
    let icon = icon
        .filter(|(_, _, width, height)| *width > 0.0 && *height > 0.0)
        .unwrap_or((area.0 + area.2, area.1 + area.3, 0.0, 0.0));
    let (x, y) = super::entry_origin(icon, area, (f64::from(size.width), f64::from(size.height)));
    let _ = window.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
}

/// Restore an existing clarification after unlock without taking keyboard focus.
pub fn show_inactive(window: &WebviewWindow) {
    if let Ok(native) = hwnd(window) {
        unsafe {
            SetWindowPos(
                native,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

/// Defense in depth for WebView2. The strict CSP and Rust navigation handlers
/// protect the first load; this blocks any network request that is not the
/// bundled app or its IPC channel, and disables remote reputation lookups.
pub fn harden_webview(window: &WebviewWindow) -> tauri::Result<()> {
    window.with_webview(|webview| {
        let _ = harden(webview.controller(), webview.environment());
    })
}

fn harden(
    controller: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    environment: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment,
) -> windows::core::Result<()> {
    use webview2_com::{
        take_pwstr, Microsoft::Web::WebView2::Win32::*, WebResourceRequestedEventHandler,
    };
    use windows::core::{Interface, PWSTR};
    unsafe {
        let webview = controller.CoreWebView2()?;
        let settings = webview.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        if !cfg!(debug_assertions) {
            // Reload, print, find and similar browser shortcuts; editing keys remain.
            if let Ok(settings) = settings.cast::<ICoreWebView2Settings3>() {
                settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
            }
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings4>() {
            settings.SetIsGeneralAutofillEnabled(false)?;
            settings.SetIsPasswordAutosaveEnabled(false)?;
        }
        // There are no remote pages to check: no SmartScreen lookups.
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings8>() {
            settings.SetIsReputationCheckingRequired(false)?;
        }
        webview.AddWebResourceRequestedFilter(
            windows::core::w!("*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        )?;
        let mut token = 0;
        webview.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                if super::blocks_network(&take_pwstr(uri)) {
                    let response = environment.CreateWebResourceResponse(
                        None,
                        403,
                        windows::core::w!("Blocked"),
                        windows::core::w!(""),
                    )?;
                    args.SetResponse(&response)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

/// The entry hid because it lost focus (for example to a tray click).
pub fn entry_dismissed() {
    if let Ok(mut dismissed) = ENTRY_DISMISSED.lock() {
        *dismissed = Some(Instant::now());
    }
}

/// Whether a tray click is the same click that just dismissed the entry.
pub fn entry_just_dismissed() -> bool {
    ENTRY_DISMISSED
        .lock()
        .ok()
        .and_then(|mut dismissed| dismissed.take())
        .is_some_and(|at| at.elapsed() < Duration::from_millis(500))
}

/// Write the signature-verified installer to a new private directory. Nothing
/// runs yet: the installer starts only after quit() has been saved durably.
pub fn stage_installer(version: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    if !bytes.starts_with(b"MZ")
        || !version
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || ".-+".contains(character))
    {
        return Err(std::io::Error::other("Invalid update installer"));
    }
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "timi-update-{version}-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir(&directory)?;
    let path = directory.join(format!("timi-{version}-setup.exe"));
    let mut file = std::fs::File::create_new(&path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(path)
}

/// Start the staged installer in passive update mode; it restarts timi afterwards.
pub fn launch_installer(path: &Path) -> Result<(), ()> {
    let file = wide(&path.to_string_lossy());
    let parameters = wide("/P /UPDATE /R");
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(())
    }
}
