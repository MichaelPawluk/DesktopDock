//! Small questions the dock asks Windows: where the pointer is, which monitor to use,
//! and whether a fullscreen app (game, video, presentation) is in front.

use crate::config::Edge;
use crate::{log_info, log_warn};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{EVENT_OBJECT_REORDER, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HANDLE, HWND, LPARAM, POINT, RECT, WAIT_ABANDONED,
    WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevation, TokenElevationType, TokenElevationTypeFull,
};
use windows::Win32::Storage::FileSystem::{FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindFirstChangeNotificationW};
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::OpenProcessToken;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteValueW, RegGetValueW,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, WaitForSingleObject};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_WINDOW_HANDLE, FindWindowW, GUI_INMOVESIZE, GUITHREADINFO, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetGUIThreadInfo, GetSystemMetrics, GetWindowRect, IsWindowVisible, IsZoomed, SM_SWAPBUTTON,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW, PostMessageW, RegisterWindowMessageW,
    SPI_GETCLIENTAREAANIMATION, SPI_GETMENUSHOWDELAY, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WM_CLOSE, WTS_CONSOLE_CONNECT,
    WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_LOGON, WTS_SESSION_UNLOCK,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// A message as people read it: Windows' error numbers ("(os error 32)", "(0x80070005)") are
/// left out, as its own words already say what happened.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let inner = &rest[open + 1..];
        let code = inner.find(')').map(|close| &inner[..close]).filter(|code| {
            let number = code.strip_prefix("os error ").map(|n| n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty());
            let hex = code.strip_prefix("0x").map(|n| n.len() == 8 && n.chars().all(|c| c.is_ascii_hexdigit()));
            number.or(hex).unwrap_or(false)
        });
        match code {
            Some(code) => {
                out.push_str(rest[..open].trim_end_matches(' '));
                rest = &inner[code.len() + 1..];
                if out.ends_with('.') {
                    rest = rest.strip_prefix('.').unwrap_or(rest); // "denied. (0x80070005)." reads "denied."
                }
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = inner;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Every message box goes through here, so the log says what it said (and a person's log tells
/// whoever helps them what they saw).
pub fn message_box(text: &str, title: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    log_info!("message box: {}", text.split_whitespace().collect::<Vec<_>>().join(" "));
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) }
}

/// Shows a message without blocking the dock: the box runs on its own thread.
pub fn notice(message: String) {
    std::thread::spawn(move || {
        message_box(&plain(&message), "Desktop Dock", MB_ICONINFORMATION | MB_OK | MB_SETFOREGROUND | MB_TOPMOST);
    });
}

/// Something went wrong: the same as `notice`, with Windows' warning icon.
pub fn warning(message: String) {
    std::thread::spawn(move || {
        message_box(&plain(&message), "Desktop Dock", MB_ICONWARNING | MB_OK | MB_SETFOREGROUND | MB_TOPMOST);
    });
}

/// Shows a message and waits for OK (for when the process is about to exit).
pub fn notice_blocking(message: String) {
    message_box(&plain(&message), "Desktop Dock", MB_ICONINFORMATION | MB_OK | MB_SETFOREGROUND | MB_TOPMOST);
}

/// A dock is running (its window is there).
pub fn dock_is_running() -> bool {
    unsafe { FindWindowW(w!("DesktopDock"), w!("Desktop Dock")).is_ok() }
}

/// Asks a running dock to exit, exactly like choosing Exit, and waits up to 5 s for its window
/// to close. True if no dock is left running. Any dock window still there is asked again, so a
/// second dock (one an older version could leave running) is closed too.
pub fn quit_running_dock() -> bool {
    unsafe {
        for _ in 0..50 {
            let Ok(hwnd) = FindWindowW(w!("DesktopDock"), w!("Desktop Dock")) else { return true };
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        FindWindowW(w!("DesktopDock"), w!("Desktop Dock")).is_err()
    }
}

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("Desktop Dock");
/// Where Windows keeps Startup apps' on/off switches (Settings > Apps > Startup, Task Manager):
/// an odd first byte is "off".
const APPROVED_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

/// The installed copy, wherever setup put it (the usual place, or a folder you chose): the one
/// that starts with Windows.
pub fn installed_exe() -> Option<std::path::PathBuf> {
    let exe = crate::setup::install_dir()?.join("desktop-dock.exe");
    exe.is_file().then_some(exe)
}

/// What Windows runs at sign-in tells the dock so: if it's already running then (started by
/// hand a moment before), that copy just leaves, rather than opening Dock settings as starting
/// it again otherwise does.
pub const STARTUP_FLAG: &str = "--startup";

/// The program Windows starts at sign-in: always the installed copy, whichever copy asks, so a
/// development build never takes over your sign-in. A portable copy (not in a build folder)
/// registers itself if nothing is installed.
pub fn startup_exe() -> Result<std::path::PathBuf, String> {
    let exe = match installed_exe() {
        Some(installed) => installed,
        None => {
            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            if crate::home::is_dev_build() {
                return Err(tr!("Start with Windows only works for the installed copy.").into());
            }
            me
        }
    };
    Ok(exe)
}

fn read_value(path: PCWSTR, name: PCWSTR, kind: windows::Win32::System::Registry::REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; 2048];
    let mut bytes = buffer.len() as u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, path, name, kind, None, Some(buffer.as_mut_ptr() as *mut _), Some(&mut bytes)) };
    (found == ERROR_SUCCESS).then(|| {
        buffer.truncate(bytes as usize);
        buffer
    })
}

/// The program Windows starts for a bare name ("notepad.exe"): its App Paths entry (yours, then
/// the PC's), else the first in a PATH folder on this PC. None if neither has it. (Folders on
/// other computers are skipped: one that's switched off would hold the dock up.)
pub fn find_program(name: &str) -> Option<String> {
    let key = HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}"));
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buffer = vec![0u16; 1024];
        let mut bytes = (buffer.len() * 2) as u32;
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ; // expanded as it's read
        let found = unsafe { RegGetValueW(root, &key, PCWSTR::null(), flags, None, Some(buffer.as_mut_ptr() as *mut _), Some(&mut bytes)) };
        if found == ERROR_SUCCESS {
            let path = String::from_utf16_lossy(&buffer[..bytes as usize / 2]).trim_end_matches('\0').trim().trim_matches('"').to_string();
            if std::path::Path::new(&path).is_file() {
                return Some(path);
            }
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty() && !crate::places::on_network(&dir.to_string_lossy()))
        .map(|dir| dir.join(name))
        .find(|file| file.is_file())
        .map(|file| file.to_string_lossy().into_owned())
}

/// A text value under HKEY_CURRENT_USER, if it's there.
pub fn read_user_text(path: &str, name: &str) -> Option<String> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let bytes = read_value(PCWSTR(path.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ)?;
    let wide: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&wide))
}

/// An entry in Windows' startup list (the Run key) for the dock, as versions before 1.0.1 used
/// for Start with Windows (see `startup`): there, whatever it says.
pub fn run_entry_exists() -> bool {
    read_value(RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ).is_some()
}

/// That entry starts this installed dock, and Windows' Startup apps switch for it isn't off.
pub fn run_entry_is_on() -> bool {
    let Some(bytes) = read_value(RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ) else { return false };
    let wide: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).take_while(|&c| c != 0).collect();
    let value = String::from_utf16_lossy(&wide);
    // As 1.0 wrote it, or as earlier versions did (the program alone).
    let ours = startup_exe().is_ok_and(|exe| {
        let value = value.trim();
        value.eq_ignore_ascii_case(&format!("\"{}\" {STARTUP_FLAG}", exe.display())) || value.eq_ignore_ascii_case(&format!("\"{}\"", exe.display()))
    });
    let switched_off = read_value(APPROVED_KEY, RUN_VALUE, RRF_RT_REG_BINARY).is_some_and(|flag| flag.first().is_some_and(|b| b % 2 == 1));
    ours && !switched_off
}

/// Takes that entry away, with its Startup apps switch.
pub fn remove_run_entry() {
    unsafe {
        for path in [RUN_KEY, APPROVED_KEY] {
            let mut key = HKEY::default();
            if RegCreateKeyExW(HKEY_CURRENT_USER, path, None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut key, None) == ERROR_SUCCESS {
                let _ = RegDeleteValueW(key, RUN_VALUE);
                let _ = RegCloseKey(key);
            }
        }
    }
}

/// Windows' accent colour, as window frames use it (Settings > Personalisation > Colours), as
/// 0..1 RGB. Read when the dock starts and whenever Windows says it changed.
pub fn accent_colour() -> Option<[f32; 3]> {
    let mut colour = 0u32;
    let mut opaque = windows::core::BOOL(0);
    unsafe { windows::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut colour, &mut opaque).ok()? };
    let channel = |shift: u32| ((colour >> shift) & 0xFF) as f32 / 255.0;
    Some([channel(16), channel(8), channel(0)])
}

/// A Ctrl key is held down (it overrides Lock icons for a drag).
pub fn control_down() -> bool {
    unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 }
}

/// Shows a file or folder in Explorer, selected. Explorer does it in its own process, so nothing
/// of Explorer's loads into the dock.
pub fn open_location(path: &str) -> Result<(), String> {
    let path = path.trim().trim_matches('"');
    if !std::path::Path::new(path).exists() {
        return Err(tr!("{path} isn't there any more.", path = path));
    }
    let windows = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    // Explorer wants the quotes around the path only (/select,"C:\Program Files\…"); quoting
    // the whole argument, as Command would for a path with spaces, isn't what it expects.
    use std::os::windows::process::CommandExt;
    let select = "/select,";
    std::process::Command::new(windows.join("explorer.exe"))
        .raw_arg(format!("{select}\"{path}\""))
        .spawn()
        .map(|_| ())
        .map_err(|e| tr!("Couldn't open File Explorer: {why}.", why = e))
}

/// Whether anyone can see the dock. While the session is locked or switched away from, or the
/// display is off, the dock stops polling entirely.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Presence {
    locked: bool,
    disconnected: bool,
    display_off: bool,
}

impl Presence {
    pub fn away(&self) -> bool {
        self.locked || self.disconnected || self.display_off
    }

    /// A WM_WTSSESSION_CHANGE code. Someone unlocking, signing in or connecting can see the
    /// screen, so the display is on, whether or not its own message got through (on a PC that
    /// sleeps in Modern Standby it can be missed, and a face unlock leaves no input behind).
    pub fn session_event(&mut self, code: u32) {
        match code {
            WTS_SESSION_LOCK => self.locked = true,
            WTS_SESSION_UNLOCK | WTS_SESSION_LOGON => (self.locked, self.display_off) = (false, false),
            WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => self.disconnected = true,
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => (self.disconnected, self.display_off) = (false, false),
            _ => {}
        }
    }

    /// The session event, in words for the log.
    pub fn session_event_name(code: u32) -> &'static str {
        match code {
            WTS_SESSION_LOCK => "session locked",
            WTS_SESSION_UNLOCK => "session unlocked",
            WTS_SESSION_LOGON => "signed in",
            WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => "session disconnected",
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => "session connected",
            _ => "session change",
        }
    }

    /// The display's state from GUID_CONSOLE_DISPLAY_STATE: 0 off, 1 on, 2 dimmed (still visible).
    pub fn display_state(&mut self, state: u32) {
        self.display_off = state == 0;
    }

    /// Corrects the state from a direct look, in case a message was missed (the dock would
    /// otherwise wait for ever): the session's lock and connection as Windows reports them now
    /// (None if it can't say), and whether there's been keyboard or mouse input since the dock
    /// decided nobody was there (then the display is on).
    pub fn correct(&mut self, session: Option<(bool, bool)>, input_since: bool) {
        if let Some((locked, disconnected)) = session {
            self.locked = locked;
            self.disconnected = disconnected;
        }
        if input_since && !self.locked && !self.disconnected {
            self.display_off = false;
        }
    }
}

/// This session as Windows sees it now: (locked, disconnected). None if it can't say.
pub fn session_state() -> Option<(bool, bool)> {
    use windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK, WTSActive, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
    };
    unsafe {
        let mut buffer = windows::core::PWSTR::null();
        let mut bytes = 0u32;
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buffer, &mut bytes).ok()?;
        let result = (!buffer.is_null() && bytes as usize >= size_of::<WTSINFOEXW>()).then(|| {
            let info = &*(buffer.0 as *const WTSINFOEXW);
            let level = info.Data.WTSInfoExLevel1;
            let flags = level.SessionFlags as u32;
            (flags == WTS_SESSIONSTATE_LOCK || flags == WTS_SESSIONSTATE_UNLOCK).then_some((flags == WTS_SESSIONSTATE_LOCK, level.SessionState != WTSActive))
        });
        if !buffer.is_null() {
            WTSFreeMemory(buffer.0 as *mut c_void);
        }
        result.flatten()
    }
}

/// When the last keyboard or mouse input happened (a tick count), to tell whether someone has
/// been there since.
pub fn last_input_tick() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    info.dwTime
}

/// Asks Windows to tell the dock's window when the session locks or unlocks and when the
/// display turns off or on (it sends the display's current state straight away). Fail soft:
/// without these messages the dock just keeps polling as before.
pub fn watch_presence(hwnd: HWND) {
    unsafe {
        if let Err(e) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
            log_warn!("no lock/unlock messages: {}", e.message());
        }
        if let Err(e) = RegisterPowerSettingNotification(HANDLE(hwnd.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE) {
            log_warn!("no display on/off messages: {}", e.message());
        }
    }
}

pub fn unwatch_presence(hwnd: HWND) {
    unsafe {
        let _ = WTSUnRegisterSessionNotification(hwnd);
    }
}

/// The display state carried by a WM_POWERBROADCAST / PBT_POWERSETTINGCHANGE message.
///
/// # Safety
/// `lparam` must be that message's lParam.
pub unsafe fn display_state(lparam: LPARAM) -> Option<u32> {
    let setting = unsafe { (lparam.0 as *const POWERBROADCAST_SETTING).as_ref()? };
    if setting.PowerSetting != GUID_CONSOLE_DISPLAY_STATE || setting.DataLength < 4 {
        return None;
    }
    Some(unsafe { std::ptr::read_unaligned(setting.Data.as_ptr() as *const u32) })
}

/// Windows' "Animation effects" setting (Settings → Accessibility → Visual effects).
pub fn animations_enabled() -> bool {
    let mut on: i32 = 1;
    let read = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut i32 as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    read.is_err() || on != 0
}

/// How long the pointer rests on a menu's entry before its submenu opens (Windows' own setting,
/// 400 ms unless changed): a folder's list opens a folder's list beside it after the same.
pub fn menu_show_delay() -> u32 {
    let mut ms: u32 = 400;
    let read = unsafe { SystemParametersInfoW(SPI_GETMENUSHOWDELAY, 0, Some(&mut ms as *mut u32 as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    if read.is_err() { 400 } else { ms.min(2000) }
}

/// The message Explorer broadcasts when the taskbar is (re)created, e.g. after Explorer restarts.
pub fn taskbar_created_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}

/// A handle Windows signals when a file directly inside `dir` is written, created, renamed or
/// deleted. Re-arm it with FindNextChangeNotification after each signal.
pub fn watch_folder(dir: &std::path::Path) -> Option<HANDLE> {
    unsafe {
        FindFirstChangeNotificationW(&HSTRING::from(dir), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME)
            .inspect_err(|e| log_warn!("can't watch {} for changes ({}); checking every second instead", dir.display(), e.message()))
            .ok()
    }
}

/// The dock's rights, next to the rest of the desktop's (Explorer's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rights {
    /// Ordinary rights, as a program started the normal way has.
    Normal,
    /// Administrator rights the rest of the desktop doesn't have ("Run as administrator", or
    /// started by a program running as administrator): everything the dock opens runs as
    /// administrator too, and Windows won't let files be dragged onto it from ordinary windows.
    AboveDesktop,
    /// Administrator rights, as the rest of the desktop has them (as when User Account Control is
    /// off, or on Windows' built-in Administrator account): dropping files onto the dock works,
    /// and nothing it opens has more rights than it would from Explorer.
    LikeDesktop,
}

impl Rights {
    /// `elevated`: the dock runs as administrator. `raised`: Windows raised it from ordinary
    /// rights; not so when it has no ordinary rights to give, as when User Account Control is off
    /// (None if that couldn't be read). `desktop`: whether Explorer's desktop runs as
    /// administrator, when it's there to ask (the dock can start before it, at sign-in).
    pub fn judge(elevated: bool, raised: Option<bool>, desktop: Option<bool>) -> Rights {
        match (elevated, desktop, raised) {
            (false, _, _) => Rights::Normal,
            (true, Some(true), _) => Rights::LikeDesktop,
            (true, Some(false), _) => Rights::AboveDesktop,
            (true, None, Some(false)) => Rights::LikeDesktop,
            (true, None, _) => Rights::AboveDesktop,
        }
    }
}

/// How the dock's rights compare with the desktop's (see `Rights`).
pub fn rights() -> Rights {
    let Some((elevated, raised)) = token_rights(unsafe { GetCurrentProcess() }) else { return Rights::Normal };
    if !elevated {
        return Rights::Normal;
    }
    Rights::judge(elevated, raised, desktop_elevated())
}

/// Whether `process` runs as administrator and, if so, whether Windows raised it from ordinary
/// rights (None if that couldn't be read). None if its rights can't be read at all.
fn token_rights(process: HANDLE) -> Option<(bool, Option<bool>)> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let raised = GetTokenInformation(
            token,
            TokenElevationType,
            Some(&mut kind as *mut TOKEN_ELEVATION_TYPE as *mut c_void),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut size,
        )
        .is_ok()
        .then_some(kind == TokenElevationTypeFull);
        let _ = CloseHandle(token);
        read.ok()?;
        Some((elevation.TokenIsElevated != 0, raised))
    }
}

/// Whether the desktop (the program showing it, normally Explorer) runs as administrator. None
/// when there's no desktop yet, or it can't be asked.
fn desktop_elevated() -> Option<bool> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
    unsafe {
        let shell = GetShellWindow();
        if shell.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(shell, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let rights = token_rights(process);
        let _ = CloseHandle(process);
        rights.map(|(elevated, _)| elevated)
    }
}

/// This process's private memory in MB (what Task Manager calls "Memory").
pub fn private_mb() -> f64 {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    let ok = unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, counters.cb)
    }
    .is_ok();
    if ok { counters.PrivateUsage as f64 / (1024.0 * 1024.0) } else { 0.0 }
}

/// The processor time this process has used so far, on all its threads, in milliseconds (Windows
/// counts it in steps of about 16).
pub fn cpu_ms() -> Option<f64> {
    use windows::Win32::{Foundation::FILETIME, System::Threading::GetProcessTimes};
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    let ms = |time: FILETIME| ((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64) as f64 / 10_000.0;
    Some(ms(kernel) + ms(user))
}

/// For tests: this process's heaps (how many; MB handed out and MB committed). (The thread
/// count a test wants comes from outside the process.)
/// Allocated rising means something is kept; committed rising with allocated flat means the
/// heap is holding freed space (fragmentation), not a leak.
pub fn heap_and_threads() -> String {
    use windows::Win32::System::Memory::{GetProcessHeaps, HEAP_SUMMARY, HeapSummary};
    let mb = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
    let mut heaps = [HANDLE::default(); 64];
    let count = (unsafe { GetProcessHeaps(&mut heaps) } as usize).min(heaps.len());
    let (mut allocated, mut committed, mut process_allocated, mut process_committed) = (0, 0, 0, 0);
    let process_heap = unsafe { windows::Win32::System::Memory::GetProcessHeap() }.ok();
    for &heap in &heaps[..count] {
        let mut summary = HEAP_SUMMARY { cb: size_of::<HEAP_SUMMARY>() as u32, ..Default::default() };
        if unsafe { HeapSummary(heap, 0, &mut summary) }.as_bool() {
            allocated += summary.cbAllocated;
            committed += summary.cbCommitted;
            if Some(heap) == process_heap {
                (process_allocated, process_committed) = (summary.cbAllocated, summary.cbCommitted);
            }
        }
    }
    format!(
        "heaps={count} heap_alloc_mb={:.2} heap_commit_mb={:.2} main_heap_alloc_mb={:.2} main_heap_commit_mb={:.2}",
        mb(allocated), mb(committed), mb(process_allocated), mb(process_committed)
    )
}

/// What this process is using now, for the hourly log line: private memory, handles, GDI and
/// USER objects.
pub fn health() -> String {
    use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetGuiResources, GetProcessHandleCount};
    let mut handles = 0u32;
    unsafe {
        let process = GetCurrentProcess();
        let _ = GetProcessHandleCount(process, &mut handles);
        let gdi = GetGuiResources(process, GR_GDIOBJECTS);
        let user = GetGuiResources(process, GR_USEROBJECTS);
        format!("{:.1} MB private, {handles} handles, {gdi} GDI and {user} USER objects", private_mb())
    }
}

/// Asks Windows to hand back what the process's heaps hold but no longer use: their caches
/// and free space (`HeapOptimizeResources`, Windows 8.1 and later; about 50 microseconds).
/// Drawing frees and reuses memory in many sizes, and without this the heaps kept growing
/// with use: about +2 MB for every few minutes of pointing along the dock, measured live, and
/// flat with it (`--hover-churn` shows it).
pub fn give_back_memory() {
    use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    #[repr(C)]
    struct OptimizeResources {
        version: u32,
        flags: u32,
    }
    let info = OptimizeResources { version: 1, flags: 0 }; // HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION
    unsafe {
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&info as *const OptimizeResources as *const c_void), size_of::<OptimizeResources>());
    }
}

/// What the running dock is using now, in MB of private memory: the dock, and its watchdog if
/// there is one (for the settings window's About page). None if no dock is running.
pub fn dock_memory() -> Option<(f64, Option<f64>)> {
    use windows::Win32::UI::WindowsAndMessaging::{GetPropW, GetWindowThreadProcessId};
    unsafe {
        let dock = FindWindowW(w!("DesktopDock"), w!("Desktop Dock")).ok()?;
        let mut pid = 0u32;
        GetWindowThreadProcessId(dock, Some(&mut pid));
        let mine = process_private_mb(pid, false)?;
        // Its watchdog: the desktop-dock.exe that started it, which the dock names on its window.
        let watchdog_pid = GetPropW(dock, WATCHDOG_PROP).0 as usize as u32;
        let watchdog = (watchdog_pid != 0).then(|| process_private_mb(watchdog_pid, true)).flatten();
        Some((mine, watchdog))
    }
}

/// The window property by which the dock tells which process started it (its watchdog).
pub const WATCHDOG_PROP: PCWSTR = w!("DesktopDock.Watchdog");

/// Private memory in MB of process `pid`, asking Windows for no more than the right to query
/// it. With `must_be_dock`, only if that process is a desktop-dock.exe.
fn process_private_mb(pid: u32, must_be_dock: bool) -> Option<f64> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut is_dock = !must_be_dock;
        if must_be_dock {
            let mut name = [0u16; 520];
            let mut len = name.len() as u32;
            if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut len).is_ok() {
                let path = String::from_utf16_lossy(&name[..len as usize]);
                is_dock = path.rsplit('\\').next().is_some_and(|file| file.eq_ignore_ascii_case("desktop-dock.exe"));
            }
        }
        let mut counters = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        let ok = is_dock && GetProcessMemoryInfo(process, &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, counters.cb).is_ok();
        let _ = CloseHandle(process);
        ok.then_some(counters.PrivateUsage as f64 / (1024.0 * 1024.0))
    }
}

const SINGLE_INSTANCE: PCWSTR = w!("Local\\DesktopDock.SingleInstance");

/// The dock under its watchdog holds the single-instance lock too, so it stays taken while
/// either runs: a dock whose watchdog was ended (Task Manager, say) still counts as running, and
/// starting it again opens its settings rather than a second dock.
pub fn hold_single_instance() {
    unsafe {
        // The handle is intentionally kept open for the life of the process.
        let _ = CreateMutexW(None, false, SINGLE_INSTANCE);
    }
}

/// Returns false if another copy of the dock is already running.
pub fn claim_single_instance() -> bool {
    unsafe {
        match CreateMutexW(None, true, SINGLE_INSTANCE) {
            // The handle is intentionally kept open for the life of the process.
            Ok(_) => GetLastError() != ERROR_ALREADY_EXISTS,
            Err(_) => true,
        }
    }
}

/// A session-wide lock that one process at a time holds, until it ends. One that ended without
/// letting go counts as let go.
pub struct ProcessLock(HANDLE);

impl ProcessLock {
    pub fn new(name: &str) -> Option<ProcessLock> {
        // The handle is intentionally kept open for the life of the process.
        unsafe { CreateMutexW(None, false, &HSTRING::from(name)).ok().map(ProcessLock) }
    }

    /// Takes it for the rest of this process, waiting up to `wait` for another to let go; false
    /// if another still has it.
    pub fn take(&self, wait: std::time::Duration) -> bool {
        let ms = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX);
        unsafe { matches!(WaitForSingleObject(self.0, ms), WAIT_OBJECT_0 | WAIT_ABANDONED) }
    }
}

pub fn cursor_pos() -> Option<POINT> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok().map(|_| pt) }
}

/// Windows' own double click (Mouse settings > Double-click speed): how soon, and how near the
/// first press the second must come, in pixels at `dpi`.
pub fn double_click(dpi: u32) -> crate::motion::DoubleClickLimits {
    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    use windows::Win32::UI::WindowsAndMessaging::{SM_CXDOUBLECLK, SM_CYDOUBLECLK};
    let usual = crate::motion::DoubleClickLimits::default();
    unsafe {
        let ms = GetDoubleClickTime();
        let (width, height) = (GetSystemMetricsForDpi(SM_CXDOUBLECLK, dpi), GetSystemMetricsForDpi(SM_CYDOUBLECLK, dpi));
        crate::motion::DoubleClickLimits {
            time: if ms > 0 { std::time::Duration::from_millis(ms.into()) } else { usual.time },
            width: if width > 0 { width } else { usual.width },
            height: if height > 0 { height } else { usual.height },
        }
    }
}

/// A window is being dragged by its title bar or resized, for example toward Snap at the top
/// edge. Windows reports this reliably, while file and text drags don't set it.
pub fn window_being_moved() -> bool {
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(0, &mut info).is_ok() && (info.flags.0 & GUI_INMOVESIZE.0) != 0
    }
}
/// Sends files to the Recycle Bin the way Explorer's Delete does: restorable, and if a file
/// can't go there (some network drives) Windows warns before deleting it. Runs in the helper
/// process (`--recycle`), so this machinery stays out of the dock. 0 means done.
pub fn recycle(paths: &[String]) -> i32 {
    // A list of paths, each ending in a null, and one more at the very end.
    let mut list: Vec<u16> = Vec::new();
    for path in paths.iter().filter(|p| !p.trim().is_empty()) {
        list.extend(path.encode_utf16());
        list.push(0);
    }
    if list.is_empty() {
        return 0;
    }
    list.push(0);
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(list.as_ptr()),
        fFlags: (FOF_ALLOWUNDO.0 | FOF_WANTNUKEWARNING.0) as u16,
        ..Default::default()
    };
    unsafe { SHFileOperationW(&mut operation) }
}


/// Esc is down, or was tapped since the last look (a quick tap can fall between two of the
/// dock's looks). Call `forget_escape` first when a look starts mattering, so an Esc pressed long
/// ago elsewhere doesn't count.
pub fn escape_pressed() -> bool {
    unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8001) != 0 }
}

pub fn forget_escape() {
    unsafe {
        GetAsyncKeyState(VK_ESCAPE.0 as i32);
    }
}

/// The primary button (left, or right if they're swapped in Windows' mouse settings) is down.
pub fn primary_button_down() -> bool {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let key = if swapped { VK_RBUTTON } else { VK_LBUTTON };
    unsafe { (GetAsyncKeyState(key.0 as i32) as u16 & 0x8000) != 0 }
}

pub fn mouse_buttons_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .iter()
        .any(|key| unsafe { (GetAsyncKeyState(key.0 as i32) as u16 & 0x8000) != 0 })
}

/// The whole of the screen a point is on, or the nearest screen's (None if Windows says nothing).
pub fn screen_at(x: i32, y: i32) -> Option<RECT> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).as_bool().then_some(info.rcMonitor)
    }
}

/// The primary monitor's full rectangle (not the work area: the dock overlays) and its DPI.
pub fn primary_monitor() -> (RECT, u32) {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            dpi_x = 96;
        }
        (info.rcMonitor, dpi_x)
    }
}

/// A screen as the dock sees it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Screen {
    /// Stays the same across restarts and when screens are plugged in again: the monitor's
    /// device path, or Windows' display name if there's none.
    pub id: String,
    /// Windows' number for it, as in Settings > System > Display ("1", "2", …).
    pub number: String,
    /// The whole screen, and the part not taken by a taskbar or other app bars.
    pub monitor: RECT,
    pub work: RECT,
    pub dpi: u32,
    pub main: bool,
}

/// Every screen, the main one first.
pub fn screens() -> Vec<Screen> {
    use windows::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, HDC, HMONITOR, MONITORINFOEXW};
    use windows::Win32::UI::WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY};
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> windows::core::BOOL {
        unsafe { (*(found.0 as *mut Vec<HMONITOR>)).push(monitor) };
        windows::core::BOOL(1)
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut handles as *mut Vec<HMONITOR> as isize));
    }
    let text = |wide: &[u16]| String::from_utf16_lossy(&wide[..wide.iter().position(|&c| c == 0).unwrap_or(wide.len())]);
    let mut found: Vec<Screen> = handles
        .into_iter()
        .filter_map(|handle| unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(handle, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
                return None;
            }
            let device = text(&info.szDevice);
            let mut display = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            let path = EnumDisplayDevicesW(&HSTRING::from(device.as_str()), 0, &mut display, EDD_GET_DEVICE_INTERFACE_NAME)
                .as_bool()
                .then(|| text(&display.DeviceID))
                .filter(|path| !path.is_empty());
            let (mut dpi, mut dpi_y) = (96u32, 96u32);
            if GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).is_err() {
                dpi = 96;
            }
            Some(Screen {
                id: path.unwrap_or_else(|| device.clone()),
                number: device.trim_start_matches(r"\\.\DISPLAY").to_string(),
                monitor: info.monitorInfo.rcMonitor,
                work: info.monitorInfo.rcWork,
                dpi,
                main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            })
        })
        .collect();
    found.sort_by_key(|screen| !screen.main);
    found
}

/// Which screen the dock goes on for the `monitor` setting: "main" (or nothing) is Windows'
/// main screen; anything else is a screen's id. A screen that isn't there gives the main one;
/// the setting is kept, so the dock goes back when that screen is plugged in again.
pub fn choose_screen<'a>(screens: &'a [Screen], wanted: &str) -> Option<&'a Screen> {
    let wanted = wanted.trim();
    let main = screens.iter().find(|screen| screen.main).or(screens.first());
    if wanted.is_empty() || wanted.eq_ignore_ascii_case("main") {
        return main;
    }
    screens.iter().find(|screen| screen.id.eq_ignore_ascii_case(wanted)).or(main)
}

/// The dock's screen now: the chosen one if it's there, otherwise the main one, otherwise
/// (Windows can't say) the screen at 0,0.
pub fn dock_screen(wanted: &str) -> Screen {
    if let Some(screen) = choose_screen(&screens(), wanted) {
        return screen.clone();
    }
    let (monitor, dpi) = primary_monitor();
    Screen { id: String::new(), number: "1".into(), monitor, work: monitor, dpi, main: true }
}

/// A program's name as it gives it ("Google Chrome" for chrome.exe), from its version resource.
pub fn program_name(file: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    unsafe {
        let name = HSTRING::from(file);
        let size = GetFileVersionInfoSizeW(&name, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&name, None, size, data.as_mut_ptr() as *mut core::ffi::c_void).ok()?;
        let query = |path: &str| -> Option<(*const u16, usize)> {
            let mut at: *mut core::ffi::c_void = std::ptr::null_mut();
            let mut len = 0u32;
            let found = VerQueryValueW(data.as_ptr() as *const core::ffi::c_void, &HSTRING::from(path), &mut at, &mut len).as_bool();
            (found && !at.is_null() && len > 0).then_some((at as *const u16, len as usize))
        };
        // The file's own language and code page first, then US English as most programs have.
        let mut tables = Vec::new();
        if let Some((at, bytes)) = query(r"\VarFileInfo\Translation") {
            // Language and code page pairs, 4 bytes each (its length here is in bytes).
            let pairs = std::slice::from_raw_parts(at, bytes.min(64) / 4 * 2);
            tables.extend(pairs.chunks_exact(2).map(|pair| format!("{:04x}{:04x}", pair[0], pair[1])));
        }
        tables.extend(["040904b0".to_string(), "040904e4".to_string()]);
        tables.iter().find_map(|table| {
            let (at, len) = query(&format!(r"\StringFileInfo\{table}\FileDescription"))?;
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(at, len));
            let text = text.trim_end_matches('\0').trim().to_string();
            (!text.is_empty()).then_some(text)
        })
    }
}

/// A text file's contents, whatever it was saved as: UTF-16 or UTF-8 (with or without a
/// byte-order mark), or else this PC's own code page (older programs save `.url` files and
/// REGEDIT4 exports that way).
pub fn text_from_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let wide: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&wide);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
    unsafe {
        let needed = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        if needed <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut wide = vec![0u16; needed as usize];
        let written = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide));
        String::from_utf16_lossy(&wide[..written.max(0) as usize])
    }
}

/// The user's locale name ("en-US", "de-DE", …), for DirectWrite; "en-us" if Windows can't say.
pub fn locale_name() -> HSTRING {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut name = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    let len = unsafe { GetUserDefaultLocaleName(&mut name) };
    if len > 1 { HSTRING::from_wide(&name[..len as usize - 1]) } else { HSTRING::from("en-us") }
}

/// What to know about reaching the dock on this edge of this screen (Settings > Screen), and
/// whether Windows' taskbar is on that edge (then Settings > Screen offers its settings, where it
/// can be moved).
pub fn edge_note(screen: &Screen, edge: Edge) -> (Option<&'static str>, bool) {
    let taskbar_hides = auto_hide_bar_on(screen.monitor, edge);
    let taskbar_shown = !work_reaches_edge(screen, edge);
    let note = if monitor_beyond(screen.monitor, edge) {
        Some(match edge {
            Edge::Top => tr!("Another screen sits right above this one, so the pointer slides past the top edge instead of stopping there: the dock is hard to bring out with the mouse. Choose another screen or edge, or set a keyboard shortcut below."),
            Edge::Bottom => tr!("Another screen sits right below this one, so the pointer slides past the bottom edge instead of stopping there: the dock is hard to bring out with the mouse. Choose another screen or edge, or set a keyboard shortcut below."),
            Edge::Left => tr!("Another screen sits right beside this one on the left, so the pointer slides past that edge instead of stopping there: the dock is hard to bring out with the mouse. Choose another screen or edge, or set a keyboard shortcut below."),
            Edge::Right => tr!("Another screen sits right beside this one on the right, so the pointer slides past that edge instead of stopping there: the dock is hard to bring out with the mouse. Choose another screen or edge, or set a keyboard shortcut below."),
        })
    } else if taskbar_hides {
        Some(tr!("The taskbar also hides along this edge, so the two come out together. To give the dock the edge to itself, move the taskbar (Taskbar settings), or use a keyboard shortcut (below) to bring out just the dock."))
    } else if taskbar_shown {
        Some(tr!("The taskbar is on this edge: the dock sits beside it, and pushing the pointer against the screen's edge (across the taskbar) brings it out. To give the dock the edge to itself, move the taskbar (Taskbar settings)."))
    } else {
        None
    };
    (note, taskbar_hides || taskbar_shown)
}

/// The screen's work area reaches its own `edge`: no taskbar or other bar is shown on it.
pub fn work_reaches_edge(screen: &Screen, edge: Edge) -> bool {
    let (monitor, work) = (screen.monitor, screen.work);
    match edge {
        Edge::Top => work.top <= monitor.top,
        Edge::Bottom => work.bottom >= monitor.bottom,
        Edge::Left => work.left <= monitor.left,
        Edge::Right => work.right >= monitor.right,
    }
}

/// A taskbar (or other bar) that hides itself along this screen's `edge`.
fn auto_hide_bar_on(monitor: RECT, edge: Edge) -> bool {
    use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage};
    let side = match edge {
        Edge::Top => ABE_TOP,
        Edge::Bottom => ABE_BOTTOM,
        Edge::Left => ABE_LEFT,
        Edge::Right => ABE_RIGHT,
    };
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, uEdge: side, rc: monitor, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) != 0 }
}

/// True if another monitor touches this one's `edge` (anywhere along it): the pointer slides past
/// that edge instead of stopping there.
pub fn monitor_beyond(monitor: RECT, edge: Edge) -> bool {
    let (width, height) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    (1..8).any(|i| unsafe {
        let point = match edge {
            Edge::Top => POINT { x: monitor.left + width * i / 8, y: monitor.top - 1 },
            Edge::Bottom => POINT { x: monitor.left + width * i / 8, y: monitor.bottom },
            Edge::Left => POINT { x: monitor.left - 1, y: monitor.top + height * i / 8 },
            Edge::Right => POINT { x: monitor.right, y: monitor.top + height * i / 8 },
        };
        !MonitorFromPoint(point, MONITOR_DEFAULTTONULL).is_invalid()
    })
}

/// What Windows' own signal (`SHQueryUserNotificationState`) says, as far as the dock cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signal {
    /// Nothing that matters here.
    Quiet,
    /// "A full-screen program is running." Windows also says this when another program keeps an
    /// invisible, click-through window over the whole screen (overlays often do) and the desktop
    /// or the taskbar is in front, so on its own it decides nothing: it only confirms a maximized
    /// window that covers the screen.
    Busy,
    /// An exclusive-fullscreen game.
    Game,
    /// Presentation mode, which the user turns on.
    Presentation,
}

/// A window, as far as the fullscreen check cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Win {
    /// The desktop or a taskbar.
    shell: bool,
    /// Visible, and not cloaked by Windows (as the lock screen's window can be, left in front
    /// after unlocking).
    seen: bool,
    /// Clicks go through it to whatever is underneath (`WS_EX_TRANSPARENT`).
    click_through: bool,
    /// It covers the dock's whole screen.
    covers: bool,
    /// Maximized.
    zoomed: bool,
}

/// Why the dock stays out of the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fullscreen {
    Presentation,
    Game,
    /// A window over the whole screen: the one in front (`shown: None`) or the one Windows found
    /// at a spot on the screen (`Some(i)`); `confirmed` when it's maximized and Windows' signal is
    /// what says it's full-screen.
    Window { shown: Option<usize>, confirmed: bool },
}

/// The rules, from Windows' signal, the window in front (`None`: Windows says there's none) and
/// the windows showing at a few spots on the dock's screen. Those are found the way Windows finds
/// what a click lands on, so an overlay the pointer clicks through, or a fully see-through part
/// of one, is never among them; a full-screen window showing on the dock's screen is, even when
/// it isn't the one in front (a video on this screen while you work on another).
fn fullscreen_verdict(signal: Signal, front: Option<Win>, shown: &[Win]) -> Option<Fullscreen> {
    if signal == Signal::Presentation {
        return Some(Fullscreen::Presentation);
    }
    // The desktop or the taskbar in front: no full-screen game is, whatever Windows says.
    if signal == Signal::Game && !front.is_some_and(|front| front.shell) {
        return Some(Fullscreen::Game);
    }
    let full = |window: &Win| {
        // The desktop, a taskbar, a window nobody can see or one the pointer clicks through
        // isn't in the way.
        if window.shell || !window.seen || window.click_through || !window.covers {
            return None;
        }
        // A maximized window also covers the screen when the taskbar hides itself; that's not
        // full-screen unless Windows says so too.
        if !window.zoomed { Some(false) } else { (signal == Signal::Busy).then_some(true) }
    };
    if let Some(confirmed) = front.as_ref().and_then(full) {
        return Some(Fullscreen::Window { shown: None, confirmed });
    }
    shown.iter().enumerate().find_map(|(i, window)| full(window).map(|confirmed| Fullscreen::Window { shown: Some(i), confirmed }))
}

/// The window in front and where it is: enough to tell when that changes (two cheap questions,
/// where a look for a fullscreen program asks several).
pub fn front_window() -> (isize, [i32; 4]) {
    unsafe {
        let window = GetForegroundWindow();
        let mut rect = RECT::default();
        let _ = GetWindowRect(window, &mut rect);
        (window.0 as isize, [rect.left, rect.top, rect.right, rect.bottom])
    }
}

/// What fullscreen game, video or presentation is in front on this monitor, if any, in words
/// for the log. Windows' own signal catches exclusive fullscreen; the rectangle check catches
/// borderless-window games and fullscreen video, which the signal can miss. The rules are in
/// `fullscreen_verdict`.
pub fn fullscreen_in_front(monitor: RECT) -> Option<String> {
    let signal = match unsafe { SHQueryUserNotificationState() } {
        Ok(state) if state == QUNS_RUNNING_D3D_FULL_SCREEN => Signal::Game,
        Ok(state) if state == QUNS_PRESENTATION_MODE => Signal::Presentation,
        Ok(state) if state == QUNS_BUSY => Signal::Busy,
        _ => Signal::Quiet,
    };
    let in_front = unsafe { GetForegroundWindow() };
    let front = (!in_front.is_invalid()).then(|| describe_window(in_front, monitor));
    let showing: Vec<HWND> = windows_showing(monitor).into_iter().filter(|&window| window != in_front).collect();
    let shown: Vec<Win> = showing.iter().map(|&window| describe_window(window, monitor)).collect();
    Some(match fullscreen_verdict(signal, front, &shown)? {
        Fullscreen::Presentation => "a presentation".into(),
        Fullscreen::Game => "a fullscreen game".into(),
        Fullscreen::Window { shown, confirmed } => {
            let window = shown.map_or(in_front, |i| showing[i]);
            let place = if shown.is_some() { ", not the active one" } else { "" };
            let also = if confirmed { "; Windows says so too" } else { "" };
            format!("a fullscreen window ({} of {}{place}{also})", class_name(window), process_name(window))
        }
    })
}

/// The top-level window a click at `point` would land on is `window` (as Windows finds it: not
/// where another window covers it, nor where it's see-through).
pub fn window_under(point: POINT, window: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};
    unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) == window }
}

/// Show desktop (Win+D, or the far end of the taskbar) lifts the desktop over every ordinary
/// window and makes it the window in use, so a window resting at the bottom of them, as the dock
/// does behind windows, ends up under it. While that's so (the desktop in use and above
/// `window`), the place just above the desktop, as the window to go after: `HWND_TOP` if
/// nothing is above it. (Only then: a desktop above it for a moment, as when Explorer starts
/// again, isn't Show desktop.) Usually another window is in use, and the look ends there.
pub fn desktop_over(window: HWND) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GW_HWNDPREV, GetWindow, HWND_TOP};
    unsafe {
        let desktop = GetForegroundWindow();
        if desktop.is_invalid() || class_name(desktop) != "Progman" || !IsWindowVisible(desktop).as_bool() {
            return None;
        }
        let mut below = GetWindow(desktop, GW_HWNDNEXT).ok();
        // (Bounded, in case the windows change order while it looks.)
        for _ in 0..10_000 {
            match below {
                Some(next) if next == window => return Some(GetWindow(desktop, GW_HWNDPREV).unwrap_or(HWND_TOP)),
                Some(next) => below = GetWindow(next, GW_HWNDNEXT).ok(),
                None => return None,
            }
        }
        None
    }
}

/// Where `DesktopNews` sends its note, and which message it sends.
static DESKTOP_NEWS_TO: AtomicIsize = AtomicIsize::new(0);
static DESKTOP_NEWS_MESSAGE: AtomicU32 = AtomicU32::new(0);
/// When it last sent one (Windows' tick count, in ms): a note at most every quarter second, as
/// windows that keep changing places would otherwise send one for every change (see
/// `worth_telling`).
static DESKTOP_NEWS_SENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Hears windows change order while the desktop is the window in use (Show desktop lifting it
/// over them all, a dock resting behind windows included), so the dock can come up onto it at once
/// rather than at its next look. Windows posts the news to the dock afterwards (an out-of-context
/// event hook): nothing waits on the dock, and nothing of another program's is touched. (Show
/// desktop doesn't say the window in use changed; windows changing order, it does.) Stops when
/// dropped.
pub struct DesktopNews(HWINEVENTHOOK);

impl DesktopNews {
    pub fn start(to: HWND, message: u32) -> Option<DesktopNews> {
        DESKTOP_NEWS_TO.store(to.0 as isize, Ordering::Relaxed);
        DESKTOP_NEWS_MESSAGE.store(message, Ordering::Relaxed);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER, None, Some(desktop_news), 0, 0, flags) };
        if hook.is_invalid() {
            log_warn!("can't hear Show desktop at once; the dock looks 10 times a second instead");
            return None;
        }
        Some(DesktopNews(hook))
    }
}

impl Drop for DesktopNews {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

/// Whether the dock is told of windows changing order `since_last` ms after it last was. Several
/// changes come with one Show desktop, and the first may be told before the desktop is up: the one
/// that puts it over the dock always is.
fn worth_telling(since_last: u64, desktop_over_dock: impl FnOnce() -> bool) -> bool {
    since_last >= 250 || desktop_over_dock()
}

unsafe extern "system" fn desktop_news(_hook: HWINEVENTHOOK, _event: u32, window: HWND, _object: i32, _child: i32, _thread: u32, _time: u32) {
    use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
    // Only the top-level windows' order, and only while the desktop is in use.
    unsafe {
        if window != GetDesktopWindow() || class_name(GetForegroundWindow()) != "Progman" {
            return;
        }
    }
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    let to = HWND(DESKTOP_NEWS_TO.load(Ordering::Relaxed) as *mut c_void);
    if !worth_telling(now.saturating_sub(DESKTOP_NEWS_SENT.load(Ordering::Relaxed)), || desktop_over(to).is_some()) {
        return;
    }
    DESKTOP_NEWS_SENT.store(now, Ordering::Relaxed);
    if !to.is_invalid() {
        unsafe {
            let _ = PostMessageW(Some(to), DESKTOP_NEWS_MESSAGE.load(Ordering::Relaxed), WPARAM(0), LPARAM(0));
        }
    }
}

/// Hears things go into the Recycle Bin and come out of it, whichever program does it, so its icon
/// can follow at once. Explorer posts the news to the dock (shell change notifications): nothing
/// waits on the dock, no folder is watched and no drive is kept awake or in use. Stops when
/// dropped. An Explorer that restarts has forgotten it: start another.
pub struct BinNews(u32);

impl BinNews {
    pub fn start(to: HWND, message: u32) -> Option<BinNews> {
        use windows::Win32::UI::Shell::{
            FOLDERID_RecycleBinFolder, ILFree, SHCNE_CREATE, SHCNE_DELETE, SHCNE_EXTENDED_EVENT, SHCNE_UPDATEDIR, SHCNRF_NewDelivery, SHCNRF_ShellLevel,
            SHChangeNotifyEntry, SHChangeNotifyRegister, SHGetKnownFolderIDList,
        };
        // An "extended event" is what comes each time something is recycled or restored, or the bin
        // is emptied (often nothing else does); the rest say a file in the bin came or went.
        let events = SHCNE_EXTENDED_EVENT | SHCNE_CREATE | SHCNE_DELETE | SHCNE_UPDATEDIR;
        let id = unsafe {
            let bin = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None).inspect_err(|e| log_warn!("can't find the Recycle Bin: {}", e.message())).ok()?;
            let entry = SHChangeNotifyEntry { pidl: bin, fRecursive: true.into() };
            let id = SHChangeNotifyRegister(to, SHCNRF_ShellLevel | SHCNRF_NewDelivery, events.0 as i32, message, 1, &entry);
            ILFree(Some(bin));
            id
        };
        if id == 0 {
            log_warn!("can't hear the Recycle Bin change; the dock looks as it comes out instead");
            return None;
        }
        Some(BinNews(id))
    }

    /// Takes the news a message brings (Windows keeps it until it's taken). True: it was real.
    pub fn heard(wparam: WPARAM, lparam: LPARAM) -> bool {
        use windows::Win32::UI::Shell::{SHChangeNotification_Lock, SHChangeNotification_Unlock};
        unsafe {
            let held = SHChangeNotification_Lock(HANDLE(wparam.0 as *mut c_void), lparam.0 as u32, None, None);
            !held.is_invalid() && SHChangeNotification_Unlock(held).as_bool()
        }
    }
}

impl Drop for BinNews {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::Shell::SHChangeNotifyDeregister(self.0);
        }
    }
}

/// The top-level windows showing at three spots in the lower half of this monitor (away from
/// the dock and its pop-ups), found as Windows finds what a click there would land on; none of
/// the dock's own.
fn windows_showing(monitor: RECT) -> Vec<HWND> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowThreadProcessId, WindowFromPoint};
    let (width, height) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    let spots = [
        POINT { x: monitor.left + width / 4, y: monitor.top + height * 3 / 4 },
        POINT { x: monitor.left + width / 2, y: monitor.bottom - 2 },
        POINT { x: monitor.left + width * 3 / 4, y: monitor.top + height * 3 / 4 },
    ];
    let mut found: Vec<HWND> = Vec::with_capacity(spots.len());
    unsafe {
        let me = GetCurrentProcessId();
        for spot in spots {
            let window = GetAncestor(WindowFromPoint(spot), GA_ROOT);
            if window.is_invalid() || found.contains(&window) {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid != me {
                found.push(window);
            }
        }
    }
    found
}

/// A window, described for `fullscreen_verdict`.
fn describe_window(window: HWND, monitor: RECT) -> Win {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, WS_EX_TRANSPARENT};
    unsafe {
        let mut rect = RECT::default();
        let covers = GetWindowRect(window, &mut rect).is_ok()
            && rect.left <= monitor.left
            && rect.top <= monitor.top
            && rect.right >= monitor.right
            && rect.bottom >= monitor.bottom;
        Win {
            shell: matches!(class_name(window).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"),
            seen: IsWindowVisible(window).as_bool() && !cloaked(window),
            click_through: GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0,
            covers,
            zoomed: IsZoomed(window).as_bool(),
        }
    }
}

fn class_name(window: HWND) -> String {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    String::from_utf16_lossy(&class[..len])
}

/// The file name of the program a window belongs to ("vlc.exe"), or "?" if Windows won't say.
fn process_name(window: HWND) -> String {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return "?".into();
        };
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(path.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        if !ok {
            return "?".into();
        }
        let path = String::from_utf16_lossy(&path[..len as usize]);
        path.rsplit('\\').next().filter(|name| !name.is_empty()).unwrap_or("?").to_string()
    }
}

/// Windows has hidden this window without hiding it (cloaked): still "visible", never shown.
fn cloaked(window: HWND) -> bool {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    let mut value = 0u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut value as *mut u32 as *mut c_void, size_of::<u32>() as u32) }.is_ok() && value != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_coming_over_the_dock_is_always_told() {
        assert!(worth_telling(250, || false) && worth_telling(3, || true));
        assert!(!worth_telling(249, || false)); // windows trading places, the dock where it was
        assert!(worth_telling(60_000, || unreachable!())); // (nothing to look at then)
    }

    #[test]
    fn the_administrator_notice_is_only_for_rights_the_desktop_doesnt_have() {
        use Rights::*;
        // Started the normal way: nothing to say, whatever else is known.
        assert_eq!(Rights::judge(false, Some(false), None), Normal);
        assert_eq!(Rights::judge(false, None, Some(true)), Normal);
        // "Run as administrator" (Windows raised it; Explorer runs without): the notice.
        assert_eq!(Rights::judge(true, Some(true), Some(false)), AboveDesktop);
        // The same before Explorer's desktop is there to ask: judged by how it got its rights.
        assert_eq!(Rights::judge(true, Some(true), None), AboveDesktop);
        // User Account Control off (or the built-in Administrator account): every program runs
        // as administrator, Explorer too, and drops work. No notice, whether the dock starts
        // before the desktop (at sign-in) or after it (a double-click).
        assert_eq!(Rights::judge(true, Some(false), None), LikeDesktop);
        assert_eq!(Rights::judge(true, Some(false), Some(true)), LikeDesktop);
        // Explorer decides when it's there: another account's administrator copy started on an
        // ordinary desktop still gets the notice; one raised on a desktop that runs as
        // administrator anyway doesn't.
        assert_eq!(Rights::judge(true, Some(false), Some(false)), AboveDesktop);
        assert_eq!(Rights::judge(true, Some(true), Some(true)), LikeDesktop);
        // Nothing known about either: the notice, as before.
        assert_eq!(Rights::judge(true, None, None), AboveDesktop);
    }

    #[test]
    fn messages_leave_out_windows_error_numbers() {
        assert_eq!(
            plain("Your dock's file can't be opened right now: The process cannot access the file because it is being used by another process. (os error 32)"),
            "Your dock's file can't be opened right now: The process cannot access the file because it is being used by another process."
        );
        assert_eq!(plain("Couldn't open it: Access is denied. (0x80070005)."), "Couldn't open it: Access is denied.");
        assert_eq!(plain("Icon size (in pixels) stays (os error x) as is"), "Icon size (in pixels) stays (os error x) as is");
        assert_eq!(plain("unclosed (os error 5"), "unclosed (os error 5");
    }

    #[test]
    fn a_process_memory_is_read_with_only_the_right_to_query_it() {
        // The About page asks Windows for no more than PROCESS_QUERY_LIMITED_INFORMATION.
        let mb = process_private_mb(std::process::id(), false).expect("memory of a process, without the right to read its memory");
        assert!(mb > 0.5 && mb < 4096.0, "{mb} MB");
        // A watchdog must be a desktop-dock.exe: this is the test program.
        assert_eq!(process_private_mb(std::process::id(), true), None);
    }

    // A window for the fullscreen rules: an ordinary one unless changed.
    fn win() -> Win {
        Win { shell: false, seen: true, click_through: false, covers: false, zoomed: false }
    }
    fn desktop() -> Win {
        Win { shell: true, covers: true, ..win() }
    }
    fn taskbar() -> Win {
        Win { shell: true, ..win() }
    }

    #[test]
    fn over_the_desktop_or_the_taskbar_nothing_is_fullscreen_whatever_windows_signals() {
        // An invisible, click-through window over the whole screen (as overlays keep open) makes
        // Windows signal "busy" whenever the desktop or the taskbar is in front. Finding what a
        // click would land on passes through it, so the spots show the desktop, the taskbar or
        // ordinary windows.
        for signal in [Signal::Quiet, Signal::Busy, Signal::Game] {
            assert_eq!(fullscreen_verdict(signal, Some(desktop()), &[desktop(), taskbar()]), None, "desktop, {signal:?}");
            assert_eq!(fullscreen_verdict(signal, Some(taskbar()), &[win(), taskbar(), desktop()]), None, "taskbar, {signal:?}");
        }
    }

    #[test]
    fn windows_busy_signal_only_confirms_a_maximized_window_that_covers_the_screen() {
        // An always-on-top overlay makes Windows signal "busy" over ordinary windows too.
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(win()), &[win(), taskbar()]), None, "an ordinary window in front");
        assert_eq!(fullscreen_verdict(Signal::Busy, None, &[desktop()]), None, "no window in front");
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(Win { covers: true, seen: false, ..win() }), &[]), None, "one nobody can see");
        // A maximized window covering the screen (the taskbar hides itself): only with the signal.
        let maximized = Win { covers: true, zoomed: true, ..win() };
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(maximized), &[maximized]), None, "maximized, no signal");
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(maximized), &[]), Some(Fullscreen::Window { shown: None, confirmed: true }), "maximized, Windows says busy");
    }

    #[test]
    fn a_window_over_the_whole_screen_is_fullscreen_unless_clicks_go_through_it() {
        let cover = Win { covers: true, ..win() };
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(cover), &[]), Some(Fullscreen::Window { shown: None, confirmed: false }), "a borderless video or game");
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(cover), &[]), Some(Fullscreen::Window { shown: None, confirmed: false }));
        let overlay = Win { covers: true, click_through: true, ..cover };
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(overlay), &[desktop()]), None, "an overlay in front");
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(overlay), &[overlay, win()]), None, "an overlay, Windows says busy");
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(Win { covers: true, seen: false, ..win() }), &[]), None, "hidden or cloaked");
    }

    #[test]
    fn a_fullscreen_window_showing_on_the_screen_counts_though_another_is_in_front() {
        // A video on this screen while you work on another, one kept on top, or one Windows
        // wouldn't let come to the front: found at the spots on the screen.
        let full = Win { covers: true, ..win() };
        let maximized = Win { zoomed: true, ..full };
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(desktop()), &[full]), Some(Fullscreen::Window { shown: Some(0), confirmed: false }));
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(win()), &[win(), full]), Some(Fullscreen::Window { shown: Some(1), confirmed: false }));
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(desktop()), &[taskbar(), maximized]), Some(Fullscreen::Window { shown: Some(1), confirmed: true }));
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(win()), &[maximized]), None, "maximized, no signal");
        assert_eq!(fullscreen_verdict(Signal::Busy, Some(win()), &[win(), taskbar()]), None, "nothing covering shows");
    }

    #[test]
    fn exclusive_games_and_presentation_mode_keep_the_dock_away() {
        assert_eq!(fullscreen_verdict(Signal::Game, Some(win()), &[]), Some(Fullscreen::Game));
        assert_eq!(fullscreen_verdict(Signal::Game, None, &[]), Some(Fullscreen::Game), "no window in front");
        // Presentation mode is the user's own setting: it holds even over the desktop.
        assert_eq!(fullscreen_verdict(Signal::Presentation, Some(desktop()), &[desktop()]), Some(Fullscreen::Presentation));
        assert_eq!(fullscreen_verdict(Signal::Presentation, None, &[]), Some(Fullscreen::Presentation));
        assert_eq!(fullscreen_verdict(Signal::Quiet, Some(win()), &[win()]), None, "an ordinary window, nothing signalled");
    }

    fn screen(id: &str, main: bool, left: i32) -> Screen {
        let rect = RECT { left, top: 0, right: left + 1920, bottom: 1080 };
        Screen { id: id.into(), number: id.into(), monitor: rect, work: rect, dpi: 96, main }
    }

    #[test]
    fn text_files_read_right_however_they_were_saved() {
        let text = "Caf\u{e9} [InternetShortcut]";
        assert_eq!(text_from_bytes(text.as_bytes()), text, "UTF-8");
        let with_bom: Vec<u8> = [0xEF, 0xBB, 0xBF].into_iter().chain(text.bytes()).collect();
        assert_eq!(text_from_bytes(&with_bom), text, "UTF-8 with a byte-order mark");
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(text_from_bytes(&utf16), text, "UTF-16");
        // "Café" in Western European ANSI (0xE9 for é) isn't valid UTF-8: the code page decodes
        // it. On a PC set to Western European that's "Café"; elsewhere it's still readable text.
        let ansi = b"Caf\xe9 [InternetShortcut]";
        let decoded = text_from_bytes(ansi);
        assert!(decoded.starts_with("Caf") && decoded.ends_with("[InternetShortcut]") && !decoded.contains('\u{fffd}'), "{decoded}");
    }

    #[test]
    fn the_dock_goes_on_the_chosen_screen_or_else_the_main_one() {
        let screens = [screen(r"\\?\DISPLAY#GSM5B09#1", true, 0), screen(r"\\?\DISPLAY#DEL40A3#2", false, 1920)];
        assert_eq!(choose_screen(&screens, "main").unwrap().left_id(), "GSM", "main");
        assert_eq!(choose_screen(&screens, "").unwrap().left_id(), "GSM", "nothing set: main");
        assert_eq!(choose_screen(&screens, r"\\?\display#del40a3#2").unwrap().left_id(), "DEL", "by id, any case");
        assert_eq!(choose_screen(&screens, r"\\?\DISPLAY#ACR0000#9").unwrap().left_id(), "GSM", "unplugged: main");
        assert!(choose_screen(&[], "main").is_none());
        let no_main = [screen("a", false, 0)];
        assert_eq!(choose_screen(&no_main, "main").unwrap().id, "a", "Windows names no main screen: the first");
    }

    impl Screen {
        fn left_id(&self) -> &str {
            &self.id[self.id.find('#').map_or(0, |i| i + 1)..][..3]
        }
    }

    #[test]
    fn this_pc_has_a_main_screen_with_a_work_area_inside_it() {
        let screens = screens();
        assert!(!screens.is_empty());
        let main = &screens[0];
        assert!(main.main, "the main screen comes first: {screens:?}");
        assert!(main.work.left >= main.monitor.left && main.work.top >= main.monitor.top);
        assert!(main.work.right <= main.monitor.right && main.work.bottom <= main.monitor.bottom);
        assert!(main.dpi >= 96);
    }

    #[test]
    fn presence_is_corrected_from_a_direct_look() {
        let mut presence = Presence::default();
        presence.session_event(WTS_SESSION_LOCK);
        presence.display_state(0);
        assert!(presence.away());
        presence.correct(Some((true, false)), true);
        assert!(presence.away(), "still locked: input on the lock screen doesn't count");
        presence.correct(Some((false, false)), false);
        assert!(presence.away(), "unlocked, but the display is off and nobody has touched anything");
        presence.correct(Some((false, false)), true);
        assert!(!presence.away(), "unlocked and someone moved the mouse: back");
        presence.display_state(0);
        presence.correct(None, true);
        assert!(!presence.away(), "Windows can't say about the session: input alone brings it back");
    }

    #[test]
    fn locking_pauses_and_unlocking_resumes() {
        let mut presence = Presence::default();
        assert!(!presence.away());
        presence.session_event(WTS_SESSION_LOCK);
        assert!(presence.away());
        presence.session_event(WTS_SESSION_UNLOCK);
        assert!(!presence.away());
    }

    #[test]
    fn display_off_pauses_but_dimmed_does_not() {
        let mut presence = Presence::default();
        presence.display_state(2);
        assert!(!presence.away(), "dimmed is still visible");
        presence.display_state(0);
        assert!(presence.away());
        presence.display_state(1);
        assert!(!presence.away());
    }

    #[test]
    fn every_reason_must_clear_before_resuming() {
        let mut presence = Presence::default();
        presence.session_event(WTS_SESSION_LOCK);
        presence.display_state(0);
        presence.display_state(1);
        assert!(presence.away(), "display back on, but still locked");
        presence.session_event(WTS_SESSION_UNLOCK);
        assert!(!presence.away());
    }

    #[test]
    fn switching_users_or_remote_desktop_away_and_back() {
        let mut presence = Presence::default();
        presence.session_event(WTS_CONSOLE_DISCONNECT);
        assert!(presence.away());
        presence.session_event(WTS_REMOTE_CONNECT);
        assert!(!presence.away(), "now on a remote screen");
        presence.session_event(WTS_REMOTE_DISCONNECT);
        presence.session_event(WTS_CONSOLE_CONNECT);
        assert!(!presence.away(), "back at the computer");
    }

    #[test]
    fn unlocking_means_the_display_is_on_even_if_its_own_message_was_missed() {
        // Modern Standby: display off, locked; the display-on message lost on the way back.
        let mut presence = Presence::default();
        presence.display_state(0);
        presence.session_event(WTS_SESSION_LOCK);
        presence.session_event(WTS_SESSION_UNLOCK);
        assert!(!presence.away(), "someone unlocked, so they can see the screen");
        presence.display_state(0);
        presence.session_event(WTS_REMOTE_CONNECT);
        assert!(!presence.away(), "connecting from another PC: that screen is on");
    }
}
