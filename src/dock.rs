//! The dock window: show/hide behaviour, hover and click handling, and drawing.
//! The arithmetic lives in `layout` and `motion`, where it's unit-tested.

use crate::chrome;
use crate::config::{self, ChangeWatch, Config, DockLook, DockSettings, DockStyle, Edge, HoverGlow, HoverMove, HoverZoom, ItemConfig, LaunchEffect, StayOut};
use crate::config::{Kind, View};
use crate::effects::{self, Move, Pose};
use crate::folder;
use crate::skin::{self, Rgba, Skin};
use crate::update;
use crate::heal;
use crate::hotkey;
use crate::tray;
use crate::home::Home;
use crate::icons::{self, IconLoader, IconSource, IconWorker, Job, Part};
use crate::layout::{self, DragZone, Layout, Wave};
use crate::motion::{self, ClickGuard, DoubleClick, Dwell, Push};
use crate::render::Renderer;
use crate::resize::Resize;
use crate::drop;
use crate::pickers::{self, Pick};
use crate::popup;
use crate::edit::{self, Spot};
use crate::removed::{self, Removed};
use crate::store::{self, Mode, Saves, Store};
use crate::{launch, places, system};
use crate::{log_info, log_warn};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{FindCloseChangeNotification, FindNextChangeNotification};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::Ole::{OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ELLIPSE, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_OPACITY_MASK_CONTENT_GRAPHICS, D2D1_ROUNDED_RECT, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1LinearGradientBrush, ID2D1PathGeometry,
    ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_FAR, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WHOLE_WORD,
    DWRITE_WORD_WRAPPING_WRAP, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetDoubleClickTime, HOT_KEY_MODIFIERS, RegisterHotKey, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEMOUSE,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    ASFW_ANY, AllowSetForegroundWindow, GetMessageW, GetWindowRect, HTCLIENT, HWND_BOTTOM, HWND_TOPMOST, IDC_ARROW, IDC_SIZENS, IDC_SIZEWE, KillTimer, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE,
    IDYES, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PBT_APMRESUMEAUTOMATIC,
    PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, PM_REMOVE, PeekMessageW, PostMessageW, ENDSESSION_LOGOFF, WM_ENDSESSION,
    PostQuitMessage, QS_ALLINPUT, RegisterClassExW, SM_CXDRAG, SM_CYDRAG, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
    SWP_NOSIZE, SWP_SHOWWINDOW, SetCoalescableTimer, SetCursor, SetCursorPos, SetLayeredWindowAttributes, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    SetMenuDefaultItem, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN, TrackPopupMenuEx,
    TranslateMessage, WM_APP, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_CAPTURECHANGED, WM_HOTKEY, WM_INPUT, WM_MOUSEACTIVATE, WM_MOUSEFIRST, WM_MOUSEHWHEEL, WM_MOUSELAST, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER,
    MF_GRAYED, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

/// From winuser.h; the windows crate files it under Common Controls.
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_POLL: usize = 1;
/// One-shot: the recheck after display, DPI, Explorer, sleep or unlock changes (see `recheck`).
const TIMER_RECHECK: usize = 2;
/// One-shot: dock.toml's second look, to be sure it has finished being saved.
const TIMER_CONFIG: usize = 3;
/// One-shot: the undo strip's time is up.
const TIMER_STRIP: usize = 4;
/// One-shot: read dock.toml again after something held it (antivirus, a sync app).
const TIMER_READ_RETRY: usize = 5;
/// Every hour: a line in the log with what the dock is using (memory, handles, GDI and USER
/// objects), so a slow leak in real use shows up in the log.
const TIMER_HEALTH: usize = 7;
const HEALTH_EVERY_MS: u32 = 60 * 60 * 1000;
/// The daily check for a new version (when ticked): a minute and a half after the dock starts
/// (unless it was checked today already), then once a day; telling about one found, again in a
/// while if it couldn't come out to say so (a full-screen game, nobody there).
const TIMER_UPDATES: usize = 9;
const TIMER_UPDATE_TELL: usize = 10;
/// Staying out, resting: a moment later, the drawing buffer goes and the heaps hand back their
/// free space, as when it hides (Windows keeps the picture on screen).
const TIMER_REST_TIDY: usize = 11;
const REST_TIDY_MS: u32 = 2000;
/// One-shot: opening with a double click, one click has had its double-click time with no second
/// press: the item says how to open it, in place of its name.
const TIMER_LONE_CLICK: usize = 12;
/// A folder showing what's inside that hasn't answered by then says it isn't answering (the
/// answer still shows if it comes).
const TIMER_FOLDER_SLOW: usize = 13;
/// The tray icon wasn't taken (Explorer busy just after signing in): asked again this often, a
/// few times, besides whenever Explorer says it has started.
const TIMER_TRAY_RETRY: usize = 14;
/// The pointer resting on a row of a folder's list (`list_point`) for Windows' menu delay.
const TIMER_LIST_POINT: usize = 15;
/// One-shot: Windows said the Recycle Bin changed; the dock looks at it (see `BinChecks`).
const TIMER_BIN: usize = 16;
/// An end of the dock let go of: how many icons that gives has been shown long enough; and the
/// dock has settled at its new length.
const TIMER_LENGTH_SHOWN: usize = 17;
const TIMER_LENGTH_SETTLED: usize = 18;
const TRAY_RETRY_MS: u32 = 2000;
const TRAY_TRIES: u32 = 15;
const FOLDER_SLOW_MS: u32 = 1500;
/// A folder's pop-up gliding to where the wheel or its scroll bar sends it: each frame, this
/// share of the way left per second (as 1 - e^(-rate x seconds)): a row in about a fifth of a
/// second, a page a little longer, slowing as it settles.
const POPUP_SCROLL_RATE: f32 = 20.0;
/// A folder's icons are kept apart from the dock's, and the lot is cleared past this many.
const FOLDER_ICONS_KEEP: usize = 2000;
/// Scrolling: how long the icons take to glide to where an arrow or the wheel sends them.
const SCROLL_GLIDE: Duration = Duration::from_millis(200);
/// Scrolling: how long an arrow's glow takes to come up under the pointer, and to fade once
/// the pointer leaves (ms).
const ARROW_GLOW_IN: u64 = 120;
const ARROW_GLOW_OUT: u64 = 260;
/// The dock's ends, where they can be dragged: how long the line that says so takes to come up
/// under the pointer and to fade (ms).
const GRIP_FADE: u64 = 140;
/// An end let go of: how long the number of icons stays beside it, and takes to fade (ms).
const LENGTH_SHOWN_MS: u32 = 700;
const LENGTH_FADE: u64 = 260;
/// One notch of the mouse wheel, as Windows counts it (WHEEL_DELTA).
const WHEEL_NOTCH: i32 = 120;
/// A drag held on an arrow moves the icons one along this often (the first time after this long,
/// so passing over an arrow scrolls nothing).
const DRAG_SCROLL_EVERY: Duration = Duration::from_millis(400);
/// On a side, the space between the icons and their names (in pixels at 100%).
const SIDE_TEXT_GAP: f32 = 8.0;
/// Staying out but sent away by a full-screen program: how often it looks whether it can come back.
const COME_BACK_EVERY: Duration = Duration::from_secs(1);
/// A pointer seen to move with no word from the mouse this long around it can't push past the
/// edge (see `check_pointer_kind`). The mouse's word comes within a few milliseconds.
const POINTER_KIND_AFTER: Duration = Duration::from_millis(50);
/// Raw input's "button went down" flags, for all five buttons (RI_MOUSE_*_DOWN).
const RAW_BUTTONS_DOWN: u16 = 0x0001 | 0x0004 | 0x0010 | 0x0040 | 0x0100;
const UPDATES_FIRST_MS: u32 = 90 * 1000;
const UPDATES_EVERY_MS: u32 = 24 * 60 * 60 * 1000;
const UPDATE_TELL_AGAIN_MS: u32 = 10 * 60 * 1000;
/// One-shot: the very first start's welcome, once the icons are in (see `welcome`).
const TIMER_WELCOME: usize = 8;
const WELCOME_AFTER_MS: u32 = 800;
/// How long the welcome keeps the dock out, unless the pointer goes to it.
const WELCOME_FOR: Duration = Duration::from_secs(8);
/// While nobody's there (polling paused): a look once a minute in case "they're back" was missed.
const TIMER_PRESENCE: usize = 6;
const PRESENCE_CHECK_MS: u32 = 60_000;
/// Missing items and placeholder icons get a second look at most this often when the dock comes
/// out (see `recheck_missing`).
const MISSING_RECHECK_EVERY: Duration = Duration::from_secs(5 * 60);
/// Placeholder icons are tried again this many times after starting or waking, so one that
/// never loads isn't tried for ever.
const PLACEHOLDER_RETRIES: u32 = 3;
/// dock.toml held by another program (antivirus, a sync app): tried again quickly this many
/// times, then every few seconds for as long as it takes. Only a file that stays unreadable
/// this long is worth a word; one that frees up sooner is just read.
const READ_RETRIES: u32 = 5;
const READ_RETRY_MS: u32 = 400;
const READ_RETRY_SLOW_MS: u32 = 3000;
const UNREADABLE_TELL_AFTER: Duration = Duration::from_secs(15);
/// How long the "Removed X · Undo" strip stays (the dock stays out meanwhile). Undo lasts as
/// long as the strip; after that, Put back is the way to return a removed item.
const STRIP_FOR: Duration = Duration::from_secs(6);
/// Shown when a drag meets a locked dock.
const LOCKED_NOTICE: &str = n!("Icons are locked (right-click > Lock icons to unlock)");
/// Shown when one of the dock's own icons is dragged while locked.
const LOCKED_ICON_NOTICE: &str = n!("Icons are locked (hold Ctrl to move one, or right-click > Lock icons to unlock)");
/// Shown in place of an item's name after one click on it, when items open with a double click.
const DOUBLE_CLICK_HINT: &str = n!("Double-click to open");
/// After a drop into a group's pop-up it stays this long, so you see where the icon landed...
const SETTLE_HOLD: Duration = Duration::from_millis(600);
/// ...and a closing pop-up fades out over this long (at once with Windows' animations off).
const POPUP_FADE: Duration = Duration::from_millis(180);
/// How long the pointer may be away from an open group (and the dock) before it closes.
const GROUP_CLOSE_GRACE: Duration = Duration::from_millis(500);
/// A whole group dragged off the dock goes only after it's been held there this long.
const GROUP_HOLD: Duration = Duration::from_secs(1);
/// The small icons on a group's tile, as a share of the tile's size when pointed at.
const PREVIEW_FRACTION: f32 = 0.36;
/// Held over a group while dragging an icon, it springs open to place the icon exactly.
const SPRING_OPEN: Duration = Duration::from_millis(600);
/// What right-click → New group calls it (rename it in Properties), in the language in use.
const NEW_GROUP_NAME: &str = n!("New group");
/// Changes like these often come in bursts; one recheck runs once they've settled.
const RECHECK_DELAY_MS: u32 = 3000;
/// dock.toml is reloaded once its date stays the same this long (an editor may still be writing).
const CONFIG_SETTLE_MS: u32 = 500;
const MENU_EXIT: usize = 2;
const MENU_RESTORE: usize = 5;
const MENU_EMPTY_BIN: usize = 6;
const MENU_REMOVE: usize = 9;
const MENU_LOCK: usize = 10;
const MENU_ICON_CHOOSE: usize = 11;
const MENU_ADD_FILES: usize = 14;
const MENU_ADD_FOLDER: usize = 15;
const MENU_ADD_SEPARATOR: usize = 16;
const MENU_ADD_BIN: usize = 17;
const MENU_SETTINGS: usize = 18;
const MENU_PROPERTIES: usize = 19;
const MENU_NEW_GROUP: usize = 20;
const MENU_UNGROUP: usize = 21;
const MENU_OPEN_LOCATION: usize = 22;
const MENU_AUTO_HIDE: usize = 23;
/// The tray icon's menu: bring the dock out (never sends it back, unlike a click).
const MENU_SHOW_DOCK: usize = 24;
/// Move to group ▸: one entry per group on the dock.
const MENU_TO_GROUP: usize = 200;
/// Add ▸ Windows item ▸ (one entry per places::all() entry, from here).
const MENU_ADD_WINDOWS: usize = 400;
/// Put back: one id per Recently removed entry shown, from here up.
const MENU_PUT_BACK: usize = 100;
const PUT_BACK_SHOWN: usize = 10;
/// Posted by the icon worker when icons are ready.
const WM_APP_ICONS: u32 = WM_APP + 1;
/// Posted when the Recycle Bin check finishes.
const WM_APP_BIN: u32 = WM_APP + 2;
// Test-only messages (WM_APP+91…99) are answered only by development builds (home::is_dev_build).
/// Test only: write what the dock shows now to %TEMP%\desktop-dock-test-state.json before
/// answering, so a test can check what a person would see (see `test_state`).
const WM_APP_TEST_STATE: u32 = WM_APP + 91;
/// Test only: log where every icon is on screen, so a test can drag to it.
const WM_APP_TEST_WHERE: u32 = WM_APP + 98;
/// Test only: crash on purpose, to prove the watchdog restarts the dock
/// (wparam 1: as a Windows exception rather than a Rust abort, to check it's logged).
const WM_APP_TEST_CRASH: u32 = WM_APP + 99;
/// Test only: stop responding for good, to prove the watchdog notices.
const WM_APP_TEST_HANG: u32 = WM_APP + 94;
/// Test only: log what the dock is holding, so a test can see what grows.
const WM_APP_TEST_STATS: u32 = WM_APP + 93;
/// Test only: run a message loop of its own for wparam seconds, as an
/// open menu or a Yes/No question does, to prove the watchdog doesn't take that for a hang.
const WM_APP_TEST_MODAL: u32 = WM_APP + 92;
/// Test only: open and close the first group wparam times, in a row.
const WM_APP_TEST_GROUP: u32 = WM_APP + 97;
/// Test only: point at item wparam (nothing, if it's past the end), as
/// the mouse would: it zooms, shows its name and glows.
const WM_APP_TEST_HOVER: u32 = WM_APP + 95;
/// Test only: click item wparam (a program or file), as the mouse would.
const WM_APP_TEST_LAUNCH: u32 = WM_APP + 96;
/// Posted after emptying the Recycle Bin, to check it again straight away.
const WM_APP_RECHECK_BIN: u32 = WM_APP + 3;
/// Asks for a self-healing pass (posted when a launch finds its program has moved).
const WM_APP_HEAL: u32 = WM_APP + 4;
/// Posted when a self-healing pass finishes.
const WM_APP_HEALED: u32 = WM_APP + 5;
/// Posted when a launch fails (wparam = item, lparam = generation): the item shakes.
const WM_APP_LAUNCH_FAILED: u32 = WM_APP + 6;
/// Posted by a drop, to add what was dropped once Windows' drop call has returned.
const WM_APP_DROPPED: u32 = WM_APP + 7;
/// Posted when a chooser (in its helper process) has been answered or closed.
const WM_APP_PICKED: u32 = WM_APP + 8;
/// The settings window saved dock.toml: reload now (sent by settings.rs; keep the number).
const WM_APP_RELOAD_NOW: u32 = WM_APP + 9;
/// The settings window changed something you can see: come out for a moment to show it.
const WM_APP_PEEK: u32 = WM_APP + 10;
/// The settings window: a Look slider is moving. Show its value now, without saving it
/// (wparam: which, in settings.rs' PREVIEWED order; lparam: the value × 10).
const WM_APP_PREVIEW: u32 = WM_APP + 11;
/// Posted when the second look at missing items finishes (wparam 1: one of them is back).
const WM_APP_MISSING_CHECKED: u32 = WM_APP + 12;
/// Posted when the look at the icons' files finishes (see `check_icon_stamps`).
const WM_APP_STAMPS_CHECKED: u32 = WM_APP + 13;
/// The update check helper finished (see `check_for_updates`).
const WM_APP_UPDATES_CHECKED: u32 = WM_APP + 14;
/// Windows changed order with the desktop in use (`system::DesktopNews`): Show desktop may have
/// lifted it over a dock resting behind windows.
const WM_APP_DESKTOP_NEWS: u32 = WM_APP + 15;
/// A folder showing what's inside has been read (see `folder::read_in_background`).
const WM_APP_FOLDER: u32 = WM_APP + 16;
/// The tray icon was clicked or right-clicked (see tray.rs).
const WM_APP_TRAY: u32 = WM_APP + 17;
/// Something went into the Recycle Bin or came out of it (see `system::BinNews`).
const WM_APP_BIN_NEWS: u32 = WM_APP + 18;
/// A length chosen by dragging an end of the dock is in dock.toml, or couldn't be saved.
const WM_APP_LENGTH_SAVED: u32 = WM_APP + 19;
/// After that news, how long the dock looks quickly for the desktop being lifted over it. News
/// that keeps coming (no quiet second between) gets that many looks in a row, then a rest.
const DESKTOP_WATCH_FOR: Duration = Duration::from_millis(600);
const DESKTOP_NEWS_QUIET: Duration = Duration::from_secs(1);
const DESKTOP_WATCHES_IN_A_ROW: u32 = 3;
const DESKTOP_WATCH_REST: Duration = Duration::from_secs(8);
/// How long a look for a fullscreen program stands, while the window in front stays put.
const FULLSCREEN_LOOK_AGAIN: Duration = Duration::from_secs(1);
/// How often, at most, the dock looks for programs updated since their icons were made.
const STAMP_CHECK_EVERY: Duration = Duration::from_secs(30);
/// How long the dock stays out after the settings window's last change.
const PEEK_FOR: Duration = Duration::from_secs(3);
/// How long the dock stays out after the keyboard shortcut, unless the pointer goes to it.
const SUMMON_FOR: Duration = Duration::from_secs(5);
/// A release counts as missed once the button has been up this long without the dock hearing
/// of it. Windows shows the button up a moment before the release reaches the dock, so a look
/// in between mustn't take a release that's on its way for a missed one (a drag would then be
/// cancelled instead of dropped).
const MISSED_RELEASE_AFTER: Duration = Duration::from_millis(150);
/// The keyboard shortcut's id with RegisterHotKey.
const HOTKEY_ID: i32 = 1;
const SHAKE: Duration = Duration::from_millis(450);
/// Zoom-size icons are made when an icon is first hovered; only this many are kept.
const ZOOM_KEEP: usize = 6;
/// Magnifying, the icons beside the pointer need theirs too.
const ZOOM_KEEP_MAGNIFIED: usize = 10;
/// The Recycle Bin is checked when the dock appears, at most this often (it may wake drives).
const BIN_CHECK_EVERY: Duration = Duration::from_secs(10);
/// After Windows says it changed, the dock looks this soon (so deleting several files is one
/// look), and at most this often while the news keeps coming.
const BIN_SETTLE: Duration = Duration::from_millis(300);
const BIN_NEWS_EVERY: Duration = Duration::from_secs(2);
/// Ending, the dock waits this long for a change still being saved: as long as a save waits for
/// another window's, and a moment for its own (Windows, ending the session, gives five).
const LAST_SAVE_WAIT: Duration = Duration::from_millis(4_500);
/// How often in a row it's looked at again when Windows can't answer: 4 s after, then 8, 16, 32
/// and 64.
const BIN_RETRIES: u32 = 5;
const BOUNCE: Duration = Duration::from_millis(700);
/// The glow's colour when Windows doesn't say what its accent colour is: a soft blue.
const DEFAULT_GLOW: [f32; 3] = [0.35, 0.65, 1.0];
/// The Glow pulse launch effect: up quickly, then fading.
const PULSE: Duration = Duration::from_millis(700);
/// A hover movement starts once the pointer has rested on an icon this long, so passing over the
/// dock sets nothing off.
const MOVE_AFTER: Duration = Duration::from_millis(110);
/// A click's movement taking over from a hover movement: that one eases out over this long.
const MOVE_FADES: Duration = Duration::from_millis(180);
/// How long the hover glow stays after the pointer has moved on (with `afterglow`), in ms.
const AFTERGLOW: u64 = 1200;
/// Windows changed its accent colour (sent to top-level windows).
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const LINGER_AT_START: Duration = Duration::from_millis(1500);
/// How often to check whether dock.toml was saved, when Windows can't tell the dock (one
/// file-date lookup a second). When it can, a slow check stays on as a safety net.
const CONFIG_CHECK: Duration = Duration::from_secs(1);
const CONFIG_CHECK_WATCHED: Duration = Duration::from_secs(10);

thread_local! {
    static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) };
}

/// Things that must happen outside the dock's borrow, because they can run a nested
/// message loop (menus, message boxes) or should not block it (launching).
enum Action {
    /// The item, and where it sits (index and layout generation) for a failure cue.
    Launch(ItemConfig, usize, u64),
    /// Where to open it, and the item under the pointer (its menu can add item actions).
    Menu(POINT, Option<usize>),
    Error(String),
    /// dock.toml couldn't be read or has an error: the dock carries on as it was.
    FileError(String),
    /// A program dropped onto another: ask before replacing (index, its label, the new one).
    ConfirmReplace(usize, String, ItemConfig),
    /// Right-click on an item in an open group's pop-up: where, the group, the item.
    ChildMenu(POINT, usize, usize),
    /// Right-click on something in a folder's pop-up: where, the folder's item, which list (0: its
    /// own; 1 and on: those beside it), which one.
    FolderMenu(POINT, usize, usize, usize),
    /// Right-click on the tray icon: where.
    TrayMenu(POINT),
    /// Test only: a message loop of its own for this many seconds (WM_APP_TEST_MODAL).
    TestModal(u64),
}

struct Item {
    cfg: ItemConfig,
    label: Vec<u16>,
    /// Where the icon comes from (paths resolved), best first.
    sources: Vec<IconSource>,
    base: Option<ID2D1Bitmap>,
    /// Zoom-size icon, made on first hover (see ZOOM_KEEP).
    zoom: Option<ID2D1Bitmap>,
    zoom_requested: bool,
    /// The icons asked for and not here yet (see `Job::ticket`). Asking again replaces the ticket,
    /// so what comes of the older one is let go.
    base_ticket: Option<u64>,
    zoom_ticket: Option<u64>,
    hover_t: f32,
    bounce_start: Option<Instant>,
    /// The Glow pulse launch effect.
    pulse_start: Option<Instant>,
    /// The launch failed: a short shake.
    shake_start: Option<Instant>,
    /// The movement it's in, from pointing at it or clicking it.
    moving: Option<Moving>,
    /// The one before, easing out under it since then.
    leaving: Option<(Moving, Instant)>,
    /// The hover glow staying on after the pointer (0 to 1).
    after: f32,
    /// Sideways offset while it makes room for a dragged icon, in pixels.
    shift: f32,
    /// A group's items (none for anything else).
    children: Vec<Child>,
}

/// An icon's movement under way.
#[derive(Clone, Copy)]
struct Moving {
    what: Move,
    since: Instant,
    /// From a click, not from pointing at it.
    clicked: bool,
}

impl Moving {
    fn pose(&self) -> Pose {
        self.what.pose(self.since.elapsed().as_secs_f32() / self.what.lasts().as_secs_f32())
    }
}

/// How long the pointer has rested on an icon, and whether that has moved it.
struct Stay {
    on: Option<usize>,
    since: Instant,
    moved: bool,
}

/// One of a group's items.
struct Child {
    cfg: ItemConfig,
    label: Vec<u16>,
    sources: Vec<IconSource>,
    /// At the dock's icon size, for the pop-up.
    icon: Option<ID2D1Bitmap>,
    /// Small, for the group's tile (the first four).
    preview: Option<ID2D1Bitmap>,
}

impl Item {
    fn new(cfg: ItemConfig) -> Self {
        let label = cfg.name.encode_utf16().collect();
        let children = cfg
            .items
            .iter()
            .map(|child| Child {
                cfg: child.clone(),
                label: edit::shown_label_of(child).encode_utf16().collect(),
                sources: Vec::new(),
                icon: None,
                preview: None,
            })
            .collect();
        Self {
            cfg,
            label,
            sources: Vec::new(),
            base: None,
            zoom: None,
            zoom_requested: false,
            base_ticket: None,
            zoom_ticket: None,
            hover_t: 0.0,
            bounce_start: None,
            pulse_start: None,
            shake_start: None,
            moving: None,
            leaving: None,
            after: 0.0,
            shift: 0.0,
            children,
        }
    }

    /// A group without an icon of its own shows its first four items on a tile.
    fn shows_preview(&self) -> bool {
        self.cfg.kind == Kind::Group && self.cfg.icon.trim().is_empty()
    }

    fn bounce(&self, amplitude: f32) -> f32 {
        self.bounce_start.map_or(0.0, |start| {
            motion::bounce_offset(start.elapsed().as_secs_f32() / BOUNCE.as_secs_f32(), amplitude)
        })
    }

    fn shake(&self, amplitude: f32) -> f32 {
        self.shake_start.map_or(0.0, |start| {
            motion::shake_offset(start.elapsed().as_secs_f32() / SHAKE.as_secs_f32(), amplitude)
        })
    }

    /// How strong the Glow pulse is now (0 to 1): up quickly, then fading.
    fn pulse(&self) -> f32 {
        self.pulse_start.map_or(0.0, |start| {
            let t = start.elapsed().as_secs_f32() / PULSE.as_secs_f32();
            match t {
                _ if t >= 1.0 => 0.0,
                _ if t < 0.15 => t / 0.15,
                _ => (1.0 - (t - 0.15) / 0.85).powi(2),
            }
        })
    }

    fn effect_running(&self) -> bool {
        self.bounce_start.is_some() || self.pulse_start.is_some() || self.shake_start.is_some() || self.moving.is_some() || self.leaving.is_some()
    }

    /// Starts a movement. Clicked again meanwhile, it goes on; a hover movement under way eases out
    /// as the click's begins.
    fn start_moving(&mut self, what: Move, clicked: bool, now: Instant) {
        if let Some(moving) = self.moving {
            if moving.clicked || !clicked {
                return;
            }
            self.leaving = Some((moving, now));
        }
        self.moving = Some(Moving { what, since: now, clicked });
    }

    fn stop_moving(&mut self) {
        (self.moving, self.leaving) = (None, None);
    }

    /// How its movements have it now.
    fn poses(&self) -> impl Iterator<Item = Pose> {
        let left = |since: Instant| 1.0 - effects::smooth(since.elapsed().as_secs_f32() / MOVE_FADES.as_secs_f32());
        let leaving = self.leaving.map(|(moving, since)| moving.pose().part(left(since)));
        leaving.into_iter().chain(self.moving.map(|moving| moving.pose()))
    }

    /// How far its movements have it away from the edge, in icons.
    fn lift(&self) -> f32 {
        self.poses().map(|pose| pose.lift).sum()
    }
}

/// An end of the dock being dragged, or let go of and settling (see `resize::Resize`).
struct Resizing {
    pull: Resize,
    held: bool,
    /// Where the pointer last was along the edge.
    at: f32,
    /// Something to draw.
    changed: bool,
}

/// A length chosen by dragging an end, on its way into dock.toml (the dock already has it).
struct LengthSave {
    /// The last one asked for: what comes of it decides.
    ticket: u64,
    /// What dock.toml has, as far as the dock knows, and every length asked for since.
    before: u32,
    ours: Vec<u32>,
}

/// What came of saving a length.
enum LengthSaved {
    Saved(u32),
    /// Another was chosen elsewhere (Dock settings, by hand) after the end was let go of: that
    /// one stays.
    Newer,
    Failed(String),
}

impl LengthSave {
    /// Saves `icons` at a time, chosen at `chosen`, unless dock.toml has been given another number
    /// since that isn't one of the dock's own (`ours`).
    fn save(store: &Store, icons: u32, chosen: SystemTime, ours: &[u32]) -> LengthSaved {
        let mut newer = false;
        let saved = store.edit(|doc| {
            let there = doc.get("dock").and_then(|dock| dock.get("icons_at_a_time")).and_then(|n| n.as_integer()).unwrap_or(0);
            let since = modified(store.config_path()).is_some_and(|at| at > chosen);
            newer = since && !ours.iter().any(|&n| i64::from(n) == there);
            if newer { Err(String::new()) } else { edit::set_dock(doc, "icons_at_a_time", i64::from(icons)) }
        });
        match saved {
            Ok(()) => LengthSaved::Saved(icons),
            Err(_) if newer => LengthSaved::Newer,
            Err(why) => LengthSaved::Failed(why),
        }
    }
}

/// How many icons an end dragged gives ("12 at a time"), shown beside that end.
struct LengthNote {
    text: Vec<u16>,
    end: layout::End,
    /// Fading out, and how much of it still shows.
    leaving: bool,
    shown: f32,
}

/// When the dock looks at the Recycle Bin: as it comes out, now and then; soon after Windows says
/// the bin changed, if the dock can be seen; one look at a time.
#[derive(Debug, Default)]
struct BinChecks {
    /// When the last look began.
    checked: Option<Instant>,
    /// A look is under way (a sleeping drive can make one take longer than `BIN_CHECK_EVERY`).
    checking: bool,
    /// The bin changed since the last look began.
    stale: bool,
    /// `TIMER_BIN` is set.
    waiting: bool,
    /// Looks in a row that Windows couldn't answer.
    failed: u32,
}

impl BinChecks {
    /// Whether to look now, as the dock comes out or rests, or when `wait` is over.
    fn due(&self, now: Instant) -> bool {
        let Some(at) = self.checked else { return !self.checking };
        let since = now.duration_since(at);
        !self.checking && (since >= BIN_CHECK_EVERY || self.stale && (self.failed == 0 || since >= self.apart()))
    }

    /// How long until a look for a change not looked at yet; none while the dock can't be seen,
    /// a look is under way (its end asks again) or one is coming, nor once Windows has failed to
    /// answer `BIN_RETRIES` more times (until the bin changes, or the dock looks anyway).
    fn wait(&self, now: Instant, seen: bool) -> Option<Duration> {
        if !self.stale || !seen || self.checking || self.waiting || self.failed > BIN_RETRIES {
            return None;
        }
        let since = self.checked.map_or(self.apart(), |at| now.duration_since(at));
        Some(self.apart().saturating_sub(since).max(BIN_SETTLE))
    }

    /// How long looks are kept apart: longer each time Windows couldn't answer.
    fn apart(&self) -> Duration {
        BIN_NEWS_EVERY * 2u32.pow(self.failed.min(BIN_RETRIES))
    }

    /// The bin changed.
    fn news(&mut self) {
        self.stale = true;
        self.failed = 0;
    }

    fn begin(&mut self, now: Instant) {
        self.checked = Some(now);
        self.checking = true;
        self.stale = false;
    }

    /// The look is over, and Windows answered or couldn't.
    fn done(&mut self, answered: bool) {
        self.checking = false;
        if answered {
            self.failed = 0;
        } else {
            self.failed = self.failed.saturating_add(1);
            self.stale = true;
        }
    }
}

pub struct Dock {
    hwnd: Option<HWND>,
    home: Home,
    /// None in snapshot mode (no reloading or saving).
    store: Option<Store>,
    mode: Mode,
    settings: DockSettings,
    items: Vec<Item>,
    layout: Layout,
    renderer: Renderer,
    brush: ID2D1SolidColorBrush,
    fill: Option<ID2D1LinearGradientBrush>,
    /// Scrolling: each arrow's glow at full strength (back, then forward), made with the layout;
    /// a frame only sets how strong it shows.
    arrow_glows: [Option<ID2D1LinearGradientBrush>; 2],
    /// Scrolling: each arrow's chevron (back, then forward), made with the layout.
    chevrons: [Option<ID2D1PathGeometry>; 2],
    /// The panel's colours, edge and corners for the style in use (see `skin`).
    skin: Skin,
    /// Windows' apps set to dark, as last seen (the capsule style follows it).
    windows_dark: bool,
    /// Every icon's name, drawn once while names are always shown (see `names_picture`);
    /// gone when the layout changes and while the dock is out of sight.
    names: Option<Names>,
    /// The panel, drawn once for as long as it keeps its shape and colours (see `panel_picture`).
    panel: Option<Panel>,
    /// Windows' accent colour, brightened to glow (see `HoverGlow::Accent`).
    accent: [f32; 3],
    /// The glow's brushes, one per colour (made as needed; dropped when the layout changes).
    glow_mask: Option<ID2D1Bitmap>,
    /// Each icon's main colour, by where it comes from (None: hardly any colour). Kept across
    /// reloads like the icons themselves.
    tints: HashMap<Vec<IconSource>, Option<[f32; 3]>>,
    text_format: Option<IDWriteTextFormat>,
    /// The names under the icons when always shown: one line, cut short with "…".
    names_format: Option<IDWriteTextFormat>,
    /// On a side, names beside the icons (see `apply_layout`).
    side_format: Option<IDWriteTextFormat>,
    /// The strip's text on several lines (on a side, where a long one wouldn't fit).
    strip_format: Option<IDWriteTextFormat>,
    /// Where the dock lives: the work area's left, top and right (beside and below any taskbar
    /// or app bar), and the screen's bottom.
    monitor: RECT,
    /// The screen it's on (see `system::dock_screen`); its whole area is for fullscreen checks.
    screen: system::Screen,
    win_x: i32,
    /// 0 = hidden above the screen edge, 1 = fully shown.
    reveal: f32,
    reveal_target: f32,
    window_visible: bool,
    hovered: Option<usize>,
    pressed: Option<usize>,
    clicks: ClickGuard,
    /// Opening with a double click: the presses on the dock's items and on those in a group's
    /// pop-up.
    double: DoubleClick<Pressed>,
    /// The press under way is the second of a double click: letting go on the item opens it.
    second_press: bool,
    /// One click on this item opened nothing; waiting out the double-click time for a second.
    lone_click: Option<Pressed>,
    /// The item that says "Double-click to open" in place of its name, while the pointer stays on it.
    hint: Option<Pressed>,
    /// The name of the icon pointed at, laid out once for as long as it shows (drawn five times
    /// a frame, for its outline: DirectWrite would lay it out again each time), and how wide it
    /// is (measured every frame with every name showing). Made again with the layout.
    label_layout: RefCell<Option<(Vec<u16>, bool, (f32, f32), IDWriteTextLayout)>>,
    label_width: RefCell<Option<(Vec<u16>, f32)>>,
    /// Scrolling (the icons don't fit and Screen > When the icons don't fit says scroll): how far
    /// along they're going, and how far they're drawn now, gliding there from `scroll_from`
    /// since `scroll_since`.
    scroll_target: f32,
    scroll_shown: f32,
    scroll_from: f32,
    scroll_since: Option<Instant>,
    /// The arrow under the pointer (lit), and the one pressed (it scrolls when let go on).
    arrow_hovered: Option<layout::Arrow>,
    arrow_pressed: Option<layout::Arrow>,
    /// How far each arrow's glow is up (back, forward): 1 lit, 0 none.
    arrow_glow: [f32; 2],
    /// The mouse wheel's turning not used yet (Windows counts 120 to a notch).
    wheel_rest: i32,
    /// An end of the dock being dragged, or let go of and settling.
    resize: Option<Resizing>,
    /// The end under the pointer, where it can be dragged, and how far the line on each end (the
    /// near one, then the far one) is up: 1 shown, 0 none.
    end_hovered: Option<layout::End>,
    end_grips: [f32; 2],
    /// How many icons an end dragged gives, beside it.
    length_note: Option<LengthNote>,
    /// Changes being saved in the background.
    saves: Saves,
    /// The length on its way into dock.toml, if one is; what came of them; and one that's in and
    /// is to be read back, once the dock has settled and nothing on it is in use.
    length_save: Option<LengthSave>,
    length_saved: Arc<Mutex<Vec<(u64, LengthSaved)>>>,
    length_read: bool,
    /// A drag held on an arrow: since when, or when it last moved the icons along.
    drag_scrolled: Option<(layout::Arrow, Instant)>,
    tracking_mouse: bool,
    /// Pointer resting at the screen edge (popup delay).
    edge: Dwell,
    /// The mouse pushing on into an edge the dock shares with a taskbar (see `wants_out`).
    push: Push,
    /// Hearing the mouse's own movement (Windows' raw input), near such an edge: see
    /// `listen_for_push`.
    listening: bool,
    /// Windows wouldn't let it listen: it doesn't try again (and resting brings the dock out).
    listen_failed: bool,
    /// Windows refused to stop sending the mouse's movement: tried again at each look.
    stop_listening_failed: bool,
    /// The pointer can push: a mouse or a touchpad, as far as the dock has seen. A pen, touch,
    /// remote desktop or a program moving the pointer gives places, not movement, and can't
    /// push past the edge: then resting there brings the dock out, as on a free edge.
    pointer_pushes: bool,
    /// While listening: where the pointer was at the last check, when it was last seen to have
    /// moved, and when the mouse last said it moved (see `check_pointer_kind`).
    pointer_was: Option<POINT>,
    pointer_moved_at: Option<Instant>,
    mouse_moved_at: Option<Instant>,
    /// Pointer away from the shown dock (hide delay).
    leave: Dwell,
    linger_until: Option<Instant>,
    /// Staying out (auto_hide off): it's resting, nobody using it (see `rest`).
    resting: bool,
    /// Staying out behind windows: it's at the bottom of the windows now, under any that cover
    /// it (resting the pointer at the edge brings it over them, unless it's always behind: see
    /// `raise`).
    lowered: bool,
    /// Staying out behind windows: hears Show desktop lift the desktop (see `onto_desktop`).
    desktop_news: Option<system::DesktopNews>,
    /// Until when it looks quickly for Show desktop lifting the desktop over it.
    desktop_watch_until: Option<Instant>,
    /// News that keeps coming: when it last came, the quick looks given it in a row, and the
    /// rest from them (see `WM_APP_DESKTOP_NEWS`).
    desktop_news_at: Option<Instant>,
    desktop_watches: u32,
    desktop_watch_rest_until: Option<Instant>,
    /// Staying out but sent away (a full-screen program): when it last looked whether it can
    /// come back.
    come_back_looked: Option<Instant>,
    /// Since when the button has been up while a press or a drag is still on (its release not
    /// heard yet): see `MISSED_RELEASE_AFTER`.
    button_up_since: Option<Instant>,
    /// Showing settings from the settings window that aren't saved (yet): see `preview`.
    previewing: bool,
    poll_ms: u32,
    menu_open: bool,
    last_frame: Option<Instant>,
    watch: ChangeWatch<SystemTime>,
    last_config_check: Option<Instant>,
    /// None in snapshot mode, where icons load directly.
    icons: Option<IconWorker>,
    /// Bumped on every relayout so late icon results from an older layout are ignored.
    generation: u64,
    zoom_lru: VecDeque<usize>,
    /// Magnifying: the wave of bigger icons under the pointer.
    wave: Wave,
    stay: Stay,
    /// Where the pointer last was over the dock, along it (window coordinates).
    pointer_along: f32,
    /// The pointer is on a separator: nothing is pointed at, but the wave goes on over it.
    on_separator: bool,
    bin_full: bool,
    bin_checks: BinChecks,
    /// What the last look found: whether it's full, or why Windows couldn't say.
    bin_result: Arc<Mutex<Option<Result<bool>>>>,
    /// Hears the Recycle Bin change while there's one on the dock.
    bin_news: Option<system::BinNews>,
    /// Process start, until every icon has arrived (for the startup-time log line).
    started: Option<Instant>,
    /// The last ticket given out (see `Item::base_ticket`).
    tickets: u64,
    /// Items whose program is missing and couldn't be repaired (drawn dimmed).
    missing: HashSet<usize>,
    healing: bool,
    /// Started by the watchdog after quick crashes: cached icons only, no repairs, no shell checks.
    safe_mode: bool,
    /// Slide by moving the drawn window (cheap) unless another monitor sits above this one,
    /// where a moving window would show; then the drawing slides inside a fixed window.
    slide_by_moving: bool,
    heal_result: Arc<Mutex<Option<heal::Report>>>,
    /// Programs already mentioned in a repair notice this session.
    repairs_told: HashSet<String>,
    /// The monitor DPI the layout was made for (with `monitor`, to notice changes).
    dpi: u32,
    /// Locked, switched away from or display off: no polling at all.
    presence: system::Presence,
    /// Windows' "Animation effects" is off: no sliding, zooming, bouncing or shaking.
    reduced_motion: bool,
    /// Signalled when a file in the dock folder changes (None: check dock.toml every second).
    folder_watch: Option<HANDLE>,
    /// The fullscreen program last found in front, as the log said it (see `fullscreen_in_front`).
    fullscreen_seen: Option<String>,
    /// Its last answer, for the window in front then and where that was, and when.
    fullscreen_cache: Option<((isize, [i32; 4]), Instant, bool)>,
    /// The last keyboard or mouse input when the dock decided nobody was there.
    away_input_tick: u32,
    /// The keyboard shortcut registered now (see `apply_hotkey`).
    hotkey: Option<hotkey::Hotkey>,
    /// The tray icon, while it's there (see `apply_tray`); how many more times to ask Windows
    /// for it when it isn't taken; when it was last clicked (a double click acts once).
    tray: Option<tray::Tray>,
    tray_tries: u32,
    tray_selected: Option<Instant>,
    /// A fingerprint of the dock.toml text last read (see WM_APP_RELOAD_NOW).
    loaded_text: Option<u64>,
    /// Reads of dock.toml tried again in a row, since when it couldn't be read, and whether
    /// that's been said (see `reload`).
    read_retries: u32,
    unreadable_since: Option<Instant>,
    unreadable_told: bool,
    /// What to say if dock.toml still can't be read a while after starting (the dock runs on
    /// its last working setup meanwhile).
    start_notice: Option<String>,
    /// When dock.toml was first seen missing (it's put back once it stays gone).
    missing_since: Option<Instant>,
    /// When missing items and placeholder icons last had a second look, and whether one is
    /// under way (see `recheck_missing`).
    missing_checked: Option<Instant>,
    missing_checking: bool,
    /// Each icon's files as they were when it was made (see `check_icon_stamps`); the icons whose
    /// program has since been updated, to make again; when the files were last looked at, and the
    /// look under way. `stamps_due`: look as soon as the icons have loaded.
    icon_stamps: HashMap<Vec<IconSource>, u64>,
    stale_icons: HashSet<Vec<IconSource>>,
    stamps_checked: Option<Instant>,
    stamps_coming: Option<std::sync::mpsc::Receiver<Vec<(Vec<IconSource>, u64)>>>,
    stamps_due: bool,
    placeholder_retries: u32,
    /// Something missing is back: refresh the dock when it next hides.
    refresh_on_hide: bool,
    /// Windows' "TaskbarCreated" message: Explorer has (re)started.
    taskbar_created: u32,
    /// Something is being dragged in from outside (files, apps, links); where it would land.
    incoming: Option<Incoming>,
    /// An invisible strip along the top edge that tells the hidden dock about drags of files,
    /// apps or links (Windows' drag and drop), shown only while a button is held near the edge.
    drop_zone: Option<HWND>,
    drop_zone_shown: bool,
    /// When the zone went out, and whether Windows has been nudged to notice it (see on_poll).
    zone_since: Option<Instant>,
    zone_nudged: bool,
    /// Dropped items waiting to be added, just after Windows' drop call has returned.
    pending_drop: Option<PendingDrop>,
    /// A chooser is open (one at a time), and where its answer lands.
    picking: bool,
    picked: Arc<Mutex<Option<(Purpose, Vec<String>)>>>,
    /// The latest change, undoable while its strip shows.
    undo: Option<UndoStep>,
    /// Recently removed items (None in snapshot and bench modes).
    removed: Option<Removed>,
    /// "Removed X · Undo" under the panel after a change, until it times out.
    strip: Option<Strip>,
    /// The left button went down on this item, here (screen); a drag starts once it moves.
    press: Option<(usize, POINT)>,
    /// The same while icons are locked (no mouse held): moving far enough shows the lock notice.
    locked_press: Option<POINT>,
    drag: Option<Drag>,
    /// Carries the dragged icon under the pointer, also outside the dock.
    drag_window: Option<HWND>,
    /// The open group, if any, and the window its pop-up shows in (see popup.rs).
    group: Option<OpenGroup>,
    /// A folder's icons: made by a worker of their own and kept in a cache folder of their own,
    /// which the dock's tidying leaves alone (started when first needed).
    folder_icons: Option<IconWorker>,
    /// Folders read in the background, and their answers.
    folder_reads: folder::Answers,
    folder_reads_made: u64,
    /// Folders still being read (a server that's off can take long): never two at once.
    folder_running: HashMap<PathBuf, u64>,
    /// The read a pop-up is waiting for.
    folder_waiting: Option<FolderWait>,
    /// The read a list beside another is waiting for.
    beside_waiting: Option<BesideWait>,
    /// A row of a folder's list the pointer has come to rest on (the list's level, the row):
    /// after Windows' menu delay a folder there opens its list beside, anything else closes the
    /// lists beyond.
    list_point: Option<(usize, usize)>,
    /// Where the pointer was when it last came onto a row: Windows also sends the pop-up a
    /// move when its window changes under a still pointer (a list scrolled or closed), and that
    /// starts no rest.
    list_point_from: Option<POINT>,
    /// Where the pointer was when the pop-up's switch reopened a folder the other way: a list is
    /// narrower than icons, so the pointer may be off it now. It stays open until the pointer moves.
    popup_kept_at: Option<POINT>,
    /// The left button went down on an item in a group's pop-up (group, item, where on the
    /// screen); a drag starts once it moves. The pop-up holds the mouse meanwhile.
    child_press: Option<(usize, usize, POINT)>,
    popup_wrap_format: Option<IDWriteTextFormat>,
    popup_window: Option<HWND>,
    /// A pop-up's names (cut short with "…") and its title.
    popup_format: Option<IDWriteTextFormat>,
    popup_title_format: Option<IDWriteTextFormat>,
    /// A folder shown as a list: its rows' names, on one line from the left, cut short with "…".
    popup_row_format: Option<IDWriteTextFormat>,
    /// Items inside groups whose program is missing: (group, item).
    missing_children: HashSet<(usize, usize)>,
    /// Off while a test opens and closes a group thousands of times (the log would fill up).
    log_groups: bool,
    /// A closed group's pop-up still on screen, fading out: since when, how long it holds first,
    /// and where it is.
    popup_fading: Option<(Instant, Duration, i32, i32)>,
}

/// An item as far as telling one from another goes (see `changed_item`).
type ItemKey = (Kind, String, String, String, usize);

fn item_key(cfg: &ItemConfig) -> ItemKey {
    (cfg.kind, cfg.name.clone(), cfg.target.clone(), cfg.app_id.clone(), cfg.items.len())
}

/// The item that changed between two versions of the dock, to bring into view: one added (put
/// back, undone, dropped in) where it went, one moved where it went, or the first that differs.
/// None when nothing did, or when the dock only lost items.
fn changed_item(before: &[ItemKey], after: &[ItemKey]) -> Option<usize> {
    if after.len() < before.len() {
        return None;
    }
    let first = (0..after.len()).find(|&i| before.get(i) != Some(&after[i]))?;
    if after.len() == before.len() {
        // One item moved: it's at one end of the stretch that changed, and the item at the
        // other end was there before.
        let last = (0..after.len()).rev().find(|&i| before[i] != after[i]).unwrap_or(first);
        if after[last] == before[first] && after[first] != before[last] {
            return Some(last);
        }
    }
    Some(first)
}

/// What a press of the left button landed on, for opening with a double click: an item on the
/// dock, or one in a group's pop-up (the group, the item in it).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pressed {
    Item(usize),
    Child(usize, usize),
    /// An item in a folder's list opened beside another (that list's level, the item).
    Beside(usize, usize),
}

/// An open group: which, where its pop-up is, and what the pointer is doing on it.
struct OpenGroup {
    index: usize,
    layout: popup::Layout,
    hovered: Option<usize>,
    pressed: Option<usize>,
    closer: popup::Closer,
    tracking: bool,
    /// Showing what's inside a folder (None: a group). Its items are the item's `children`
    /// while it's open, and gone when it closes.
    folder: Option<FolderView>,
}

/// A folder's pop-up, beyond what a group's has.
struct FolderView {
    view: View,
    /// From the dock's folder (first) to the one showing (last): name and place.
    trail: Vec<(String, PathBuf)>,
    /// The read that filled it: icons made for an older one are set aside.
    listing: u64,
    /// Which of its items are folders (a click goes inside them).
    dirs: Vec<bool>,
    /// "Without scrolling" with more than fit: the last tile opens the folder for the rest.
    capped: bool,
    /// Shown instead of items: why there are none.
    note: Option<Vec<u16>>,
    /// The pointer is on this button, and it was pressed on this one.
    button: Option<popup::Button>,
    pressed_button: Option<popup::Button>,
    /// Where its items are gliding to (scrolled that far), until they're there; the wheel's
    /// turns not yet a notch; and the glide's frames, the slowest one's drawing and its start
    /// (for the log).
    aim: Option<f32>,
    wheel_rest: i32,
    frames: (u32, Duration, Instant),
    /// The pointer is on the scroll bar; its thumb is being dragged, held this far below its top.
    bar_hot: bool,
    bar_drag: Option<f32>,
    /// The lines drawn for its buttons, made with its layout.
    glyphs: Vec<(popup::Button, ID2D1PathGeometry)>,
    /// When its read started, and how many of its icons haven't come yet (for the log).
    since: Instant,
    icons_left: usize,
    /// The items showing the same icon, by the first of them (whose icon was asked for).
    shared: HashMap<usize, Vec<usize>>,
    /// Shown as a list: the lists opened beside it, one for a folder in it, one for a folder in
    /// that, and so on (level 1, 2, ...; the folder's own list is level 0).
    beside: Vec<Beside>,
    /// Which way they went: rightwards, or leftwards where there was no room.
    rightwards: bool,
}

/// A folder's list opened beside another, like a menu's submenu: for one of the folders in the
/// list before it, pointed at or clicked. It has its own place on the screen, its own items and
/// icons, and scrolls on its own; all the lists share the pop-up's window, which spans them.
struct Beside {
    /// The row it belongs to in the list before it, and its folder.
    from_row: usize,
    name: String,
    dir: PathBuf,
    /// The read that filled it (its icons carry this).
    listing: u64,
    children: Vec<Child>,
    /// Which of them are folders (pointed at, they open their own list beside this one).
    dirs: Vec<bool>,
    /// Shown instead of items: why there are none.
    note: Option<Vec<u16>>,
    shared: HashMap<usize, Vec<usize>>,
    layout: popup::Layout,
    hovered: Option<usize>,
    pressed: Option<usize>,
    button: Option<popup::Button>,
    pressed_button: Option<popup::Button>,
    aim: Option<f32>,
    wheel_rest: i32,
    bar_hot: bool,
    bar_drag: Option<f32>,
    glyphs: Vec<(popup::Button, ID2D1PathGeometry)>,
}

/// A folder being read for a list beside another: the list it's beside (its level), the row.
#[derive(Clone)]
struct BesideWait {
    level: usize,
    row: usize,
    name: String,
    dir: PathBuf,
    id: u64,
    since: Instant,
}

/// A folder being read for its pop-up.
struct FolderWait {
    index: usize,
    view: View,
    trail: Vec<(String, PathBuf)>,
    id: u64,
    since: Instant,
}

/// Things dragged in from outside, over the dock: the gap they'd go into (None: not over it).
struct Incoming {
    gap: Option<usize>,
    /// Over the middle of this item: the drop would go onto it (see `takes_drops`).
    onto: Option<usize>,
    /// What would happen, shown under that item: "Open with Photoshop".
    label: Vec<u16>,
}

/// What a chooser's answer is for.
enum Purpose {
    /// New items, into this gap.
    Add(usize),
}

/// A drop waiting to be handled, just after Windows' drop call has returned.
enum PendingDrop {
    /// Add these in the gap.
    Add(usize, Vec<ItemConfig>),
    /// Dropped onto the item at this index (with this label, to check it's still the one).
    Onto(usize, String, drop::Dropped),
}

/// One change that can be undone.
struct UndoStep {
    /// What it did, for the menu: "remove Photoshop".
    what: String,
    change: store::Change,
    /// A removal also went into Recently removed; undoing takes it back out of there.
    removed_id: Option<String>,
    /// A Put back took it out of Recently removed; undoing returns it there.
    put_back: Option<removed::Entry>,
}

/// An icon being dragged: along the dock to move it, or well away to remove it.
struct Drag {
    /// The dock item dragged, or (with `child`) the group it's taken from.
    index: usize,
    /// An item dragged out of a group's pop-up: which one.
    child: Option<usize>,
    label: String,
    /// Where it was grabbed, from the icon's top-left, so that point stays under the pointer.
    grab: (f32, f32),
    /// Its drawn size when picked up.
    size: f32,
    /// The gap it would drop into, counted among the other items; None: off the dock (remove).
    gap: Option<usize>,
    /// Which look the drag image has now (true: the remove look); None before it's drawn.
    image_off: Option<bool>,
    /// Since when it's been off the dock (a whole group needs holding there a moment).
    off_since: Option<Instant>,
    /// Onto a group on the dock (it goes in at the end).
    into: Option<usize>,
    /// Over an open group's pop-up: that group, and the place among its items.
    in_popup: Option<(usize, usize)>,
    /// Over this group since then (it springs open after a moment).
    over: Option<(usize, Instant)>,
    /// This drag sprang a group open (it closes again if the drag moves on along the dock).
    sprung: bool,
}

/// The undo strip: its text, where it sits in the window, and its parts.
struct Strip {
    text: Vec<u16>,
    rect: D2D_RECT_F,
    text_rect: D2D_RECT_F,
    /// Its text on more than one line (a long one on a side).
    wrapped: bool,
    /// Where "Undo" sits; None for a plain notice ("Icons are locked"). Its word, in the language
    /// in use.
    undo_rect: Option<D2D_RECT_F>,
    undo: Vec<u16>,
}

/// What the panel is drawn with.
struct PanelInk {
    g: layout::Geometry,
    skin: skin::Skin,
    /// The background opacity setting, 0 to 1.
    solid: f32,
    brush: ID2D1SolidColorBrush,
    fill: Option<ID2D1LinearGradientBrush>,
}

impl PanelInk {
    /// The panel from `left` to `right`: its soft shadow, fill and edges.
    fn draw(&self, rt: &ID2D1DCRenderTarget, left: f32, right: f32) {
        let PanelInk { g, skin, solid, brush, fill } = self;
        let (frame, bottom, solid) = (g.frame(), g.panel_h, *solid);
        // Hanging from the edge, the panel's edge side sits beyond the screen, so only the far
        // corners show rounded; a floating one shows all four.
        let floating = g.panel_top > 0.0;
        let top = if floating { g.panel_top } else { -g.radius - g.shadow - 2.0 };
        let round_at = |l: f32, t: f32, r: f32, b: f32, radius: f32| {
            let (l, t, r, b) = frame.rect(l, t, r, b);
            rounded(l, t, r, b, radius)
        };
        let colour = |Rgba(r, gr, b, a): Rgba, times: f32| rgba(r, gr, b, a * times);
        unsafe {
            // Soft shadow: 1 px rings fading out (CrystalXP's falloff, at the style's strength).
            // The shadow, fill and edge all follow the background opacity setting.
            let rings = if solid > 0.0 { g.shadow as i32 } else { 0 };
            for d in 1..=rings {
                let t = (d as f32 - 0.5) / g.shadow;
                brush.SetColor(&rgba(0.0, 0.0, 0.0, skin.shadow * (1.0 - t) * (1.0 - t) * solid));
                let grow = d as f32 - 0.5;
                let ring_top = if floating { top - grow } else { top };
                rt.DrawRoundedRectangle(
                    &round_at(left - grow, ring_top, right + grow, bottom + grow, g.radius + grow),
                    brush,
                    1.0,
                    None::<&ID2D1StrokeStyle>,
                );
            }
            if let Some(fill) = fill {
                rt.FillRoundedRectangle(&round_at(left, top, right, bottom, g.radius), fill);
            }
            brush.SetColor(&colour(skin.edge, solid));
            let edge_top = if floating { top + 0.5 } else { top };
            rt.DrawRoundedRectangle(
                &round_at(left + 0.5, edge_top, right - 0.5, bottom - 0.5, g.radius - 0.5),
                brush,
                1.0,
                None::<&ID2D1StrokeStyle>,
            );
            if let Some(inner) = skin.inner_edge {
                // Glass: a fainter line just inside, so the rim catches the light.
                brush.SetColor(&colour(inner, solid));
                let inner_top = if floating { top + 1.5 } else { top };
                rt.DrawRoundedRectangle(
                    &round_at(left + 1.5, inner_top, right - 1.5, bottom - 1.5, (g.radius - 1.5).max(0.0)),
                    brush,
                    1.0,
                    None::<&ID2D1StrokeStyle>,
                );
            }
        }
    }
}

/// The panel drawn once: its two ends, and between them one line as long as there's room for. It
/// looks the same all along but at its ends, and its soft shadow is most of what drawing the dock
/// costs. (A panel too short for its ends is drawn as it is.)
struct Panel {
    picture: ID2D1Bitmap,
    /// How far its shadow reaches past it, and how long an end is, shadow included.
    past: f32,
    end: f32,
    /// What it was drawn for (see `Panel::shape`); its colours come with the layout.
    made_for: [f32; 5],
}

impl Panel {
    fn shape(g: &layout::Geometry) -> [f32; 5] {
        [g.panel_top, g.panel_h, g.radius, g.shadow, g.win_h as f32]
    }

    fn fits(&self, left: f32, right: f32) -> bool {
        right - left >= 2.0 * (self.end - self.past)
    }

    /// The same as `PanelInk::draw`, to the pixel (`left` and `right` are whole pixels).
    fn draw(&self, rt: &ID2D1DCRenderTarget, g: &layout::Geometry, left: f32, right: f32) {
        let (from, to, end, long) = (left - self.past, right + self.past, self.end, 2.0 * self.end + 1.0);
        let at = |from: f32, to: f32| {
            let (l, t, r, b) = g.frame().rect(from, 0.0, to, g.win_h as f32);
            rect(l, t, r, b)
        };
        for (place, part) in [((from, from + end), (0.0, end)), ((from + end, to - end), (end, end + 1.0)), ((to - end, to), (end + 1.0, long))] {
            let (place, part) = (at(place.0, place.1), at(part.0, part.1));
            unsafe { rt.DrawBitmap(&self.picture, Some(&place), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&part)) };
        }
    }
}

/// Every icon's name drawn once, side by side in one picture, each in a cell as wide as an
/// icon's slot, on up to two lines, cut short with "…" past them (while names are always shown).
struct Names {
    picture: ID2D1Bitmap,
    cell_w: f32,
    cell_h: f32,
    /// The cell (from the left) of each item's name; None for separators.
    cell_of: Vec<Option<usize>>,
}

/// The glow mask's width and height in pixels: smooth when stretched to the largest glow.
const GLOW_MASK_SIDE: u32 = 128;

/// The glow's shape as a white image whose alpha is the falloff (premultiplied), `side` pixels
/// square: full to 45% of the radius, then (1 - u)^2.5 to nothing at the edge.
fn glow_shape(side: u32) -> icons::Pixels {
    let falloff = |t: f32| (1.0 - ((t - 0.45) / 0.55).clamp(0.0, 1.0)).powf(2.5);
    let centre = side as f32 / 2.0;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x as f32 + 0.5 - centre, y as f32 + 0.5 - centre);
            let alpha = (falloff((dx * dx + dy * dy).sqrt() / centre) * 255.0).round() as u8;
            data.extend_from_slice(&[alpha; 4]);
        }
    }
    icons::Pixels { width: side, height: side, data }
}

/// A text as a JSON string (for the test state).
fn json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_rect(left: f32, top: f32, right: f32, bottom: f32) -> String {
    format!(r#"{{"left":{},"top":{},"right":{},"bottom":{}}}"#, left.round(), top.round(), right.round(), bottom.round())
}

fn json_index(index: Option<usize>) -> String {
    index.map_or("null".to_string(), |i| i.to_string())
}

/// A quick fingerprint of a text, to tell whether dock.toml changed since it was read.
fn fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

impl Dock {
    fn new(hwnd: Option<HWND>, config: Config, home: Home, store: Option<Store>, mode: Mode) -> Result<Self> {
        let renderer = Renderer::new()?;
        let brush = unsafe { renderer.rt.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None)? };
        let watch = ChangeWatch::new(store.as_ref().and_then(|s| modified(s.config_path())));
        Ok(Self {
            hwnd,
            home,
            store,
            mode,
            settings: config.dock,
            items: config.items.into_iter().map(Item::new).collect(),
            layout: Layout::default(),
            renderer,
            brush,
            fill: None,
            arrow_glows: [None, None],
            chevrons: [None, None],
            skin: skin::skin(DockStyle::Classic, DockLook::Light, false),
            windows_dark: chrome::windows_is_dark(),
            names: None,
            panel: None,
            accent: system::accent_colour().map_or(DEFAULT_GLOW, icons::glow_bright),
            glow_mask: None,
            tints: HashMap::new(),
            text_format: None,
            names_format: None,
            side_format: None,
            strip_format: None,
            monitor: RECT::default(),
            screen: system::Screen::default(),
            win_x: 0,
            reveal: 0.0,
            reveal_target: 0.0,
            window_visible: false,
            hovered: None,
            pressed: None,
            clicks: ClickGuard::default(),
            double: DoubleClick::default(),
            second_press: false,
            lone_click: None,
            hint: None,
            label_layout: RefCell::new(None),
            label_width: RefCell::new(None),
            scroll_target: 0.0,
            scroll_shown: 0.0,
            scroll_from: 0.0,
            scroll_since: None,
            arrow_hovered: None,
            arrow_glow: [0.0; 2],
            arrow_pressed: None,
            wheel_rest: 0,
            drag_scrolled: None,
            resize: None,
            end_hovered: None,
            end_grips: [0.0; 2],
            length_note: None,
            saves: Saves::default(),
            length_save: None,
            length_saved: Arc::new(Mutex::new(Vec::new())),
            length_read: false,
            tracking_mouse: false,
            edge: Dwell::default(),
            push: Push::default(),
            listening: false,
            listen_failed: false,
            stop_listening_failed: false,
            pointer_pushes: true,
            pointer_was: None,
            pointer_moved_at: None,
            mouse_moved_at: None,
            leave: Dwell::default(),
            linger_until: None,
            resting: false,
            lowered: false,
            desktop_news: None,
            desktop_watch_until: None,
            desktop_news_at: None,
            desktop_watches: 0,
            desktop_watch_rest_until: None,
            come_back_looked: None,
            button_up_since: None,
            previewing: false,
            poll_ms: 0,
            menu_open: false,
            last_frame: None,
            watch,
            last_config_check: None,
            icons: None,
            generation: 0,
            zoom_lru: VecDeque::new(),
            wave: Wave::default(),
            stay: Stay { on: None, since: Instant::now(), moved: false },
            pointer_along: 0.0,
            on_separator: false,
            bin_full: false,
            bin_checks: BinChecks::default(),
            bin_result: Arc::new(Mutex::new(None)),
            bin_news: None,
            started: None,
            tickets: 0,
            missing: HashSet::new(),
            healing: false,
            safe_mode: false,
            slide_by_moving: true,
            heal_result: Arc::new(Mutex::new(None)),
            repairs_told: HashSet::new(),
            dpi: 0,
            presence: system::Presence::default(),
            reduced_motion: false,
            folder_watch: None,
            fullscreen_seen: None,
            fullscreen_cache: None,
            away_input_tick: 0,
            hotkey: None,
            tray: None,
            tray_tries: 0,
            tray_selected: None,
            loaded_text: None,
            read_retries: 0,
            unreadable_since: None,
            unreadable_told: false,
            start_notice: None,
            missing_since: None,
            missing_checked: None,
            missing_checking: false,
            icon_stamps: HashMap::new(),
            stale_icons: HashSet::new(),
            stamps_checked: None,
            stamps_coming: None,
            stamps_due: true,
            placeholder_retries: PLACEHOLDER_RETRIES,
            refresh_on_hide: false,
            taskbar_created: 0,
            incoming: None,
            drop_zone: None,
            drop_zone_shown: false,
            zone_since: None,
            zone_nudged: false,
            pending_drop: None,
            picking: false,
            picked: Arc::new(Mutex::new(None)),
            undo: None,
            removed: None,
            strip: None,
            press: None,
            locked_press: None,
            drag: None,
            drag_window: None,
            group: None,
            folder_icons: None,
            folder_reads: Arc::new(Mutex::new(Vec::new())),
            folder_reads_made: 0,
            folder_running: HashMap::new(),
            folder_waiting: None,
            beside_waiting: None,
            list_point: None,
            list_point_from: None,
            popup_kept_at: None,
            child_press: None,
            popup_wrap_format: None,
            popup_window: None,
            popup_format: None,
            popup_title_format: None,
            popup_row_format: None,
            missing_children: HashSet::new(),
            log_groups: true,
            popup_fading: None,
        })
    }

    /// Recomputes every size for the current monitor and DPI, and reloads icons at the
    /// exact pixel sizes they will be drawn.
    fn relayout(&mut self) {
        let previous = self.take_icons();
        self.relayout_keeping(previous);
    }

    /// Takes the current icons out of the items, keyed by (sources, size), for reuse. The size is
    /// the image's own: during a preview, or until a new size arrives, it can differ from the
    /// layout's.
    fn take_icons(&mut self) -> HashMap<(Vec<IconSource>, u32), ID2D1Bitmap> {
        let mut taken = HashMap::new();
        let mut keep = |sources: &Vec<IconSource>, bitmap: Option<ID2D1Bitmap>| {
            if let Some(bitmap) = bitmap {
                let size = unsafe { bitmap.GetPixelSize() }.width;
                taken.insert((sources.clone(), size), bitmap);
            }
        };
        for item in &mut self.items {
            keep(&item.sources, item.base.take());
            for child in &mut item.children {
                keep(&child.sources, child.icon.take());
                keep(&child.sources, child.preview.take());
            }
        }
        taken
    }

    fn relayout_keeping(&mut self, previous: HashMap<(Vec<IconSource>, u32), ID2D1Bitmap>) {
        self.apply_layout();
        self.load_icons(previous);
        self.settle_if_hidden();
    }

    /// Sizes, positions, label text and background for the current settings, monitor and DPI.
    /// Icons stay as they are (drawn scaled if their size changed).
    fn apply_layout(&mut self) {
        self.strip = None; // its place depends on the layout
        // And the lengths an end can be dragged to on everything below: one held is let go of.
        if self.resize.take().is_some_and(|resize| resize.held) {
            self.length_note = None;
        }
        let screen = system::dock_screen(&self.settings.monitor);
        if screen.id != self.screen.id {
            let chosen = &self.settings.monitor;
            let fallback = if !chosen.eq_ignore_ascii_case("main") && !screen.id.eq_ignore_ascii_case(chosen) { " (the chosen screen isn't there)" } else { "" };
            log_info!(
                "on screen {} ({}x{} at {} dpi){fallback}",
                screen.number,
                screen.monitor.right - screen.monitor.left,
                screen.monitor.bottom - screen.monitor.top,
                screen.dpi
            );
        }
        let monitor = RECT { left: screen.work.left, top: screen.work.top, right: screen.work.right, bottom: screen.monitor.bottom };
        let dpi = screen.dpi;
        self.monitor = monitor;
        self.dpi = dpi;
        // Sliding by moving the window passes beyond the dock's edge: never over a taskbar on that
        // edge or onto a screen beyond it. Then it slides by drawing instead.
        let edge = self.settings.edge;
        self.slide_by_moving = !system::monitor_beyond(screen.monitor, edge) && system::work_reaches_edge(&screen, edge);
        self.screen = screen;
        let (from, to) = self.span();
        let was = (self.layout.geo.edge, self.layout.geo.icon, self.layout.geo.scale, self.layout.geo.panel_w);
        self.layout = self.with_plan(|plan| plan.lay_out(plan.at_rest(), None));
        // Scrolling, the icons stay where they were left (at rest, within what there is now), unless
        // the dock moved to another edge or screen or its icons changed size: then from the start.
        let g = self.layout.geo;
        if (g.edge, g.icon, g.scale, g.panel_w) != was {
            self.scroll_target = 0.0;
        }
        self.scroll_target = self.layout.settled(self.scroll_target);
        self.scroll_shown = self.scroll_target;
        self.scroll_since = None;
        self.layout.set_offset(self.scroll_shown);
        self.place_window(self.layout.window_x(from, to));
        let g = self.layout.geo;

        unsafe {
            // The user's language, for DirectWrite's font fallback and line breaking.
            let locale = system::locale_name();
            self.text_format = self
                .renderer
                .dwrite
                .CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    self.settings.label_size * g.scale,
                    &locale,
                )
                .ok();
            if let Some(format) = &self.text_format {
                let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            }
            // A group's pop-up: names cut short with "…" when they're long, and a title.
            let dwrite = self.renderer.dwrite.clone();
            let make = |weight: DWRITE_FONT_WEIGHT, size: f32, wrap: bool, trim: bool| -> Option<IDWriteTextFormat> {
                let format = dwrite.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &locale).ok()?;
                let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                let _ = format.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
                if trim {
                    if let Ok(sign) = dwrite.CreateEllipsisTrimmingSign(&format) {
                        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                        let _ = format.SetTrimming(&trimming, &sign);
                    }
                }
                Some(format)
            };
            let size = self.settings.label_size * g.scale;
            self.popup_format = make(DWRITE_FONT_WEIGHT_NORMAL, size, true, true); // two lines, then "…"
            self.popup_wrap_format = make(DWRITE_FONT_WEIGHT_NORMAL, size, true, false);
            self.popup_title_format = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, size + 1.5 * g.scale, false, true);
            self.popup_row_format = make(DWRITE_FONT_WEIGHT_NORMAL, size, false, true).inspect(|format| {
                let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            });
            // Every icon's name under it: its lines (`layout::NAME_LINES`), broken between words,
            // then "…" (a single word too long for the slot is cut short, not broken). On the
            // bottom edge the names are over the panel: they keep to the panel's side.
            self.names_format = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, size, true, true).inspect(|format| {
                let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_WHOLE_WORD);
                if g.edge == Edge::Bottom {
                    let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_FAR);
                }
            });
            // On a side, names beside the icons: from the icon outward, centred on it, cut short.
            self.side_format = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, size, false, true).inspect(|format| {
                let _ = format.SetTextAlignment(if g.edge == Edge::Right { DWRITE_TEXT_ALIGNMENT_TRAILING } else { DWRITE_TEXT_ALIGNMENT_LEADING });
                let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            });
            self.strip_format = make(DWRITE_FONT_WEIGHT_SEMI_BOLD, size, true, false).inspect(|format| {
                let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            });

            // The style's colours (see `skin`), and its fill from the panel's top (the screen edge,
            // unless it floats) to its bottom, at the background opacity setting.
            self.skin = skin::skin(self.settings.style, self.settings.look, self.windows_dark);
            (self.names, self.panel) = (None, None);
            // (The name pointed at, laid out and measured in the formats made above: again.)
            *self.label_layout.get_mut() = None;
            *self.label_width.get_mut() = None;
            let solid = self.settings.background_opacity as f32 / 100.0;
            let colour = |Rgba(r, gr, b, a): Rgba| rgba(r, gr, b, a * solid);
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: colour(self.skin.fill_top) },
                D2D1_GRADIENT_STOP { position: 1.0, color: colour(self.skin.fill_bottom) },
            ];
            let rt = &self.renderer.rt;
            // (From the dock's edge outward, whichever edge that is.)
            let (start_x, start_y, _, _) = g.frame().rect(0.0, g.panel_top, 0.0, g.panel_top);
            let (end_x, end_y, _, _) = g.frame().rect(0.0, g.panel_h, 0.0, g.panel_h);
            self.fill = rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|collection| {
                    rt.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: Vector2 { X: start_x, Y: start_y },
                            endPoint: Vector2 { X: end_x, Y: end_y },
                        },
                        None,
                        &collection,
                    )
                })
                .ok();

            // Scrolling: the arrows' glows (and chevrons, below), made here once rather than for
            // every frame (see `draw`).
            self.arrow_glows = [None, None];
            if let Some(s) = self.layout.scroll {
                let frame = g.frame();
                let arrows = [layout::Arrow::Back, layout::Arrow::Forward];
                // An arrow's end of the panel, brightest at the end and fading out smoothly toward
                // the icons, in the separators' colour.
                let Rgba(r, gr, b, a) = self.skin.divider;
                let peak = (a * 1.6).min(0.55);
                let (left, right) = (g.panel_left, g.panel_left + g.panel_w);
                let cv = (g.panel_top + g.panel_h) / 2.0;
                let reach = s.view_start - g.panel_left + g.icon * 0.6;
                // Level at the end, easing away to nothing: no edge anywhere.
                let stops = [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0].map(|p| D2D1_GRADIENT_STOP { position: p, color: rgba(r, gr, b, peak * (1.0 - p * p * (3.0 - 2.0 * p))) });
                if let Ok(collection) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                    for (glow, arrow) in self.arrow_glows.iter_mut().zip(arrows) {
                        let (outer, inner) = match arrow {
                            layout::Arrow::Back => (left, left + reach),
                            layout::Arrow::Forward => (right, right - reach),
                        };
                        let (start_x, start_y, _, _) = frame.rect(outer, cv, outer, cv);
                        let (end_x, end_y, _, _) = frame.rect(inner, cv, inner, cv);
                        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: start_x, Y: start_y }, endPoint: Vector2 { X: end_x, Y: end_y } };
                        *glow = rt.CreateLinearGradientBrush(&line, None, &collection).ok();
                    }
                }
            }
        }
        self.make_chevrons();
    }

    /// Along the edge: the work area's span (beside any taskbar), to fit and centre in.
    fn span(&self) -> (i32, i32) {
        let work = self.screen.work;
        if self.settings.edge.is_side() { (work.top, work.bottom) } else { (work.left, work.right) }
    }

    /// The window starts here along the edge now; what's under the pointer stays where it is on the
    /// screen.
    fn place_window(&mut self, win_x: i32) {
        self.wave.at += (self.win_x - win_x) as f32;
        self.win_x = win_x;
    }

    /// Where the panel may reach on the screen, in window coordinates along the edge (keeping a
    /// small margin at each end, as its length does).
    fn room(&self) -> (f32, f32) {
        let (from, to) = self.span();
        let margin = (8.0 * self.layout.geo.scale).round();
        ((from - self.win_x) as f32 + margin, (to - self.win_x) as f32 - margin)
    }

    /// What the dock's length depends on now, on the screen it's on (keeping a small margin at
    /// each end of it).
    fn with_plan<R>(&self, f: impl FnOnce(&layout::Plan) -> R) -> R {
        let separators: Vec<bool> = self.items.iter().map(|item| item.cfg.is_separator()).collect();
        let (from, to) = self.span();
        let margin = (8.0 * self.dpi as f32 / 96.0).round();
        f(&layout::Plan::new(&self.settings, &separators, self.dpi, Some((to - from) as f32 - 2.0 * margin)))
    }

    /// Scrolling, a chevron at each end (‹ › along the dock, up and down on a side).
    fn make_chevrons(&mut self) {
        self.chevrons = [None, None];
        let g = self.layout.geo;
        let frame = g.frame();
        let inset = (4.0 * g.scale).round();
        let cv = g.pad_top + g.icon / 2.0;
        let tall = (g.icon * 0.8).min(g.panel_h - g.panel_top - 2.0 * inset);
        let half = (g.icon * 0.12).max(5.0 * g.scale).min(tall * 0.3);
        let point = |u: f32, v: f32| {
            let (x, y, _, _) = frame.rect(u, v, u, v);
            Vector2 { X: x, Y: y }
        };
        for (chevron, arrow) in self.chevrons.iter_mut().zip([layout::Arrow::Back, layout::Arrow::Forward]) {
            let Some((from, to)) = self.layout.arrow_span(arrow) else { continue };
            let cu = (from + to) / 2.0;
            let reach = half * 0.5 * if arrow == layout::Arrow::Back { -1.0 } else { 1.0 };
            *chevron = self.renderer.polyline(&[point(cu - reach, cv - half), point(cu + reach, cv), point(cu - reach, cv + half)]);
        }
    }

    /// Replaced icons are only really freed when a frame is drawn (see `Renderer::settle`), so
    /// while the dock is hidden this lets Direct2D tidy up. Without it, a hidden dock that
    /// reloads leaks every replaced icon (about 1 MB per reload).
    fn settle_if_hidden(&mut self) {
        if !self.window_visible {
            self.tidy_hidden();
        }
    }

    /// Starts loading every item's icon at the current size, on the worker thread. Items whose
    /// icon didn't change (same sources and size) keep their image, so reloads don't flicker.
    /// Fail soft: an icon that can't be loaded shows a placeholder, never an error.
    fn load_icons(&mut self, mut previous: HashMap<(Vec<IconSource>, u32), ID2D1Bitmap>) {
        self.generation += 1;
        self.zoom_lru.clear();
        let g = self.layout.geo;
        let (base_px, zoom_px) = (g.icon as u32, g.hover_icon as u32);
        let preview_px = (g.hover_icon.max(g.icon) * PREVIEW_FRACTION).round().max(8.0) as u32;
        let direct = if self.icons.is_none() { IconLoader::new(None).ok() } else { None };
        let mut keep = Vec::new();
        for (index, item) in self.items.iter_mut().enumerate() {
            item.zoom = None;
            item.zoom_requested = false;
            (item.base_ticket, item.zoom_ticket) = (None, None);
            if item.cfg.is_separator() {
                continue;
            }
            // A group's items: each at the dock's size for its pop-up, and the first four small
            // for its tile (unless it has an icon of its own).
            let preview = item.shows_preview();
            let mut previewed = 0;
            for (k, child) in item.children.iter_mut().enumerate() {
                if child.cfg.is_separator() {
                    continue;
                }
                child.sources = icons::sources_for(&resolved(&self.home, &child.cfg), false);
                if child.sources.is_empty() {
                    continue;
                }
                let mut wanted = vec![(Part::Child(k), base_px)];
                if preview && previewed < 4 {
                    wanted.push((Part::Preview(k), preview_px));
                    previewed += 1;
                }
                for (part, size) in wanted {
                    keep.push((child.sources.clone(), size));
                    let slot = if part == Part::Child(k) { &mut child.icon } else { &mut child.preview };
                    // (Not one whose program was updated since: that's made again.)
                    *slot = if self.stale_icons.contains(&child.sources) { None } else { previous.remove(&(child.sources.clone(), size)) };
                    if slot.is_some() {
                        continue;
                    }
                    match (&self.icons, &direct) {
                        (Some(worker), _) => {
                            worker.request(Job { generation: self.generation, item: index, size, part, sources: child.sources.clone(), also: None, ticket: 0 })
                        }
                        (None, Some(loader)) => {
                            let pixels = loader.load(&child.sources, size);
                            if part == Part::Child(k) {
                                self.tints.insert(child.sources.clone(), pixels.as_ref().and_then(icons::main_colour));
                            }
                            *slot = pixels.and_then(|p| self.renderer.bitmap(&p).ok());
                        }
                        (None, None) => {}
                    }
                }
            }
            let resolved = resolved(&self.home, &item.cfg);
            item.sources = icons::sources_for(&resolved, self.bin_full);
            if item.sources.is_empty() {
                continue; // nothing to make an icon from (a group showing its tile, say)
            }
            keep.push((item.sources.clone(), base_px));
            keep.push((item.sources.clone(), zoom_px));
            if item.cfg.kind == Kind::RecycleBin {
                let other = icons::sources_for(&resolved, !self.bin_full);
                keep.push((other.clone(), base_px));
                keep.push((other, zoom_px));
            }
            item.base = if self.stale_icons.contains(&item.sources) { None } else { previous.remove(&(item.sources.clone(), base_px)) };
            if item.base.is_some() {
                continue;
            }
            // Not at this size yet: until it arrives, the old size stands in (scaled), so a size
            // change never flashes empty placeholders.
            let stand_in = previous.keys().find(|(sources, _)| *sources == item.sources).cloned();
            item.base = stand_in.and_then(|key| previous.remove(&key));
            match (&self.icons, &direct) {
                (Some(worker), _) => {
                    self.tickets += 1;
                    item.base_ticket = Some(self.tickets);
                    worker.request(Job {
                        generation: self.generation,
                        item: index,
                        size: base_px,
                        part: Part::Base,
                        sources: item.sources.clone(),
                        also: (zoom_px > base_px).then_some(zoom_px), // the hover size, made in the same go
                        ticket: self.tickets,
                    })
                }
                (None, Some(loader)) => {
                    let pixels = loader.load(&item.sources, base_px);
                    self.tints.insert(item.sources.clone(), pixels.as_ref().and_then(icons::main_colour));
                    item.base = pixels.and_then(|p| self.renderer.bitmap(&p).ok());
                }
                (None, None) => {}
            }
        }
        let wanted: HashSet<&Vec<IconSource>> = keep.iter().map(|(sources, _)| sources).collect();
        self.tints.retain(|sources, _| wanted.contains(sources) && !self.stale_icons.contains(sources));
        self.stale_icons.clear();
        self.stamps_due = true; // the icons' files, as they are now, once these have loaded
        if let Some(worker) = &self.icons {
            worker.prune(keep);
        }
    }

    /// Takes finished icons from the worker and puts them on the dock.
    fn receive_icons(&mut self) {
        self.receive_folder_icons();
        let zooms_kept = if self.magnifies() { ZOOM_KEEP_MAGNIFIED } else { ZOOM_KEEP };
        let Some(worker) = &self.icons else { return };
        let done: Vec<icons::Done> = worker.done.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
        let mut changed = false;
        let mut popup_changed = false;
        for result in done {
            if result.generation != self.generation || result.item >= self.items.len() {
                continue; // from an older layout
            }
            // An icon asked for again since (the Recycle Bin filled up, say): only the last one
            // asked for counts, whichever comes first.
            let item = &mut self.items[result.item];
            let awaited = match result.part {
                Part::Base => Some(&mut item.base_ticket),
                Part::Zoom => Some(&mut item.zoom_ticket),
                Part::Child(_) | Part::Preview(_) => None,
            };
            if let Some(ticket) = awaited {
                if *ticket != Some(result.ticket) {
                    continue;
                }
                *ticket = None;
            }
            // An icon's main colour, for the glow (from the dock-size icons, not the zoom ones).
            if result.part != Part::Zoom {
                let item = &self.items[result.item];
                let sources = match result.part {
                    Part::Child(k) | Part::Preview(k) => item.children.get(k).map(|child| &child.sources),
                    _ => Some(&item.sources),
                };
                if let Some(sources) = sources.filter(|sources| !self.tints.contains_key(*sources)) {
                    let tint = result.pixels.as_ref().and_then(icons::main_colour);
                    self.tints.insert(sources.clone(), tint);
                }
            }
            let bitmap = result.pixels.and_then(|p| self.renderer.bitmap(&p).ok());
            let item = &mut self.items[result.item];
            if result.part == Part::Zoom {
                item.zoom = bitmap;
                self.zoom_lru.retain(|&i| i != result.item);
                self.zoom_lru.push_back(result.item);
                while self.zoom_lru.len() > zooms_kept {
                    if let Some(oldest) = self.zoom_lru.pop_front() {
                        self.items[oldest].zoom = None;
                        self.items[oldest].zoom_requested = false;
                    }
                }
            } else {
                match result.part {
                    Part::Child(k) => {
                        if let Some(child) = item.children.get_mut(k) {
                            child.icon = bitmap;
                        }
                        popup_changed |= self.group.as_ref().is_some_and(|open| open.index == result.item);
                    }
                    Part::Preview(k) => {
                        if let Some(child) = item.children.get_mut(k) {
                            child.preview = bitmap;
                        }
                    }
                    _ => item.base = bitmap,
                }
            }
            changed = true;
        }
        if popup_changed {
            self.render_popup();
        }
        if !self.icons_coming() {
            if let Some(started) = self.started.take() {
                log_info!("all icons loaded {} ms after start", started.elapsed().as_millis());
            }
            if std::mem::take(&mut self.stamps_due) {
                self.check_icon_stamps(true);
            }
        }
        if changed {
            if self.window_visible { self.render() } else { self.settle_if_hidden() }
        }
    }

    /// Whether an icon for the dock itself (not a bigger one, nor a pop-up's) is still on its way.
    fn icons_coming(&self) -> bool {
        self.items.iter().any(|item| item.base_ticket.is_some())
    }

    /// Asks for the zoom-size icon the first time an item is hovered.
    fn request_zoom(&mut self, index: usize) {
        let zoom_px = self.layout.geo.hover_icon as u32;
        let Some(item) = self.items.get_mut(index) else { return };
        if item.zoom.is_some() || item.zoom_requested || zoom_px <= self.layout.geo.icon as u32 || item.sources.is_empty() {
            return;
        }
        if let Some(worker) = &self.icons {
            item.zoom_requested = true;
            self.tickets += 1;
            item.zoom_ticket = Some(self.tickets);
            worker.request(Job { generation: self.generation, item: index, size: zoom_px, part: Part::Zoom, sources: item.sources.clone(), also: None, ticket: self.tickets });
        }
    }

    /// The Recycle Bin is on the dock, and may be looked at (not in safe mode).
    fn shows_bin(&self) -> bool {
        !self.safe_mode && self.items.iter().any(|item| item.cfg.kind == Kind::RecycleBin)
    }

    /// Checks whether the Recycle Bin has anything in it, off the UI thread and at most every
    /// few seconds, so drives that are asleep aren't woken more than needed.
    fn check_recycle_bin(&mut self) {
        let now = Instant::now();
        let Some(hwnd) = self.hwnd else { return };
        if !self.shows_bin() || !self.bin_checks.due(now) {
            return;
        }
        self.bin_checks.begin(now);
        let result = self.bin_result.clone();
        let hwnd_value = hwnd.0 as isize;
        std::thread::spawn(move || {
            let started = Instant::now();
            let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
            let full = unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.map(|()| info.i64NumItems > 0);
            let took = started.elapsed();
            if took > Duration::from_millis(500) {
                log_info!("Recycle Bin check took {} ms (a drive may have been asleep)", took.as_millis());
            }
            if let Ok(mut slot) = result.lock() {
                *slot = Some(full);
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_BIN, WPARAM(0), LPARAM(0));
            }
        });
    }

    /// Hears the Recycle Bin change while there's one on the dock, and not otherwise.
    fn watch_bin(&mut self) {
        if !self.shows_bin() {
            self.bin_news = None;
        } else if self.bin_news.is_none() {
            self.bin_news = self.hwnd.and_then(|hwnd| system::BinNews::start(hwnd, WM_APP_BIN_NEWS));
        }
    }

    /// The Recycle Bin changed since it was last looked at: looks again in a moment, if the dock
    /// can be seen (a hidden one looks as it comes out).
    fn schedule_bin_check(&mut self) {
        if let Some(wait) = self.bin_checks.wait(Instant::now(), self.window_visible) {
            self.bin_checks.waiting = true;
            self.start_timer(TIMER_BIN, wait.as_millis() as u32);
        }
    }

    /// Checks items for programs that moved (e.g. an app update) on a worker thread, repairs
    /// dock.toml where the fix is unambiguous, and reports the rest. Never in safe start or
    /// read-only mode, where the file mustn't be saved over.
    fn start_heal(&mut self) {
        let (Some(store), Some(hwnd)) = (self.store.clone(), self.hwnd) else { return };
        if self.mode != Mode::Normal || self.healing || self.safe_mode {
            return;
        }
        self.healing = true;
        let home = self.home.clone();
        let result = self.heal_result.clone();
        let hwnd_value = hwnd.0 as isize;
        std::thread::spawn(move || {
            let report = heal::heal(&store, &home, &heal::RealFs);
            if let Ok(mut slot) = result.lock() {
                *slot = Some(report);
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_HEALED, WPARAM(0), LPARAM(0));
            }
        });
    }

    /// A healing pass finished: dim what's missing, and say what was repaired. (A repair
    /// changes dock.toml, which the dock then reloads by itself.)
    fn receive_heal(&mut self) {
        self.healing = false;
        let Some(report) = self.heal_result.lock().ok().and_then(|mut slot| slot.take()) else { return };
        self.missing = report.missing.iter().filter(|spot| spot.child.is_none()).map(|spot| spot.index).filter(|&i| i < self.items.len()).collect();
        self.missing_children = report.missing.iter().filter_map(|spot| spot.child.map(|child| (spot.index, child))).collect();
        for &index in &self.missing {
            let item = &mut self.items[index];
            item.label = tr!("{name} (not found)", name = item.cfg.name).encode_utf16().collect();
        }
        if !self.missing.is_empty() {
            self.names = None; // drawn again with "(not found)"
        }
        // Each program is mentioned once per session, however often it's repaired.
        let news: Vec<&heal::Fix> = report.fixed.iter().filter(|fix| self.repairs_told.insert(fix.name.to_lowercase())).collect();
        if !news.is_empty() {
            let programs: String = news.iter().map(|fix| format!("• {}\n", fix.line)).collect();
            system::notice(tr!(
                "Some programs moved when they were updated, so the dock now opens them from their new folders:\n\n{programs}\nYour dock as it was is kept in Dock settings > Versions.",
                programs = programs
            ));
        }
        if self.window_visible {
            self.render();
        }
    }

    /// At logon a network drive or a synced folder may not be there yet, so items show "(not
    /// found)" and some icons a placeholder. They get a second look, read-only: when the dock
    /// comes out (at most every 5 minutes; `force` after waking or a display change). If one is
    /// back, the dock refreshes (and saves any repair) when it next hides, so nothing you're
    /// doing is interrupted.
    fn recheck_missing(&mut self, force: bool) {
        let Some(hwnd) = self.hwnd else { return };
        if self.safe_mode || self.mode != Mode::Normal || self.missing_checking || self.refresh_on_hide || self.icons_coming() {
            return;
        }
        if !force && self.missing_checked.is_some_and(|at| at.elapsed() < MISSING_RECHECK_EVERY) {
            return;
        }
        let placeholders = self.placeholder_retries > 0
            && self.items.iter().any(|item| item.base.is_none() && !item.sources.is_empty() && item.cfg.kind != Kind::Group && !item.cfg.is_separator());
        let targets: Vec<String> = self
            .missing
            .iter()
            .filter_map(|&index| self.items.get(index).map(|item| &item.cfg))
            .chain(self.missing_children.iter().filter_map(|&(index, child)| self.items.get(index)?.children.get(child).map(|child| &child.cfg)))
            .map(|cfg| self.home.resolve(&cfg.target))
            .collect();
        if targets.is_empty() && !placeholders {
            return;
        }
        self.missing_checked = Some(Instant::now());
        if placeholders {
            self.placeholder_retries -= 1;
            log_info!("some icons are placeholders; trying them again when the dock hides");
            self.refresh_on_hide = true;
            return;
        }
        self.missing_checking = true;
        let hwnd_value = hwnd.0 as isize;
        std::thread::spawn(move || {
            let back = targets.iter().any(|target| Path::new(target).exists() || heal::find_moved(target, &heal::RealFs).is_some());
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_MISSING_CHECKED, WPARAM(back as usize), LPARAM(0));
            }
        });
    }

    /// A program updated while the dock runs gets a new icon on the dock too, not only on hover:
    /// a look in the background at each icon's files (their size and date; not on a network
    /// place), once the icons have loaded and when the dock comes out (at most every 30 s). An
    /// icon whose files changed is made again when the dock next hides.
    fn check_icon_stamps(&mut self, force: bool) {
        let Some(hwnd) = self.hwnd else { return };
        if self.safe_mode || self.stamps_coming.is_some() || (!force && self.stamps_checked.is_some_and(|at| at.elapsed() < STAMP_CHECK_EVERY)) {
            return;
        }
        let all: Vec<Vec<IconSource>> = self
            .items
            .iter()
            .flat_map(|item| std::iter::once(&item.sources).chain(item.children.iter().filter(|_| item.cfg.kind == Kind::Group).map(|child| &child.sources)))
            .filter(|sources| !sources.is_empty() && !icons::on_network(sources))
            .cloned()
            .collect();
        self.stamps_checked = Some(Instant::now());
        let (send, coming) = std::sync::mpsc::channel();
        self.stamps_coming = Some(coming);
        let hwnd_value = hwnd.0 as isize;
        std::thread::spawn(move || {
            let stamps: Vec<(Vec<IconSource>, u64)> = all.into_iter().map(|sources| { let stamp = icons::source_stamp(&sources); (sources, stamp) }).collect();
            let _ = send.send(stamps);
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_STAMPS_CHECKED, WPARAM(0), LPARAM(0));
            }
        });
    }

    /// The look at the icons' files finished: any whose program was updated is made again.
    fn receive_icon_stamps(&mut self) {
        let Some(stamps) = self.stamps_coming.take().and_then(|coming| coming.try_recv().ok()) else { return };
        let now: HashSet<&Vec<IconSource>> = stamps.iter().map(|(sources, _)| sources).collect();
        self.icon_stamps.retain(|sources, _| now.contains(sources));
        let changed = icons::changed_since(&mut self.icon_stamps, stamps);
        if changed.is_empty() {
            return;
        }
        for sources in &changed {
            let name = self
                .items
                .iter()
                .flat_map(|item| std::iter::once((&item.sources, &item.cfg)).chain(item.children.iter().map(|child| (&child.sources, &child.cfg))))
                .find(|(s, _)| *s == sources)
                .map(|(_, cfg)| edit::label_of(cfg));
            log_info!("{} was updated; its icon is made again when the dock hides", name.as_deref().unwrap_or("a program"));
        }
        self.stale_icons.extend(changed);
        self.refresh_on_hide = true;
        if !self.window_visible || self.resting {
            self.refresh_hidden();
        }
    }

    /// The second look at missing items finished.
    fn receive_missing_check(&mut self, back: bool) {
        self.missing_checking = false;
        if back {
            log_info!("a missing item is back; refreshing the dock when it hides");
            self.refresh_on_hide = true;
            if !self.window_visible || self.resting {
                self.refresh_hidden();
            }
        }
    }

    /// Reloads the dock while it's out of sight (icons that were placeholders are tried again,
    /// and missing items are checked and repaired).
    fn refresh_hidden(&mut self) {
        if !std::mem::take(&mut self.refresh_on_hide) {
            return;
        }
        log_info!("refreshing out of sight (placeholder icons, a missing item or an updated program)");
        if let Err(e) = self.reload_keeping_undo() {
            log_warn!("couldn't refresh the dock: {e}");
        }
    }

    /// For tests: what the dock holds now (see WM_APP_TEST_STATS).
    fn test_stats(&self) -> String {
        let count = |f: &dyn Fn(&Item) -> usize| -> usize { self.items.iter().map(f).sum() };
        format!(
            "private_mb={:.2} items={} base={} zoom={} zoom_lru={} child_icons={} child_previews={} glow_mask={} tints={} labels_kb={} missing={} {} {}",
            system::private_mb(),
            self.items.len(),
            count(&|item| usize::from(item.base.is_some())),
            count(&|item| usize::from(item.zoom.is_some())),
            self.zoom_lru.len(),
            count(&|item| item.children.iter().filter(|child| child.icon.is_some()).count()),
            count(&|item| item.children.iter().filter(|child| child.preview.is_some()).count()),
            usize::from(self.glow_mask.is_some()),
            self.tints.len(),
            count(&|item| item.label.capacity() * 2 + item.children.iter().map(|child| child.label.capacity() * 2).sum::<usize>()) / 1024,
            self.missing.len(),
            self.renderer.describe(),
            system::heap_and_threads(),
        )
    }

    /// For tests: what the dock shows now, as JSON (see WM_APP_TEST_STATE). Positions are real
    /// screen pixels; an icon's rect is where it is when the dock is out.
    fn test_state(&self) -> String {
        let g = self.layout.geo;
        let s = &self.settings;
        // The dock's own directions (along, away from its edge) on the screen, all the way out.
        let (out_x, out_y) = self.origin_at(0);
        let (out_x, out_y) = (out_x as f32, out_y as f32);
        let frame = g.frame();
        let out_rect = |along0: f32, away0: f32, along1: f32, away1: f32| {
            let (left, top, right, bottom) = frame.rect(along0, away0, along1, away1);
            json_rect(out_x + left, out_y + top, out_x + right, out_y + bottom)
        };
        // Where the pointer brings it out: the screen's edge, in the middle of the dock.
        let (reveal_x, reveal_y) = self.place().point(g.win_w / 2, 0);
        let mut window = RECT::default();
        if let Some(hwnd) = self.hwnd {
            let _ = unsafe { GetWindowRect(hwnd, &mut window) };
        }
        let items: Vec<String> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let cfg = &item.cfg;
                // Its icon, and its whole slot (the gaps either side count as it too).
                let place = self.layout.slots.iter().find(|slot| slot.item == index).map_or(r#""rect":null,"slot":null,"in_view":false"#.to_string(), |slot| {
                    let (left, centre) = (g.origin + slot.left, slot.center(&g));
                    let half = if slot.separator { slot.width / 2.0 } else { g.icon / 2.0 };
                    let (icon_top, icon_bottom) = (g.pad_top, g.pad_top + g.icon);
                    format!(
                        r#""rect":{},"slot":{},"in_view":{}"#,
                        out_rect(centre - half, icon_top, centre + half, icon_bottom),
                        out_rect(left, icon_top, left + slot.width, icon_bottom),
                        // (Scrolling: it shows whole between the arrows.)
                        self.layout.shown_part(centre - half, centre + half) > 0.999,
                    )
                });
                let children: Vec<String> = item
                    .children
                    .iter()
                    .enumerate()
                    .map(|(child, inner)| {
                        format!(
                            r#"{{"label":{},"target":{},"resolved":{},"missing":{}}}"#,
                            json_text(&edit::label_of(&inner.cfg)),
                            json_text(&inner.cfg.target),
                            json_text(&self.home.resolve(&inner.cfg.target)),
                            self.missing_children.contains(&(index, child)),
                        )
                    })
                    .collect();
                format!(
                    r#"{{"index":{index},"label":{},"shown":{},"name":{},"kind":"{:?}","target":{},"resolved":{},"args":{},"start_in":{},"run":"{:?}","admin":{},"icon":{},"missing":{},"takes_drops":{},{place},"children":[{}]}}"#,
                    json_text(&edit::label_of(cfg)),
                    json_text(&String::from_utf16_lossy(&item.label)), // the name as drawn under it
                    json_text(&cfg.name),
                    cfg.kind,
                    json_text(&cfg.target),
                    json_text(&self.home.resolve(&cfg.target)),
                    json_text(&cfg.args),
                    json_text(&cfg.start_in),
                    cfg.run,
                    cfg.admin,
                    json_text(&cfg.icon),
                    self.missing.contains(&index),
                    self.takes_drops(index),
                    children.join(","),
                )
            })
            .collect();
        let group = self.group.as_ref().map_or("null".to_string(), |open| {
            let l = &open.layout;
            let (gx, gy) = (l.x as f32, l.y as f32);
            // Each item's icon where it is unscrolled (a folder's scrolled out of sight are
            // off its view), and whether it's a folder.
            let cells = |layout: &popup::Layout, children: &[Child], dirs: &[bool]| -> String {
                let (x, y) = (layout.x as f32, layout.y as f32);
                layout
                    .cells
                    .iter()
                    .zip(children)
                    .enumerate()
                    .map(|(k, (cell, child))| {
                        let r = cell.icon;
                        let dir = dirs.get(k).copied().unwrap_or(false);
                        format!(r#"{{"label":{},"rect":{},"dir":{dir}}}"#, json_text(&edit::label_of(&child.cfg)), json_rect(x + r.left, y + r.top, x + r.right, y + r.bottom))
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let view = |layout: &popup::Layout| {
                let (x, y, v) = (layout.x as f32, layout.y as f32, layout.view);
                json_rect(x + v.left, y + v.top, x + v.right, y + v.bottom)
            };
            let f = open.folder.as_ref();
            let no_dirs = Vec::new();
            // A folder's lists beside its own: each one's place, its rows, how far it's scrolled.
            let beside: Vec<String> = f
                .map(|f| &f.beside[..])
                .unwrap_or_default()
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let p = &b.layout;
                    format!(
                        r#"{{"level":{},"name":{},"from_row":{},"rect":{},"view":{},"scroll":{:.1},"hovered":{},"cells":[{}]}}"#,
                        i + 1,
                        json_text(&b.name),
                        b.from_row,
                        json_rect(p.x as f32 + p.panel.left, p.y as f32 + p.panel.top, p.x as f32 + p.panel.right, p.y as f32 + p.panel.bottom),
                        view(p),
                        p.scroll,
                        json_index(b.hovered),
                        cells(p, &b.children, &b.dirs),
                    )
                })
                .collect();
            format!(
                r#"{{"index":{},"rect":{},"hovered":{},"list":{},"view":{},"scroll":{:.1},"cells":[{}],"beside":[{}]}}"#,
                open.index,
                json_rect(gx, gy, gx + l.width as f32, gy + l.height as f32),
                json_index(open.hovered),
                l.list,
                view(l),
                l.scroll,
                cells(l, &self.items[open.index].children, f.map_or(&no_dirs, |f| &f.dirs)),
                beside.join(","),
            )
        });
        // A drag under way: where letting go would put it (a gap among the other items, into a
        // group, or off the dock).
        let drag = self.drag.as_ref().map_or("null".to_string(), |drag| {
            format!(
                r#"{{"index":{},"child":{},"gap":{},"into":{},"off":{}}}"#,
                drag.index,
                json_index(drag.child),
                json_index(drag.gap),
                json_index(drag.into),
                drag.gap.is_none() && drag.into.is_none() && drag.in_popup.is_none()
            )
        });
        // Scrolling: how far along (from 0 to max), the items showing whole, and where each arrow
        // is on the screen and whether it can go on.
        let scroll = self.layout.scroll.map_or("null".to_string(), |scroll| {
            let shown = self.layout.whole_in_view();
            let arrow = |arrow: layout::Arrow| {
                self.layout.arrow_span(arrow).map_or("null".to_string(), |(from, to)| {
                    format!(r#"{{"rect":{},"live":{},"lit":{}}}"#, out_rect(from, g.panel_top, to, g.panel_h), self.layout.can_scroll(arrow, self.scroll_target), self.arrow_hovered == Some(arrow))
                })
            };
            format!(
                r#"{{"offset":{:.1},"target":{:.1},"max":{:.1},"first":{},"last":{},"back":{},"forward":{}}}"#,
                scroll.offset,
                self.scroll_target,
                scroll.max_offset(),
                json_index(shown.first().copied()),
                json_index(shown.last().copied()),
                arrow(layout::Arrow::Back),
                arrow(layout::Arrow::Forward),
            )
        });
        // The dock's ends on the screen, whether they can be dragged, and one being dragged (or
        // settling) with what it says.
        let length = {
            let end = |at: f32| out_rect(at - 1.0, g.panel_top, at + 1.0, g.panel_h);
            let word = |end: layout::End| if end == layout::End::Near { r#""near""# } else { r#""far""# };
            format!(
                r#"{{"resizable":{},"near":{},"far":{},"hovered":{},"held":{},"settling":{},"note":{}}}"#,
                self.can_resize(),
                end(g.panel_left),
                end(g.panel_left + g.panel_w),
                self.end_hovered.map_or("null", word),
                self.resize.as_ref().filter(|resize| resize.held).map_or("null", |resize| word(resize.pull.end)),
                self.resize.as_ref().is_some_and(|resize| !resize.held),
                self.length_note.as_ref().map_or("null".to_string(), |note| json_text(&String::from_utf16_lossy(&note.text))),
            )
        };
        let strip = self.strip.as_ref().map_or("null".to_string(), |strip| {
            let on_screen = |r: &D2D_RECT_F| json_rect(out_x + r.left, out_y + r.top, out_x + r.right, out_y + r.bottom);
            format!(
                r#"{{"text":{},"rect":{},"undo":{}}}"#,
                json_text(&String::from_utf16_lossy(&strip.text)),
                on_screen(&strip.rect),
                strip.undo_rect.as_ref().map_or("null".to_string(), on_screen),
            )
        });
        format!(
            concat!(
                r#"{{"window":{{"rect":{},"visible":{},"reveal":{:.3},"reveal_target":{:.3}}},"#,
                r#""mode":"{:?}","safe_mode":{},"locked":{},"bin_full":{},"menu_open":{},"dragging":{},"picking":{},"hovered":{},"hint":{},"#,
                r#""hotkey":{},"hotkey_registered":{},"tray":{},"screen":{{"id":{},"number":{},"main":{},"dpi":{}}},"#,
                r#""settings":{{"icon_size":{},"zoom_size":{},"zoom_ms":{},"spacing":{},"popup_delay_ms":{},"hide_delay_ms":{},"slide_in_ms":{},"slide_out_ms":{},"show_labels":{},"always_show_labels":{},"label_size":{},"background_opacity":{},"icon_opacity":{},"launch_effect":"{:?}","hover_zoom":"{:?}","hover_move":"{:?}","look":"{:?}","style":"{:?}","hover_glow":"{:?}","afterglow":{},"monitor":{},"auto_hide":{},"stay_out":"{:?}","edge":"{:?}","double_click":{},"overflow":"{:?}","icons_at_a_time":{},"drag_to_resize":{}}},"resting":{},"lowered":{},"poll_ms":{},"reveal_point":{{"x":{},"y":{}}},"push":{{"shared":{},"listening":{},"pointer_pushes":{}}},"#,
                r#""pixels":{{"scale":{},"icon":{},"zoom":{},"gap":{},"panel":{},"panel_top":{},"radius":{}}},"windows_dark":{},"#,
                r#""undo":{},"strip":{},"drag":{},"group":{},"scroll":{},"length":{},"items":[{}]}}"#,
            ),
            json_rect(window.left as f32, window.top as f32, window.right as f32, window.bottom as f32),
            self.window_visible,
            self.reveal,
            self.reveal_target,
            self.mode,
            self.safe_mode,
            s.locked,
            self.bin_full,
            self.menu_open,
            self.drag.is_some(),
            self.picking,
            json_index(self.hovered),
            // The item that says "Double-click to open" in place of its name (with the text shown).
            match self.hint {
                Some(Pressed::Item(index)) => format!(r#"{{"item":{index},"child":null,"text":{}}}"#, json_text(crate::text::t(DOUBLE_CLICK_HINT))),
                Some(Pressed::Child(group, k)) => format!(r#"{{"item":{group},"child":{k},"text":{}}}"#, json_text(crate::text::t(DOUBLE_CLICK_HINT))),
                Some(Pressed::Beside(level, k)) => format!(r#"{{"item":null,"beside":{level},"child":{k},"text":{}}}"#, json_text(crate::text::t(DOUBLE_CLICK_HINT))),
                None => "null".to_string(),
            },
            json_text(&s.hotkey),
            self.hotkey.is_some(),
            self.tray.is_some(),
            json_text(&self.screen.id),
            json_text(&self.screen.number),
            self.screen.main,
            self.dpi,
            s.icon_size,
            s.zoom_size,
            s.zoom_ms,
            s.spacing,
            s.popup_delay_ms,
            s.hide_delay_ms,
            s.slide_in_ms,
            s.slide_out_ms,
            s.show_labels,
            s.always_show_labels,
            s.label_size,
            s.background_opacity,
            s.icon_opacity,
            s.launch_effect,
            s.hover_zoom,
            s.hover_move,
            s.look,
            s.style,
            s.hover_glow,
            s.afterglow,
            json_text(&s.monitor),
            s.auto_hide,
            s.stay_out,
            s.edge,
            s.double_click,
            s.overflow,
            s.icons_at_a_time,
            s.drag_to_resize,
            self.resting,
            self.lowered,
            self.poll_ms,
            reveal_x,
            reveal_y,
            self.place().shared(),
            self.listening,
            self.pointer_pushes,
            g.scale,
            g.icon,
            g.hover_icon,
            g.gap,
            out_rect(g.panel_left, 0.0, g.panel_left + g.panel_w, g.panel_h),
            g.panel_top,
            g.radius,
            self.windows_dark,
            self.undo.as_ref().map_or("null".to_string(), |step| json_text(&step.what)),
            strip,
            drag,
            group,
            scroll,
            length,
            items.join(","),
        )
    }

    /// The Recycle Bin check finished: switch its icon between empty and full. When Windows
    /// couldn't say, it stays as it is and is looked at again in a while.
    fn receive_bin_state(&mut self) {
        let found = self.bin_result.lock().ok().and_then(|mut slot| slot.take());
        self.bin_checks.done(!matches!(found, Some(Err(_))));
        self.schedule_bin_check(); // it changed again meanwhile, or there was no answer
        let full = match found {
            Some(Ok(full)) => full,
            Some(Err(e)) => {
                if self.bin_checks.failed == 1 {
                    log_info!("Windows couldn't say what's in the Recycle Bin ({e}); its icon stays as it is");
                }
                return;
            }
            None => return,
        };
        if full == self.bin_full {
            return;
        }
        self.bin_full = full;
        log_info!("Recycle Bin is {}", if full { "full" } else { "empty" });
        let (base_px, zoom_px) = (self.layout.geo.icon as u32, self.layout.geo.hover_icon as u32);
        for index in 0..self.items.len() {
            let item = &mut self.items[index];
            if item.cfg.kind != Kind::RecycleBin {
                continue;
            }
            item.sources = icons::sources_for(&resolved(&self.home, &item.cfg), full);
            let bigger = std::mem::take(&mut item.zoom_requested);
            (item.zoom, item.zoom_ticket) = (None, None);
            self.zoom_lru.retain(|&i| i != index);
            if let Some(worker) = &self.icons {
                self.tickets += 1;
                item.base_ticket = Some(self.tickets);
                worker.request(Job {
                    generation: self.generation,
                    item: index,
                    size: base_px,
                    part: Part::Base,
                    sources: item.sources.clone(),
                    also: (zoom_px > base_px).then_some(zoom_px),
                    ticket: self.tickets,
                });
            }
            if bigger {
                self.request_zoom(index); // the pointer may still be on it
            }
        }
    }

    /// Re-reads dock.toml. On an error the current setup stays as it is and the message is
    /// returned for the caller to show (outside the dock's borrow).
    fn reload(&mut self) -> std::result::Result<(), String> {
        self.cancel_drag(); // positions are about to change
        self.close_group("dock.toml changed");
        let Some(store) = self.store.clone() else { return Ok(()) };
        let path = store.config_path().to_path_buf();
        let stamp = modified(&path);
        let text = match config::read_text(&path) {
            Ok(text) => text,
            // Held by another program (antivirus, a sync app): the current setup stays, and the
            // file is tried again, quietly, for as long as it takes. This version isn't recorded
            // as loaded, so it's read as soon as it can be. Only if it stays unreadable for a
            // while is that said, once.
            Err(e) if e.kind() != std::io::ErrorKind::InvalidData => {
                let since = *self.unreadable_since.get_or_insert_with(Instant::now);
                if self.read_retries == 0 {
                    log_info!("couldn't read dock.toml just now ({e}); trying again");
                }
                self.read_retries = self.read_retries.saturating_add(1);
                self.start_timer(TIMER_READ_RETRY, if self.read_retries < READ_RETRIES { READ_RETRY_MS } else { READ_RETRY_SLOW_MS });
                if since.elapsed() < UNREADABLE_TELL_AFTER || self.unreadable_told {
                    return Ok(());
                }
                self.unreadable_told = true;
                log_warn!("dock.toml still can't be read ({e})");
                return Err(self.start_notice.take().unwrap_or_else(|| {
                    tr!(
                        "Your dock's file can't be opened right now: {error}\n\nAnother program may be using it. The dock keeps its current setup and switches to your changes as soon as the file can be read.",
                        error = e
                    )
                }));
            }
            Err(e) => {
                self.read_retries = 0;
                self.watch.loaded(stamp); // reported once, not every second
                return Err(tr!("Your dock's file couldn't be read. {error}\n\nThe dock keeps its current setup until the file is fixed.", error = e));
            }
        };
        if self.unreadable_since.take().is_some() {
            log_info!("dock.toml can be read again");
        }
        self.read_retries = 0;
        self.unreadable_told = false;
        self.start_notice = None;
        // Remember this version even if it fails, so a broken file is reported once, not every second.
        self.watch.loaded(stamp);
        self.loaded_text = Some(fingerprint(&text));
        if text.trim().is_empty() {
            log_warn!("dock.toml is empty; keeping the current setup");
            return Err(tr!(
                "Your dock's file is empty, so the dock keeps your items as they are. It reads the file again once it has items in it (Dock settings > Versions has your recent versions)."
            )
            .into());
        }
        let parsed = config::parse(&text)
            .map_err(|e| tr!("Your dock's file has an error:\n\n{error}\n\nThe dock keeps its current setup until the file is fixed.", error = e))
            .inspect_err(|e| log_warn!("reload failed: {e}"))?;
        for warning in &parsed.warnings {
            log_warn!("dock.toml: {warning}");
        }
        if self.mode == Mode::SafeStart {
            log_info!("dock.toml is readable again; leaving safe start");
        }
        self.mode = if parsed.read_only { Mode::ReadOnly } else { Mode::Normal };
        if self.mode == Mode::Normal {
            store.remember_good(&text);
        }
        log_info!("reloaded {}", path.display());
        self.previewing = false;
        let config = parsed.config;
        let previous = self.take_icons();
        let checking_was = self.settings.check_updates;
        let staying_was = (self.settings.auto_hide, self.settings.stay_out);
        self.settings = config.dock;
        self.length_read = false;
        if let Some(save) = &mut self.length_save {
            // An end was dragged and that isn't in the file yet: it's still what was chosen last.
            if !save.ours.contains(&self.settings.icons_at_a_time) {
                save.before = self.settings.icons_at_a_time;
            }
            self.settings.icons_at_a_time = save.ours.last().copied().unwrap_or(save.before);
        }
        crate::text::use_setting(&self.settings.language); // (its menus and messages: from now on)
        self.apply_hotkey();
        self.apply_tray();
        if self.settings.check_updates != checking_was {
            self.schedule_update_check(true);
        }
        let before: Vec<ItemKey> = self.items.iter().map(|item| item_key(&item.cfg)).collect();
        self.items = config.items.into_iter().map(Item::new).collect();
        self.watch_bin();
        let changed = changed_item(&before, &self.items.iter().map(|item| item_key(&item.cfg)).collect::<Vec<_>>());
        self.hovered = None;
        self.pressed = None;
        self.clicks.reset();
        // The items may have moved: a press before this never pairs with one after it.
        self.double.reset();
        self.second_press = false;
        self.lone_click = None;
        self.hint = None;
        self.stop_timer(TIMER_LONE_CLICK);
        self.missing.clear();
        self.relayout_keeping(previous);
        // Scrolling: what was just added, put back, undone or moved comes into view.
        if let Some(index) = changed.filter(|_| self.layout.scroll.is_some() && !before.is_empty()) {
            let target = self.layout.showing(index, self.scroll_target);
            self.scroll_to(target, "a change on the dock");
        }
        if self.window_visible {
            self.render(); // when hidden, the next reveal draws it
        }
        if (self.settings.auto_hide, self.settings.stay_out) != staying_was {
            self.apply_staying_out();
        }
        self.start_heal();
        Ok(())
    }

    /// "Restore last working version": keeps the broken file as a pinned backup, then puts
    /// last-good back and reloads it.
    fn restore_last_good(&mut self) -> std::result::Result<(), String> {
        let store = self.store.clone().ok_or(tr!("There's nothing to restore."))?;
        let good = store.last_good().ok_or(tr!("There's no earlier working version to restore."))?;
        if let Some(kept) = store.pin("broken") {
            log_info!("kept the broken dock.toml as {}", kept.display());
        }
        store.replace(&good)?;
        log_info!("restored the last working version of dock.toml");
        self.reload()
    }

    // ---- Editing ------------------------------------------------------------------------------

    /// Edits are saved to dock.toml straight away, so they need a file that's safe to write.
    fn editable(&self) -> std::result::Result<(Store, Removed), String> {
        match self.mode {
            Mode::Normal => {}
            Mode::ReadOnly => return Err(tr!("Your dock was saved by a newer Desktop Dock, so this one can't change it.").into()),
            Mode::SafeStart => return Err(tr!("Your dock's file can't be read right now, so it can't be changed. Fix the file, or right-click the dock > Restore last working version.").into()),
        }
        match (&self.store, &self.removed) {
            (Some(store), Some(removed)) => Ok((store.clone(), removed.clone())),
            _ => Err(tr!("This copy of the dock can't change your dock.").into()),
        }
    }

    /// The item at `spot` as loaded.
    fn cfg_at(&self, spot: Spot) -> Option<&ItemConfig> {
        let item = self.items.get(spot.index)?;
        match spot.child {
            None => Some(&item.cfg),
            Some(child) => item.children.get(child).map(|child| &child.cfg),
        }
    }

    /// What the item at `spot` is called where people see it (its name, or what kind of thing it
    /// is in the language in use), if it's still the one called `expect`; otherwise `expect`.
    fn shown_as(&self, spot: Spot, expect: &str) -> String {
        match self.cfg_at(spot) {
            Some(cfg) if edit::label_of(cfg) == expect => edit::shown_label_of(cfg),
            _ => expect.to_string(),
        }
    }

    /// What the item at `spot` is called where people see it.
    fn shown_at(&self, spot: Spot) -> String {
        self.cfg_at(spot).map(edit::shown_label_of).unwrap_or_default()
    }

    /// Takes an item off the dock. Nothing is lost: Undo on the strip that appears puts it straight
    /// back, and afterwards it's in Recently removed (right-click → Put back).
    fn remove_item(&mut self, index: usize, expect: &str) -> std::result::Result<(), String> {
        let (store, removed) = self.editable()?;
        let label = edit::label_of(&self.items.get(index).ok_or(tr!("That item isn't there any more."))?.cfg);
        if label != expect {
            return Err(tr!("The dock changed while the menu was open ({name} has moved), so nothing was done. Try again.", name = expect));
        }
        let shown = self.shown_at(Spot::dock(index));
        let (table, change) = store.change(|doc| edit::remove(doc, Spot::dock(index), &label))?;
        let removed_id = removed.add(&table, index, None).inspect_err(|e| log_warn!("Recently removed: {e}")).ok();
        log_info!("removed {label}");
        self.show_change(UndoStep { what: format!("remove {label}"), change, removed_id, put_back: None }, tr!("Removed {name}", name = shown))
    }

    /// Puts a Recently removed item back where it was.
    fn put_back(&mut self, id: &str) -> std::result::Result<(), String> {
        let (store, removed) = self.editable()?;
        let entry = removed.take(id).ok_or(tr!("It's no longer in Recently removed."))?;
        let result = store.change(|doc| {
            let spot = edit::put_back_spot(doc, entry.was_at, entry.was_in.as_deref());
            edit::insert(doc, spot, entry.table.clone())
        });
        let ((), change) = result.inspect_err(|_| {
            let _ = removed.restore(&entry); // leave it in the list
        })?;
        let label = edit::label(&entry.table);
        log_info!("put back {label}");
        let done = tr!("Put {name} back", name = entry.label);
        self.show_change(UndoStep { what: format!("put back {label}"), change, removed_id: None, put_back: Some(entry) }, done)
    }

    /// Undoes the latest change (the strip's Undo), unless dock.toml was changed by hand since:
    /// then nothing is touched.
    fn undo(&mut self) -> std::result::Result<(), String> {
        let (store, removed) = self.editable()?;
        let step = self.undo.take().ok_or(tr!("There's nothing to undo."))?;
        store.revert(&step.change)?;
        if let Some(id) = &step.removed_id {
            removed.take(id);
        }
        if let Some(entry) = &step.put_back {
            let _ = removed.restore(entry).inspect_err(|e| log_warn!("Recently removed: {e}"));
        }
        log_info!("undid: {}", step.what);
        self.strip = None;
        self.reload_keeping_undo()
    }

    /// Moves an item along the dock into `gap` (counted among the other items).
    fn move_to(&mut self, from: usize, gap: usize, expect: &str) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        let label = edit::label_of(&self.items.get(from).ok_or(tr!("That item isn't there any more."))?.cfg);
        if label != expect {
            return Err(tr!("The dock changed during the drag ({name} has moved), so nothing was done. Try again.", name = expect));
        }
        let shown = self.shown_at(Spot::dock(from));
        let to = if gap >= from { gap + 1 } else { gap }; // edit::move_item counts the item itself
        let ((), change) = store.change(|doc| edit::move_item(doc, Spot::dock(from), Spot::dock(to), &label))?;
        log_info!("moved {label}");
        self.show_change(UndoStep { what: format!("move {label}"), change, removed_id: None, put_back: None }, tr!("Moved {name}", name = shown))
    }

    /// Lock icons: no dragging them around or off the dock, and no Remove in the menu.
    fn set_locked(&mut self, locked: bool) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        store.edit(|doc| edit::set_dock(doc, "locked", locked))?;
        log_info!("icons {}", if locked { "locked" } else { "unlocked" });
        self.reload_keeping_undo()
    }

    /// Right-click > Hide automatically: on, it slides out of sight as usual; off, it stays out
    /// the way it was last set to (behind windows, unless Dock settings says otherwise).
    fn set_auto_hide(&mut self, auto_hide: bool) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        store.edit(|doc| edit::set_dock(doc, "auto_hide", auto_hide))?;
        log_info!("hide automatically: {}", if auto_hide { "on" } else { "off" });
        self.reload_keeping_undo()
    }

    // ---- Dragging icons -------------------------------------------------------------------------

    /// The button went down on an icon and the pointer has since moved past Windows' own drag
    /// distance, so a click never turns into a move.
    fn drag_should_start(&self) -> bool {
        self.press.is_some_and(|(_, start)| self.moved_past_drag_distance(start))
    }

    fn moved_past_drag_distance(&self, start: POINT) -> bool {
        let Some(pt) = system::cursor_pos() else { return false };
        let (dx, dy) = unsafe { (GetSystemMetricsForDpi(SM_CXDRAG, self.dpi), GetSystemMetricsForDpi(SM_CYDRAG, self.dpi)) };
        (pt.x - start.x).abs() > dx || (pt.y - start.y).abs() > dy
    }

    fn start_drag(&mut self) {
        let Some((index, start)) = self.press.take() else { return };
        self.close_group_now("a drag started");
        let g = self.layout.geo;
        let (Some(slot), Some(item)) = (self.layout.slot_of(index), self.items.get(index)) else {
            self.end_press(); // the item went away (a reload): let go of the mouse
            return;
        };
        let swell = self.layout.swell(self.wave, self.room());
        let (x, y, size) = self.icon_place(slot, swell.as_ref(), 0.0);
        // The icon's top-left corner on the screen, wherever the dock's edge is.
        let offset = self.content_offset();
        let (icon_left, icon_top, _, _) = g.frame().rect(x, y + offset, x + size, y + size + offset);
        let (window_left, window_top) = self.origin();
        let (left, top) = (window_left as f32 + icon_left, window_top as f32 + icon_top);
        self.drag = Some(Drag {
            index,
            label: edit::label_of(&item.cfg),
            grab: (start.x as f32 - left, start.y as f32 - top),
            size,
            gap: Some(index),
            image_off: None,
            off_since: None,
            child: None,
            into: None,
            in_popup: None,
            over: None,
            sprung: false,
        });
        self.hovered = None;
        self.pressed = None;
        self.drag_scrolled = None;
        system::forget_escape(); // only an Esc from now on cancels it
        self.render(); // its place shows empty
        self.update_drag();
    }

    /// Follows the pointer: the others make room where it would land, and the icon fades with a
    /// remove mark once it's well away from the dock.
    fn update_drag(&mut self) {
        if system::escape_pressed() {
            self.cancel_drag();
            return;
        }
        let Some(pt) = system::cursor_pos() else { return };
        let (x, y) = self.from_screen(pt.x, pt.y);
        self.drag_scroll(x, y);
        let Some((index, child)) = self.drag.as_ref().map(|drag| (drag.index, drag.child)) else { return };
        let now = Instant::now();
        // A whole group never goes inside a group, nor does a separator (a group holds things to open).
        let stays_out_of_groups = child.is_none() && self.items.get(index).is_some_and(|item| matches!(item.cfg.kind, Kind::Group | Kind::Separator));
        let is_group = |i: usize| self.items.get(i).is_some_and(|item| item.cfg.kind == Kind::Group);
        // Over an open group's pop-up: a place among its items.
        let in_popup = match &self.group {
            Some(open) if open.folder.is_none() && !stays_out_of_groups && open.layout.covers(pt.x, pt.y) => {
                Some((open.index, open.layout.gap_at((pt.x - open.layout.x) as f32, (pt.y - open.layout.y) as f32)))
            }
            _ => None,
        };
        let off = in_popup.is_none() && self.layout.drag_is_off(x, y);
        // On the dock: between items, or onto a group (its middle).
        let (gap, into) = if in_popup.is_some() || off {
            (None, None)
        } else {
            let zone = match child {
                None => self.layout.drag_zone(index, x, |i| !stays_out_of_groups && is_group(i)),
                Some(_) => match self.layout.onto_icon(x, y).filter(|&i| is_group(i)) {
                    Some(group) => DragZone::Onto(group),
                    None => DragZone::Gap(self.layout.insert_gap(x)),
                },
            };
            match zone {
                DragZone::Onto(group) => (None, Some(group)),
                DragZone::Gap(gap) => (Some(gap), None),
            }
        };
        // Held over a group a moment, it springs open to place the icon exactly; it closes again
        // if the drag moves on along the dock (not on the way down into it).
        let previous = self.drag.as_ref().map(|drag| (drag.into, drag.in_popup, drag.over, drag.sprung));
        let Some((was_into, was_in_popup, was_over, sprung)) = previous else { return };
        let over = match (into, was_over) {
            (Some(group), Some((was, since))) if was == group => Some((group, since)),
            (Some(group), _) => Some((group, now)),
            (None, _) => None,
        };
        let spring = over
            .filter(|&(group, since)| now - since >= SPRING_OPEN && !self.group.as_ref().is_some_and(|open| open.index == group))
            .filter(|&(group, _)| self.items.get(group).is_some_and(|item| !item.children.is_empty()))
            .map(|(group, _)| group);
        // (Not while the pointer is anywhere above the pop-up: on the way down into it, a slanting
        // path leaves the group's narrow middle while still at the dock's height.)
        let slack = self.layout.geo.icon;
        let above_popup = self.group.as_ref().is_some_and(|open| {
            // (Along the dock: across the screen on top or bottom, up and down on a side.)
            let (at, from, size) = if self.layout.geo.edge.is_side() { (pt.y, open.layout.y, open.layout.height) } else { (pt.x, open.layout.x, open.layout.width) };
            at as f32 >= from as f32 - slack && (at as f32) < (from + size) as f32 + slack
        });
        let leave_sprung = sprung && in_popup.is_none() && into.is_none() && y < self.layout.geo.panel_h && !above_popup;
        if let Some(drag) = &mut self.drag {
            drag.off_since = if off { drag.off_since.or(Some(now)) } else { None };
            drag.gap = gap;
            drag.into = into;
            drag.in_popup = in_popup;
            drag.over = over;
        }
        if leave_sprung {
            self.close_group("the drag moved on");
            if let Some(drag) = &mut self.drag {
                drag.sprung = false;
            }
        }
        if let Some(group) = spring {
            self.open_group(group);
            if let Some(drag) = &mut self.drag {
                drag.sprung = self.group.is_some();
            }
            if let Some(window) = self.drag_window {
                unsafe {
                    // The dragged icon stays on top of the pop-up that just opened.
                    let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        if in_popup != was_in_popup {
            self.render_popup();
        }
        if into != was_into && self.window_visible {
            self.render();
        }
        // A whole group goes only after it's been held off the dock for a moment.
        let whole_group = child.is_none() && self.items.get(index).is_some_and(|item| item.cfg.kind == Kind::Group);
        let held = self.drag.as_ref().and_then(|drag| drag.off_since).is_some_and(|since| now - since >= GROUP_HOLD);
        let removable = off && (!whole_group || held);
        let redraw = self.drag.as_ref().is_some_and(|drag| drag.image_off != Some(removable));
        if redraw {
            self.draw_drag_image(removable);
        }
        if let (Some(drag), Some(window)) = (&self.drag, self.drag_window) {
            let pad = drag_image_pad(drag.size);
            let (left, top) = (pt.x - (drag.grab.0 + pad) as i32, pt.y - (drag.grab.1 + pad) as i32);
            let _ = self.renderer.present_drag_image(window, left, top);
            if redraw && drag.image_off.is_some() {
                // On top of everything, the dock included: the dock puts itself on top each time
                // it appears, and a window that's merely shown would sit underneath it.
                unsafe {
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
                    let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                }
            }
        }
    }

    /// The icon under the pointer: as it looks on the dock, or faded with a remove mark.
    fn draw_drag_image(&mut self, off: bool) {
        let Some(drag) = &self.drag else { return };
        let g = self.layout.geo;
        let (size, index) = (drag.size, drag.index);
        let pad = drag_image_pad(size);
        let side = (size + 2.0 * pad).ceil() as i32;
        if self.renderer.begin_drag_image(side).is_err() {
            return;
        }
        let rt = self.renderer.rt.clone();
        let brush = &self.brush;
        let item = &self.items[index];
        let child = drag.child.and_then(|k| item.children.get(k));
        let bitmap = match child {
            Some(child) => child.icon.as_ref(),
            None if size > g.icon + 0.5 => item.zoom.as_ref().or(item.base.as_ref()),
            None => item.base.as_ref(),
        };
        let dest = rect(pad, pad, pad + size, pad + size);
        unsafe {
            match bitmap {
                _ if child.is_none() && item.cfg.is_separator() => {
                    // A separator: a short upright bar, easy to see over anything.
                    let (cx, half_w, half_h) = (pad + size / 2.0, (1.5 * g.scale).max(1.5), size * 0.42);
                    let bar = rounded(cx - half_w, pad + size / 2.0 - half_h, cx + half_w, pad + size / 2.0 + half_h, half_w);
                    brush.SetColor(&rgba(0.0, 0.0, 0.0, if off { 0.25 } else { 0.45 }));
                    rt.FillRoundedRectangle(&rounded(bar.rect.left - 1.0, bar.rect.top - 1.0, bar.rect.right + 1.0, bar.rect.bottom + 1.0, half_w + 1.0), brush);
                    brush.SetColor(&rgba(1.0, 1.0, 1.0, if off { 0.45 } else { 0.95 }));
                    rt.FillRoundedRectangle(&bar, brush);
                }
                _ if child.is_none() && item.shows_preview() => draw_group_tile(&rt, brush, item, dest, if off { 0.45 } else { 0.92 }),
                Some(bitmap) => {
                    let opacity = if off { 0.45 } else { 0.92 };
                    rt.DrawBitmap(bitmap, Some(&dest), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                }
                None => {
                    brush.SetColor(&rgba(1.0, 1.0, 1.0, 0.35));
                    rt.FillRoundedRectangle(&rounded(pad, pad, pad + size, pad + size, size * 0.2), brush);
                }
            }
            if off {
                // A red badge with a white cross at the top right: let go to remove.
                let (cx, cy, r) = (pad + size - pad * 0.2, pad + pad * 0.2, pad * 0.95);
                brush.SetColor(&rgba(0.84, 0.22, 0.2, 1.0));
                rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r }, brush);
                brush.SetColor(&rgba(1.0, 1.0, 1.0, 1.0));
                let arm = r * 0.42;
                let width = (r * 0.26).max(1.5);
                rt.DrawLine(Vector2 { X: cx - arm, Y: cy - arm }, Vector2 { X: cx + arm, Y: cy + arm }, brush, width, None);
                rt.DrawLine(Vector2 { X: cx - arm, Y: cy + arm }, Vector2 { X: cx + arm, Y: cy - arm }, brush, width, None);
            }
        }
        if self.renderer.end().is_ok() {
            if let Some(drag) = &mut self.drag {
                drag.image_off = Some(off);
            }
        }
    }

    /// Let go: off the dock removes it, anywhere along the dock moves it there.
    fn finish_drag(&mut self) -> Option<Action> {
        // Esc and the release in the same moment, between two of the dock's looks: the Esc
        // wins, as it would have a moment earlier.
        if self.drag.is_some() && system::escape_pressed() {
            self.cancel_drag();
            return None;
        }
        let drag = self.drag.take()?;
        self.end_drag_visuals();
        let result = match (drag.child, drag.in_popup, drag.into) {
            // Into or within a group, at the place shown in its pop-up (which then stays a moment,
            // showing it there, before it fades); or onto a group: at its end.
            (child, Some((group, place)), _) => {
                let done = self.drop_in_group(drag.index, child, group, Some(place), &drag.label);
                if done.is_ok() {
                    self.open_group(group);
                    self.close_group_after("dropped into it", SETTLE_HOLD);
                }
                done
            }
            (child, None, Some(group)) => self.drop_in_group(drag.index, child, group, None, &drag.label),
            // Out of a group: onto the dock, or (well away) removed.
            (Some(child), None, None) => match drag.gap {
                Some(gap) => self.take_out_to(drag.index, child, gap, &drag.label),
                None if drag.image_off == Some(true) => {
                    let group_label = self.items.get(drag.index).map(|item| edit::label_of(&item.cfg)).unwrap_or_default();
                    self.remove_child(drag.index, child, &drag.label, &group_label)
                }
                None => Ok(()),
            },
            (None, None, None) => self.finish_dock_drag(&drag),
        };
        self.close_group("the drag ended");
        result.err().map(Action::Error)
    }

    /// A dock icon let go along the dock (moved) or well away (removed).
    fn finish_dock_drag(&mut self, drag: &Drag) -> std::result::Result<(), String> {
        match drag.gap {
            None if drag.image_off != Some(true) => {
                // A group let go before it was held off long enough: nothing happens.
                log_info!("{} let go off the dock too soon to remove it", drag.label);
                let shown = self.shown_as(Spot::dock(drag.index), &drag.label);
                self.show_notice(&tr!("To remove {name}, hold it off the dock for a moment", name = shown));
                Ok(())
            }
            None => self.remove_item(drag.index, &drag.label),
            Some(gap) if gap == drag.index => {
                log_info!("dropped {} back in its own place", drag.label);
                Ok(())
            }
            Some(gap) => self.move_to(drag.index, gap, &drag.label),
        }
    }

    /// Let go into a group: the dock icon or group item `child` of `from` goes into `group`, at
    /// `place` (counted the way its pop-up showed it) or at its end.
    fn drop_in_group(&mut self, from: usize, child: Option<usize>, group: usize, place: Option<usize>, expect: &str) -> std::result::Result<(), String> {
        let group_label = self.items.get(group).map(|item| edit::label_of(&item.cfg)).ok_or(tr!("That group isn't there any more."))?;
        let end = self.items.get(group).map_or(0, |item| item.children.len());
        let source = match child {
            Some(k) => Spot::in_group(from, k),
            None => Spot::dock(from),
        };
        let place = place.unwrap_or(end);
        let shown = self.shown_as(source, expect);
        if child.is_some() && from == group {
            let k = child.unwrap_or(0);
            if place == k || place == k + 1 {
                log_info!("dropped {expect} back in its own place");
                return Ok(());
            }
            return self.move_spot(source, Spot::in_group(group, place), expect, format!("Moved {expect}"), tr!("Moved {name}", name = shown));
        }
        let done = tr!("Moved {name} to {group}", name = shown, group = self.shown_at(Spot::dock(group)));
        self.move_spot(source, Spot::in_group(group, place), expect, format!("Moved {expect} to {group_label}"), done)
    }

    /// Out of a group onto the dock, at `gap` (counted among everything on the dock).
    fn take_out_to(&mut self, group: usize, child: usize, gap: usize, expect: &str) -> std::result::Result<(), String> {
        let group_label = self.items.get(group).map(|item| edit::label_of(&item.cfg)).unwrap_or_default();
        let done = tr!("Took {name} out of {group}", name = self.shown_as(Spot::in_group(group, child), expect), group = self.shown_at(Spot::dock(group)));
        self.move_spot(Spot::in_group(group, child), Spot::dock(gap), expect, format!("Took {expect} out of {group_label}"), done)
    }

    /// One move, saved, with the Undo strip saying `done` (and the log `what`, in English).
    fn move_spot(&mut self, from: Spot, to: Spot, expect: &str, what: String, done: String) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        let ((), change) = store.change(|doc| edit::move_item(doc, from, to, expect))?;
        log_info!("{}", what.to_lowercase());
        let step = UndoStep { what: what.to_lowercase(), change, removed_id: None, put_back: None };
        self.show_change(step, done)
    }

    /// Esc, a right-click, or Windows taking the mouse away: everything goes back.
    fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take() {
            // (a sprung or source pop-up closes below, fading)
            log_info!("drag cancelled");
            self.end_drag_visuals();
            if drag.sprung || drag.child.is_some() {
                self.close_group("the drag was cancelled");
            }
        }
    }

    /// The button went down on an item in a group's pop-up and the pointer has moved: it's
    /// picked up (the pop-up stays, with a trace where it was).
    fn start_child_drag(&mut self) {
        let Some((group, child, start)) = self.child_press.take() else { return };
        let Some(open) = &self.group else { return };
        let (Some(cell), Some(item)) = (open.layout.cells.get(child), self.items.get(group).and_then(|item| item.children.get(child))) else {
            return;
        };
        if open.index != group || item.cfg.is_separator() {
            return;
        }
        let left = open.layout.x as f32 + cell.icon.left;
        let top = open.layout.y as f32 + cell.icon.top;
        self.drag = Some(Drag {
            index: group,
            child: Some(child),
            label: edit::label_of(&item.cfg),
            grab: (start.x as f32 - left, start.y as f32 - top),
            size: cell.icon.width(),
            gap: None,
            image_off: None,
            off_since: None,
            into: None,
            in_popup: Some((group, child)),
            over: None,
            sprung: false,
        });
        if let Some(open) = &mut self.group {
            open.hovered = None;
            open.pressed = None;
        }
        log_info!("dragging {} out of a group", edit::label_of(&item.cfg));
        system::forget_escape(); // only an Esc from now on cancels it
        self.render_popup();
        self.update_drag();
    }

    fn end_drag_visuals(&mut self) {
        self.press = None;
        self.child_press = None;
        unsafe {
            let _ = ReleaseCapture();
            if let Some(window) = self.drag_window {
                let _ = ShowWindow(window, SW_HIDE);
            }
        }
        self.renderer.release_drag_image();
        if self.window_visible {
            self.render(); // its place fills again; the others glide back
        }
    }

    // ---- Dropping things in from outside ------------------------------------------------------

    /// Files, apps or links dragged in arrive. From the drop zone, the dock comes out for them.
    /// Lock icons turns this off too: a locked dock doesn't change.
    fn drop_enter(&mut self, pt: POINT, from_zone: bool) -> bool {
        if self.settings.locked {
            // Never silent: the dock comes out and says why it won't take the drop.
            log_info!("icons are locked: the drag is turned away (and told why)");
            self.show();
            self.show_notice(crate::text::t(LOCKED_NOTICE));
            return false;
        }
        if self.editable().is_err() {
            return false;
        }
        if from_zone {
            // The zone stays until the drag is over (the dock comes out on top of it): taking it away
            // could leave nothing under the pointer for a moment, and a drop there would land on
            // whatever is behind (on the desktop, Explorer would move the file).
            self.show();
        }
        self.incoming = Some(Incoming { gap: None, onto: None, label: Vec::new() });
        self.drag_scrolled = None;
        self.drop_over(pt)
    }

    /// Follows them over the dock: over the middle of a program or the Recycle Bin they'd go
    /// onto it (it grows and says what would happen); anywhere else a gap opens where they'd go.
    fn drop_over(&mut self, pt: POINT) -> bool {
        let Some(previous) = self.incoming.as_ref().map(|incoming| incoming.onto) else { return false };
        // Measured against where the dock is when fully out, so this works while it slides in.
        let (along, _, from_dock) = self.place().locate(pt.x, pt.y);
        let (x, y) = (along as f32, from_dock as f32);
        self.drag_scroll(x, y);
        let onto = self.layout.onto_icon(x, y).filter(|&index| self.takes_drops(index));
        let gap = if onto.is_some() || self.layout.drag_is_off(x, y) { None } else { Some(self.layout.insert_gap(x)) };
        let label = match onto {
            Some(index) if self.items[index].cfg.kind == Kind::RecycleBin => tr!("Move to Recycle Bin").to_string(),
            Some(index) if self.items[index].cfg.kind == Kind::Group => tr!("Add to {group}", group = edit::shown_label_of(&self.items[index].cfg)),
            Some(index) => tr!("Open with {name}", name = edit::shown_label_of(&self.items[index].cfg)),
            None => String::new(),
        };
        if onto != previous {
            if let Some(index) = onto {
                self.request_zoom(index);
            }
        }
        let was_over = self.incoming.as_ref().is_some_and(|incoming| incoming.gap.is_some() || incoming.onto.is_some());
        if onto != previous || (gap.is_some() || onto.is_some()) != was_over {
            // A line each time a drag changes between onto an icon, between icons and off the dock.
            let place = match (onto, gap) {
                (Some(index), _) => format!("onto {}", edit::label_of(&self.items[index].cfg)),
                (None, Some(_)) => "between icons".to_string(),
                (None, None) => format!("off the dock (at {x:.0},{y:.0} in the dock)"),
            };
            log_info!("drag over: {place}");
        }
        self.incoming = Some(Incoming { gap, onto, label: label.encode_utf16().collect() });
        gap.is_some() || onto.is_some()
    }

    /// Items that take things dropped onto them: ordinary programs (to open files) and the
    /// Recycle Bin. Folders, documents, links and Store apps only take drops beside them.
    fn takes_drops(&self, index: usize) -> bool {
        let Some(item) = self.items.get(index) else { return false };
        match item.cfg.kind {
            Kind::RecycleBin | Kind::Group => true,
            Kind::App => drop::opens_files(&self.home.resolve(item.cfg.launch_target())),
            _ => false,
        }
    }

    fn drop_leave(&mut self) {
        self.incoming = None; // the gap closes; the dock hides as usual once the pointer is away
    }

    /// Let go over the dock. The work (saving, opening, recycling, asking) happens just after
    /// Windows' drop call returns, so Explorer never waits on the dock.
    fn drop_items(&mut self, dropped: drop::Dropped) -> std::result::Result<bool, String> {
        let Some(incoming) = self.incoming.take() else { return Ok(false) };
        self.pending_drop = match (incoming.onto, incoming.gap) {
            (Some(index), _) => {
                let label = self.items.get(index).map(|item| edit::label_of(&item.cfg)).unwrap_or_default();
                Some(PendingDrop::Onto(index, label, dropped))
            }
            (None, Some(gap)) if !dropped.items.is_empty() => Some(PendingDrop::Add(gap, dropped.items)),
            (None, Some(_)) => return Err(tr!("The dock can't add what was dropped.").into()),
            (None, None) => return Ok(false),
        };
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_DROPPED, WPARAM(0), LPARAM(0));
            }
        }
        Ok(true)
    }

    /// Something dropped onto an item: the Recycle Bin recycles it; a program opens the files,
    /// or, for a single program dropped on it, offers to be replaced by it (asks first).
    fn drop_onto(&mut self, index: usize, expect: &str, dropped: drop::Dropped) -> Option<Action> {
        let item = self.items.get(index).filter(|item| edit::label_of(&item.cfg) == expect);
        let Some(item) = item else {
            return Some(Action::Error(tr!("The dock changed during the drop ({name} has moved), so nothing was done. Try again.", name = expect)));
        };
        if item.cfg.kind == Kind::RecycleBin {
            self.recycle(dropped.paths);
            return None;
        }
        if item.cfg.kind == Kind::Group {
            return self.add_into_group(index, expect, &dropped.items).err().map(Action::Error);
        }
        if let [program] = dropped.items.as_slice() {
            if drop::is_program(&program.target) {
                return Some(Action::ConfirmReplace(index, expect.to_string(), program.clone()));
            }
        }
        if dropped.paths.is_empty() {
            return Some(Action::Error(tr!("Only files and folders can be opened with {name}.", name = edit::shown_label_of(&item.cfg))));
        }
        let quoted: Vec<String> = dropped.paths.iter().map(|path| format!("\"{path}\"")).collect();
        let mut with_files = item.cfg.clone();
        with_files.args = format!("{} {}", with_files.args, quoted.join(" ")).trim().to_string();
        log_info!("opening {} file(s) with {expect}", dropped.paths.len());
        self.launch_effect(index);
        Some(Action::Launch(with_files, index, self.generation))
    }

    /// Files dropped on the Recycle Bin go there the way Explorer's Delete does (they can be
    /// restored; Windows asks first if you've set it to), on a worker thread.
    fn recycle(&self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        let Some(hwnd) = self.hwnd else { return };
        let hwnd_value = hwnd.0 as isize;
        log_info!("recycling {} dropped item(s)", paths.len());
        // Done by the helper process (`--recycle`), like icons: Windows' file-operation machinery
        // stays out of the dock. It may ask questions, so there's no time limit; the dock doesn't wait.
        std::thread::spawn(move || {
            // Its own list for each drop, so two quick drops never share one.
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let list = std::env::temp_dir().join(format!("desktop-dock-recycle-{}-{n}.txt", std::process::id()));
            let ran = std::fs::write(&list, paths.join("\n"))
                .map_err(|e| e.to_string())
                .and_then(|()| std::env::current_exe().map_err(|e| e.to_string()))
                .and_then(|exe| std::process::Command::new(exe).arg("--recycle").arg(&list).status().map_err(|e| e.to_string()));
            match ran {
                Ok(status) if status.success() => {}
                Ok(status) => log_warn!("recycling ended with code {:?}", status.code()),
                Err(e) => log_warn!("couldn't recycle: {e}"),
            }
            let _ = std::fs::remove_file(&list);
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_RECHECK_BIN, WPARAM(0), LPARAM(0));
            }
        });
    }

    // ---- Choosers (Icon, Add) ------------------------------------------------------------------

    /// Opens one of Windows' choosers in a helper process (see pickers.rs) and carries on; the
    /// answer arrives as WM_APP_PICKED. One at a time.
    fn start_pick(&mut self, pick: Pick, start: String, purpose: Purpose) -> std::result::Result<(), String> {
        self.editable()?;
        if self.picking {
            return Err(tr!("A file window is already open.").into());
        }
        let Some(hwnd) = self.hwnd else { return Ok(()) };
        self.picking = true;
        let slot = self.picked.clone();
        let hwnd_value = hwnd.0 as isize;
        unsafe {
            // The dock just had your click; let the chooser come to the front.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        std::thread::spawn(move || {
            let chosen = pickers::ask(pick, &start);
            if let Ok(mut slot) = slot.lock() {
                *slot = Some((purpose, chosen));
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_PICKED, WPARAM(0), LPARAM(0));
            }
        });
        Ok(())
    }

    /// A chooser was answered (or closed): make the change, show the dock with its Undo strip.
    fn apply_pick(&mut self) -> std::result::Result<(), String> {
        self.picking = false;
        let Some((purpose, chosen)) = self.picked.lock().ok().and_then(|mut slot| slot.take()) else { return Ok(()) };
        if chosen.is_empty() {
            return Ok(()); // cancelled
        }
        let result = match purpose {
            Purpose::Add(gap) => {
                let items: Vec<ItemConfig> = chosen.iter().map(|path| drop::item_for_path(path, &self.home)).collect();
                self.add_items(gap.min(self.items.len()), &items)
            }
        };
        if result.is_ok() {
            self.show(); // so you see the change, and Undo
        }
        result
    }

    /// After you've said yes: points the item at the dropped program. Its place, name, icon and
    /// settings stay; Undo is on the strip.
    fn replace_program(&mut self, index: usize, expect: &str, new: &ItemConfig) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        let shown = self.shown_as(Spot::dock(index), expect);
        let ((), change) = store.change(|doc| edit::replace_program(doc, Spot::dock(index), expect, new))?;
        log_info!("replaced {expect}'s program with {} ({})", edit::label_of(new), new.target);
        self.show_change(UndoStep { what: format!("replace {expect}"), change, removed_id: None, put_back: None }, tr!("Replaced {name}", name = shown))
    }
    /// Things dropped onto a group go in at its end.
    fn add_into_group(&mut self, group: usize, expect: &str, items: &[ItemConfig]) -> std::result::Result<(), String> {
        let shown_group = self.shown_as(Spot::dock(group), expect);
        if items.is_empty() {
            return Err(tr!("None of that can go into {group}.", group = shown_group));
        }
        let (store, _) = self.editable()?;
        let end = self.items.get(group).map_or(0, |item| item.children.len());
        let ((), change) = store.change(|doc| {
            for (k, item) in items.iter().enumerate() {
                edit::insert(doc, Spot::in_group(group, end + k), edit::item_table(item))?;
            }
            Ok(())
        })?;
        let (label, done) = match items {
            [one] => (edit::label_of(one), tr!("Added {name} to {group}", name = edit::shown_label_of(one), group = shown_group)),
            many => (format!("{} items", many.len()), trn!("Added {n} item to {group}", "Added {n} items to {group}", many.len(), group = shown_group)),
        };
        log_info!("added {label} to {expect}");
        self.show_change(UndoStep { what: format!("add {label} to {expect}"), change, removed_id: None, put_back: None }, done)
    }

    fn add_items(&mut self, gap: usize, items: &[ItemConfig]) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        let ((), change) = store.change(|doc| {
            for (k, item) in items.iter().enumerate() {
                edit::insert(doc, Spot::dock(gap + k), edit::item_table(item))?;
            }
            Ok(())
        })?;
        let (label, done) = match items {
            [one] => (edit::label_of(one), tr!("Added {name}", name = edit::shown_label_of(one))),
            many => (format!("{} items", many.len()), trn!("Added {n} item", "Added {n} items", many.len())),
        };
        for item in items {
            log_info!("added {} ({})", edit::label_of(item), item.target);
        }
        self.show_change(UndoStep { what: format!("add {label}"), change, removed_id: None, put_back: None }, done)
    }

    /// Shows or hides the drop zone along the top edge, over the dock's width.
    fn set_drop_zone(&mut self, show: bool) {
        if show == self.drop_zone_shown {
            return;
        }
        let Some(zone) = self.drop_zone else { return };
        self.drop_zone_shown = show;
        self.zone_since = show.then(Instant::now);
        self.zone_nudged = false;
        unsafe {
            if show {
                // Along the screen's own edge (beyond a taskbar on it, where the pointer stops),
                // as long as the panel.
                let g = self.layout.geo;
                let place = self.place();
                // (From the edge's own row or column, where the pointer stops, inward.)
                let thick = ((3.0 * g.scale).round() as i32).max(1);
                let (x0, y0) = place.point(g.panel_left as i32, 0);
                let (x1, y1) = place.point((g.panel_left + g.panel_w) as i32 - 1, thick - 1);
                let (left, top) = (x0.min(x1), y0.min(y1));
                let (width, height) = ((x1 - x0).abs() + 1, (y1 - y0).abs() + 1);
                let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
                let _ = SetWindowPos(zone, Some(HWND_TOPMOST), left, top, width, height, flags);
            } else {
                let _ = ShowWindow(zone, SW_HIDE);
            }
        }
    }

    /// The button came up without a drag: let go of the mouse.
    fn end_press(&mut self) {
        self.press = None;
        self.sync_capture();
    }

    /// The one rule for the mouse: the dock holds it only while a press or a drag of one of its
    /// icons, or of one of its ends, is in progress. Checked after every mouse message and on every
    /// poll, so the dock can never keep the mouse by mistake (every click elsewhere would go to it).
    fn sync_capture(&self) {
        if self.press.is_some() || self.child_press.is_some() || self.drag.is_some() || self.holds_end() {
            return;
        }
        unsafe {
            let held = GetCapture();
            if !held.is_invalid() && (Some(held) == self.hwnd || Some(held) == self.popup_window) {
                let _ = ReleaseCapture();
            }
        }
    }

    /// Where `item` should sit sideways right now (making room for a dragged icon).
    fn shift_target(&self, item: usize) -> f32 {
        if let Some(drag) = &self.drag {
            return match drag.child {
                // Out of a group: room opens where it would go, like something dragged in.
                Some(_) => drag.gap.map_or(0.0, |gap| self.layout.insert_shift(gap, item)),
                // Into a group: its own place stays open; nothing else moves.
                None if drag.into.is_some() || drag.in_popup.is_some() => self.layout.drag_shift(drag.index, None, item),
                None => self.layout.drag_shift(drag.index, drag.gap, item),
            };
        }
        match self.incoming.as_ref().and_then(|incoming| incoming.gap) {
            Some(gap) => self.layout.insert_shift(gap, item),
            None => 0.0,
        }
    }

    /// After a change: show it straight away (no waiting for the file watch), and put up the strip
    /// with its Undo.
    fn show_change(&mut self, step: UndoStep, strip: String) -> std::result::Result<(), String> {
        self.reload_keeping_undo()?;
        self.undo = Some(step);
        self.show_strip(&strip);
        Ok(())
    }

    fn reload_keeping_undo(&mut self) -> std::result::Result<(), String> {
        let undo = self.undo.take();
        let result = self.reload();
        self.undo = undo;
        result
    }

    /// "Removed X · Undo" under the panel for a few seconds; the dock stays out meanwhile.
    fn show_strip(&mut self, message: &str) {
        self.put_strip(message, true);
    }

    /// A plain notice in the same place, without Undo ("Icons are locked").
    fn show_notice(&mut self, message: &str) {
        self.put_strip(message, false);
    }

    /// The daily check for a new version, when ticked (Dock settings > About): the first a minute
    /// and a half from now, unless it was checked today already (`soon`: the dock just started,
    /// or the box was just ticked); off when it isn't ticked.
    fn schedule_update_check(&mut self, soon: bool) {
        self.stop_timer(TIMER_UPDATES);
        if !self.settings.check_updates || self.safe_mode {
            self.stop_timer(TIMER_UPDATE_TELL); // nothing said that was waiting either
            return;
        }
        let today = crate::log::now_text()[..10].to_string();
        let checked_today = update::Status::load(&self.home.dir).checked.starts_with(&today);
        self.start_timer(TIMER_UPDATES, if soon && !checked_today { UPDATES_FIRST_MS } else { UPDATES_EVERY_MS });
    }

    /// Asks GitHub in a helper (`--check-updates`), so the dock's own memory never holds
    /// Windows' web code; the helper keeps what it found in the dock folder, and the dock looks
    /// once it's done.
    fn check_for_updates(&mut self) {
        self.schedule_update_check(false);
        let Some(hwnd) = self.hwnd else { return };
        let (dir, hwnd) = (self.home.dir.clone(), hwnd.0 as isize);
        log_info!("checking for a new version (once a day, as ticked)");
        std::thread::spawn(move || {
            let ran = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--check-updates").arg("--home").arg(&dir).status());
            if let Err(e) = ran {
                log_warn!("couldn't check for a new version: {e}");
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut std::ffi::c_void)), WM_APP_UPDATES_CHECKED, WPARAM(0), LPARAM(0));
            }
        });
    }

    /// A newer version was found: the dock comes out once to say so (once per version), unless
    /// it can't just now (a full-screen game, nobody there): then it tries again in a while.
    fn tell_about_update(&mut self) {
        if !self.settings.check_updates {
            return; // (unticked since the check began)
        }
        let mut status = update::Status::load(&self.home.dir);
        if !status.error.is_empty() {
            let detail = if status.detail.is_empty() { String::new() } else { format!(" ({})", status.detail) };
            log_info!("couldn't check for a new version: {}{detail}", status.error);
            return;
        }
        let Some(version) = status.latest_version() else { return };
        if !update::is_newer(version, update::this_version()) || status.told == status.latest {
            log_info!("newest version {} (this is {})", status.latest, update::shown(update::this_version()));
            return;
        }
        self.peek(false);
        if self.reveal_target < 0.5 {
            self.start_timer(TIMER_UPDATE_TELL, UPDATE_TELL_AGAIN_MS);
            return;
        }
        self.show_notice(&tr!("Desktop Dock {version} is out: see Dock settings > About.", version = status.latest));
        self.linger_until = Some(Instant::now() + WELCOME_FOR);
        self.start_timer(TIMER_STRIP, WELCOME_FOR.as_millis() as u32);
        log_info!("said Desktop Dock {} is out", status.latest);
        status.told = status.latest.clone();
        status.save(&self.home.dir);
    }

    /// The very first start (a new dock was just made, by setup or a new portable copy): the
    /// dock comes out for a few seconds with a line saying how to bring it out, so someone new
    /// sees where it lives. Not over a fullscreen app, nor with nobody there.
    fn welcome(&mut self) {
        self.peek(false);
        if self.reveal_target < 0.5 {
            return;
        }
        self.show_notice(match self.settings.edge {
            Edge::Top => tr!("Rest the pointer at the top of the screen to bring your dock out."),
            Edge::Bottom => tr!("Push the pointer against the bottom edge of the screen to bring your dock out."),
            Edge::Left => tr!("Rest the pointer at the left edge of the screen to bring your dock out."),
            Edge::Right => tr!("Rest the pointer at the right edge of the screen to bring your dock out."),
        });
        self.linger_until = Some(Instant::now() + WELCOME_FOR);
        self.start_timer(TIMER_STRIP, WELCOME_FOR.as_millis() as u32);
        log_info!("first start: the dock came out to show where it lives");
    }

    fn put_strip(&mut self, message: &str, undoable: bool) {
        log_info!("strip: {message}{}", if undoable { " · Undo" } else { "" });
        let g = self.layout.geo;
        let text: Vec<u16> = message.encode_utf16().collect();
        let undo: Vec<u16> = tr!("Undo").encode_utf16().collect();
        let text_w = self.text_width(&text);
        let undo_w = if undoable { self.text_width(&undo) } else { 0.0 };
        let (pad, gap) = (12.0 * g.scale, if undoable { 14.0 * g.scale } else { 0.0 });
        // On a side there's only so much room beside the panel: a longer text goes on more lines.
        let room = (g.strip_w - g.shadow - 2.0 * pad - gap - undo_w).floor().max(40.0 * g.scale);
        let (text_w, text_h) = match &self.strip_format {
            Some(format) if g.edge.is_side() && text_w > room => (room, self.text_height_in(&text, format, room).ceil()),
            _ => (text_w, 0.0),
        };
        let wrapped = text_h > 0.0;
        let height = if wrapped { (text_h + 12.0 * g.scale).round().max(g.strip_h) } else { g.strip_h };
        let width = (pad + text_w + gap + undo_w + pad).round();
        // Under the panel (over it, on the bottom edge), centred; on a side, beside the panel's
        // middle. Its text always reads left to right, Undo last.
        let frame = g.frame();
        let (left, top) = if g.edge.is_side() {
            let (left, _, _, _) = frame.rect(0.0, g.strip_top, 0.0, g.strip_top + width);
            (left, (g.panel_left + g.panel_w / 2.0 - height / 2.0).round())
        } else {
            let (_, top, _, _) = frame.rect(0.0, g.strip_top, 0.0, g.strip_top + g.strip_h);
            ((g.panel_left + (g.panel_w - width) / 2.0).round(), top)
        };
        let (top, bottom) = (top, top + height);
        let text_left = left + pad;
        let undo_left = text_left + text_w + gap;
        let text_rect = if wrapped { rect(text_left, ((top + bottom - text_h) / 2.0).round(), text_left + text_w, bottom) } else { rect(text_left, top, text_left + text_w, bottom) };
        self.strip = Some(Strip {
            text,
            rect: rect(left, top, left + width, bottom),
            text_rect,
            wrapped,
            undo_rect: undoable.then(|| rect(undo_left, top, undo_left + undo_w, bottom)),
            undo,
        });
        let now = Instant::now();
        self.linger_until = Some(self.linger_until.map_or(now + STRIP_FOR, |until| until.max(now + STRIP_FOR)));
        self.start_timer(TIMER_STRIP, STRIP_FOR.as_millis() as u32);
        if self.window_visible {
            self.render();
        }
    }

    /// How wide a line of label text is, in pixels.
    fn text_width(&self, text: &[u16]) -> f32 {
        match &self.text_format {
            Some(format) => self.text_width_in(text, format),
            None => 0.0,
        }
    }

    /// How wide a list needs to be for its names: the widest of the longest few (measuring
    /// every name of a folder of thousands would hold up its opening).
    fn widest_row_name(&self, children: &[Child]) -> f32 {
        let Some(format) = &self.popup_row_format else { return 0.0 };
        let mut longest: Vec<&Child> = children.iter().collect();
        longest.sort_by_key(|child| std::cmp::Reverse(child.label.len()));
        longest.iter().take(24).map(|child| self.text_width_in(&child.label, format)).fold(0.0, f32::max)
    }

    /// How tall text is when it wraps at `width`, in pixels.
    fn text_height_in(&self, text: &[u16], format: &IDWriteTextFormat, width: f32) -> f32 {
        unsafe {
            let Ok(layout) = self.renderer.dwrite.CreateTextLayout(text, format, width.max(1.0), 4000.0) else { return 0.0 };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_err() {
                return 0.0;
            }
            metrics.height.ceil()
        }
    }

    /// The name of the icon pointed at, laid out in `format` within `size` (see `label_layout`).
    fn label_layout_of(&self, text: &[u16], format: &IDWriteTextFormat, side: bool, size: (f32, f32)) -> Option<IDWriteTextLayout> {
        if let Some((was, was_side, was_size, layout)) = self.label_layout.borrow().as_ref() {
            if was == text && *was_side == side && *was_size == size {
                return Some(layout.clone());
            }
        }
        let layout = unsafe { self.renderer.dwrite.CreateTextLayout(text, format, size.0, size.1) }.ok()?;
        *self.label_layout.borrow_mut() = Some((text.to_vec(), side, size, layout.clone()));
        Some(layout)
    }

    /// How wide the name of the icon pointed at is (`text_width`), kept while it shows.
    fn label_width_of(&self, text: &[u16]) -> f32 {
        if let Some((was, width)) = self.label_width.borrow().as_ref() {
            if was == text {
                return *width;
            }
        }
        let width = self.text_width(text);
        *self.label_width.borrow_mut() = Some((text.to_vec(), width));
        width
    }

    fn text_width_in(&self, text: &[u16], format: &IDWriteTextFormat) -> f32 {
        unsafe {
            let Ok(layout) = self.renderer.dwrite.CreateTextLayout(text, format, 4000.0, 100.0) else { return 0.0 };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_err() {
                return 0.0;
            }
            metrics.widthIncludingTrailingWhitespace.ceil()
        }
    }

    /// The regular check, from the poll timer: every second, or every 10 s as a safety net when
    /// Windows tells the dock about changes in its folder.
    fn check_config(&mut self, now: Instant) -> Option<String> {
        let every = if self.folder_watch.is_some() { CONFIG_CHECK_WATCHED } else { CONFIG_CHECK };
        if self.last_config_check.is_some_and(|last| now - last < every) {
            return None;
        }
        self.last_config_check = Some(now);
        self.check_config_now()
    }

    /// Reloads dock.toml once a new save has stayed unchanged for a moment (an editor may still
    /// be writing it at first sight). Returns an error message for the caller to show.
    fn check_config_now(&mut self) -> Option<String> {
        if self.resize.is_some() || self.length_save.is_some() {
            // Not while an end is dragged or settling, or its length is being saved (the file
            // changes then, and not by hand): in a moment.
            self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS);
            return None;
        }
        if self.length_read {
            return self.read_length_back();
        }
        let store = self.store.clone()?;
        let Some(stamp) = modified(store.config_path()) else {
            self.config_missing(&store);
            return None;
        };
        self.missing_since = None;
        if self.watch.observe(stamp) {
            // Changed outside the dock (a hand edit): the last change can no longer be undone.
            self.undo = None;
            self.strip = None;
            return self.reload().err();
        }
        if self.watch.is_pending() {
            self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS); // take the second look soon
        }
        None
    }

    /// dock.toml is gone (deleted, or lost by a sync app). Once it has stayed gone for a moment
    /// (an editor may save by deleting and renaming), the last working version is put back; the
    /// next check then reads it.
    fn config_missing(&mut self, store: &Store) {
        if !matches!(store.config_path().try_exists(), Ok(false)) || self.mode == Mode::ReadOnly {
            return;
        }
        let now = Instant::now();
        match self.missing_since {
            Some(since) if now - since >= Duration::from_millis(CONFIG_SETTLE_MS.into()) => {
                self.missing_since = None;
                if store.restore_missing().is_some() {
                    self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS);
                }
            }
            Some(_) => self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS),
            None => {
                self.missing_since = Some(now);
                self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS);
            }
        }
    }

    fn start_timer(&self, id: usize, ms: u32) {
        if let Some(hwnd) = self.hwnd {
            unsafe {
                SetTimer(Some(hwnd), id, ms, None); // the same id restarts it: a natural debounce
            }
        }
    }

    fn stop_timer(&self, id: usize) {
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = KillTimer(Some(hwnd), id);
            }
        }
    }

    // ---- Keeping up with Windows ------------------------------------------------------------

    /// Brings the dock up to date with the screen and Windows' settings: runs after display,
    /// DPI or settings changes, an Explorer restart, waking or unlocking, and whenever the dock
    /// appears. Safe to run any number of times; does nothing when nothing changed.
    fn recheck(&mut self) {
        self.reduced_motion = !system::animations_enabled();
        let screen = system::dock_screen(&self.settings.monitor);
        if screen.id != self.screen.id || screen.monitor != self.screen.monitor || screen.work != self.screen.work || screen.dpi != self.dpi {
            log_info!(
                "screen changed to {}x{} at {} dpi; laying the dock out again",
                screen.monitor.right - screen.monitor.left,
                screen.monitor.bottom - screen.monitor.top,
                screen.dpi
            );
            self.relayout();
            if self.window_visible {
                self.render();
            }
        }
        // Windows' apps switched between light and dark: the capsule style follows.
        let dark = chrome::windows_is_dark();
        if dark != self.windows_dark {
            self.windows_dark = dark;
            if skin::follows_windows(self.settings.style) {
                log_info!("Windows' apps are {} now; the dock follows", if dark { "dark" } else { "light" });
                self.apply_layout();
                if self.window_visible {
                    self.render();
                }
            }
        }
        // After Explorer restarts or the display changes, make sure the dock is still on top
        // (unless it's resting behind windows).
        if let (true, false, Some(hwnd)) = (self.window_visible, self.lowered, self.hwnd) {
            unsafe {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn schedule_recheck(&self) {
        self.start_timer(TIMER_RECHECK, RECHECK_DELAY_MS);
    }

    /// Stops all polling while nobody can see the dock (locked, switched away, display off),
    /// and picks up again when they're back.
    fn apply_presence(&mut self) {
        if self.presence.away() {
            if self.poll_ms != 0 {
                log_info!("away (locked, switched user or display off): polling paused");
                self.stop_timer(TIMER_POLL);
                self.poll_ms = 0;
                self.away_input_tick = system::last_input_tick();
                self.start_timer(TIMER_PRESENCE, PRESENCE_CHECK_MS);
            }
            self.listen_for_push(false);
            self.hide_now();
        } else if self.poll_ms == 0 {
            log_info!("back: polling resumed");
            self.stop_timer(TIMER_PRESENCE);
            self.set_poll(100);
            self.schedule_recheck();
            if self.stays_out() {
                self.apply_staying_out(); // out again, as it was
            }
        }
    }

    /// Looks directly at whether someone's there, in case a lock, unlock or display message
    /// was missed (after waking, and once a minute while away).
    fn check_presence(&mut self) {
        if !self.presence.away() {
            return;
        }
        self.presence.correct(system::session_state(), system::last_input_tick() != self.away_input_tick);
        if !self.presence.away() {
            log_info!("someone is back, though Windows didn't say so");
        }
        self.apply_presence();
    }

    // ---- Showing and hiding -------------------------------------------------------------

    fn show(&mut self) {
        self.edge.reset();
        self.push.reset();
        self.leave.reset();
        if !self.window_visible {
            self.recheck(); // in case the screen changed while the dock was hidden
            self.render(); // draw the hidden position first so nothing stale flashes
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            self.window_visible = true;
            self.lowered = false;
        }
        self.reveal_target = 1.0;
        self.check_recycle_bin();
        self.recheck_missing(false);
        self.check_icon_stamps(false);
    }

    fn hide(&mut self) {
        self.close_group("the dock hid");
        self.reveal_target = 0.0;
        self.hovered = None;
        self.pressed = None;
        self.leave.reset();
        self.linger_until = None;
        self.resting = false;
        self.stop_timer(TIMER_REST_TIDY);
        if self.previewing {
            // A preview that was never saved (the slider went back, or the window closed):
            // back to what dock.toml says.
            if let Err(e) = self.reload() {
                log_warn!("couldn't go back from a preview: {e}");
            }
        }
    }

    /// The dock doesn't hide when you're not using it (auto_hide off): it stays out.
    fn stays_out(&self) -> bool {
        !self.settings.auto_hide
    }

    /// Staying out, nobody using it: what hiding would do, but it stays where it is (behind
    /// windows: under them, see `lower`), and a moment later lets go of its drawing buffer.
    fn rest(&mut self) {
        self.close_group("the dock rested");
        self.hovered = None;
        self.pressed = None;
        self.leave.reset();
        self.edge.reset();
        self.push.reset();
        self.linger_until = None;
        self.resting = true;
        if self.settings.stay_out.behind() {
            self.lower();
        }
        if self.previewing {
            if let Err(e) = self.reload() {
                log_warn!("couldn't go back from a preview: {e}");
            }
        }
        self.start_timer(TIMER_REST_TIDY, REST_TIDY_MS);
    }

    /// Staying out behind windows: to the bottom of the windows, so any window covers it (it
    /// shows on the desktop). Each time it rests, whatever happened since (a click on it, its
    /// menu, coming back after a full-screen program).
    fn lower(&mut self) {
        if let Some(hwnd) = self.hwnd {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            unsafe {
                let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
                // After Show desktop the desktop is over every window: the bottom is under it, out
                // of sight, so just above it instead (at once, before anything is drawn).
                if let Some(after) = system::desktop_over(hwnd) {
                    let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, flags);
                }
            }
            self.lowered = true;
        }
    }

    /// Resting under the windows, and Show desktop has lifted the desktop over them all, the dock
    /// included (see `system::desktop_over`): the dock comes up just above the desktop, still
    /// under any window opened or brought back after. True if it did.
    fn onto_desktop(&mut self) -> bool {
        let Some(hwnd) = self.hwnd.filter(|_| self.lowered) else { return false };
        let Some(after) = system::desktop_over(hwnd) else { return false };
        unsafe {
            let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        log_info!("onto the desktop (Show desktop put it in front)");
        true
    }

    /// Hears Show desktop lift the desktop while it stays out behind windows, and not otherwise.
    fn watch_desktop(&mut self) {
        let wanted = self.stays_out() && self.settings.stay_out.behind();
        if !wanted {
            self.desktop_news = None;
        } else if self.desktop_news.is_none() {
            self.desktop_news = self.hwnd.and_then(|hwnd| system::DesktopNews::start(hwnd, WM_APP_DESKTOP_NEWS));
        }
    }

    /// Over every window again (to be used, or because it no longer stays behind them). The log
    /// says why, when it was under them.
    fn raise(&mut self, why: &str) {
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        if self.lowered {
            log_info!("over the windows ({why})");
        }
        self.lowered = false;
        self.resting = false;
        self.edge.reset();
        self.push.reset();
        // The pointer has been "away" all the while it rested (under windows, it's never over the
        // dock): counted from now, or it would rest again at once.
        self.leave.reset();
    }

    /// Hiding turned off or on, or the way it stays out changed (dock.toml, Dock settings, the
    /// right-click menu): out and resting, or back to hiding as usual.
    fn apply_staying_out(&mut self) {
        if self.stays_out() {
            if self.reveal_target < 0.5 && !self.presence.away() && !self.fullscreen_in_front() {
                self.show();
            }
            if self.window_visible {
                self.raise("to rest afresh"); // on top, or brought up to rest behind afresh
                self.rest();
            }
            self.watch_desktop();
            log_info!(
                "stays out ({})",
                match self.settings.stay_out {
                    StayOut::BehindWindows => "behind windows",
                    StayOut::AlwaysBehind => "always behind windows",
                    StayOut::OnTop => "on top of windows",
                }
            );
        } else {
            self.stop_timer(TIMER_REST_TIDY);
            if self.window_visible {
                self.raise("hiding automatically again");
                self.hide(); // it comes out at the edge as usual from now on
            }
            self.resting = false;
            self.watch_desktop();
            log_info!("hides automatically");
        }
    }

    /// Registers the keyboard shortcut from the settings (and lets go of an old one). If another
    /// program already has it, the log says so and the dock carries on without one.
    fn apply_hotkey(&mut self) {
        let Some(hwnd) = self.hwnd else { return };
        let wanted = hotkey::parse(&self.settings.hotkey).ok().flatten();
        if wanted == self.hotkey {
            return;
        }
        unsafe {
            if self.hotkey.take().is_some() {
                let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            }
            if let Some(key) = wanted {
                let modifiers = HOT_KEY_MODIFIERS(key.modifiers | hotkey::MOD_NOREPEAT);
                match RegisterHotKey(Some(hwnd), HOTKEY_ID, modifiers, key.key) {
                    Ok(()) => {
                        log_info!("shortcut {} brings the dock out", hotkey::format(key));
                        self.hotkey = Some(key);
                    }
                    Err(_) => log_warn!("another program already uses {}; no shortcut", hotkey::format(key)),
                }
            }
        }
    }

    /// Puts the tray icon in, or takes it out, as the settings say. Not taken (Explorer not
    /// there yet, or busy just after signing in): asked again a few times, and whenever
    /// Explorer says it has started.
    fn apply_tray(&mut self) {
        let Some(hwnd) = self.hwnd else { return };
        if !self.settings.tray_icon {
            if self.tray.take().is_some() {
                log_info!("tray icon taken out");
            }
            self.tray_tries = 0;
            self.stop_timer(TIMER_TRAY_RETRY);
            return;
        }
        if self.tray.is_some() {
            return;
        }
        match tray::Tray::add(hwnd, WM_APP_TRAY) {
            Some(icon) => {
                self.tray = Some(icon);
                self.tray_tries = 0;
                self.stop_timer(TIMER_TRAY_RETRY);
                log_info!("tray icon in");
            }
            None if self.tray_tries == 0 => {
                log_info!("the tray didn't take the icon; asking again");
                self.tray_tries = TRAY_TRIES;
                self.start_timer(TIMER_TRAY_RETRY, TRAY_RETRY_MS);
            }
            None => {}
        }
    }

    /// The tray icon was clicked (or chosen with the keyboard): as the keyboard shortcut, out
    /// if it's hidden and back if it's out. A double click, or the second of the two messages
    /// Windows can send for one press of Enter, does nothing more.
    fn tray_select(&mut self) {
        let now = Instant::now();
        let twice = unsafe { Duration::from_millis(u64::from(GetDoubleClickTime())) };
        if self.tray_selected.is_some_and(|last| now.duration_since(last) < twice) {
            return;
        }
        self.tray_selected = Some(now);
        log_info!("tray icon clicked");
        self.summon(true);
    }

    /// A fullscreen game, video or presentation in front on the dock's screen: the dock stays
    /// out of its way. The log says so when that changes, so a dock that "didn't come out" can
    /// be told from one that went wrong.
    fn fullscreen_in_front(&mut self) -> bool {
        // (Asked at every check while the dock is out, and the look asks Windows several things:
        // its answer stands while the window in front stays where it is, for up to a second.)
        let now = Instant::now();
        let front = system::front_window();
        if let Some((was, at, answer)) = self.fullscreen_cache {
            if was == front && now.duration_since(at) < FULLSCREEN_LOOK_AGAIN {
                return answer;
            }
        }
        let found = system::fullscreen_in_front(self.screen.monitor);
        if found != self.fullscreen_seen {
            match &found {
                Some(what) => log_info!("staying hidden: {what} is in front"),
                None => log_info!("nothing fullscreen in front now"),
            }
            self.fullscreen_seen = found.clone();
        }
        self.fullscreen_cache = Some((front, now, found.is_some()));
        found.is_some()
    }

    /// The keyboard shortcut, or the tray icon: out if the dock is hidden (for a few seconds, or
    /// until the pointer has been over it and left; Esc sends it back), back up if it's out
    /// (unless `may_hide` is false: the tray menu's Show the dock). Not over a fullscreen app
    /// or game.
    fn summon(&mut self, may_hide: bool) {
        self.check_presence(); // the key press itself means someone's there
        if self.presence.away() || self.fullscreen_in_front() {
            return;
        }
        if self.stays_out() && self.window_visible {
            // Staying out: the shortcut brings it over the windows covering it (until the
            // pointer has been on it and left, or Esc). Always behind windows too: the shortcut
            // is the one way up.
            if self.lowered {
                system::forget_escape();
                self.raise("the shortcut");
                self.linger_until = Some(Instant::now() + SUMMON_FOR);
                self.set_poll(16);
            }
            return;
        }
        if self.reveal_target >= 0.5 {
            if may_hide {
                self.hide();
            }
            return;
        }
        // Windows keeps "Esc was pressed" until someone asks, and the dock doesn't while it's up
        // out of sight: an Esc pressed in another program before would send it straight back.
        system::forget_escape();
        self.linger_until = Some(Instant::now() + SUMMON_FOR);
        self.show();
        self.set_poll(16); // Esc sends it back: see the end of `tick`
    }

    /// Comes out for a moment, to show something: a change made in Dock settings, the first
    /// start's welcome, or a new version. Staying out behind windows, it comes over them to be
    /// seen; always behind them, only for what Dock settings shows (a new version is then said
    /// where the dock is). Not over a fullscreen app or game, and not while nobody's there.
    fn peek(&mut self, from_settings: bool) {
        if self.presence.away() || self.fullscreen_in_front() {
            return;
        }
        if self.lowered && (from_settings || self.settings.stay_out.comes_up_at_edge()) {
            self.raise("to show a change"); // staying out behind windows: over them, to be seen
        }
        let now = Instant::now();
        if self.linger_until.is_none() {
            system::forget_escape(); // only an Esc from now on sends it back (see `summon`)
        }
        self.linger_until = Some(self.linger_until.map_or(now + PEEK_FOR, |until| until.max(now + PEEK_FOR)));
        if self.reveal_target < 0.5 {
            self.show();
        }
    }

    /// A Look slider moving in the settings window: shown now, saved by the window when it
    /// settles or is let go of (then the dock reloads as usual). Sizes are shown by scaling the
    /// current icons; new ones are made only once the size is saved.
    fn preview(&mut self, which: usize, value: f32) {
        let s = &mut self.settings;
        match which {
            0 => {
                s.icon_size = value.clamp(16.0, 256.0);
                s.zoom_size = s.zoom_size.max(s.icon_size);
            }
            1 => s.zoom_size = value.clamp(s.icon_size, 512.0),
            2 => s.spacing = value.clamp(0.0, 64.0),
            3 => s.label_size = value.clamp(8.0, 24.0),
            4 => s.background_opacity = value.clamp(0.0, 100.0) as u32,
            5 => s.icon_opacity = value.clamp(10.0, 100.0) as u32,
            _ => return,
        }
        self.previewing = true;
        self.cancel_drag(); // positions are about to change
        self.apply_layout();
        self.peek(true);
        if self.window_visible {
            self.render();
        }
    }

    // ---- Groups ----------------------------------------------------------------------------

    /// Opens a group's pop-up below its icon (closing any other).
    fn open_group(&mut self, index: usize) {
        self.close_group_now("another group opened");
        let Some(item) = self.items.get(index) else { return };
        if item.children.is_empty() {
            let label = edit::shown_label_of(&item.cfg);
            self.show_notice(&tr!("{group} is empty: right-click an icon > Move to group", group = label));
            return;
        }
        self.show_popup(index, None);
    }

    /// Where a group's or a folder's pop-up goes, below its icon.
    fn popup_params(&self, index: usize, count: usize, folder: Option<popup::FolderLook>) -> Option<popup::Params> {
        let item = self.items.get(index)?;
        let slot = self.layout.slot_of(index)?;
        let g = self.layout.geo;
        Some(popup::Params {
            count,
            icon: g.icon,
            scale: g.scale,
            line_h: (self.settings.label_size * 1.4 * g.scale).ceil(), // Segoe UI's own line height
            anchor_x: self.win_x as f32 + slot.center(&g) + item.shift,
            // Just past how far the icons reach from the dock's edge, on the screen.
            top: {
                let (edge, past) = (self.place().dock_edge as f32, g.reach() + (6.0 * g.scale).round());
                match self.settings.edge {
                    Edge::Top | Edge::Left => edge + past,
                    Edge::Bottom | Edge::Right => edge + 1.0 - past,
                }
            },
            screen_left: self.screen.work.left as f32,
            screen_right: self.screen.work.right as f32,
            screen_top: self.screen.work.top as f32,
            screen_bottom: self.screen.work.bottom as f32,
            edge: self.settings.edge,
            folder,
        })
    }

    /// Shows the pop-up of a group, or of a folder (`folder`), whose items are its `children`.
    fn show_popup(&mut self, index: usize, folder: Option<FolderView>) {
        let Some(item) = self.items.get(index) else { return };
        // Going into a subfolder or back, the pop-up already open stays at least its size.
        let at_least = match &self.group {
            Some(open) if open.index == index && open.folder.is_some() && folder.is_some() => (open.layout.panel.width(), open.layout.panel.height()),
            _ => (0.0, 0.0),
        };
        // With nothing to show, room for saying why.
        let (max_columns, max_rows) = (self.settings.folder_columns as usize, self.settings.folder_rows as usize);
        let list = folder.as_ref().is_some_and(|f| f.view == View::List);
        let name_w = if list { self.widest_row_name(&item.children) } else { 0.0 };
        // The switch between a list and icons: at the folder's top, when the dock can change.
        let switch = folder.as_ref().is_some_and(|f| f.trail.len() == 1) && self.mode == Mode::Normal && !self.settings.locked;
        let look = folder.as_ref().map(|f| popup::FolderLook { back: f.trail.len() > 1, max_columns, max_rows, at_least, note: f.note.is_some(), list, name_w, switch });
        let count = item.children.len();
        let Some(params) = self.popup_params(index, count, look) else { return };
        if self.log_groups {
            let what = if folder.is_some() { "folder" } else { "group" };
            log_info!("opened {what} {} ({} items)", edit::label_of(&item.cfg), item.children.len());
        }
        let layout = popup::layout(&params);
        let closer = popup::Closer::new(GROUP_CLOSE_GRACE);
        let mut folder = folder;
        if let Some(f) = folder.as_mut() {
            f.glyphs = self.button_glyphs(&layout);
        }
        self.group = Some(OpenGroup { index, layout, hovered: None, pressed: None, closer, tracking: false, folder });
        if self.drag.is_none() {
            system::forget_escape(); // only an Esc from now on closes it
        }
        if self.render_popup() {
            if let Some(window) = self.popup_window {
                unsafe {
                    let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        self.set_poll(25);
        if self.window_visible {
            self.render(); // its name under it gives way to the pop-up
        }
    }

    // ---- Folders that show what's inside ----------------------------------------------------

    /// A folder on the dock that shows what's inside: how, and where it is on disk, if this item
    /// is one and it's there. (One on another computer isn't asked here: its reader finds out.)
    fn folder_of(&self, index: usize) -> Option<(View, PathBuf)> {
        let item = self.items.get(index)?;
        let view = item.cfg.view();
        if !view.shows_inside() {
            return None;
        }
        let dir = places::on_disk(&self.home, item.cfg.launch_target());
        (places::on_network(&dir) || Path::new(&dir).is_dir()).then(|| (view, PathBuf::from(dir)))
    }

    /// Clicked: reads the folder, and shows its pop-up once it's read.
    fn open_folder(&mut self, index: usize, view: View, dir: PathBuf) {
        self.close_group_now("a folder opened");
        let name = self.items.get(index).map(|item| edit::shown_label_of(&item.cfg)).unwrap_or_default();
        self.read_folder(index, view, vec![(name, dir)]);
    }

    /// Reads the last folder of `trail` in the background, for item `index`'s pop-up.
    fn read_folder(&mut self, index: usize, view: View, trail: Vec<(String, PathBuf)>) {
        let Some((_, dir)) = trail.last() else { return };
        let Some(id) = self.start_read(&dir.clone()) else { return };
        self.folder_waiting = Some(FolderWait { index, view, trail, id, since: Instant::now() });
        self.start_timer(TIMER_FOLDER_SLOW, FOLDER_SLOW_MS);
    }

    /// Starts reading a folder in the background (its answer comes as WM_APP_FOLDER), unless
    /// it's still being read (a slow server): then that read's answer is the one to wait for.
    fn start_read(&mut self, dir: &Path) -> Option<u64> {
        let hwnd = self.hwnd?;
        if let Some(&running) = self.folder_running.get(dir) {
            return Some(running);
        }
        self.folder_reads_made += 1;
        let id = self.folder_reads_made;
        self.folder_running.insert(dir.to_path_buf(), id);
        folder::read_in_background(id, dir.to_path_buf(), self.folder_reads.clone(), hwnd, WM_APP_FOLDER);
        Some(id)
    }

    /// A folder has been read: its pop-up shows what's inside, if it's still wanted.
    fn receive_folder(&mut self) {
        let answers: Vec<(u64, std::result::Result<Vec<folder::Entry>, folder::Failure>)> =
            self.folder_reads.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
        for (id, answer) in answers {
            self.folder_running.retain(|_, running| *running != id);
            if self.beside_waiting.as_ref().is_some_and(|wait| wait.id == id) {
                let Some(wait) = self.beside_waiting.take() else { continue };
                if self.folder_waiting.is_none() {
                    self.stop_timer(TIMER_FOLDER_SLOW);
                }
                if let (Err(failure), true) = (&answer, self.log_groups) {
                    log_info!("folder {} couldn't be read: {failure:?}", wait.name);
                }
                let content = answer.map_err(|failure| failure_words(failure, &wait.name));
                self.show_beside(wait, content);
                continue;
            }
            if !self.folder_waiting.as_ref().is_some_and(|wait| wait.id == id) {
                continue; // closed meanwhile, or another folder clicked
            }
            let Some(wait) = self.folder_waiting.take() else { continue };
            if self.beside_waiting.is_none() {
                self.stop_timer(TIMER_FOLDER_SLOW);
            }
            let name = wait.trail.last().map(|(name, _)| name.clone()).unwrap_or_default();
            if let (Err(failure), true) = (&answer, self.log_groups) {
                log_info!("folder {name} couldn't be read: {failure:?}");
            }
            let content = answer.map_err(|failure| failure_words(failure, &name));
            self.show_folder(wait.index, wait.view, wait.trail, id, wait.since, content);
        }
    }

    /// A folder that hasn't answered yet: its pop-up says so, and fills in if the answer comes.
    fn folder_slow(&mut self) {
        if self.folder_waiting.is_none() {
            // A list beside another: it says so in its place, and fills in if the answer comes.
            let Some(wait) = self.beside_waiting.clone() else { return };
            log_info!("folder {} isn't answering", wait.name);
            let words = tr!("{folder} isn't answering", folder = wait.name).to_string();
            self.show_beside(wait.clone(), Err(words));
            self.beside_waiting = Some(wait); // still waiting for it
            return;
        }
        let Some(wait) = &self.folder_waiting else { return };
        let (index, view, trail, id, since) = (wait.index, wait.view, wait.trail.clone(), wait.id, wait.since);
        let name = trail.last().map(|(name, _)| name.clone()).unwrap_or_default();
        log_info!("folder {name} isn't answering");
        self.show_folder(index, view, trail, id, since, Err(tr!("{folder} isn't answering", folder = name).to_string()));
        // Still waiting for it: `folder_waiting` stays.
        if let Some(wait) = self.folder_waiting.as_mut() {
            wait.id = id;
        }
    }

    /// Shows what a folder holds (or why there's nothing to show) in item `index`'s pop-up.
    fn show_folder(&mut self, index: usize, view: View, trail: Vec<(String, PathBuf)>, listing: u64, since: Instant, content: std::result::Result<Vec<folder::Entry>, String>) {
        let Some(dir) = trail.last().map(|(_, dir)| dir.clone()) else { return };
        let network = places::on_network(&dir.to_string_lossy());
        let (mut entries, note) = match content {
            Ok(entries) => (entries, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let all = entries.len();
        // "Without scrolling": as many as fit the grid, the last tile opening the rest in File
        // Explorer.
        let fits = (self.settings.folder_columns * self.settings.folder_rows) as usize;
        let capped = view == View::GridFit && all > fits;
        if capped {
            entries.truncate(fits - 1);
        }
        let (mut children, mut dirs) = folder_children(&entries, network);
        if capped {
            let shown = tr!("Show all {n} in File Explorer", n = all).to_string();
            children.push(child_of(shown, dir.to_string_lossy().into_owned(), vec![IconSource::FileType(folder::FOLDER_TYPE.into())]));
            dirs.push(false);
        }
        let note = note.or_else(|| children.is_empty().then(|| tr!("This folder is empty").to_string()));
        let (shared, asks) = icon_asks(&children);
        let size = if view == View::List { (popup::LIST_ICON * self.layout.geo.scale).round() as u32 } else { self.layout.geo.icon as u32 };
        if let Some(worker) = self.folder_icon_worker() {
            for (k, sources) in asks.iter().cloned() {
                worker.request(Job { generation: listing, item: index, size, part: Part::Child(k), sources, also: None, ticket: 0 });
            }
        }
        let Some(item) = self.items.get_mut(index) else { return };
        let (shown, icons_left) = (children.len(), asks.len());
        item.children = children;
        if self.log_groups {
            let name = trail.last().map(|(name, _)| name.as_str()).unwrap_or_default();
            log_info!("folder {name}: {shown} shown of {all}, read in {} ms", since.elapsed().as_millis());
            log_info!("folder {name}: {icons_left} different icons");
        }
        let note = note.map(|n| n.encode_utf16().collect());
        let folder = FolderView {
            view,
            trail,
            listing,
            dirs,
            capped,
            note,
            button: None,
            pressed_button: None,
            aim: None,
            wheel_rest: 0,
            frames: (0, Duration::ZERO, Instant::now()),
            bar_hot: false,
            bar_drag: None,
            glyphs: Vec::new(),
            since,
            icons_left,
            shared,
            beside: Vec::new(),
            // Away from the dock's edge: on the right edge, leftwards.
            rightwards: self.settings.edge != Edge::Right,
        };
        self.show_popup(index, Some(folder));
        if let Some(open) = self.group.as_ref().filter(|open| open.folder.is_some() && self.log_groups) {
            log_info!("folder pop-up {} x {} px", open.layout.width, open.layout.height);
        }
    }

    /// The worker that makes a folder's icons, into a cache folder of its own (kept from one
    /// opening to the next, but emptied once it holds a great many).
    fn folder_icon_worker(&mut self) -> Option<&IconWorker> {
        if self.folder_icons.is_none() {
            let hwnd = self.hwnd?;
            let cache = self.home.icon_cache().join("folders");
            if std::fs::read_dir(&cache).map(|list| list.count()).unwrap_or(0) > FOLDER_ICONS_KEEP {
                let _ = std::fs::remove_dir_all(&cache);
            }
            self.folder_icons = Some(IconWorker::start_in(cache, hwnd, WM_APP_ICONS, self.safe_mode));
        }
        self.folder_icons.as_ref()
    }

    /// Takes a folder's finished icons into its open pop-up (set aside if it's closed or showing
    /// another folder by now).
    fn receive_folder_icons(&mut self) {
        let Some(worker) = &self.folder_icons else { return };
        let done: Vec<icons::Done> = worker.done.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
        let Some((index, listing)) = self.group.as_ref().and_then(|open| Some((open.index, open.folder.as_ref()?.listing))) else { return };
        let mut changed = false;
        for result in done {
            let Part::Child(k) = result.part else { continue };
            if result.item != index {
                continue;
            }
            if result.generation != listing {
                // For a list beside the folder's own, if it's still showing.
                let bitmap = result.pixels.as_ref().and_then(|p| self.renderer.bitmap(p).ok());
                let Some(b) = self.group.as_mut().and_then(|open| open.folder.as_mut()).and_then(|f| f.beside.iter_mut().find(|b| b.listing == result.generation)) else { continue };
                for j in b.shared.get(&k).cloned().unwrap_or_else(|| vec![k]) {
                    if let Some(child) = b.children.get_mut(j) {
                        child.icon = bitmap.clone();
                        changed = true;
                    }
                }
                continue;
            }
            let bitmap = result.pixels.and_then(|p| self.renderer.bitmap(&p).ok());
            // The one picture, for every item showing that icon.
            let same = self.group.as_ref().and_then(|open| open.folder.as_ref()).and_then(|f| f.shared.get(&k).cloned()).unwrap_or_else(|| vec![k]);
            if let Some(item) = self.items.get_mut(index) {
                for j in same {
                    if let Some(child) = item.children.get_mut(j) {
                        child.icon = bitmap.clone();
                        changed = true;
                    }
                }
            }
            if let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()).filter(|f| f.icons_left > 0) {
                f.icons_left -= 1;
                if f.icons_left == 0 && self.log_groups {
                    log_info!("folder icons all in, {} ms after its click", f.since.elapsed().as_millis());
                }
            }
        }
        if changed {
            self.render_popup();
        }
    }

    // ---- A folder shown as a list: the lists beside it ----------------------------------------

    /// The pop-up's window on the screen: around the folder's own list and any beside it (x, y,
    /// width, height).
    fn popup_frame(&self) -> Option<(i32, i32, i32, i32)> {
        let open = self.group.as_ref()?;
        let l = &open.layout;
        let (mut left, mut top, mut right, mut bottom) = (l.x, l.y, l.x + l.width, l.y + l.height);
        for b in open.folder.iter().flat_map(|f| &f.beside) {
            left = left.min(b.layout.x);
            top = top.min(b.layout.y);
            right = right.max(b.layout.x + b.layout.width);
            bottom = bottom.max(b.layout.y + b.layout.height);
        }
        Some((left, top, right - left, bottom - top))
    }

    /// The list beside another at a point on the screen, by its level (1: the one beside the
    /// folder's own list), if the point is on one. The last opened first: it's drawn on top.
    fn beside_at(&self, x: i32, y: i32) -> Option<usize> {
        let f = self.group.as_ref()?.folder.as_ref()?;
        f.beside.iter().enumerate().rev().find(|(_, b)| b.layout.covers(x, y)).map(|(k, _)| k + 1)
    }

    /// A row of a folder's lists (level 0: its own): the name, what it opens, whether it's a
    /// folder.
    fn list_entry(&self, level: usize, row: usize) -> Option<(String, PathBuf, bool)> {
        let open = self.group.as_ref()?;
        let f = open.folder.as_ref()?;
        let (children, dirs) = if level == 0 {
            (&self.items.get(open.index)?.children, &f.dirs)
        } else {
            let b = f.beside.get(level - 1)?;
            (&b.children, &b.dirs)
        };
        let child = children.get(row)?;
        Some((child.cfg.name.clone(), PathBuf::from(&child.cfg.target), dirs.get(row).copied().unwrap_or(false)))
    }

    /// The pointer has come onto a row of a list. Once it has rested there for Windows' menu
    /// delay, a folder there opens its list beside, and anything else closes the lists beyond
    /// (crossing rows on the way to a list beside opens and closes nothing).
    fn point_at_row(&mut self, level: usize, row: Option<usize>) {
        // Where the pointer is now; the same as at the last move means it hasn't moved: the
        // list moved under it (scrolled, or a list beside it closed), and that rests nowhere.
        let pt = system::cursor_pos();
        let still = pt.is_some_and(|pt| self.list_point_from.is_some_and(|from| from.x == pt.x && from.y == pt.y));
        self.list_point_from = pt;
        let Some(row) = row else { return };
        if self.list_point == Some((level, row)) || still {
            return;
        }
        self.list_point = Some((level, row));
        self.start_timer(TIMER_LIST_POINT, system::menu_show_delay().max(1));
    }

    /// A list scrolled under the pointer: the row it was resting on has moved away, so nothing
    /// opens or closes until the pointer moves again.
    fn forget_list_point(&mut self) {
        self.list_point = None;
        self.stop_timer(TIMER_LIST_POINT);
    }

    fn list_point_rested(&mut self) {
        self.stop_timer(TIMER_LIST_POINT);
        let Some((level, row)) = self.list_point else { return };
        match self.list_entry(level, row) {
            Some((_, _, true)) => self.open_beside(level, row),
            Some(_) => self.close_beside_from(level),
            None => {}
        }
    }

    /// Opens a folder of a list in its own list beside it, closing any beyond that list first.
    /// It's read in the background and shows once it's read.
    fn open_beside(&mut self, level: usize, row: usize) {
        let Some((name, dir, true)) = self.list_entry(level, row) else { return };
        let f = self.group.as_ref().and_then(|open| open.folder.as_ref());
        if f.and_then(|f| f.beside.get(level)).is_some_and(|b| b.from_row == row) || self.beside_waiting.as_ref().is_some_and(|w| w.level == level && w.row == row) {
            return; // open already, or on its way
        }
        self.close_beside_from(level);
        let Some(id) = self.start_read(&dir) else { return };
        self.beside_waiting = Some(BesideWait { level, row, name, dir, id, since: Instant::now() });
        self.start_timer(TIMER_FOLDER_SLOW, FOLDER_SLOW_MS);
    }

    /// Closes the lists beyond the list at `level` (0: every list beside the folder's own), and
    /// forgets any still being read for them.
    fn close_beside_from(&mut self, level: usize) {
        if self.beside_waiting.as_ref().is_some_and(|w| w.level >= level) {
            self.beside_waiting = None;
        }
        let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()) else { return };
        if f.beside.len() <= level {
            return;
        }
        f.beside.truncate(level);
        if self.log_groups {
            log_info!("folder lists beside: {level}");
        }
        self.render_popup();
    }

    /// A folder for a list beside another has been read: its list shows beside the row it's
    /// for, its first row level with that row (if that list is still open).
    fn show_beside(&mut self, wait: BesideWait, content: std::result::Result<Vec<folder::Entry>, String>) {
        let Some(index) = self.group.as_ref().filter(|open| open.folder.as_ref().is_some_and(|f| f.beside.len() >= wait.level)).map(|open| open.index) else {
            return;
        };
        let network = places::on_network(&wait.dir.to_string_lossy());
        let (entries, note) = match content {
            Ok(entries) => (entries, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let (children, dirs) = folder_children(&entries, network);
        let note = note.or_else(|| children.is_empty().then(|| tr!("This folder is empty").to_string()));
        let (shared, asks) = icon_asks(&children);
        let size = (popup::LIST_ICON * self.layout.geo.scale).round() as u32;
        if let Some(worker) = self.folder_icon_worker() {
            for (k, sources) in asks {
                worker.request(Job { generation: wait.id, item: index, size, part: Part::Child(k), sources, also: None, ticket: 0 });
            }
        }
        let name_w = self.widest_row_name(&children);
        let Some(params) = self.popup_params(index, children.len(), None) else { return };
        let look = popup::FolderLook { back: false, max_columns: 1, max_rows: popup::LIST_ROWS, at_least: (0.0, 0.0), note: note.is_some(), list: true, name_w, switch: false };
        let placed = self.group.as_ref().and_then(|open| {
            let f = open.folder.as_ref()?;
            let (parent, rightwards) = if wait.level == 0 { (&open.layout, f.rightwards) } else { (&f.beside.get(wait.level - 1)?.layout, f.rightwards) };
            Some(popup::beside(&popup::Params { folder: Some(look), ..params }, look, parent, wait.row, rightwards))
        });
        let Some((layout, rightwards)) = placed else { return };
        let glyphs = self.button_glyphs(&layout);
        if self.log_groups {
            log_info!("folder {} beside: {} shown, read in {} ms", wait.name, children.len(), wait.since.elapsed().as_millis());
        }
        let note = note.map(|n| n.encode_utf16().collect());
        let b = Beside {
            from_row: wait.row,
            name: wait.name,
            dir: wait.dir,
            listing: wait.id,
            children,
            dirs,
            note,
            shared,
            layout,
            hovered: None,
            pressed: None,
            button: None,
            pressed_button: None,
            aim: None,
            wheel_rest: 0,
            bar_hot: false,
            bar_drag: None,
            glyphs,
        };
        if let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()) {
            f.beside.truncate(wait.level);
            f.beside.push(b);
            f.rightwards = rightwards; // the next ones carry on this way
        }
        self.rehover_popup();
        self.render_popup();
    }

    /// A row of a folder's lists clicked (or Open in its menu: `explicit`): a folder opens its
    /// list beside at once; anything else opens (with a double click, when items open so).
    fn list_click(&mut self, level: usize, k: usize, explicit: bool) -> Option<Action> {
        let (name, target, is_dir) = self.list_entry(level, k)?;
        let index = self.group.as_ref()?.index;
        if is_dir {
            self.stop_timer(TIMER_LIST_POINT);
            self.list_point = Some((level, k));
            self.open_beside(level, k);
            return None;
        }
        let on = if level == 0 { Pressed::Child(index, k) } else { Pressed::Beside(level, k) };
        if self.settings.double_click && !self.second_press && !explicit {
            self.lone_click(on, &name, false);
            return None;
        }
        self.close_group("launched an item");
        self.launch_effect(index);
        Some(Action::Launch(ItemConfig::new(name, target.to_string_lossy()), index, self.generation))
    }

    /// Whether a list beside's scroll bar thumb is being dragged: which list.
    fn beside_bar_dragged(&self) -> Option<usize> {
        let f = self.group.as_ref()?.folder.as_ref()?;
        f.beside.iter().position(|b| b.bar_drag.is_some()).map(|k| k + 1)
    }

    /// Sends a list beside's rows `rows` rows on (back if negative); they glide there, as the
    /// folder's own do. The lists beyond it close.
    fn scroll_beside_rows(&mut self, level: usize, rows: i32) {
        let reduced = self.reduced_motion;
        let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()) else { return };
        let Some(b) = f.beside.get_mut(level.wrapping_sub(1)) else { return };
        if b.layout.max_scroll <= 0.0 {
            return;
        }
        let from = b.aim.unwrap_or(b.layout.scroll);
        let to = b.layout.scrolled(from, rows);
        if (to - b.layout.scroll).abs() < 0.5 && b.aim.is_none() {
            return;
        }
        if reduced {
            b.layout.scroll = to;
            b.aim = None;
        } else {
            b.aim = Some(to);
        }
        self.close_beside_from(level);
        self.forget_list_point();
        self.rehover_popup();
        self.render_popup();
    }

    /// The mouse on a list beside another (`level`; the point on the screen): hover, a click on
    /// a row or its button, a right-click for its menu, its scroll bar.
    fn handle_beside(&mut self, msg: u32, level: usize, sx: i32, sy: i32) -> (Option<LRESULT>, Option<Action>) {
        let done = Some(LRESULT(0));
        let window = self.popup_window;
        let hint_here = matches!(self.hint, Some(Pressed::Beside(l, _)) if l == level);
        let Some(open) = self.group.as_mut() else { return (None, None) };
        let index = open.index;
        // Off the folder's own list and the other lists: nothing there is pointed at now.
        let mut redraw = open.hovered.take().is_some();
        if !open.tracking {
            open.tracking = true;
            if let Some(window) = window {
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
            }
        }
        let Some(f) = open.folder.as_mut() else { return (None, None) };
        redraw |= f.button.take().is_some() | std::mem::take(&mut f.bar_hot);
        for (k, other) in f.beside.iter_mut().enumerate().filter(|(k, _)| k + 1 != level) {
            let _ = k;
            redraw |= other.hovered.take().is_some() | other.button.take().is_some() | std::mem::take(&mut other.bar_hot);
        }
        let Some(b) = f.beside.get_mut(level - 1) else { return (None, None) };
        let (x, y) = ((sx - b.layout.x) as f32, (sy - b.layout.y) as f32);
        let at = b.layout.hit(x, y);
        let button = b.layout.button_at(x, y);
        let bar = b.layout.bar_at(x, y);
        match msg {
            WM_MOUSEMOVE => {
                if b.hovered != at || b.button != button || b.bar_hot != bar.is_some() {
                    b.hovered = at;
                    b.button = button;
                    b.bar_hot = bar.is_some();
                    redraw = true;
                }
                if hint_here && redraw {
                    self.hint = None;
                }
                if redraw {
                    self.render_popup();
                }
                self.point_at_row(level, at);
                (done, None)
            }
            WM_LBUTTONDOWN => {
                if let Some(part) = bar {
                    b.pressed = None;
                    b.pressed_button = None;
                    if part == popup::BarPart::Thumb {
                        b.bar_drag = Some(y - b.layout.thumb().map_or(0.0, |(top, _)| top));
                        b.aim = None;
                        if let Some(window) = window {
                            unsafe {
                                SetCapture(window);
                            }
                        }
                        self.close_beside_from(level);
                        self.render_popup();
                    } else {
                        let page = (b.layout.shown_rows() as i32 - 1).max(1);
                        self.scroll_beside_rows(level, if part == popup::BarPart::Above { -page } else { page });
                    }
                    return (done, None);
                }
                b.pressed_button = button;
                b.pressed = if button.is_some() { None } else { at };
                self.note_press(at.filter(|_| button.is_none()).map(|k| Pressed::Beside(level, k)));
                (done, None)
            }
            WM_LBUTTONUP => {
                let (pressed_button, pressed) = (b.pressed_button.take(), b.pressed.take());
                if button.is_some_and(|button| Some(button) == pressed_button && button == popup::Button::Explore) {
                    let (name, dir) = (b.name.clone(), b.dir.clone());
                    self.close_group("opened in File Explorer");
                    self.launch_effect(index);
                    return (done, Some(Action::Launch(ItemConfig::new(name, dir.to_string_lossy()), index, self.generation)));
                }
                let Some(k) = pressed.filter(|&k| Some(k) == at) else { return (done, None) };
                (done, self.list_click(level, k, false))
            }
            WM_RBUTTONUP => match (at, system::cursor_pos()) {
                (Some(k), Some(pt)) => (done, Some(Action::FolderMenu(pt, index, level, k))),
                _ => (done, None),
            },
            _ => (None, None),
        }
    }

    /// A list beside's thumb dragged with the pointer at screen y `sy`, or let go of.
    fn drag_beside_bar(&mut self, level: usize, sy: i32, letting_go: bool) {
        let Some(b) = self.group.as_mut().and_then(|open| open.folder.as_mut()).and_then(|f| f.beside.get_mut(level.wrapping_sub(1))) else { return };
        let Some(grip) = b.bar_drag else { return };
        if letting_go {
            b.bar_drag = None;
            unsafe {
                let _ = ReleaseCapture();
            }
            self.scroll_beside_rows(level, 0);
            self.rehover_popup();
            self.render_popup();
            return;
        }
        let to = b.layout.scroll_for_thumb((sy - b.layout.y) as f32 - grip);
        if (to - b.layout.scroll).abs() >= 0.5 {
            b.layout.scroll = to;
            self.render_popup();
        }
    }

    /// The lines of a folder pop-up's buttons, made once with its layout.
    fn button_glyphs(&self, layout: &popup::Layout) -> Vec<(popup::Button, ID2D1PathGeometry)> {
        let scale = self.layout.geo.scale;
        let mut glyphs = Vec::new();
        for (button, _) in &layout.buttons {
            for line in layout.glyph(*button, scale) {
                let points: Vec<Vector2> = line.iter().map(|&(x, y)| Vector2 { X: x, Y: y }).collect();
                if let Some(path) = self.renderer.polyline(&points) {
                    glyphs.push((*button, path));
                }
            }
        }
        glyphs
    }

    /// One of a folder pop-up's buttons, clicked.
    fn folder_button(&mut self, button: popup::Button) -> Option<Action> {
        let open = self.group.as_ref()?;
        let index = open.index;
        let f = open.folder.as_ref()?;
        let (view, mut trail) = (f.view, f.trail.clone());
        match button {
            popup::Button::Back => {
                trail.pop();
                if !trail.is_empty() {
                    self.read_folder(index, view, trail);
                }
                None
            }
            popup::Button::Explore => {
                let (name, dir) = trail.last()?.clone();
                self.close_group("opened in File Explorer");
                self.launch_effect(index);
                Some(Action::Launch(ItemConfig::new(name, dir.to_string_lossy()), index, self.generation))
            }
            popup::Button::Switch => self.switch_view(index),
        }
    }

    /// The pop-up's switch: from now on this folder shows a list, or its icons (saved as When
    /// clicked is in Properties), and it opens again that way at once.
    fn switch_view(&mut self, index: usize) -> Option<Action> {
        let item = self.items.get(index)?;
        let label = edit::label_of(&item.cfg);
        let (word, list) = if item.cfg.view() == View::List { ("grid", false) } else { ("list", true) };
        let saved = self.editable().and_then(|(store, _)| store.edit(|doc| edit::set_text(doc, edit::Spot::dock(index), &label, "view", word)));
        if let Err(e) = saved {
            return Some(Action::Error(e));
        }
        log_info!("{label} shows {} from now on", if list { "a list" } else { "icons" });
        self.popup_kept_at = system::cursor_pos();
        self.close_group_now("switched how it shows");
        if let Err(e) = self.reload_keeping_undo() {
            return Some(Action::FileError(e));
        }
        if let Some((view, dir)) = self.folder_of(index) {
            self.open_folder(index, view, dir);
        }
        None
    }

    /// Whether a folder pop-up's scroll bar thumb is being dragged.
    fn bar_dragged(&self) -> bool {
        self.group.as_ref().and_then(|open| open.folder.as_ref()).is_some_and(|f| f.bar_drag.is_some())
    }

    /// The scroll bar's thumb, dragged with the pointer at window y `y`: the items follow it.
    fn drag_bar(&mut self, y: f32) {
        let Some(open) = self.group.as_mut() else { return };
        let Some(grip) = open.folder.as_ref().and_then(|f| f.bar_drag) else { return };
        let to = open.layout.scroll_for_thumb(y - grip);
        if (to - open.layout.scroll).abs() >= 0.5 {
            open.layout.scroll = to;
            if let Some(f) = open.folder.as_mut() {
                f.beside.clear(); // its rows move away from the lists beside it
            }
            self.beside_waiting = None;
            self.forget_list_point();
            self.render_popup();
        }
    }

    /// Lets go of the scroll bar's thumb: the items settle on the nearest whole row.
    fn drop_bar(&mut self) {
        let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()) else { return };
        if f.bar_drag.take().is_none() {
            return;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        self.scroll_rows(0);
        self.rehover_popup();
        self.render_popup();
    }

    /// Something in a folder's pop-up, clicked (or Open in its menu: `explicit`): a folder goes
    /// inside, anything else opens.
    fn folder_click(&mut self, index: usize, k: usize, explicit: bool) -> Option<Action> {
        let open = self.group.as_ref()?;
        let f = open.folder.as_ref()?;
        if f.view == View::List {
            return self.list_click(0, k, explicit); // a folder opens its list beside instead
        }
        let is_dir = f.dirs.get(k).copied().unwrap_or(false);
        let last = f.capped && k + 1 == f.dirs.len();
        let (view, mut trail) = (f.view, f.trail.clone());
        let child = self.items.get(index)?.children.get(k)?.cfg.clone();
        if is_dir {
            trail.push((child.name.clone(), PathBuf::from(&child.target)));
            self.read_folder(index, view, trail);
            return None;
        }
        // Opening with a double click, a file needs one here too (a folder goes inside at once).
        if self.settings.double_click && !self.second_press && !last && !explicit {
            self.lone_click(Pressed::Child(index, k), &child.name, false);
            return None;
        }
        self.close_group(if last { "opened in File Explorer" } else { "launched an item" });
        self.launch_effect(index);
        Some(Action::Launch(child, index, self.generation))
    }

    /// The mouse wheel on a folder's pop-up: a row a notch. A touchpad's or a fine wheel's small
    /// turns add up to a notch first, as on the dock.
    fn popup_wheel(&mut self, wparam: WPARAM) {
        let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
        // Over a list beside the folder's own: that list, three rows a notch.
        if let Some(level) = system::cursor_pos().and_then(|pt| self.beside_at(pt.x, pt.y)) {
            let Some(b) = self.group.as_mut().and_then(|open| open.folder.as_mut()).and_then(|f| f.beside.get_mut(level - 1)) else { return };
            b.wheel_rest -= delta;
            let rows = b.wheel_rest / WHEEL_NOTCH;
            if rows != 0 {
                b.wheel_rest -= rows * WHEEL_NOTCH;
                self.scroll_beside_rows(level, rows.clamp(-6, 6) * 3);
            }
            return;
        }
        let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()) else { return };
        f.wheel_rest -= delta; // turned toward you: on down the folder
        let rows = f.wheel_rest / WHEEL_NOTCH;
        if rows == 0 {
            return;
        }
        f.wheel_rest -= rows * WHEEL_NOTCH;
        // A list's rows are short: three a notch, as Windows scrolls lines.
        let per = if f.view == View::List { 3 } else { 1 };
        self.scroll_rows(rows.clamp(-6, 6) * per);
    }

    /// A page up or down: the rows showing less one, so the last row seen stays in sight.
    fn scroll_pages(&mut self, pages: i32) {
        let Some(open) = &self.group else { return };
        let page = (open.layout.shown_rows() as i32 - 1).max(1);
        self.scroll_rows(pages * page);
    }

    /// Sends a folder's items `rows` rows on (back if negative) from where they're going; they
    /// glide there in the dock's frames (`step_popup_scroll`). Another turn of the wheel on the
    /// way only moves where they're going: the glide carries on, it doesn't start again.
    fn scroll_rows(&mut self, rows: i32) {
        let reduced = self.reduced_motion;
        let Some(open) = self.group.as_mut() else { return };
        let Some(f) = open.folder.as_mut() else { return };
        if open.layout.max_scroll <= 0.0 {
            return;
        }
        let from = f.aim.unwrap_or(open.layout.scroll);
        let to = open.layout.scrolled(from, rows);
        if (to - open.layout.scroll).abs() < 0.5 && f.aim.is_none() {
            return;
        }
        if (to - from).abs() >= 0.5 && f.view == View::List {
            // Its rows move away from the lists beside them: those close, and the row the
            // pointer rested on has moved away (nothing opens until the pointer moves).
            f.beside.clear();
            self.beside_waiting = None;
            self.list_point = None;
        }
        if reduced {
            open.layout.scroll = to;
            f.aim = None;
            self.rehover_popup();
            self.render_popup();
            return;
        }
        if f.aim.is_none() {
            f.frames = (0, Duration::ZERO, Instant::now());
        }
        f.aim = Some(to);
    }

    /// A frame of a folder pop-up gliding to where it's scrolling: a share of the way that
    /// depends only on the time since the last frame (so it moves as smoothly at any frame rate
    /// and carries straight on when sent further), settling exactly on its row. Drawn in step
    /// with the screen (the dock's frames wait for each refresh). Whether it's still moving.
    fn step_popup_scroll(&mut self, dt: f32) -> bool {
        let reduced = self.reduced_motion;
        let share = if reduced { 1.0 } else { 1.0 - (-dt * POPUP_SCROLL_RATE).exp() };
        // The lists beside a folder's own glide the same way.
        let (mut beside_moved, mut beside_moving) = (false, false);
        for b in self.group.as_mut().and_then(|open| open.folder.as_mut()).into_iter().flat_map(|f| f.beside.iter_mut()) {
            let Some(aim) = b.aim else { continue };
            beside_moved = true;
            let scroll = b.layout.scroll + (aim - b.layout.scroll) * share;
            if (aim - scroll).abs() < 1.0 {
                b.layout.scroll = aim;
                b.aim = None;
            } else {
                b.layout.scroll = scroll;
                beside_moving = true;
            }
        }
        let Some(aim) = self.group.as_ref().and_then(|open| open.folder.as_ref()).and_then(|f| f.aim) else {
            if beside_moved {
                self.rehover_popup();
                self.render_popup();
            }
            return beside_moving;
        };
        let Some(open) = self.group.as_mut() else { return false };
        let Some(f) = open.folder.as_mut() else { return false };
        let scroll = open.layout.scroll + (aim - open.layout.scroll) * share;
        let settled = (aim - scroll).abs() < 1.0;
        open.layout.scroll = if settled { aim } else { scroll };
        if settled {
            f.aim = None;
        }
        self.rehover_popup();
        let drawing = Instant::now();
        self.render_popup();
        let took = drawing.elapsed();
        if let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()) {
            let (frames, slowest, since) = f.frames;
            f.frames = (frames + 1, slowest.max(took), since);
            if settled && self.log_groups {
                log_info!("folder scroll: {} frames in {} ms, the slowest drawn in {:.1} ms", frames + 1, since.elapsed().as_millis(), slowest.max(took).as_secs_f64() * 1000.0);
            }
        }
        !settled || beside_moving
    }

    /// What's under the pointer in the pop-up now (after it scrolled under a still pointer).
    fn rehover_popup(&mut self) {
        let Some(pt) = system::cursor_pos() else { return };
        let on_beside = self.beside_at(pt.x, pt.y);
        let Some(open) = self.group.as_mut() else { return };
        let (x, y) = ((pt.x - open.layout.x) as f32, (pt.y - open.layout.y) as f32);
        let mine = on_beside.is_none();
        open.hovered = open.layout.hit(x, y).filter(|_| mine);
        let button = open.layout.button_at(x, y).filter(|_| mine);
        let on_bar = mine && open.layout.bar_at(x, y).is_some();
        if let Some(f) = open.folder.as_mut() {
            f.button = button;
            f.bar_hot = on_bar;
            for (i, b) in f.beside.iter_mut().enumerate() {
                let mine = on_beside == Some(i + 1);
                let (x, y) = ((pt.x - b.layout.x) as f32, (pt.y - b.layout.y) as f32);
                b.hovered = b.layout.hit(x, y).filter(|_| mine);
                b.button = b.layout.button_at(x, y).filter(|_| mine);
                b.bar_hot = mine && b.layout.bar_at(x, y).is_some();
            }
        }
    }

    /// Closes the open group's pop-up, fading it out.
    fn close_group(&mut self, why: &str) {
        self.close_group_after(why, Duration::ZERO);
    }

    /// Closes it after it has stayed `hold` (it takes no clicks meanwhile), then fades it out.
    /// With Windows' animations off, or while a test runs thousands of opens, it goes at once.
    fn close_group_after(&mut self, why: &str, hold: Duration) {
        let Some((x, y, _, _)) = self.popup_frame() else { return };
        if self.reduced_motion || !self.log_groups || self.popup_window.is_none() {
            self.close_group_now(why);
            return;
        }
        self.end_group(why);
        self.popup_fading = Some((Instant::now(), hold, x, y));
        self.last_frame = None; // the frame loop picks it up
    }

    /// Closes it at once (another group opening, a drag starting).
    fn close_group_now(&mut self, why: &str) {
        self.end_group(why);
        self.end_fade();
    }

    fn end_fade(&mut self) {
        self.popup_fading = None;
        if let Some(window) = self.popup_window {
            unsafe {
                let _ = ShowWindow(window, SW_HIDE);
            }
        }
        self.renderer.release_popup();
    }

    /// One step of a closing pop-up's fade; true while it's still showing.
    fn fade_popup(&mut self) -> bool {
        let Some((since, hold, x, y)) = self.popup_fading else { return false };
        let alpha = popup::fade(since.elapsed(), hold, POPUP_FADE);
        if alpha <= 0.0 {
            self.end_fade();
            return false;
        }
        if let Some(window) = self.popup_window {
            let _ = self.renderer.present_popup_faded(window, x, y, alpha);
        }
        true
    }

    fn end_group(&mut self, why: &str) {
        let Some(open) = self.group.take() else { return };
        self.child_press = None;
        if open.folder.is_some() {
            // Nothing about a folder's contents is kept: its icons are freed with it (and a glide
            // under way goes with it).
            self.folder_waiting = None;
            self.beside_waiting = None;
            self.list_point = None;
            self.stop_timer(TIMER_LIST_POINT);
            if let Some(item) = self.items.get_mut(open.index) {
                item.children.clear();
            }
        }
        if matches!(self.hint, Some(Pressed::Child(..) | Pressed::Beside(..))) {
            self.hint = None;
        }
        if self.log_groups {
            let label = self.items.get(open.index).map(|item| edit::label_of(&item.cfg)).unwrap_or_default();
            log_info!("closed group {label} ({why})");
        }
        if self.window_visible {
            self.render();
        }
    }

    /// Draws the open group's pop-up; true if there's a picture to show.
    fn draw_popup(&mut self) -> bool {
        let Some(open) = &self.group else { return false };
        let (Some(name_font), Some(wrapped), Some(title), Some(row)) = (&self.popup_format, &self.popup_wrap_format, &self.popup_title_format, &self.popup_row_format) else {
            return false;
        };
        let Some(item) = self.items.get(open.index) else { return false };
        // One window for the folder's own list and any beside it: each is drawn at its place.
        let Some((fx, fy, fw, fh)) = self.popup_frame() else { return false };
        if self.renderer.begin_popup(fw, fh).is_err() {
            return false;
        }
        let at = |l: &popup::Layout| ((l.x - fx) as f32, (l.y - fy) as f32);
        // An item being dragged out of this group leaves a trace; where a dragged icon would
        // land shows as a bar.
        let dragged = self.drag.as_ref().filter(|drag| drag.index == open.index).and_then(|drag| drag.child);
        let marker = self.drag.as_ref().and_then(|drag| drag.in_popup).filter(|&(group, _)| group == open.index).map(|(_, gap)| gap);
        // Opening with a double click, after one click on an item: how to open it, as its name.
        let hinted = match self.hint {
            Some(Pressed::Child(group, k)) if group == open.index => Some(k),
            _ => None,
        };
        let hint_text: Vec<u16> = if hinted.is_some() { crate::text::t(DOUBLE_CLICK_HINT).encode_utf16().collect() } else { Vec::new() };
        let shown: Vec<popup::Shown> = item
            .children
            .iter()
            .enumerate()
            .map(|(k, child)| popup::Shown {
                icon: child.icon.as_ref(),
                label: if hinted == Some(k) { &hint_text } else { &child.label },
                dim: self.missing_children.contains(&(open.index, k)),
                ghost: dragged == Some(k),
                opens: open.folder.as_ref().is_some_and(|f| f.view == View::List && f.dirs.get(k).copied().unwrap_or(false)),
            })
            .collect();
        // A folder's title is where it is: the folder it's in, then its own name.
        let name: Vec<u16> = match open.folder.as_ref().map(|f| &f.trail) {
            Some(trail) if trail.len() > 1 => format!("{} \u{203a} {}", trail[trail.len() - 2].0, trail[trail.len() - 1].0).encode_utf16().collect(),
            Some(trail) if !trail.is_empty() => trail[0].0.encode_utf16().collect(),
            _ => edit::shown_label_of(&item.cfg).encode_utf16().collect(),
        };
        let fonts = popup::Fonts { name: name_font, wrapped, title, row };
        let f = open.folder.as_ref();
        let state = popup::State {
            hovered: open.hovered,
            marker,
            button: f.and_then(|f| f.button),
            bar_hot: f.is_some_and(|f| f.bar_hot),
            bar_dragged: f.is_some_and(|f| f.bar_drag.is_some()),
            open_row: f.and_then(|f| f.beside.first()).map(|b| b.from_row),
        };
        let measure = |text: &[u16], width: f32| self.text_height_in(text, wrapped, width);
        let note = open.folder.as_ref().and_then(|f| f.note.as_deref());
        let scale = self.layout.geo.scale;
        popup::draw(&self.renderer.rt, &self.brush, &fonts, &open.layout, &name, &shown, state, scale, &measure, note, at(&open.layout));
        let stroke_glyphs = |glyphs: &[(popup::Button, ID2D1PathGeometry)], lit: Option<popup::Button>| {
            for (button, line) in glyphs {
                let alpha = if lit == Some(*button) { 1.0 } else { 0.78 };
                unsafe {
                    self.brush.SetColor(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: alpha });
                }
                self.renderer.stroke(line, &self.brush, (1.6 * scale).max(1.0));
            }
        };
        if let Some(f) = &open.folder {
            stroke_glyphs(&f.glyphs, f.button);
            // The lists beside it, in the order they opened (each over the one before).
            let hint_text: Vec<u16> = crate::text::t(DOUBLE_CLICK_HINT).encode_utf16().collect();
            for (i, b) in f.beside.iter().enumerate() {
                let level = i + 1;
                let shown: Vec<popup::Shown> = b
                    .children
                    .iter()
                    .enumerate()
                    .map(|(k, child)| popup::Shown {
                        icon: child.icon.as_ref(),
                        label: if self.hint == Some(Pressed::Beside(level, k)) { &hint_text } else { &child.label },
                        dim: false,
                        ghost: false,
                        opens: b.dirs.get(k).copied().unwrap_or(false),
                    })
                    .collect();
                let state = popup::State {
                    hovered: b.hovered,
                    marker: None,
                    button: b.button,
                    bar_hot: b.bar_hot,
                    bar_dragged: b.bar_drag.is_some(),
                    open_row: f.beside.get(level).map(|next| next.from_row),
                };
                let name: Vec<u16> = b.name.encode_utf16().collect();
                popup::draw(&self.renderer.rt, &self.brush, &fonts, &b.layout, &name, &shown, state, scale, &measure, b.note.as_deref(), at(&b.layout));
                stroke_glyphs(&b.glyphs, b.button);
            }
        }
        unsafe {
            self.renderer.rt.SetTransform(&popup::moved(0.0, 0.0));
        }
        self.renderer.end().is_ok()
    }

    fn render_popup(&mut self) -> bool {
        if !self.draw_popup() {
            return false;
        }
        let (Some(window), Some((x, y, _, _))) = (self.popup_window, self.popup_frame()) else { return false };
        self.renderer.present_popup(window, x, y).is_ok()
    }

    /// The mouse on an open group's pop-up: hover, click to launch, right-click for its menu.
    fn handle_popup(&mut self, msg: u32, lparam: LPARAM) -> (Option<LRESULT>, Option<Action>) {
        let done = Some(LRESULT(0));
        if msg == WM_MOUSEACTIVATE {
            return (Some(LRESULT(MA_NOACTIVATE as isize)), None); // never takes the focus
        }
        // Where the pointer is: in the window, on the screen, and on the folder's own list (a
        // folder's list shares the window with the lists opened beside it).
        let (wx, wy) = point_from_lparam(lparam);
        let (fx, fy) = self.popup_frame().map_or((0, 0), |(x, y, _, _)| (x, y));
        let (sx, sy) = (wx + fx, wy + fy);
        let (ox, oy) = self.group.as_ref().map_or((0, 0), |open| (open.layout.x - fx, open.layout.y - fy));
        // A list beside's scroll bar thumb held: it has the mouse.
        if let Some(level) = self.beside_bar_dragged() {
            match msg {
                WM_MOUSEMOVE => {
                    self.drag_beside_bar(level, sy, false);
                    return (done, None);
                }
                WM_LBUTTONUP => {
                    self.drag_beside_bar(level, sy, true);
                    return (done, None);
                }
                _ => {}
            }
        }
        // Dragging an item out of the pop-up, or a folder's scroll bar (the pop-up holds the mouse
        // meanwhile).
        match msg {
            WM_MOUSEMOVE if self.bar_dragged() => {
                self.drag_bar((wy - oy) as f32);
                return (done, None);
            }
            WM_LBUTTONUP if self.bar_dragged() => {
                self.drop_bar();
                return (done, None);
            }
            WM_MOUSEMOVE if self.drag.is_some() => {
                self.update_drag();
                return (done, None);
            }
            WM_MOUSEMOVE if self.child_press.is_some_and(|(_, _, start)| self.moved_past_drag_distance(start)) => {
                self.start_child_drag();
                return (done, None);
            }
            WM_LBUTTONUP if self.drag.is_some() => return (done, self.finish_drag()),
            WM_RBUTTONUP if self.drag.is_some() => {
                self.cancel_drag();
                return (done, None);
            }
            WM_CAPTURECHANGED => {
                if lparam.0 != self.popup_window.map_or(0, |window| window.0 as isize) {
                    self.child_press = None;
                    self.cancel_drag();
                    // The mouse taken away mid-drag of the scroll bar: it settles where it is.
                    if let Some(f) = self.group.as_mut().and_then(|open| open.folder.as_mut()).filter(|f| f.bar_drag.is_some()) {
                        f.bar_drag = None;
                        self.scroll_rows(0);
                        self.render_popup();
                    }
                    if let Some(level) = self.beside_bar_dragged() {
                        self.drag_beside_bar(level, sy, true);
                    }
                }
                return (done, None);
            }
            WM_LBUTTONUP => self.child_press = None, // a click, not a drag
            _ => {}
        }
        // On a list beside the folder's own: that list's.
        if self.drag.is_none() && self.child_press.is_none() && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP) {
            if let Some(level) = self.beside_at(sx, sy) {
                return self.handle_beside(msg, level, sx, sy);
            }
        }
        let (x, y) = (wx - ox, wy - oy);
        let Some(open) = self.group.as_mut() else { return (None, None) };
        let at = open.layout.hit(x as f32, y as f32);
        let list = open.folder.as_ref().is_some_and(|f| f.view == View::List);
        match msg {
            WM_MOUSEMOVE => {
                if !open.tracking {
                    open.tracking = true;
                    if let Some(window) = self.popup_window {
                        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                        unsafe {
                            let _ = TrackMouseEvent(&mut track);
                        }
                    }
                }
                let button = open.folder.as_ref().and_then(|_| open.layout.button_at(x as f32, y as f32));
                let on_bar = open.layout.bar_at(x as f32, y as f32).is_some();
                let mut redraw = false;
                if let Some(f) = open.folder.as_mut().filter(|f| f.button != button || f.bar_hot != on_bar) {
                    f.button = button;
                    f.bar_hot = on_bar;
                    redraw = true;
                }
                // Off the lists beside it: nothing there is pointed at now.
                if let Some(f) = open.folder.as_mut() {
                    for b in &mut f.beside {
                        redraw |= b.hovered.take().is_some() | b.button.take().is_some() | std::mem::take(&mut b.bar_hot);
                    }
                }
                if open.hovered != at {
                    open.hovered = at;
                    // Off the item that said how to open it: its name again.
                    if matches!(self.hint, Some(Pressed::Child(..) | Pressed::Beside(..))) {
                        self.hint = None;
                    }
                    redraw = true;
                }
                if redraw {
                    self.render_popup();
                }
                if list {
                    self.point_at_row(0, at);
                }
                (done, None)
            }
            WM_MOUSELEAVE => {
                open.tracking = false;
                if matches!(self.hint, Some(Pressed::Child(..) | Pressed::Beside(..))) {
                    self.hint = None;
                }
                let had_button = open.folder.as_mut().and_then(|f| f.button.take()).is_some();
                let had_bar = open.folder.as_mut().is_some_and(|f| std::mem::take(&mut f.bar_hot));
                let had_beside = open.folder.as_mut().is_some_and(|f| {
                    f.beside.iter_mut().fold(false, |any, b| any | b.hovered.take().is_some() | b.button.take().is_some() | std::mem::take(&mut b.bar_hot))
                });
                if open.hovered.take().is_some() || had_button || had_bar || had_beside {
                    self.render_popup();
                }
                (done, None)
            }
            WM_LBUTTONDOWN if open.folder.is_some() => {
                // The scroll bar: take hold of its thumb, or go a page toward the click.
                if let Some(part) = open.layout.bar_at(x as f32, y as f32) {
                    open.pressed = None;
                    let thumb_top = open.layout.thumb().map_or(0.0, |(top, _)| top);
                    if let Some(f) = open.folder.as_mut() {
                        f.pressed_button = None;
                        if part == popup::BarPart::Thumb {
                            f.bar_drag = Some(y as f32 - thumb_top);
                            f.aim = None; // held where it is: the drag moves it now
                        }
                    }
                    match part {
                        popup::BarPart::Thumb => {
                            if let Some(window) = self.popup_window {
                                unsafe {
                                    SetCapture(window);
                                }
                            }
                            self.render_popup();
                        }
                        popup::BarPart::Above => self.scroll_pages(-1),
                        popup::BarPart::Below => self.scroll_pages(1),
                    }
                    return (done, None);
                }
                // What's inside a folder is opened from here, never dragged about.
                let button = open.layout.button_at(x as f32, y as f32);
                if let Some(f) = open.folder.as_mut() {
                    f.pressed_button = button;
                }
                open.pressed = if button.is_some() { None } else { at };
                let index = open.index;
                self.note_press(at.filter(|_| button.is_none()).map(|k| Pressed::Child(index, k)));
                (done, None)
            }
            WM_LBUTTONUP if open.folder.is_some() => {
                let button = open.layout.button_at(x as f32, y as f32);
                let pressed_button = open.folder.as_mut().and_then(|f| f.pressed_button.take());
                let (index, pressed) = (open.index, open.pressed.take());
                if let Some(button) = button.filter(|&b| Some(b) == pressed_button) {
                    return (done, self.folder_button(button));
                }
                let Some(k) = pressed.filter(|&k| Some(k) == at) else { return (done, None) };
                (done, self.folder_click(index, k, false))
            }
            WM_RBUTTONUP if open.folder.is_some() => {
                let index = open.index;
                match (at, system::cursor_pos()) {
                    (Some(k), Some(pt)) => (done, Some(Action::FolderMenu(pt, index, 0, k))),
                    _ => (done, None),
                }
            }
            WM_LBUTTONDOWN => {
                log_info!("pop-up: press on {at:?}");
                open.pressed = at;
                // Hold the mouse while the button is down, so a drag out of the pop-up keeps
                // getting moves (not when locked: then a press can only be a click).
                let group = open.index;
                self.note_press(at.map(|k| Pressed::Child(group, k)));
                let locked = self.settings.locked && !system::control_down(); // Ctrl overrides Lock
                if let (Some(k), false, Some(pt), Some(window)) = (at, locked, system::cursor_pos(), self.popup_window) {
                    self.child_press = Some((group, k, pt));
                    unsafe {
                        SetCapture(window);
                    }
                }
                (done, None)
            }
            WM_LBUTTONUP => {
                let (index, pressed) = (open.index, open.pressed.take());
                let Some(k) = pressed.filter(|&k| Some(k) == at) else { return (done, None) };
                let Some(child) = self.items.get(index).and_then(|item| item.children.get(k)).map(|child| child.cfg.clone()) else {
                    return (done, None);
                };
                if child.is_separator() {
                    return (done, None);
                }
                // Opening with a double click, one click opens nothing here either.
                if self.settings.double_click && !self.second_press {
                    self.lone_click(Pressed::Child(index, k), &edit::label_of(&child), false);
                    return (done, None);
                }
                self.close_group("launched an item");
                self.launch_effect(index); // on the group's icon
                (done, Some(Action::Launch(child, index, self.generation)))
            }
            WM_RBUTTONUP => {
                let index = open.index;
                match (at, system::cursor_pos()) {
                    (Some(k), Some(pt)) => (done, Some(Action::ChildMenu(pt, index, k))),
                    _ => (done, None),
                }
            }
            _ => (None, None),
        }
    }

    /// Right-click → New group: the item becomes a group holding it, in its place.
    fn new_group(&mut self, index: usize, expect: &str) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        let shown = self.shown_as(Spot::dock(index), expect);
        let ((), change) = store.change(|doc| edit::make_group(doc, index, expect, crate::text::t(NEW_GROUP_NAME)))?;
        log_info!("made a new group with {expect}");
        let step = UndoStep { what: format!("new group with {expect}"), change, removed_id: None, put_back: None };
        self.show_change(step, tr!("New group with {name} (right-click > Properties to name it)", name = shown))
    }

    /// Right-click → Ungroup: its items go back on the dock, in its place.
    fn ungroup(&mut self, index: usize, expect: &str) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        let shown = self.shown_as(Spot::dock(index), expect);
        let (count, change) = store.change(|doc| edit::ungroup(doc, index, expect))?;
        log_info!("ungrouped {expect} ({count} items)");
        let step = UndoStep { what: format!("ungroup {expect}"), change, removed_id: None, put_back: None };
        self.show_change(step, tr!("Ungrouped {group}", group = shown))
    }

    /// Right-click → Move to group ▸: into that group, at its end.
    fn move_into_group(&mut self, index: usize, expect: &str, group: usize, group_label: &str) -> std::result::Result<(), String> {
        let end = self.items.get(group).map_or(0, |item| item.children.len());
        let done = tr!("Moved {name} to {group}", name = self.shown_as(Spot::dock(index), expect), group = self.shown_as(Spot::dock(group), group_label));
        self.move_spot(Spot::dock(index), Spot::in_group(group, end), expect, format!("Moved {expect} to {group_label}"), done)
    }

    /// From a group's pop-up: out onto the dock, just after the group.
    fn take_out(&mut self, group: usize, child: usize, expect: &str, group_label: &str) -> std::result::Result<(), String> {
        let done = tr!("Took {name} out of {group}", name = self.shown_as(Spot::in_group(group, child), expect), group = self.shown_as(Spot::dock(group), group_label));
        self.move_spot(Spot::in_group(group, child), Spot::dock(group + 1), expect, format!("Took {expect} out of {group_label}"), done)
    }

    /// From a group's pop-up: removed (into Recently removed, remembering its group).
    fn remove_child(&mut self, group: usize, child: usize, expect: &str, group_label: &str) -> std::result::Result<(), String> {
        let (store, removed) = self.editable()?;
        let done = tr!("Removed {name} from {group}", name = self.shown_as(Spot::in_group(group, child), expect), group = self.shown_as(Spot::dock(group), group_label));
        let (table, change) = store.change(|doc| edit::remove(doc, Spot::in_group(group, child), expect))?;
        let removed_id = removed.add(&table, child, Some(group_label)).inspect_err(|e| log_warn!("Recently removed: {e}")).ok();
        log_info!("removed {expect} from {group_label}");
        let step = UndoStep { what: format!("remove {expect} from {group_label}"), change, removed_id, put_back: None };
        self.show_change(step, done)
    }

    /// Hides at once, with no slide.
    fn hide_now(&mut self) {
        self.cancel_drag();
        self.hide();
        self.reveal = 0.0;
        if self.window_visible {
            self.finish_hiding();
        }
        self.last_frame = None;
    }

    /// The dock is out of sight: hide the window, stop every animation (nothing would show, and
    /// drawing would rebuild the buffer) and free the drawing buffer.
    fn finish_hiding(&mut self) {
        // Never keep the mouse while out of sight.
        self.end_press();
        self.cancel_drag();
        if self.resize.is_some() {
            self.apply_layout(); // as the settings have it
            self.sync_capture();
            if self.length_read {
                self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS); // (it had yet to settle)
            }
        }
        (self.end_hovered, self.end_grips, self.length_note) = (None, [0.0; 2], None);
        self.incoming = None;
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.window_visible = false;
        self.lowered = false; // (shown again, it's on top)
        self.tracking_mouse = false;
        if self.drop_zone_shown {
            self.set_drop_zone(false); // nothing left up there catching clicks while out of sight
        }
        for item in &mut self.items {
            item.hover_t = 0.0;
            item.bounce_start = None;
            item.pulse_start = None;
            item.shake_start = None;
            item.stop_moving();
            item.after = 0.0;
        }
        (self.wave.level, self.on_separator, self.stay.on) = (0.0, false, None);
        self.refresh_hidden();
        self.tidy_hidden();
    }

    /// Once out of sight: the drawing buffer goes (~3 MB back while hidden; rebuilt in ~2 ms on
    /// the next reveal), Direct2D lets go of what it freed, and the heaps hand back their free
    /// space (see `system::give_back_memory`).
    fn tidy_hidden(&mut self) {
        self.names = None; // drawn again in a moment when the dock comes back
        self.renderer.settle();
        system::give_back_memory();
    }

    /// Runs on a timer: slowly (10x a second) while the pointer is far from the edge, quickly
    /// while it's near, so the dock reacts on time without waking the CPU constantly.
    fn on_poll(&mut self) -> Option<Action> {
        let now = Instant::now();
        if let Some(message) = self.check_config(now) {
            return Some(Action::FileError(message));
        }
        // Windows can't say where the pointer is while the lock screen or a UAC prompt is up:
        // then it counts as far away, so the dock still goes back up.
        let pt = system::cursor_pos().unwrap_or(POINT { x: -1_000_000, y: -1_000_000 });
        // The screen's own edge (beyond a taskbar on it) and the dock's (see `layout::Place`).
        let place = self.place();
        // Safety net: the dock thinks a press or a drag is going on, but the button is up (its
        // release never reached the dock). Let go of the mouse, so nothing else is blocked.
        if (self.press.is_some() || self.child_press.is_some() || self.drag.is_some() || self.holds_end()) && !system::primary_button_down() {
            if now.duration_since(*self.button_up_since.get_or_insert(now)) >= MISSED_RELEASE_AFTER {
                log_warn!("missed a button release; letting go of the mouse");
                self.button_up_since = None;
                self.child_press = None;
                self.let_go_of_end(false);
                self.end_press();
                self.cancel_drag();
            }
        } else {
            self.button_up_since = None;
        }
        self.sync_capture();

        if self.reveal_target < 0.5 {
            // A held mouse button means a drag: a window toward Snap (never reveals the dock), or
            // files, apps or links. For those, an invisible drop zone goes out along the edge, and
            // Windows' drag and drop tells the dock when they arrive. Text drags never do.
            let at_edge = self.layout.at_reveal_edge(&place, pt.x, pt.y);
            let near = self.layout.near_edge(&place, pt.x, pt.y);
            // Buttons are only asked about near the edge, or while the zone is out (it's not free).
            let buttons = (near || self.drop_zone_shown) && system::mouse_buttons_down();
            let held = near && buttons;
            // The zone goes out once a button is held near the edge, and then stays put until every
            // button is up: no windows coming and going under a drag in progress.
            let allowed = !system::window_being_moved(); // locked too: the dock then says so
            self.set_drop_zone(allowed && (held || (self.drop_zone_shown && buttons)));
            // Windows only looks for a drop target when the pointer moves. A drag that came to rest
            // on the edge before the zone was out would never be noticed, so nudge the pointer one
            // pixel and straight back (invisible), once.
            let waited = self.zone_since.is_some_and(|since| now - since >= Duration::from_millis(100));
            if self.drop_zone_shown && at_edge && held && waited && !self.zone_nudged && self.incoming.is_none() {
                self.zone_nudged = true;
                let (along, away, _) = place.locate(pt.x, pt.y);
                let (x, y) = place.point(along, away + 1); // a pixel in from the edge
                unsafe {
                    let _ = SetCursorPos(x, y);
                    let _ = SetCursorPos(pt.x, pt.y);
                }
            }
            let at_edge = at_edge && !held;
            // (Always behind windows, sent away by a full-screen program: the pointer doesn't
            // bring it, over the windows; it comes back under them once that's gone, below.)
            let always_behind = self.stays_out() && self.settings.stay_out == StayOut::AlwaysBehind;
            // Near an edge shared with a taskbar, it hears the mouse, to tell a push past the
            // edge from a rest on the taskbar (see `wants_out`). All over the taskbar, so a push
            // counts from the moment the pointer reaches the edge: hearing costs nothing while
            // the mouse is still, only the timed looks do (see `close` below).
            let push_zone = place.shared() && self.layout.near_push_zone(&place, pt.x, pt.y);
            self.listen_for_push(near && place.shared() && !always_behind);
            self.check_pointer_kind(pt, now);
            if self.wants_out(&place, at_edge, now) && !always_behind && !self.fullscreen_in_front() {
                self.show();
            }
            // Staying out, but sent away by a full-screen program: back once it's gone.
            if self.stays_out() && self.reveal_target < 0.5 && self.come_back_looked.is_none_or(|at| now - at >= COME_BACK_EVERY) {
                self.come_back_looked = Some(now);
                if !self.fullscreen_in_front() {
                    self.apply_staying_out();
                }
            }
            // Quick checks near the edge, and while any button is held (a drag may be on its way
            // up). On an edge shared with a taskbar, quick only close to the screen's edge: on the
            // rest of the taskbar people rest the pointer on its buttons, and every 50 ms is soon
            // enough to see it set off for the edge.
            let close = near && (!place.shared() || push_zone);
            let quick = close || self.drop_zone_shown || system::mouse_buttons_down();
            self.set_poll(if quick { 16 } else if near { 50 } else { 100 });
        } else {
            // The dock (on top of the zone) takes drops now; the zone goes once the drag is over.
            if self.drop_zone_shown && !system::mouse_buttons_down() {
                self.set_drop_zone(false);
            }
            let busy = self.in_use();
            // (Staying out and resting, it looks for a full-screen program once a second, not at
            // every check: it's out for hours.)
            let resting = self.stays_out() && self.resting;
            let look = !resting || self.come_back_looked.is_none_or(|at| now - at >= COME_BACK_EVERY);
            if look && resting {
                self.come_back_looked = Some(now);
            }
            if self.stays_out() && self.settings.stay_out == StayOut::AlwaysBehind {
                // Always behind windows, a full-screen program covers it where it is: it stays,
                // under it, rather than going and coming back. Only if it's over the windows
                // just then (the shortcut, a change being shown) does it go back under them.
                if !self.lowered && !busy && self.fullscreen_in_front() {
                    self.linger_until = None;
                    self.rest();
                }
            } else if !busy && look && self.fullscreen_in_front() {
                self.hide();
                return None;
            }
            // Resting under the windows, and Show desktop has put the desktop over them all: up
            // onto the desktop, where it's wanted. (Usually heard at once: see `WM_APP_DESKTOP_NEWS`.)
            if self.onto_desktop() {
                self.desktop_watch_until = None;
            }
            // (Under other windows, the pointer is over the dock only where the dock shows.)
            let over = self.layout.pointer_over(&place, pt.x, pt.y) && (!self.lowered || self.hwnd.is_some_and(|hwnd| system::window_under(pt, hwnd)));
            // Staying out behind windows: resting the pointer at the edge brings it over them
            // (as coming out does; never for a window dragged up there). Always behind them, the
            // pointer never does.
            let comes_up = self.lowered && self.settings.stay_out.comes_up_at_edge();
            let push_zone = place.shared() && self.layout.near_push_zone(&place, pt.x, pt.y);
            if comes_up {
                self.listen_for_push(place.shared() && self.layout.near_edge(&place, pt.x, pt.y));
                self.check_pointer_kind(pt, now);
                let at_edge = self.layout.at_reveal_edge(&place, pt.x, pt.y) && !system::window_being_moved();
                if self.wants_out(&place, at_edge, now) {
                    self.raise("the pointer at the edge");
                }
            } else {
                self.listen_for_push(false);
            }
            // An open group never has the keyboard focus, so the dock looks: Esc, a click
            // anywhere else, or the pointer away from the dock and the pop-up for a moment.
            if self.group.is_some() && !self.menu_open && self.drag.is_none() && self.child_press.is_none() && !self.bar_dragged() && self.beside_bar_dragged().is_none() {
                let on_popup = self.group.as_ref().is_some_and(|open| open.layout.covers(pt.x, pt.y)) || self.beside_at(pt.x, pt.y).is_some();
                let kept = self.popup_kept_at.is_some_and(|at| at.x == pt.x && at.y == pt.y);
                if !kept {
                    self.popup_kept_at = None;
                }
                let inside = over || on_popup || kept;
                let seen = popup::Seen { inside, button_outside: !inside && system::mouse_buttons_down(), escape: system::escape_pressed() };
                if let Some(why) = self.group.as_mut().and_then(|open| open.closer.update(seen, now)) {
                    self.close_group(&format!("{why:?}"));
                }
            }
            // During a drag, things that happen with the pointer still: a group held off the dock
            // gets its remove mark, a group held over springs open.
            if self.drag.is_some() {
                self.update_drag();
            }
            if self.holds_end() {
                self.pull_end(); // (Esc, with the pointer still)
            }
            if over {
                self.linger_until = None; // from now on it goes when the pointer does
            }
            let lingering = self.linger_until.is_some_and(|until| now < until);
            if lingering && !busy && system::escape_pressed() {
                self.linger_until = None;
                if self.stays_out() {
                    self.rest();
                } else {
                    self.hide();
                }
                return None;
            }
            let away = !(over || lingering || busy);
            let left = self.leave.update(away, now, Duration::from_millis(self.settings.hide_delay_ms));
            if self.stays_out() {
                // In use again, or resting once the pointer has been away a moment.
                if !away && self.resting {
                    self.resting = false;
                    self.stop_timer(TIMER_REST_TIDY);
                } else if left && !self.resting {
                    self.rest();
                }
            } else if left {
                self.hide();
            }
            // During a drag, and while out for the shortcut, Esc counts: looked for often enough
            // to see a quick tap while it's down (Windows' "was pressed" note isn't reliable).
            // Resting while staying out, it's as quiet as when hidden (quick near the edge,
            // behind windows, so resting the pointer there is seen on time; always behind, the
            // edge brings nothing, so not there either).
            // (On an edge shared with a taskbar, quick only close to the screen's edge, as when
            // hidden.)
            let near = self.layout.near_edge(&place, pt.x, pt.y);
            let close = near && (!place.shared() || push_zone);
            self.set_poll(if self.drag.is_some() || self.holds_end() || lingering {
                16
            } else if self.group.is_some() {
                25
            } else if self.stays_out() && self.resting {
                let watching = self.desktop_watch_until.is_some_and(|until| now < until);
                if (comes_up && close) || watching {
                    16
                } else if comes_up && near {
                    50
                } else {
                    100
                }
            } else {
                50
            });
        }
        None
    }

    /// The pointer asks for the dock at the edge: it rested there for the popup delay or, on an
    /// edge shared with a taskbar, the mouse pushed on into the edge. Resting there is how the
    /// taskbar's buttons are used (and their windows' previews seen), so on that edge it takes a
    /// push, from a pointer that can push (see `pointer_pushes`).
    fn wants_out(&mut self, place: &layout::Place, at_edge: bool, now: Instant) -> bool {
        if place.shared() && self.listening && self.pointer_pushes {
            self.edge.reset();
            if !at_edge {
                self.push.reset();
            }
            at_edge && self.push.done(now)
        } else {
            self.push.reset();
            self.edge.update(at_edge, now, Duration::from_millis(self.settings.popup_delay_ms))
        }
    }

    /// Hears the mouse's own movement while the pointer is near an edge shared with a taskbar,
    /// and nowhere else (Windows' raw input: it only reads the movement, holding up, changing or
    /// taking nothing from other programs). Should Windows refuse, resting at the edge brings
    /// the dock out there as on any edge.
    fn listen_for_push(&mut self, on: bool) {
        if on == self.listening || (on && self.listen_failed) {
            return;
        }
        let Some(hwnd) = self.hwnd else { return };
        let device = RAWINPUTDEVICE {
            usUsagePage: 0x01, // generic desktop controls
            usUsage: 0x02,     // a mouse (touchpads included)
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { hwnd } else { HWND::default() },
        };
        if let Err(e) = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) } {
            if !on {
                // Still hearing it (Windows sends every move of the mouse while it does): tried
                // again at the next look, said once.
                if !self.stop_listening_failed {
                    log_warn!("couldn't stop hearing the mouse's movement: {e}; trying again");
                    self.stop_listening_failed = true;
                }
                return;
            }
            log_warn!("couldn't hear the mouse's movement: {e}; resting at the edge brings the dock out");
            self.listen_failed = true;
        }
        self.stop_listening_failed = false;
        self.listening = on && !self.listen_failed;
        self.push.reset();
        self.pointer_was = None;
        self.pointer_moved_at = None;
    }

    /// The mouse moved (raw input, while listening). Into the edge with the pointer on it, it's
    /// pushing; away from it, or with a button pressed, it isn't. A pointer that gives places,
    /// not movement, can't push.
    fn on_raw_input(&mut self, lparam: LPARAM) {
        if !self.listening {
            return;
        }
        let mut input = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let read = unsafe {
            GetRawInputData(HRAWINPUT(lparam.0 as _), RID_INPUT, Some(&mut input as *mut RAWINPUT as *mut _), &mut size, size_of::<RAWINPUTHEADER>() as u32)
        };
        if read == 0 || read == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
            return;
        }
        let mouse = unsafe { input.data.mouse };
        let pressed = unsafe { mouse.Anonymous.Anonymous.usButtonFlags } & RAW_BUTTONS_DOWN != 0;
        if mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 {
            self.set_pointer_pushes(false);
            self.push.reset();
            return;
        }
        let (dx, dy) = (mouse.lLastX, mouse.lLastY);
        if dx == 0 && dy == 0 {
            if pressed {
                self.push.reset(); // a click on the taskbar
            }
            return;
        }
        let now = Instant::now();
        self.mouse_moved_at = Some(now);
        self.set_pointer_pushes(true);
        let place = self.place();
        let at_edge = system::cursor_pos().is_some_and(|pt| self.layout.at_reveal_edge(&place, pt.x, pt.y));
        let into = place.into_edge(dx, dy);
        if pressed || !at_edge || into < 0 {
            self.push.reset();
        } else if into > 0 {
            self.push.moved(now);
        }
    }

    /// While listening: a pointer that moves without the mouse saying so (a pen, touch, remote
    /// desktop, a program moving it) can't push. Decided a moment after the move, so that the
    /// mouse's own word, which can come just after it, is in by then.
    fn check_pointer_kind(&mut self, pt: POINT, now: Instant) {
        if !self.listening {
            return;
        }
        if self.pointer_was.is_some_and(|was| (was.x, was.y) != (pt.x, pt.y)) && self.pointer_moved_at.is_none() {
            self.pointer_moved_at = Some(now);
        }
        self.pointer_was = Some(pt);
        let Some(moved) = self.pointer_moved_at.filter(|&moved| now.saturating_duration_since(moved) >= POINTER_KIND_AFTER) else { return };
        self.pointer_moved_at = None;
        if !self.mouse_moved_at.is_some_and(|heard| heard + POINTER_KIND_AFTER >= moved) {
            self.set_pointer_pushes(false);
        }
    }

    fn set_pointer_pushes(&mut self, pushes: bool) {
        if pushes != self.pointer_pushes {
            self.pointer_pushes = pushes;
            if pushes {
                log_info!("a mouse at the edge: pushing past the edge brings the dock out where the taskbar is");
            } else {
                log_info!("a pointer that can't push past the edge (a pen, touch or remote desktop): resting there brings the dock out");
            }
        }
    }

    fn set_poll(&mut self, ms: u32) {
        if self.poll_ms == ms || self.presence.away() {
            return; // while away, polling stays off until `apply_presence` turns it back on
        }
        self.poll_ms = ms;
        if let Some(hwnd) = self.hwnd {
            let tolerance = if ms >= 100 { 50 } else { 0 };
            unsafe {
                SetCoalescableTimer(Some(hwnd), TIMER_POLL, ms, None, tolerance);
            }
        }
    }

    // ---- Input ---------------------------------------------------------------------------

    fn on_mouse_move(&mut self, x: f32, y: f32) {
        if !self.tracking_mouse {
            if let Some(hwnd) = self.hwnd {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
            }
            self.tracking_mouse = true;
        }
        if self.reveal_target == 0.0 && self.reveal > 0.0 {
            self.show(); // pointer came back while the dock was sliding away
        }
        self.leave.reset();
        // On an end that can be dragged: that, and nothing else under the pointer.
        self.end_hovered = self.end_under(x, y);
        let hovered = self.layout.hit_test(x, y).filter(|_| self.end_hovered.is_none());
        if hovered != self.hovered {
            if let Some(index) = hovered {
                self.request_zoom(index);
            }
            // Off the item that said how to open it: its name, when it's pointed at again.
            if matches!(self.hint, Some(Pressed::Item(_))) {
                self.hint = None;
            }
        }
        self.hovered = hovered;
        self.pointer_along = x;
        self.on_separator = hovered.is_none() && self.end_hovered.is_none() && self.layout.separator_at(x, y).is_some();
        // Scrolling: the arrow under the pointer lights up.
        let arrow = self.layout.arrow_at(x, y).filter(|_| self.end_hovered.is_none());
        if arrow != self.arrow_hovered {
            self.arrow_hovered = arrow;
            if self.window_visible {
                self.render();
            }
        }
    }

    // ---- Dragging an end of the dock --------------------------------------------------------------

    /// The end of the dock at a point (along, away), where dragging it would change its length: not
    /// with that turned off (Dock settings > Screen), nor while the icons are locked, nor with too
    /// few icons for another length.
    fn end_under(&self, x: f32, y: f32) -> Option<layout::End> {
        let end = self.layout.end_at(x, y)?;
        (self.reveal_target == 1.0 && self.can_resize()).then_some(end)
    }

    fn can_resize(&self) -> bool {
        self.settings.drag_to_resize && !self.settings.locked && self.editable().is_ok() && self.with_plan(|plan| plan.rests().len() > 1)
    }

    fn holds_end(&self) -> bool {
        self.resize.as_ref().is_some_and(|resize| resize.held)
    }

    /// The pointer is on an end that can be dragged, or dragging one: the pointer says so.
    fn points_at_end(&self) -> bool {
        if self.holds_end() {
            return true;
        }
        if self.press.is_some() || self.drag.is_some() || self.incoming.is_some() {
            return false;
        }
        system::cursor_pos().is_some_and(|pt| {
            let (along, away) = self.from_screen(pt.x, pt.y);
            self.end_under(along, away).is_some()
        })
    }

    /// The pointer as Windows shows it on a window's edge: ↔, or ↕ on a side.
    fn set_end_cursor(&self) {
        let shape = if self.settings.edge.is_side() { IDC_SIZENS } else { IDC_SIZEWE };
        unsafe {
            if let Ok(cursor) = LoadCursorW(None, shape) {
                SetCursor(Some(cursor));
            }
        }
    }

    /// Where a point on the screen is along the dock's edge.
    fn along_edge(&self, pt: POINT) -> f32 {
        if self.settings.edge.is_side() { pt.y as f32 } else { pt.x as f32 }
    }

    /// The button went down on an end of the dock.
    fn take_end(&mut self, end: layout::End) {
        let (Some(pt), Some(hwnd)) = (system::cursor_pos(), self.hwnd) else { return };
        let (along, offset, still, scale) = (self.along_edge(pt), self.scroll_target, self.reduced_motion, self.layout.geo.scale);
        let Some(pull) = self.with_plan(|plan| Resize::new(plan, end, along, plan.at_rest(), offset, still, scale)) else { return };
        self.close_group("an end of the dock taken hold of");
        self.note_press(None);
        (self.hovered, self.pressed) = (None, None);
        (self.arrow_hovered, self.arrow_pressed) = (None, None);
        self.end_hovered = Some(end);
        self.length_note = None;
        self.stop_timer(TIMER_LENGTH_SHOWN);
        self.resize = Some(Resizing { pull, held: true, at: along, changed: false });
        // Holds on to the mouse while the button is down, as a drag of an icon does.
        unsafe {
            SetCapture(hwnd);
        }
        self.set_end_cursor();
        system::forget_escape(); // only an Esc from now on puts it back
        self.set_poll(16);
        self.render();
    }

    /// The end follows the pointer (drawn in the next frame).
    fn pull_end(&mut self) {
        if system::escape_pressed() {
            self.let_go_of_end(false);
            return;
        }
        let Some(along) = system::cursor_pos().map(|pt| self.along_edge(pt)) else { return };
        let Some(resize) = self.resize.as_mut().filter(|resize| resize.held && resize.at != along) else { return };
        resize.at = along;
        let another = resize.pull.pull(along, Instant::now());
        let (Some(rest), end) = (resize.pull.picked(), resize.pull.end) else { return };
        resize.changed = true;
        // (Both are where the layout before put them.)
        self.scroll_since = None;
        self.strip = None;
        if another {
            let text = match rest.icons {
                0 if rest.arrows => tr!("As many as fit").to_string(),
                0 => tr!("All icons").to_string(),
                icons => tr!("{count} at a time", count = icons),
            };
            self.length_note = Some(LengthNote { text: text.encode_utf16().collect(), end, leaving: false, shown: 1.0 });
        }
    }

    /// The end is let go of: the dock settles on the nearest whole number of icons, and that's
    /// saved in the background (`receive_length_saves` hears what came of it). `keep` false (Esc, a right-click, or Windows taking the mouse away): back as it was.
    fn let_go_of_end(&mut self, keep: bool) -> Option<Action> {
        let keep = keep && !system::escape_pressed();
        let resize = self.resize.as_mut().filter(|resize| resize.held)?;
        resize.held = false;
        let Some(rest) = resize.pull.picked() else {
            self.resize = None; // pressed, never moved
            return None;
        };
        let mut chosen = (keep && resize.pull.changed()).then_some(rest);
        let mut failed = None;
        if let Some(rest) = chosen {
            match self.save_length(rest.icons) {
                Ok(()) => self.settings.icons_at_a_time = rest.icons,
                Err(e) => (chosen, failed) = (None, Some(Action::Error(e))),
            }
        } else {
            log_info!("an end of the dock let go of: as long as it was");
        }
        let offset = self.resize.as_ref()?.pull.settled_offset(chosen);
        let (pose, offset) = self.with_plan(|plan| {
            let pose = plan.at_rest();
            (pose, plan.lay_out(pose, None).nearest(offset))
        });
        let now = Instant::now();
        if let Some(resize) = &mut self.resize {
            resize.pull.settle(pose, offset, now);
            resize.changed = true;
        }
        if keep && failed.is_none() {
            // Out a moment longer, so what it settled on can be read (its end may have settled away
            // from under the pointer).
            let until = now + Duration::from_millis(u64::from(LENGTH_SHOWN_MS) + LENGTH_FADE);
            self.linger_until = Some(self.linger_until.map_or(until, |was| was.max(until)));
            self.start_timer(TIMER_LENGTH_SHOWN, LENGTH_SHOWN_MS);
        } else if let Some(note) = &mut self.length_note {
            note.leaving = true;
        }
        failed
    }

    /// Saves the length an end was dragged to, without waiting for it.
    fn save_length(&mut self, icons: u32) -> std::result::Result<(), String> {
        let (store, _) = self.editable()?;
        self.tickets += 1;
        let ticket = self.tickets;
        let (before, mut ours) = self.length_save.take().map_or((self.settings.icons_at_a_time, Vec::new()), |save| (save.before, save.ours));
        let known: Vec<u32> = ours.iter().copied().chain([before]).collect();
        ours.push(icons);
        self.length_save = Some(LengthSave { ticket, before, ours });
        let (chosen, done, hwnd) = (SystemTime::now(), self.length_saved.clone(), self.hwnd.map(|hwnd| hwnd.0 as isize));
        self.saves.add(move || {
            let saved = LengthSave::save(&store, icons, chosen, &known);
            if let Ok(mut done) = done.lock() {
                done.push((ticket, saved));
            }
            if let Some(hwnd) = hwnd {
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as *mut std::ffi::c_void)), WM_APP_LENGTH_SAVED, WPARAM(0), LPARAM(0));
                }
            }
        });
        log_info!("an end of the dock dragged: {}", if icons == 0 { "as many icons as fit".to_string() } else { format!("{icons} icons at a time") });
        Ok(())
    }

    /// The dock is ending: a change just made is saved first.
    fn finish_saves(&mut self) {
        if !self.saves.finish(LAST_SAVE_WAIT) {
            log_warn!("ending before the last change was saved");
        }
    }

    /// A length was saved, or couldn't be. Only the last one chosen decides: if it's in dock.toml
    /// that's read back like any other change; if not, the dock goes back to the length it has
    /// there, and says why.
    fn receive_length_saves(&mut self) -> Option<Action> {
        let done = self.length_saved.lock().map(|mut done| std::mem::take(&mut *done)).unwrap_or_default();
        for (ticket, saved) in done {
            let Some(save) = &mut self.length_save else { break };
            if ticket != save.ticket {
                match saved {
                    LengthSaved::Saved(icons) => save.before = icons,
                    LengthSaved::Newer => {}
                    LengthSaved::Failed(why) => log_info!("a length wasn't saved, but another was chosen since ({why})"),
                }
                continue;
            }
            let before = save.before;
            self.length_save = None;
            match saved {
                LengthSaved::Saved(_) | LengthSaved::Newer => {
                    self.length_read = true;
                    return self.read_length_back().map(Action::FileError);
                }
                LengthSaved::Failed(why) => {
                    log_warn!("the dock's new length wasn't saved: {why}");
                    self.take_length_back(before);
                    return Some(Action::Error(why));
                }
            }
        }
        None
    }

    /// Reads dock.toml after a new length went in, once the dock has settled (`finish_resize`) and
    /// nothing on it is in use: reading it back would end a drag or close a pop-up.
    fn read_length_back(&mut self) -> Option<String> {
        if self.resize.is_some() {
            return None;
        }
        if self.in_use() {
            self.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS);
            return None;
        }
        self.reload_keeping_undo().err()
    }

    /// The menu, a pop-up, or a press or drag of anything is on.
    fn in_use(&self) -> bool {
        self.menu_open || self.drag.is_some() || self.press.is_some() || self.child_press.is_some() || self.incoming.is_some() || self.group.is_some() || self.resize.is_some()
    }

    /// The length chosen couldn't be saved: back to `icons` at a time, gliding if it's in sight.
    fn take_length_back(&mut self, icons: u32) {
        let from = self.with_plan(|plan| plan.at_rest());
        self.settings.icons_at_a_time = icons;
        if let Some(note) = &mut self.length_note {
            note.leaving = true;
        }
        if self.holds_end() {
            return; // held again: it settles from there, by the settings as they are now
        }
        if !self.window_visible {
            self.apply_layout();
            self.settle_if_hidden();
            return;
        }
        let (offset, still, scale) = (self.scroll_target, self.reduced_motion, self.layout.geo.scale);
        if self.resize.is_none() {
            let pull = self.with_plan(|plan| Resize::new(plan, layout::End::Far, 0.0, from, offset, still, scale));
            self.resize = pull.map(|pull| Resizing { pull, held: false, at: 0.0, changed: true });
        }
        let (pose, offset) = self.with_plan(|plan| {
            let pose = plan.at_rest();
            (pose, plan.lay_out(pose, None).nearest(offset))
        });
        match &mut self.resize {
            Some(resize) => {
                resize.pull.settle(pose, offset, Instant::now());
                resize.changed = true;
            }
            None => self.apply_layout(),
        }
        self.render();
    }

    /// An end dragged, or settling: the dock as long as it is now. Whether it was drawn anew.
    fn step_resize(&mut self, now: Instant) -> bool {
        let Some(resize) = self.resize.as_mut().filter(|resize| resize.changed || resize.pull.moving()) else { return false };
        resize.changed = false;
        let (pose, offset) = resize.pull.step(now);
        let settled = !resize.held && !resize.pull.moving();
        let (from, to) = self.span();
        let mut layout = self.with_plan(|plan| plan.lay_out(pose, Some(to - from)));
        layout.set_offset(offset);
        if (layout.geo.icon, layout.geo.gap) != (self.layout.geo.icon, self.layout.geo.gap) {
            self.names = None; // (their picture is made for one size)
        }
        self.layout = layout;
        self.place_window(self.layout.window_x(from, to));
        (self.scroll_target, self.scroll_shown, self.scroll_since) = (offset, offset, None);
        self.arrow_glows = [None, None]; // (none is lit meanwhile; made again with the layout)
        self.make_chevrons();
        if settled {
            self.start_timer(TIMER_LENGTH_SETTLED, 1);
        }
        true
    }

    /// The dock has settled at its new length: laid out as at rest and, if that's saved by now,
    /// read back like any other change.
    fn finish_resize(&mut self) -> Option<Action> {
        if self.holds_end() {
            return None;
        }
        self.resize.take()?;
        self.apply_layout();
        let read = if self.length_read { self.reload_keeping_undo() } else { Ok(()) };
        self.end_hovered = None;
        self.rehover();
        if self.window_visible {
            self.render();
        }
        read.err().map(Action::FileError)
    }

    /// Whether the line on each end is going up (the end under the pointer; both, once one is
    /// dragged) or down.
    fn end_grip_goal(&self) -> [f32; 2] {
        let held = self.holds_end();
        [layout::End::Near, layout::End::Far].map(|end| if held || (self.end_hovered == Some(end) && self.reveal_target == 1.0) { 1.0 } else { 0.0 })
    }

    /// The arrow under the pointer (a mouse message's position), if the dock scrolls.
    fn arrow_under(&self, lparam: LPARAM) -> Option<layout::Arrow> {
        let (x, y) = point_from_lparam(lparam);
        let (along, away) = self.layout.geo.frame().from_window(x as f32, y as f32);
        self.layout.arrow_at(along, away)
    }

    /// Scrolling: sends the icons `target` along (kept within what there is); they glide there.
    /// An open group's pop-up closes (its icon moves away from under it), except during a drag:
    /// an item dragged out of it is still held by it.
    fn scroll_to(&mut self, target: f32, why: &str) {
        let target = target.clamp(0.0, self.layout.max_offset());
        if (target - self.scroll_target).abs() < 0.5 {
            return;
        }
        if self.drag.is_none() {
            self.close_group("the dock scrolled");
        }
        log_info!("scrolled to {target:.0} of {:.0} ({why})", self.layout.max_offset());
        self.scroll_target = target;
        self.scroll_from = self.scroll_shown;
        if self.reduced_motion || !self.window_visible {
            self.scroll_shown = target;
            self.scroll_since = None;
            self.layout.set_offset(target);
            if self.window_visible {
                self.render();
            }
        } else {
            self.scroll_since = Some(Instant::now());
        }
    }

    /// An arrow clicked (a page) or the mouse wheel (one icon), from where the icons are going.
    fn scroll_by(&mut self, arrow: layout::Arrow, page: bool, why: &str) {
        let from = self.scroll_target;
        let target = if page { self.layout.page(arrow, from) } else { self.layout.step(arrow, from) };
        self.scroll_to(target, why);
    }

    /// The pointer stays put while icons move under it: the one under it now is the one
    /// pointed at.
    fn rehover(&mut self) {
        if !self.tracking_mouse || self.drag.is_some() {
            return;
        }
        let Some(pt) = system::cursor_pos() else { return };
        let (left, top) = self.origin();
        let (along, away) = self.layout.geo.frame().from_window((pt.x - left) as f32, (pt.y - top) as f32);
        let hovered = self.layout.hit_test(along, away);
        self.pointer_along = along;
        if hovered != self.hovered {
            if let Some(index) = hovered {
                self.request_zoom(index);
            }
            self.hovered = hovered;
        }
    }

    /// A drag (an icon, or files from Explorer) held on an arrow moves the icons along one at a
    /// time, so what's dragged can go anywhere on the dock. Passing over an arrow moves nothing.
    fn drag_scroll(&mut self, along: f32, away: f32) {
        let Some(arrow) = self.layout.arrow_at(along, away) else {
            self.drag_scrolled = None;
            return;
        };
        let now = Instant::now();
        match self.drag_scrolled {
            Some((held, since)) if held == arrow && now.duration_since(since) < DRAG_SCROLL_EVERY => {}
            Some((held, _)) if held == arrow => {
                self.drag_scrolled = Some((arrow, now));
                self.scroll_by(arrow, false, "a drag held on an arrow");
            }
            _ => self.drag_scrolled = Some((arrow, now)),
        }
    }

    /// The launch effect on a clicked icon: a bounce, a glow pulse or a movement (none with Windows'
    /// "Animation effects" off).
    fn launch_effect(&mut self, index: usize) {
        let Some(item) = self.items.get_mut(index).filter(|_| !self.reduced_motion) else { return };
        match self.settings.launch_effect {
            LaunchEffect::Bounce => item.bounce_start = Some(Instant::now()),
            LaunchEffect::Glow => item.pulse_start = Some(Instant::now()),
            effect => {
                if let Some(what) = effect.movement() {
                    item.start_moving(what, true, Instant::now());
                }
            }
        }
    }

    /// A press of the left button on an item (on the dock or in a group's pop-up) or on nothing.
    /// Opening with a double click: whether it's the second press on that item. Any press puts
    /// off the "Double-click to open" an earlier click was waiting to show.
    fn note_press(&mut self, on: Option<Pressed>) {
        self.stop_timer(TIMER_LONE_CLICK);
        self.lone_click = None;
        self.second_press = false;
        self.clear_hint();
        if !self.settings.double_click {
            return;
        }
        match (on, system::cursor_pos()) {
            (Some(on), Some(pt)) => self.second_press = self.double.press(on, (pt.x, pt.y), Instant::now(), system::double_click(self.dpi)),
            _ => self.double.reset(),
        }
    }

    /// Opening with a double click, one click on an item opened nothing. Unless the item has just
    /// opened (the rest of a triple click), it says how to open it, in place of its name, once
    /// Windows' double-click time has passed with no second press (`show_hint`).
    fn lone_click(&mut self, on: Pressed, label: &str, just_opened: bool) {
        if just_opened {
            log_info!("click on {label} ignored: it has just opened");
            return;
        }
        log_info!("one click on {label}: it opens with a double click");
        self.lone_click = Some(on);
        let wait = system::double_click(self.dpi).time;
        self.start_timer(TIMER_LONE_CLICK, u32::try_from(wait.as_millis()).unwrap_or(u32::MAX));
    }

    /// The double-click time after one click has passed: if the pointer is still on that item, and
    /// nothing else is going on, it reads "Double-click to open" instead of its name until the
    /// pointer leaves it or the next press. (Where its name goes, so it's beside what was clicked
    /// and never under an open group's pop-up.)
    fn show_hint(&mut self) {
        let Some(on) = self.lone_click.take() else { return };
        let pointer_on = match on {
            Pressed::Item(index) => self.window_visible && self.hovered == Some(index),
            Pressed::Child(group, k) => self.group.as_ref().is_some_and(|open| open.index == group && open.hovered == Some(k)),
            Pressed::Beside(level, k) => self.group.as_ref().and_then(|open| open.folder.as_ref()).and_then(|f| f.beside.get(level.wrapping_sub(1))).is_some_and(|b| b.hovered == Some(k)),
        };
        if !self.settings.double_click || !pointer_on || self.press.is_some() || self.drag.is_some() {
            return;
        }
        log_info!("the clicked item says how to open it");
        self.hint = Some(on);
        match on {
            Pressed::Item(_) => self.render(),
            Pressed::Child(..) | Pressed::Beside(..) => {
                self.render_popup();
            }
        }
    }

    /// The item that said "Double-click to open" shows its name again.
    fn clear_hint(&mut self) {
        match self.hint.take() {
            Some(Pressed::Item(_)) if self.window_visible => self.render(),
            Some(Pressed::Child(..) | Pressed::Beside(..)) if self.group.is_some() => {
                self.render_popup();
            }
            _ => {}
        }
    }

    /// The end of the dock under the pointer (a mouse message's position), if it can be dragged.
    fn end_at_mouse(&self, lparam: LPARAM) -> Option<layout::End> {
        let (x, y) = point_from_lparam(lparam);
        let (along, away) = self.layout.geo.frame().from_window(x as f32, y as f32);
        self.end_under(along, away)
    }

    /// The separator under the pointer (a mouse message's position), if any.
    fn separator_at(&self, lparam: LPARAM) -> Option<usize> {
        let (x, y) = point_from_lparam(lparam);
        let (along, away) = self.layout.geo.frame().from_window(x as f32, y as f32);
        self.layout.separator_at(along, away)
    }

    /// A click on the undo strip (anywhere on it: it's small, and it only does one thing).
    fn strip_hit(&self, lparam: LPARAM) -> bool {
        let Some(strip) = self.strip.as_ref().filter(|strip| strip.undo_rect.is_some()) else { return false };
        let (x, y) = point_from_lparam(lparam);
        let (shift_x, shift_y) = self.layout.geo.frame().shift(self.content_offset());
        let (x, y) = (x as f32 - shift_x, y as f32 - shift_y);
        x >= strip.rect.left && x < strip.rect.right && y >= strip.rect.top && y < strip.rect.bottom
    }
    fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> (Option<LRESULT>, Option<Action>) {
        let done = Some(LRESULT(0));
        if msg == self.taskbar_created && msg != 0 {
            log_info!("Explorer restarted");
            // A new taskbar has no tray icons: the dock's goes in again.
            self.tray = None;
            self.apply_tray();
            // News of the Recycle Bin came from the Explorer that's gone: asked for again.
            self.bin_news = None;
            self.watch_bin();
            self.schedule_recheck();
            return (done, None);
        }
        match msg {
            WM_MOUSEMOVE => {
                if self.holds_end() {
                    self.pull_end();
                } else if self.drag.is_some() {
                    self.update_drag();
                } else if self.drag_should_start() {
                    self.start_drag();
                } else if self.locked_press.is_some_and(|start| self.moved_past_drag_distance(start)) {
                    self.locked_press = None; // an icon can't be dragged while locked: say so
                    self.show_notice(crate::text::t(LOCKED_ICON_NOTICE));
                } else {
                    let (x, y) = point_from_lparam(lparam);
                    let (along, away) = self.layout.geo.frame().from_window(x as f32, y as f32);
                    self.on_mouse_move(along, away);
                }
                (done, None)
            }
            WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT && self.points_at_end() => {
                self.set_end_cursor();
                (Some(LRESULT(1)), None)
            }
            WM_MOUSELEAVE => {
                self.tracking_mouse = false;
                self.hovered = None;
                self.on_separator = false;
                self.end_hovered = None;
                if matches!(self.hint, Some(Pressed::Item(_))) {
                    self.hint = None;
                }
                if self.arrow_hovered.take().is_some() && self.window_visible {
                    self.render();
                }
                (done, None)
            }
            // An end of the dock: dragged, it makes the dock longer or shorter. (Not again while it
            // settles, a fifth of a second.)
            WM_LBUTTONDOWN if self.resize.is_some() => (done, None),
            WM_LBUTTONDOWN if self.end_at_mouse(lparam).is_some() => {
                if let Some(end) = self.end_at_mouse(lparam) {
                    self.take_end(end);
                }
                (done, None)
            }
            WM_LBUTTONUP if self.holds_end() => {
                self.pull_end(); // to where it was let go of
                (done, self.let_go_of_end(true))
            }
            WM_RBUTTONUP if self.holds_end() => (done, self.let_go_of_end(false)),
            // Scrolling: an arrow takes the press (it scrolls when let go on, below); nothing
            // under it is picked up.
            WM_LBUTTONDOWN if self.arrow_under(lparam).is_some() => {
                self.arrow_pressed = self.arrow_under(lparam);
                self.pressed = None;
                self.note_press(None);
                (done, None)
            }
            WM_LBUTTONUP if self.arrow_pressed.is_some() && self.drag.is_none() => {
                if let Some(arrow) = self.arrow_pressed.take().filter(|&arrow| Some(arrow) == self.arrow_under(lparam)) {
                    self.scroll_by(arrow, true, "an arrow clicked");
                }
                (done, None)
            }
            // The mouse wheel (turned toward you, or tilted right: on along the dock), a notch an icon.
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL if self.resize.is_some() => (done, None),
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL if self.layout.scroll.is_some() => {
                let delta = (wparam.0 >> 16) as u16 as i16 as i32;
                self.wheel_rest += if msg == WM_MOUSEWHEEL { -delta } else { delta };
                let mut target = self.scroll_target;
                while self.wheel_rest.abs() >= WHEEL_NOTCH {
                    let arrow = if self.wheel_rest > 0 { layout::Arrow::Forward } else { layout::Arrow::Back };
                    self.wheel_rest -= WHEEL_NOTCH * self.wheel_rest.signum();
                    target = self.layout.step(arrow, target);
                }
                self.scroll_to(target, "the mouse wheel");
                (done, None)
            }
            WM_LBUTTONDOWN => {
                if self.group.is_some() || self.hovered.is_none() {
                    let (x, y) = point_from_lparam(lparam);
                    log_info!("dock: press at {x},{y} (window) on {:?}; group open: {}", self.hovered, self.group.is_some());
                }
                self.pressed = self.hovered;
                self.arrow_pressed = None; // (one pressed and let go off the dock never scrolls later)
                self.note_press(self.hovered.map(Pressed::Item));
                // An icon, or a separator (picked up and moved like one; never clicked).
                let grabbed = self.hovered.or_else(|| self.separator_at(lparam));
                // Hold on to the mouse while the button is down, so a drag keeps getting moves
                // outside the dock too. Not when locked: then a press can only be a click.
                if self.settings.locked && !system::control_down() {
                    self.locked_press = grabbed.and(system::cursor_pos());
                } else if let (Some(index), Some(pt), Some(hwnd)) = (grabbed, system::cursor_pos(), self.hwnd) {
                    self.press = Some((index, pt));
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
                (done, None)
            }
            WM_LBUTTONUP if self.drag.is_some() => (done, self.finish_drag()),
            WM_LBUTTONUP if self.strip_hit(lparam) => {
                self.end_press();
                self.pressed = None;
                (done, self.undo().err().map(Action::Error))
            }
            WM_LBUTTONUP => {
                self.locked_press = None;
                self.end_press();
                match (self.pressed.take(), self.hovered) {
                    (Some(pressed), Some(hovered)) if pressed == hovered => {
                        let now = Instant::now();
                        // Opening with a double click, one click opens nothing (a group still
                        // opens with one), though it closes an open group as any click does.
                        let folder = self.folder_of(pressed);
                        if self.settings.double_click && self.items[pressed].cfg.kind != Kind::Group && folder.is_none() && !self.second_press {
                            self.close_group("another item clicked");
                            self.lone_click(Pressed::Item(pressed), &edit::label_of(&self.items[pressed].cfg), self.clicks.holds(pressed, now));
                            return (done, None);
                        }
                        if !self.clicks.allow(pressed, now) {
                            log_info!("click on {} ignored: the second half of a double-click", edit::label_of(&self.items[pressed].cfg));
                            return (done, None);
                        }
                        // A folder showing what's inside opens as a group does.
                        if let Some((view, dir)) = folder {
                            let open_here = self.group.as_ref().is_some_and(|open| open.index == pressed);
                            if open_here || self.folder_waiting.as_ref().is_some_and(|wait| wait.index == pressed) {
                                self.folder_waiting = None;
                                self.close_group("its icon clicked again");
                            } else {
                                self.open_folder(pressed, view, dir);
                            }
                            return (done, None);
                        }
                        // A group opens (or, already open, closes); anything else closes it.
                        if self.items[pressed].cfg.kind == Kind::Group {
                            if self.group.as_ref().is_some_and(|open| open.index == pressed) {
                                self.close_group("its icon clicked again");
                            } else {
                                self.open_group(pressed);
                            }
                            return (done, None);
                        }
                        self.close_group("another item clicked");
                        self.launch_effect(pressed);
                        (done, Some(Action::Launch(self.items[pressed].cfg.clone(), pressed, self.generation)))
                    }
                    (pressed, hovered) => {
                        // Not a click on one item (pressed on one, let go on another or on none).
                        if pressed.is_some() || hovered.is_some() {
                            log_info!("no click: pressed on {pressed:?}, let go on {hovered:?}");
                        }
                        (done, None)
                    }
                }
            }
            WM_RBUTTONUP if self.drag.is_some() => {
                self.cancel_drag();
                (done, None)
            }
            WM_RBUTTONUP => {
                self.close_group("right-click on the dock");
                let item = self.hovered.or_else(|| self.separator_at(lparam));
                (done, system::cursor_pos().map(|pt| Action::Menu(pt, item)))
            }
            WM_CAPTURECHANGED => {
                // Windows gave the mouse to another window (not us letting go): cancel the drag.
                if lparam.0 != self.hwnd.map_or(0, |hwnd| hwnd.0 as isize) {
                    self.press = None;
                    self.let_go_of_end(false);
                    self.cancel_drag();
                }
                (done, None)
            }
            WM_MOUSEACTIVATE => (Some(LRESULT(MA_NOACTIVATE as isize)), None),
            WM_TIMER if wparam.0 == TIMER_POLL => (done, self.on_poll()),
            WM_TIMER if wparam.0 == TIMER_RECHECK => {
                self.stop_timer(TIMER_RECHECK);
                self.recheck();
                self.recheck_missing(true);
                (done, None)
            }
            WM_APP_MISSING_CHECKED => {
                self.receive_missing_check(wparam.0 != 0);
                (done, None)
            }
            WM_APP_STAMPS_CHECKED => {
                self.receive_icon_stamps();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_WELCOME => {
                self.stop_timer(TIMER_WELCOME);
                self.welcome();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_UPDATES => {
                self.check_for_updates();
                (done, None)
            }
            WM_APP_UPDATES_CHECKED => {
                self.tell_about_update();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_UPDATE_TELL => {
                self.stop_timer(TIMER_UPDATE_TELL);
                self.tell_about_update();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_REST_TIDY => {
                self.stop_timer(TIMER_REST_TIDY);
                if self.resting && self.window_visible {
                    // Staying out, it never hides: what waits for that (icons tried again, an
                    // item that's back, an updated program's icon) happens now, while nobody's
                    // using it, and the next looks are taken (as coming out does).
                    self.refresh_hidden();
                    self.check_recycle_bin();
                    self.recheck_missing(false);
                    self.check_icon_stamps(false);
                }
                // Still resting, nothing moving: as tidy as when hidden. Windows keeps the
                // picture on screen; the next frame makes a new buffer.
                if self.resting && self.window_visible && !self.needs_frames() {
                    self.tidy_hidden();
                }
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_LONE_CLICK => {
                self.stop_timer(TIMER_LONE_CLICK);
                self.show_hint();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_STRIP => {
                self.stop_timer(TIMER_STRIP);
                self.undo = None; // from now on, Put back
                if self.strip.take().is_some() {
                    log_info!("strip gone");
                    if self.window_visible {
                        self.render();
                    }
                }
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_LENGTH_SHOWN => {
                self.stop_timer(TIMER_LENGTH_SHOWN);
                if let Some(note) = &mut self.length_note {
                    note.leaving = true;
                }
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_LENGTH_SETTLED => {
                self.stop_timer(TIMER_LENGTH_SETTLED);
                (done, self.finish_resize())
            }
            WM_APP_LENGTH_SAVED => (done, self.receive_length_saves()),
            WM_TIMER if wparam.0 == TIMER_CONFIG => {
                self.stop_timer(TIMER_CONFIG);
                (done, self.check_config_now().map(Action::FileError))
            }
            WM_TIMER if wparam.0 == TIMER_HEALTH => {
                log_info!("health: {}", system::health());
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_PRESENCE => {
                self.check_presence(); // the timer repeats while away
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_READ_RETRY => {
                self.stop_timer(TIMER_READ_RETRY);
                (done, self.reload_keeping_undo().err().map(Action::FileError))
            }
            WM_APP_PICKED => (done, self.apply_pick().err().map(Action::Error)),
            WM_APP_PEEK => {
                self.peek(true);
                (done, None)
            }
            WM_APP_DESKTOP_NEWS => {
                // Up onto the desktop now, if Show desktop has lifted it; if not yet, looks quickly
                // for a moment, in case it's about to. News after a quiet second always gets that
                // look, so Show desktop is met at once. News that keeps coming (windows changing
                // places again and again) gets three looks in a row, then a rest: it would keep it
                // looking quickly. (It still looks at its usual pace meanwhile.)
                if self.lowered && !self.onto_desktop() {
                    let now = Instant::now();
                    if self.desktop_news_at.is_none_or(|at| now.duration_since(at) >= DESKTOP_NEWS_QUIET) {
                        (self.desktop_watches, self.desktop_watch_rest_until) = (0, None);
                    }
                    self.desktop_news_at = Some(now);
                    let watching = self.desktop_watch_until.is_some_and(|until| now < until);
                    let resting = self.desktop_watch_rest_until.is_some_and(|until| now < until);
                    if !watching && !resting {
                        self.desktop_watch_until = Some(now + DESKTOP_WATCH_FOR);
                        self.desktop_watches += 1;
                        if self.desktop_watches >= DESKTOP_WATCHES_IN_A_ROW {
                            self.desktop_watch_rest_until = Some(now + DESKTOP_WATCH_FOR + DESKTOP_WATCH_REST);
                            self.desktop_watches = 0;
                        }
                        self.set_poll(16);
                    }
                }
                (done, None)
            }
            WM_APP_PREVIEW => {
                self.preview(wparam.0, lparam.0 as f32 / 10.0);
                (done, None)
            }
            WM_APP_RELOAD_NOW => {
                // Its saves are complete when it says so (atomic), so no need to wait for the
                // file to settle. Like any change made elsewhere, it ends the last Undo. The
                // text is compared, not the file's date: on some drives (FAT32) two saves in
                // the same 2 seconds have the same date.
                let text = self.store.as_ref().and_then(|store| config::read_text(store.config_path()).ok());
                if text.is_some() && text.as_deref().map(fingerprint) == self.loaded_text {
                    (done, None)
                } else {
                    self.undo = None;
                    self.strip = None;
                    (done, self.reload().err().map(Action::FileError))
                }
            }
            WM_APP_DROPPED => match self.pending_drop.take() {
                Some(PendingDrop::Add(gap, items)) => (done, self.add_items(gap, &items).err().map(Action::Error)),
                Some(PendingDrop::Onto(index, label, dropped)) => (done, self.drop_onto(index, &label, dropped)),
                None => (done, None),
            },
            WM_APP_LAUNCH_FAILED => {
                let (index, generation) = (wparam.0, lparam.0 as u64);
                let showing = self.window_visible && self.reveal_target == 1.0;
                if showing && generation == self.generation && index < self.items.len() && !self.reduced_motion {
                    self.items[index].bounce_start = None;
                    self.items[index].pulse_start = None;
                    self.items[index].shake_start = Some(Instant::now());
                    log_info!("shook {} (launch failed)", edit::label_of(&self.items[index].cfg));
                }
                (done, None)
            }
            WM_APP_ICONS => {
                self.receive_icons();
                (done, None)
            }
            WM_APP_FOLDER => {
                self.receive_folder();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_LIST_POINT => {
                self.list_point_rested();
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_FOLDER_SLOW => {
                self.stop_timer(TIMER_FOLDER_SLOW);
                self.folder_slow();
                (done, None)
            }
            WM_APP_BIN => {
                self.receive_bin_state();
                (done, None)
            }
            WM_APP_TEST_WHERE if crate::home::is_dev_build() => {
                // (Between numbered begin and end lines, so a test knows it has the whole list.)
                log_info!("TEST where begin {}", wparam.0);
                let g = self.layout.geo;
                for slot in &self.layout.slots {
                    let item = &self.items[slot.item];
                    let (x, y) = self.out_on_screen(slot.center(&g).round(), (g.pad_top + g.icon / 2.0).round());
                    let (x, y) = (x.round() as i32, y.round() as i32);
                    if slot.separator {
                        log_info!("TEST where: separator {} at {x},{y} kind Separator takes drops false", slot.item);
                        continue;
                    }
                    log_info!("TEST where: {} at {x},{y} kind {:?} takes drops {}", edit::label_of(&item.cfg), item.cfg.kind, self.takes_drops(slot.item));
                }
                if let Some(open) = &self.group {
                    for (cell, child) in open.layout.cells.iter().zip(&self.items[open.index].children) {
                        let cy = (cell.icon.top + cell.icon.bottom) / 2.0 - open.layout.scroll;
                        if open.folder.is_some() && (cy < open.layout.view.top || cy > open.layout.view.bottom) {
                            continue; // scrolled out of sight
                        }
                        let x = open.layout.x + ((cell.icon.left + cell.icon.right) / 2.0) as i32;
                        let y = open.layout.y + cy as i32;
                        log_info!("TEST where: in group {} at {x},{y}", edit::label_of(&child.cfg));
                    }
                    for (button, rect) in &open.layout.buttons {
                        let x = open.layout.x + ((rect.left + rect.right) / 2.0) as i32;
                        let y = open.layout.y + ((rect.top + rect.bottom) / 2.0) as i32;
                        log_info!("TEST where: pop-up button {button:?} at {x},{y}");
                    }
                    if let (Some(bar), Some((top, bottom))) = (open.layout.bar, open.layout.thumb()) {
                        let (x, y) = (open.layout.x + bar.x as i32, open.layout.y);
                        log_info!(
                            "TEST where: pop-up scroll bar at x {x}, from {} to {}, thumb from {} to {}",
                            y + bar.top as i32,
                            y + bar.bottom as i32,
                            y + top as i32,
                            y + bottom as i32
                        );
                    }
                }
                log_info!("TEST where end {}", wparam.0);
                (done, None)
            }
            WM_APP_TEST_GROUP if crate::home::is_dev_build() => {
                if let Some(index) = self.items.iter().position(|item| item.cfg.kind == Kind::Group) {
                    self.log_groups = false;
                    for _ in 0..wparam.0.min(10_000) {
                        self.open_group(index);
                        self.close_group("test");
                    }
                    self.log_groups = true;
                }
                log_info!("TEST group cycles done");
                (done, None)
            }
            WM_APP_TEST_HOVER if crate::home::is_dev_build() => {
                let index = self.items.get(wparam.0).filter(|item| !item.cfg.is_separator()).map(|_| wparam.0);
                if index != self.hovered {
                    if let Some(index) = index {
                        self.request_zoom(index);
                    }
                }
                self.hovered = index;
                (done, None)
            }
            WM_APP_TEST_LAUNCH if crate::home::is_dev_build() => match self.items.get(wparam.0).filter(|item| item.cfg.kind == Kind::App) {
                Some(item) => {
                    let cfg = item.cfg.clone();
                    self.launch_effect(wparam.0);
                    (done, Some(Action::Launch(cfg, wparam.0, self.generation)))
                }
                None => (done, None),
            },
            WM_APP_TEST_CRASH if crate::home::is_dev_build() => {
                log_warn!("crashing on purpose (test)");
                if wparam.0 == 1 {
                    unsafe { windows::Win32::System::Diagnostics::Debug::RaiseException(0xE0D0_C0DE, 0, None) };
                }
                std::process::abort();
            }
            WM_APP_TEST_STATS if crate::home::is_dev_build() => {
                log_info!("TEST stats {}", self.test_stats());
                (done, None)
            }
            WM_APP_TEST_STATE if crate::home::is_dev_build() => {
                // Outside the dock folder: a write there is a change the dock waits to settle,
                // and a test asking often would hold up the very reload it waits for. Whole or
                // not at all: a test may be reading the last one.
                let path = std::env::temp_dir().join("desktop-dock-test-state.json");
                let temp = path.with_extension("json.tmp");
                if let Err(e) = std::fs::write(&temp, self.test_state()).and_then(|()| std::fs::rename(&temp, &path)) {
                    log_warn!("couldn't write the test state: {e}");
                }
                (done, None)
            }
            WM_APP_TEST_MODAL if crate::home::is_dev_build() => (done, Some(Action::TestModal(wparam.0 as u64))),
            WM_APP_TEST_HANG if crate::home::is_dev_build() => {
                log_warn!("not responding on purpose (test)");
                loop {
                    std::thread::sleep(Duration::from_secs(3600));
                }
            }
            WM_APP_HEAL => {
                self.start_heal();
                (done, None)
            }
            WM_APP_HEALED => {
                self.receive_heal();
                (done, None)
            }
            WM_APP_RECHECK_BIN => {
                self.bin_checks.news(); // a check under way may have started before
                self.check_recycle_bin();
                (done, None)
            }
            WM_APP_BIN_NEWS => {
                if system::BinNews::heard(wparam, lparam) {
                    self.bin_checks.news();
                    self.schedule_bin_check();
                }
                (done, None)
            }
            WM_TIMER if wparam.0 == TIMER_BIN => {
                self.stop_timer(TIMER_BIN);
                self.bin_checks.waiting = false;
                if self.window_visible {
                    self.check_recycle_bin();
                    self.schedule_bin_check(); // (the timer was a little early)
                }
                (done, None)
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                if msg != WM_SETTINGCHANGE {
                    if let Some(icon) = self.tray.as_mut() {
                        icon.refresh(); // its size follows the screen's scale
                    }
                }
                self.schedule_recheck();
                (done, None)
            }
            WM_DWMCOLORIZATIONCOLORCHANGED => {
                self.accent = system::accent_colour().map_or(DEFAULT_GLOW, icons::glow_bright);
                if self.window_visible {
                    self.render();
                }
                (done, None)
            }
            WM_POWERBROADCAST => {
                match wparam.0 as u32 {
                    PBT_APMSUSPEND => log_info!("Windows is going to sleep"),
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                        log_info!("{}", if wparam.0 as u32 == PBT_APMRESUMESUSPEND { "woke up for someone at the PC" } else { "Windows woke up" });
                        self.placeholder_retries = PLACEHOLDER_RETRIES;
                        self.check_presence();
                        self.schedule_recheck();
                    }
                    PBT_POWERSETTINGCHANGE => {
                        if let Some(state) = unsafe { system::display_state(lparam) } {
                            log_info!("display {}", match state { 0 => "off", 2 => "dimmed", _ => "on" });
                            self.presence.display_state(state);
                            self.apply_presence();
                        }
                    }
                    _ => {}
                }
                (Some(LRESULT(1)), None)
            }
            WM_WTSSESSION_CHANGE => {
                log_info!("{}", system::Presence::session_event_name(wparam.0 as u32));
                self.presence.session_event(wparam.0 as u32);
                self.apply_presence();
                (done, None)
            }
            // Windows is ending the session: say so, so the log doesn't just stop. (Windows ends
            // the dock straight after; the watchdog knows not to start it again.)
            WM_ENDSESSION if wparam.0 != 0 => {
                log_info!("Windows is {}", if lparam.0 as u32 & ENDSESSION_LOGOFF != 0 { "signing out" } else { "shutting down or restarting" });
                self.finish_saves();
                (None, None)
            }
            WM_HOTKEY if wparam.0 as i32 == HOTKEY_ID => {
                self.summon(true);
                (done, None)
            }
            WM_APP_TRAY => match tray::event(wparam, lparam) {
                tray::Event::Select => {
                    self.tray_select();
                    (done, None)
                }
                tray::Event::Menu(x, y) => (done, Some(Action::TrayMenu(POINT { x, y }))),
                tray::Event::Other => (done, None),
            },
            WM_TIMER if wparam.0 == TIMER_TRAY_RETRY => {
                self.tray_tries = self.tray_tries.saturating_sub(1);
                if self.tray_tries == 0 {
                    self.stop_timer(TIMER_TRAY_RETRY);
                    log_warn!("the tray never took the icon; it goes in when Explorer next starts");
                } else {
                    self.apply_tray();
                }
                (done, None)
            }
            WM_INPUT => {
                self.on_raw_input(lparam);
                (None, None) // and Windows' own handling, which tidies up after it
            }
            WM_DESTROY => {
                self.listen_for_push(false);
                self.finish_saves(); // (whoever asked it to close waits for the window to go)
                if let Some(hwnd) = self.hwnd.filter(|_| self.hotkey.take().is_some()) {
                    unsafe {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                    }
                }
                unsafe { PostQuitMessage(0) };
                (done, None)
            }
            _ => (None, None),
        }
    }

    // ---- Animation and drawing -----------------------------------------------------------

    fn hover_goal(&self, index: usize) -> f32 {
        let onto = self.incoming.as_ref().is_some_and(|incoming| incoming.onto == Some(index));
        if (self.hovered == Some(index) || onto) && self.reveal_target == 1.0 { 1.0 } else { 0.0 }
    }

    /// Whether the icons beside the one pointed at grow too (not with Windows' "Animation effects"
    /// off: then only that one does, at once).
    fn magnifies(&self) -> bool {
        self.settings.hover_zoom != HoverZoom::One && !self.reduced_motion
    }

    /// Magnifying: where the wave should be highest, along the dock; none for no wave. It follows
    /// the pointer over the icons and the separators between them; dragging something in from
    /// elsewhere, it's on the icon that would take it.
    fn wave_aim(&self) -> Option<f32> {
        if !self.magnifies() || self.reveal_target != 1.0 || self.drag.is_some() || self.resize.is_some() {
            return None;
        }
        let g = &self.layout.geo;
        if let Some(index) = self.incoming.as_ref().and_then(|incoming| incoming.onto) {
            return self.layout.slot_of(index).map(|slot| slot.center(g));
        }
        match self.hovered {
            Some(index) => self.layout.slot_of(index).map(|slot| self.pointer_along.clamp(g.origin + slot.left, g.origin + slot.left + slot.width)),
            None => self.on_separator.then_some(self.pointer_along),
        }
    }

    /// Whether the dock makes room for the bigger icons (1) or they overlap (0). A dock that
    /// scrolls keeps its length, and so does one something is dragged onto.
    fn wave_spread(&self) -> f32 {
        let spreads = self.settings.hover_zoom == HoverZoom::Magnify && self.layout.scroll.is_none() && self.incoming.is_none();
        if spreads { 1.0 } else { 0.0 }
    }

    fn wave_moving(&self) -> bool {
        match self.wave_aim() {
            Some(at) => self.wave.level != 1.0 || self.wave.at != at || self.wave.spread != self.wave_spread(),
            None => self.wave.level != 0.0,
        }
    }

    /// The wave rises and falls as fast as an icon zooms, and follows the pointer smoothly.
    fn step_wave(&mut self, dt: f32, zoom_ms: u64) {
        let (aim, spread) = (self.wave_aim(), self.wave_spread());
        let wave = &mut self.wave;
        if wave.level == 0.0 {
            wave.spread = spread;
            wave.at = aim.unwrap_or(wave.at);
        }
        wave.spread = motion::step_toward(wave.spread, spread, dt, zoom_ms, zoom_ms);
        if let Some(at) = aim {
            let left = at - wave.at;
            wave.at = if left.abs() < 0.25 { at } else { wave.at + left * (1.0 - (-30.0 * dt).exp()) };
        }
        wave.level = motion::step_toward(wave.level, if aim.is_some() { 1.0 } else { 0.0 }, dt, zoom_ms, zoom_ms);
        if aim.is_none() {
            return;
        }
        // Those that grow enough to look soft otherwise get their zoom-size icon.
        let enough = (self.layout.geo.hover_icon - self.layout.geo.icon) * 0.15;
        if let Some(swell) = self.layout.swell(Wave { level: 1.0, ..self.wave }, self.room()) {
            for index in (0..swell.grow.len()).filter(|&index| swell.grow[index] > enough) {
                self.request_zoom(index);
            }
        }
    }

    /// The hover movement chosen (none with Windows' "Animation effects" off).
    fn hover_movement(&self) -> Option<Move> {
        self.settings.hover_move.movement().filter(|_| !self.reduced_motion)
    }

    /// The icon pointed at has yet to move.
    fn move_waits(&self) -> bool {
        self.hover_movement().is_some() && (self.stay.on != self.hovered || (self.hovered.is_some() && !self.stay.moved && self.reveal_target == 1.0))
    }

    /// Moves the icon pointed at, once the dock is out and the pointer has rested on it a moment.
    fn step_hover_move(&mut self, now: Instant) {
        if self.stay.on != self.hovered {
            self.stay = Stay { on: self.hovered, since: now, moved: false };
        }
        let (Some(what), Some(index), false) = (self.hover_movement(), self.stay.on, self.stay.moved) else { return };
        if self.reveal != 1.0 {
            self.stay.since = now;
        } else if now.duration_since(self.stay.since) >= MOVE_AFTER {
            self.stay.moved = true;
            if let Some(item) = self.items.get_mut(index) {
                item.start_moving(what, false, now);
            }
        }
    }

    /// Where an item's icon is drawn now, in the dock's own directions: along, away, and its size.
    fn icon_place(&self, slot: &layout::Slot, swell: Option<&layout::Swell>, bounce: f32) -> (f32, f32, f32) {
        let g = &self.layout.geo;
        match swell {
            Some(swell) => layout::swollen_rect(g, slot, swell.grow[slot.item], swell.shift[slot.item], bounce),
            None if self.magnifies() => layout::swollen_rect(g, slot, 0.0, 0.0, bounce),
            None => layout::icon_rect(g, slot, self.items[slot.item].hover_t, bounce),
        }
    }

    /// Whether an arrow's glow is going up (1: under the pointer, where it can go on) or down.
    fn arrow_glow_goal(&self) -> [f32; 2] {
        [layout::Arrow::Back, layout::Arrow::Forward].map(|arrow| {
            let lit = self.arrow_hovered == Some(arrow) && self.layout.can_scroll(arrow, self.scroll_target) && self.reveal_target == 1.0;
            if lit { 1.0 } else { 0.0 }
        })
    }

    fn needs_frames(&self) -> bool {
        self.popup_fading.is_some()
            || self.group.as_ref().and_then(|open| open.folder.as_ref()).is_some_and(|f| f.aim.is_some() || f.beside.iter().any(|b| b.aim.is_some()))
            || self.scroll_since.is_some()
            || self.resize.as_ref().is_some_and(|resize| resize.changed || resize.pull.moving())
            || self.end_grips != self.end_grip_goal()
            || self.length_note.as_ref().is_some_and(|note| note.leaving)
            || self.arrow_glow != self.arrow_glow_goal()
            || self.reveal != self.reveal_target
            || self.wave_moving()
            || self.move_waits()
            || self.items.iter().enumerate().any(|(i, item)| {
                let goal = self.hover_goal(i);
                item.hover_t != goal || item.effect_running() || item.shift != self.shift_target(i) || (item.after > 0.0 && goal == 0.0)
            })
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 120.0, |last| (now - last).as_secs_f32()).min(0.05);
        self.last_frame = Some(now);
        if self.step(now, dt) {
            self.render();
        } else {
            self.move_window(); // only the slide is moving: no redraw needed
        }

        if self.reveal == 0.0 && self.reveal_target == 0.0 && self.window_visible {
            self.finish_hiding();
            self.set_poll(100);
        }
        if !self.needs_frames() {
            self.last_frame = None;
        }
    }

    /// Moves everything that's moving on by `dt` seconds. Whether the dock has to be drawn again
    /// (not when only its window slides).
    fn step(&mut self, now: Instant, dt: f32) -> bool {
        // With Windows' "Animation effects" off, everything jumps straight to where it's going.
        let s = &self.settings;
        let (slide_in, slide_out, zoom_ms) =
            if self.reduced_motion { (0, 0, 0) } else { (s.slide_in_ms, s.slide_out_ms, s.zoom_ms) };
        self.reveal = motion::step_toward(self.reveal, self.reveal_target, dt, slide_in, slide_out);
        let goals: Vec<f32> = (0..self.items.len()).map(|i| self.hover_goal(i)).collect();
        let hover_was_moving = self.items.iter().zip(&goals).any(|(item, goal)| item.hover_t != *goal);
        self.step_hover_move(now);
        let effects_were_running = self.items.iter().any(|item| item.effect_running() || item.after > 0.0);
        let wave_was_moving = self.wave_moving();
        self.step_wave(dt, zoom_ms);
        let lingers = self.settings.afterglow && self.settings.hover_glow != HoverGlow::None && !self.reduced_motion;
        // Icons making room for a dragged one glide sideways.
        let targets: Vec<f32> = (0..self.items.len()).map(|i| self.shift_target(i)).collect();
        let shifts_were_moving = self.items.iter().zip(&targets).any(|(item, target)| item.shift != *target);
        let glide = if self.reduced_motion { 1.0 } else { (dt * 18.0).min(1.0) };
        for (item, target) in self.items.iter_mut().zip(&targets) {
            item.shift += (target - item.shift) * glide;
            if (target - item.shift).abs() < 0.5 {
                item.shift = *target;
            }
        }
        for (item, goal) in self.items.iter_mut().zip(goals) {
            item.hover_t = motion::step_toward(item.hover_t, goal, dt, zoom_ms, zoom_ms);
            if item.bounce_start.is_some_and(|start| now - start >= BOUNCE) {
                item.bounce_start = None;
            }
            if item.pulse_start.is_some_and(|start| now - start >= PULSE) {
                item.pulse_start = None;
            }
            if item.shake_start.is_some_and(|start| now - start >= SHAKE) {
                item.shake_start = None;
            }
            if item.moving.is_some_and(|moving| now - moving.since >= moving.what.lasts()) {
                item.moving = None;
            }
            if item.leaving.is_some_and(|(_, since)| now - since >= MOVE_FADES) {
                item.leaving = None;
            }
            item.after = match (lingers, goal > 0.0) {
                (false, _) => 0.0,
                (true, true) => item.after.max(item.hover_t),
                (true, false) => motion::step_toward(item.after, 0.0, dt, 0, AFTERGLOW),
            };
        }

        // Scrolling: the icons glide to where an arrow or the wheel sent them, and settle.
        let scrolling = self.scroll_since.is_some();
        if let Some(since) = self.scroll_since {
            let t = if self.reduced_motion { 1.0 } else { now.duration_since(since).as_secs_f32() / SCROLL_GLIDE.as_secs_f32() };
            self.scroll_shown = if t >= 1.0 { self.scroll_target } else { self.scroll_from + (self.scroll_target - self.scroll_from) * motion::ease_out(t) };
            if t >= 1.0 {
                self.scroll_since = None;
            }
            self.layout.set_offset(self.scroll_shown);
            self.rehover();
        }
        let resizing = self.step_resize(now);
        let grip_goal = self.end_grip_goal();
        let grips_fading = self.end_grips != grip_goal;
        let (grip_fade, length_fade) = if self.reduced_motion { (0, 0) } else { (GRIP_FADE, LENGTH_FADE) };
        for (grip, goal) in self.end_grips.iter_mut().zip(grip_goal) {
            *grip = motion::step_toward(*grip, goal, dt, grip_fade, grip_fade);
        }
        let length_leaving = self.length_note.as_ref().is_some_and(|note| note.leaving);
        if let Some(note) = self.length_note.as_mut().filter(|note| note.leaving) {
            note.shown = motion::step_toward(note.shown, 0.0, dt, 0, length_fade);
            if note.shown == 0.0 {
                self.length_note = None;
            }
        }
        let arrow_goal = self.arrow_glow_goal();
        let arrows_glowing = self.arrow_glow != arrow_goal;
        let (glow_in, glow_out) = if self.reduced_motion { (0, 0) } else { (ARROW_GLOW_IN, ARROW_GLOW_OUT) };
        for (glow, goal) in self.arrow_glow.iter_mut().zip(arrow_goal) {
            *glow = motion::step_toward(*glow, goal, dt, glow_in, glow_out);
        }

        self.fade_popup();
        // A folder's pop-up scrolling (it's drawn on its own; the dock needn't be).
        self.step_popup_scroll(dt);
        !self.slide_by_moving
            || scrolling
            || resizing
            || grips_fading
            || length_leaving
            || arrows_glowing
            || effects_were_running
            || wave_was_moving
            || shifts_were_moving
            || (0..self.items.len()).any(|i| self.items[i].hover_t != self.hover_goal(i))
            || hover_was_moving
    }

    fn render(&mut self) {
        // Fail soft: a failed frame is skipped; the next one tries again.
        if self.draw().is_ok() {
            if let Some(hwnd) = self.hwnd {
                let (x, y) = self.origin();
                let _ = self.renderer.present(hwnd, x, y);
            }
        }
    }

    /// Where the window's top-left corner goes on the screen. When sliding by moving the window, it
    /// passes beyond the screen edge as `reveal` goes to 0; otherwise it stays put and the drawing
    /// slides instead. It sits against the work area's edge (beside a taskbar on that edge).
    fn origin(&self) -> (i32, i32) {
        let offset = if self.slide_by_moving { self.layout.geo.slide_offset(self.reveal) as i32 } else { 0 };
        self.origin_at(offset)
    }

    /// The window's top-left on the screen when slid `offset` pixels away from its edge's inside
    /// (0: all the way out).
    fn origin_at(&self, offset: i32) -> (i32, i32) {
        let (width, height) = self.layout.geo.window_size();
        let work = self.screen.work;
        match self.settings.edge {
            Edge::Top => (self.win_x, work.top + offset),
            Edge::Bottom => (self.win_x, work.bottom - height - offset),
            Edge::Left => (work.left + offset, self.win_x),
            Edge::Right => (work.right - width - offset, self.win_x),
        }
    }

    /// Where the dock is on the screen, for the pointer (see `layout::Place`).
    fn place(&self) -> layout::Place {
        let (monitor, work) = (self.screen.monitor, self.screen.work);
        let (screen_edge, dock_edge) = match self.settings.edge {
            Edge::Top => (monitor.top, work.top),
            Edge::Bottom => (monitor.bottom - 1, work.bottom - 1),
            Edge::Left => (monitor.left, work.left),
            Edge::Right => (monitor.right - 1, work.right - 1),
        };
        layout::Place { edge: self.settings.edge, start: self.win_x, screen_edge, dock_edge }
    }

    /// A point in the window (from a mouse message) in the dock's own directions (along, away),
    /// as laid out: the slide drawn into it taken back out.
    fn from_window(&self, x: i32, y: i32) -> (f32, f32) {
        let (along, away) = self.layout.geo.frame().from_window(x as f32, y as f32);
        (along, away - self.content_offset())
    }

    /// A point on the screen in the dock's own directions (along, away), as laid out.
    fn from_screen(&self, x: i32, y: i32) -> (f32, f32) {
        let (left, top) = self.origin();
        self.from_window(x - left, y - top)
    }

    /// A point in the dock's own directions on the screen, where it is when the dock is all the
    /// way out (wherever it is now).
    fn out_on_screen(&self, along: f32, away: f32) -> (f32, f32) {
        let (left, top) = self.origin_at(0);
        let (x, y, _, _) = self.layout.geo.frame().rect(along, away, along, away);
        (left as f32 + x, top as f32 + y)
    }

    /// How far the drawing itself is shifted up, when sliding by drawing (see `slide_by_moving`).
    fn content_offset(&self) -> f32 {
        if self.slide_by_moving { 0.0 } else { self.layout.geo.slide_offset(self.reveal) }
    }

    /// Slides the already-drawn dock by moving its window: no redraw at all.
    fn move_window(&self) {
        if let Some(hwnd) = self.hwnd {
            let (x, y) = self.origin();
            unsafe {
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    /// The glow's colour for an item: Windows' accent, or the icon's own main colour (a group's
    /// tile: its first item's), the accent standing in for icons with hardly any colour.
    fn glow_colour(&self, item: &Item) -> [f32; 3] {
        if self.settings.hover_glow == HoverGlow::Accent {
            return self.accent;
        }
        let sources = if item.shows_preview() {
            item.children.iter().find(|child| !child.cfg.is_separator()).map_or(&item.sources, |child| &child.sources)
        } else {
            &item.sources
        };
        self.tints.get(sources).copied().flatten().unwrap_or(self.accent)
    }

    /// How strongly an item glows now: its hover (if the hover glow is on) or a launch pulse.
    fn glow_strength(&self, item: &Item) -> f32 {
        let hover = if self.settings.hover_glow == HoverGlow::None { 0.0 } else { motion::ease_out(item.hover_t).max(effects::smooth(item.after)) };
        // (Edge on, a flipping icon hides none of its glow: it dims meanwhile.)
        let across = item.poses().map(|pose| pose.across).product::<f32>();
        hover.max(item.pulse()) * (0.3 + 0.7 * across)
    }

    /// The glow's shape, made once and drawn in each icon's own colour (`FillOpacityMask`):
    /// full in the middle, already easing off under the icon (from 45% of the radius; its edge
    /// is at about 60%) and fading gradually to nothing, (1 - u)^2.5. No rim. One small bitmap
    /// instead of a gradient brush per colour, which Direct2D's software renderer kept adding to
    /// as the glow grew and shrank (`--hover-churn` shows it).
    fn glow_mask(&mut self) -> Option<ID2D1Bitmap> {
        if let Some(mask) = &self.glow_mask {
            return Some(mask.clone());
        }
        let mask = self.renderer.bitmap(&glow_shape(GLOW_MASK_SIDE)).ok()?;
        self.glow_mask = Some(mask.clone());
        Some(mask)
    }

    /// Every icon's name, drawn once into one picture (see `Names`): a thin dark outline keeps
    /// the white text readable on any wallpaper, as for the icon you point at.
    fn names_picture(&mut self) -> Option<Names> {
        let g = self.layout.geo;
        // A cell per name: under the icons, as wide as a slot and its lines deep; on a side, a
        // line as long as the room beside them, aligned toward the icon.
        let (format, cell_w, text_h) = if g.edge.is_side() {
            (self.side_format.clone()?, g.label_w.floor().max(8.0), g.label_h)
        } else {
            (self.names_format.clone()?, (g.icon + g.gap).floor().max(8.0), g.names_h.max(g.line_h))
        };
        let cell_h = (text_h + 2.0).ceil();
        let mut cell_of = vec![None; self.items.len()];
        let mut labels: Vec<&[u16]> = Vec::new();
        for slot in self.layout.slots.iter().filter(|slot| !slot.separator) {
            cell_of[slot.item] = Some(labels.len());
            labels.push(&self.items[slot.item].label);
        }
        if labels.is_empty() {
            return None;
        }
        let brush = self.brush.clone();
        let width = (cell_w * labels.len() as f32) as i32;
        let picture = self.renderer.picture(width, cell_h as i32, |rt| unsafe {
            for (k, text) in labels.iter().enumerate() {
                let x = k as f32 * cell_w;
                let area = rect(x + 1.0, 1.0, x + cell_w - 1.0, 1.0 + text_h);
                brush.SetColor(&rgba(0.0, 0.0, 0.0, 0.55));
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    let shifted = rect(area.left + dx, area.top + dy, area.right + dx, area.bottom + dy);
                    rt.DrawText(text, &format, &shifted, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                }
                brush.SetColor(&rgba(1.0, 1.0, 1.0, 1.0));
                rt.DrawText(text, &format, &area, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
        });
        match picture {
            Ok(picture) => Some(Names { picture, cell_w, cell_h, cell_of }),
            Err(e) => {
                log_warn!("couldn't draw the icons' names: {e}");
                None
            }
        }
    }

    fn panel_ink(&self) -> PanelInk {
        PanelInk { g: self.layout.geo, skin: self.skin, solid: self.settings.background_opacity as f32 / 100.0, brush: self.brush.clone(), fill: self.fill.clone() }
    }

    /// The panel's two ends and one line between them, in a picture of their own (see `Panel`).
    fn panel_picture(&mut self) -> Option<Panel> {
        let (ink, g) = (self.panel_ink(), self.layout.geo);
        let past = g.shadow.ceil() + 2.0;
        let end = past + g.radius.ceil() + 2.0;
        let long = 2.0 * end + 1.0;
        let (width, height) = g.frame().window_size(long as i32, g.win_h);
        match self.renderer.picture(width, height, |rt| ink.draw(rt, past, long - past)) {
            Ok(picture) => Some(Panel { picture, past, end, made_for: Panel::shape(&g) }),
            Err(e) => {
                log_warn!("couldn't draw the panel ahead: {e}");
                None
            }
        }
    }

    fn draw(&mut self) -> Result<()> {
        if self.panel.as_ref().is_some_and(|panel| panel.made_for != Panel::shape(&self.layout.geo)) {
            self.panel = None;
        }
        if self.panel.is_none() && self.resize.is_none() {
            self.panel = self.panel_picture();
        }
        if self.settings.show_labels && self.settings.always_show_labels && self.names.is_none() {
            self.names = self.names_picture();
        }
        let g = self.layout.geo;
        // The glows this frame (behind the icons under the pointer, or pulsing after a click).
        let mut glows = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            let strength = self.glow_strength(item);
            if strength > 0.0 && !item.cfg.is_separator() && self.drag.as_ref().is_none_or(|drag| drag.child.is_some() || drag.index != index) {
                glows.push((index, strength, self.glow_colour(item)));
            }
        }
        let glow_mask = if glows.is_empty() { None } else { self.glow_mask() };
        // Magnifying: how much each icon has grown and moved along, and the panel with them.
        let swell = self.layout.swell(self.wave, self.room());
        let along = |index: usize| self.items[index].shift + swell.as_ref().map_or(0.0, |swell| swell.shift[index]);
        let (width, height) = g.window_size();
        self.renderer.begin(width, height)?;
        let rt = self.renderer.rt.clone();
        let brush = &self.brush;
        unsafe {
            // Slide by drawing (when another screen sits beyond the edge, or a taskbar on it; see
            // `slide_by_moving`): everything moves past the screen edge as `reveal` goes to 0.
            let content_offset = self.content_offset();
            let (shift_x, shift_y) = g.frame().shift(content_offset);
            let slid = translate(shift_x, shift_y);
            rt.SetTransform(&slid);
            // Everything below is laid out in the dock's own directions (along the edge, away from
            // it) and placed for its edge (see `layout::Frame`): never turned, always upright.
            let frame = g.frame();
            let at = |l: f32, t: f32, r: f32, b: f32| {
                let (l, t, r, b) = frame.rect(l, t, r, b);
                rect(l, t, r, b)
            };
            let round_at = |l: f32, t: f32, r: f32, b: f32, radius: f32| {
                let (l, t, r, b) = frame.rect(l, t, r, b);
                rounded(l, t, r, b, radius)
            };

            let longer = swell.as_ref().map_or((0.0, 0.0), |swell| (swell.start, swell.end));
            let (left, right, bottom) = ((g.panel_left + longer.0).round(), (g.panel_left + g.panel_w + longer.1).round(), g.panel_h);
            // Hanging from the edge, the panel's edge side sits beyond the screen, so only the far
            // corners show rounded; a floating one shows all four.
            let floating = g.panel_top > 0.0;
            let top = if floating { g.panel_top } else { -g.radius - g.shadow - 2.0 };
            let skin = self.skin;
            let colour = |Rgba(r, gr, b, a): Rgba, times: f32| rgba(r, gr, b, a * times);

            match &self.panel {
                Some(panel) if panel.fits(left, right) => panel.draw(&rt, &g, left, right),
                _ => self.panel_ink().draw(&rt, left, right),
            }

            // Scrolling: under the pointer, an arrow's end of the panel glows, brightest at the
            // end and fading out smoothly toward the icons (under them), in the panel's own round
            // shape. In the separators' colour: white on most styles, dark on a milky panel. (Made
            // with the layout, in `apply_layout`; here it's only shown as strong as it is now.)
            for (glow_t, glow) in self.arrow_glow.into_iter().zip(&self.arrow_glows) {
                if let Some(glow) = glow.as_ref().filter(|_| glow_t > 0.0) {
                    glow.SetOpacity(glow_t * glow_t * (3.0 - 2.0 * glow_t));
                    rt.FillRoundedRectangle(&round_at(left, top, right, bottom, g.radius), glow);
                }
            }

            let inset = (4.0 * g.scale).round();
            // Scrolling: separators, resting icons and their names show only between the arrows,
            // leaving the room beside them clear. An icon pointed at grows over everything, arrows
            // too, as it does anywhere on the dock, and its glow isn't cut off.
            let scroll = self.layout.scroll;
            // Where they show: between the arrows (see `Layout::view_span`).
            let span = self.layout.view_span();
            let clip = || {
                if scroll.is_some() {
                    rt.PushAxisAlignedClip(&at(span.0, -10_000.0, span.1, 10_000.0), D2D1_ANTIALIAS_MODE_ALIASED);
                }
            };
            let unclip = || {
                if scroll.is_some() {
                    rt.PopAxisAlignedClip();
                }
            };
            let icon_opacity = self.settings.icon_opacity as f32 / 100.0;
            let mut icons = Vec::with_capacity(self.layout.slots.len());
            let dragged = self.drag.as_ref().filter(|drag| drag.child.is_none()).map(|drag| drag.index);
            let into = self.drag.as_ref().and_then(|drag| drag.into);
            // Glows go under every icon, so a glow never tints the icon beside it.
            let peak = skin.glow_peak;
            if let Some(mask) = &glow_mask {
                // Drawing through a mask needs aliased mode (the mask's own edges are soft).
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                for &(index, strength, [r, gr, b]) in &glows {
                    let Some(slot) = self.layout.slot_of(index) else { continue };
                    let item = &self.items[index];
                    let (x, y, size) = self.icon_place(slot, swell.as_ref(), item.bounce(g.bounce));
                    let (cx, cy) = (x + item.shake(6.0 * g.scale) + item.shift + size / 2.0, y + size * (0.5 + item.lift()));
                    // Out to about a third of the icon past its edge; a pulse reaches a little further.
                    let radius = size * (0.85 + 0.12 * item.pulse());
                    brush.SetColor(&rgba(r, gr, b, peak * strength));
                    let area = at(cx - radius, cy - radius, cx + radius, cy + radius);
                    rt.FillOpacityMask(mask, brush, D2D1_OPACITY_MASK_CONTENT_GRAPHICS, Some(&area), None);
                }
                rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            clip();
            for slot in &self.layout.slots {
                if Some(slot.item) == dragged {
                    continue; // it's under the pointer, in its own window
                }
                if slot.separator {
                    let x = (slot.center(&g) + along(slot.item)).floor();
                    brush.SetColor(&colour(skin.divider, 1.0));
                    rt.FillRectangle(&at(x, g.panel_top + inset, x + 1.0, g.panel_h - inset), brush);
                } else {
                    icons.push(slot);
                }
            }
            // An item's icon in its place, `part` as solid as it would be.
            let paint = |index: usize, dest: D2D_RECT_F, part: f32| {
                let item = &self.items[index];
                let size = dest.right - dest.left;
                // The icon opacity setting, rising to solid as the icon grows under the pointer.
                let opacity = (icon_opacity + (1.0 - icon_opacity) * item.hover_t) * part;
                if item.shows_preview() {
                    draw_group_tile(&rt, brush, item, dest, opacity);
                    return;
                }
                let bitmap = if size > g.icon + 0.5 { item.zoom.as_ref().or(item.base.as_ref()) } else { item.base.as_ref() };
                match bitmap {
                    Some(bitmap) => {
                        // Dimmed further: the program is missing and couldn't be repaired.
                        let opacity = if self.missing.contains(&index) { 0.4 * opacity } else { opacity };
                        rt.DrawBitmap(bitmap, Some(&dest), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None)
                    }
                    None => {
                        brush.SetColor(&rgba(1.0, 1.0, 1.0, 0.35 * part));
                        rt.FillRoundedRectangle(&rounded(dest.left, dest.top, dest.right, dest.bottom, size * 0.2), brush);
                    }
                }
            };
            // One icon. `whole`: drawn all of it (one pointed at); otherwise one reaching under an
            // arrow fades as it goes.
            let draw_icon = |slot: &layout::Slot, whole: bool| {
                let item = &self.items[slot.item];
                let (x, y, size) = self.icon_place(slot, swell.as_ref(), item.bounce(g.bounce));
                let x = x + item.shake(6.0 * g.scale) + item.shift;
                let dest = at(x, y, x + size, y + size);
                let part = if whole { 1.0 } else { self.layout.shown_part(x, x + size) };
                if part <= 0.0 {
                    return;
                }
                if into == Some(slot.item) {
                    // The group a dragged icon would go into lights up.
                    let m = 5.0 * g.scale;
                    brush.SetColor(&rgba(0.55, 0.78, 1.0, 0.55));
                    rt.FillRoundedRectangle(&round_at(x - m, y - m, x + size + m, y + size + m, size * 0.25), brush);
                }
                // Moving: turned, stretched or lifted about its own place.
                let moved = item.poses().map(|pose| pose.matrix(g.edge, dest.left, dest.top, size)).reduce(|a, b| a * b);
                if let Some(moved) = moved {
                    rt.SetTransform(&(moved * slid));
                }
                paint(slot.item, dest, part);
                if moved.is_some() {
                    rt.SetTransform(&slid);
                }
            };
            // Enlarged icons are drawn last, so they sit on top of their neighbours instead of
            // under the next icon along (the most enlarged on top of all). Scrolling, they're drawn
            // after the arrows too.
            let grown = |index: usize| swell.as_ref().map_or(self.items[index].hover_t, |swell| swell.grow[index]);
            icons.sort_by(|a, b| grown(a.item).total_cmp(&grown(b.item)));
            let (resting, grown): (Vec<&layout::Slot>, Vec<&layout::Slot>) = icons.into_iter().partition(|slot| scroll.is_none() || self.items[slot.item].hover_t <= 0.0);
            for slot in &resting {
                draw_icon(slot, false);
            }
            unclip();
            // Scrolling: a chevron at each end (‹ › along the dock, up and down on a side), a fine
            // line with round ends, dimmed where it can't go on. On a milky panel (frosted, a light
            // capsule: dark separators) dark; on the others white.
            // (Made with the layout, in `apply_layout`.)
            let on_milk = skin.divider.0 < 0.5;
            if let Some(scroll) = scroll {
                let width = (1.7 * g.scale).max(1.5);
                let arrows = [layout::Arrow::Back, layout::Arrow::Forward];
                for ((glow_t, arrow), chevron) in self.arrow_glow.into_iter().zip(arrows).zip(&self.chevrons) {
                    let Some(chevron) = chevron else { continue };
                    let live = self.layout.can_scroll(arrow, self.scroll_target);
                    // Brighter as its glow comes up.
                    let alpha = scroll.shown * if live { 0.78 + 0.22 * glow_t } else { 0.3 };
                    brush.SetColor(&if on_milk { rgba(0.12, 0.16, 0.24, 0.9 * alpha) } else { rgba(1.0, 1.0, 1.0, alpha) });
                    self.renderer.stroke(chevron, brush, width);
                }
            }
            // An end that can be dragged, under the pointer: a line on it, as tall as the panel is
            // straight there (short of its corners, and of a capsule's round ends).
            let deep = bottom - g.panel_top;
            let tall = (deep - 12.0 * g.scale).min(if g.radius * 2.0 >= deep - 1.0 { 2.0 * (6.0 * g.scale * g.radius).sqrt() } else { f32::MAX });
            for (shown, (from, to)) in self.end_grips.into_iter().zip([(left - g.scale, left + 3.0 * g.scale), (right - 3.0 * g.scale, right + g.scale)]) {
                if shown > 0.0 && tall > 0.0 {
                    let (from, to, middle) = (from.round(), to.round(), g.panel_top + deep / 2.0);
                    let line = |grow: f32| round_at(from - grow, middle - tall / 2.0 - grow, to + grow, middle + tall / 2.0 + grow, (to - from) / 2.0 + grow);
                    brush.SetColor(&rgba(0.0, 0.0, 0.0, 0.3 * shown));
                    rt.FillRoundedRectangle(&line(1.0), brush);
                    brush.SetColor(&if on_milk { rgba(0.12, 0.16, 0.24, 0.9 * shown) } else { rgba(1.0, 1.0, 1.0, shown) });
                    rt.FillRoundedRectangle(&line(0.0), brush);
                }
            }
            for slot in &grown {
                draw_icon(slot, true);
            }
            // Zooming away: a copy of the icon over everything, growing and fading.
            for slot in self.layout.slots.iter().filter(|slot| !slot.separator && Some(slot.item) != dragged) {
                for (larger, shown) in self.items[slot.item].poses().filter_map(|pose| pose.copy) {
                    let (x, y, size) = self.icon_place(slot, swell.as_ref(), 0.0);
                    let x = x + self.items[slot.item].shift;
                    let dest = at(x, y, x + size, y + size);
                    let middle = Vector2 { X: (dest.left + dest.right) / 2.0, Y: (dest.top + dest.bottom) / 2.0 };
                    rt.SetTransform(&(Matrix3x2::scale_around(larger, larger, middle) * slid));
                    paint(slot.item, dest, shown);
                    rt.SetTransform(&slid);
                }
            }
            clip();

            // Under the hovered icon its name; under an icon something is dragged onto, what would
            // happen (shown even with labels off: it's the only sign of what a drop will do).
            let into_text = into.and_then(|g| self.items.get(g)).map(|item| tr!("Move into {group}", group = edit::shown_label_of(&item.cfg)).encode_utf16().collect::<Vec<u16>>());
            // Opening with a double click, after one click: how to open it, where its name goes.
            let hinted = match self.hint {
                Some(Pressed::Item(index)) if self.hovered == Some(index) => Some(index),
                _ => None,
            };
            let hint_text = hinted.map(|_| crate::text::t(DOUBLE_CLICK_HINT).encode_utf16().collect::<Vec<u16>>());
            let onto = self
                .incoming
                .as_ref()
                .and_then(|incoming| incoming.onto.map(|index| (index, &incoming.label)))
                .or(into.zip(into_text.as_ref()))
                .or(hinted.zip(hint_text.as_ref()));
            // With names always shown, the one just left keeps its full name while it shrinks back,
            // fading into its short one.
            let always = self.settings.show_labels && self.settings.always_show_labels;
            let shrinking = || {
                let growing = self.items.iter().enumerate().filter(|(_, item)| item.hover_t > 0.01 && !item.cfg.is_separator());
                growing.max_by(|a, b| a.1.hover_t.total_cmp(&b.1.hover_t)).map(|(index, _)| index)
            };
            let shown = match onto {
                Some((index, text)) => Some((index, text)),
                None => self
                    .hovered
                    .or_else(|| if always { shrinking() } else { None })
                    .filter(|_| self.settings.show_labels)
                    .filter(|&index| !self.group.as_ref().is_some_and(|open| open.index == index)) // its pop-up names it
                    .and_then(|index| self.items.get(index).map(|item| (index, &item.label))),
            };
            // Every icon's name, while names are always shown: from the picture, on the panel under
            // the icons (beside them on a side), each fading out while its own icon is pointed at
            // (its full name shows instead) and dimmed beside it, so that one reads clearly.
            if let Some(names) = &self.names {
                // (The picture's cells keep a pixel round the text for its outline.)
                let top = g.names_top.round() - if g.edge.is_side() { 0.0 } else { 1.0 };
                let open_group = self.group.as_ref().map(|open| open.index);
                let icons: Vec<&layout::Slot> = self.layout.slots.iter().filter(|slot| !slot.separator).collect();
                // Names under the panel: the full name of the icon pointed at goes among them (just
                // past its grown icon), and the names it would run over fade out while it shows.
                let cover = if g.names_h > 0.0 && !g.edge.is_side() {
                    shown.and_then(|(index, text)| {
                        let slot = self.layout.slot_of(index)?;
                        self.text_format.as_ref()?;
                        let half = self.label_width_of(text) / 2.0 + 4.0 * g.scale;
                        let cx = slot.center(&g) + along(index);
                        Some((cx - half, cx + half, self.items[index].hover_t))
                    })
                } else {
                    None
                };
                for (k, slot) in icons.iter().enumerate() {
                    let index = slot.item;
                    if Some(index) == dragged || Some(index) == open_group || shown.is_some_and(|(i, _)| i == index) {
                        continue;
                    }
                    let Some(cell) = names.cell_of.get(index).copied().flatten() else { continue };
                    let item = &self.items[index];
                    let beside = [k.checked_sub(1), Some(k + 1)].into_iter().flatten().filter_map(|n| icons.get(n)).map(|s| self.items[s.item].hover_t).fold(0.0f32, f32::max);
                    let covered = cover.map_or(0.0, |(from, to, t)| {
                        let left = slot.center(&g) + along(index) - names.cell_w / 2.0 + 4.0 * g.scale;
                        let right = left + names.cell_w - 8.0 * g.scale;
                        if right > from && left < to { t } else { 0.0 }
                    });
                    // (Scrolling: it fades with its icon under an arrow.)
                    let part = self.layout.shown_part(slot.center(&g) + item.shift - g.icon / 2.0, slot.center(&g) + item.shift + g.icon / 2.0);
                    // (Magnified, an icon grows over its name, which is gone by half way.)
                    let under = swell.as_ref().map_or(0.0, |swell| (2.0 * swell.grow[index] / (g.hover_icon - g.icon).max(1.0)).min(1.0));
                    let opacity = (1.0 - item.hover_t) * (1.0 - 0.8 * beside) * (1.0 - covered) * (1.0 - under) * part;
                    if opacity <= 0.01 {
                        continue;
                    }
                    let centre = slot.center(&g) + along(index) + item.shake(6.0 * g.scale);
                    let source = rect(cell as f32 * names.cell_w, 0.0, (cell + 1) as f32 * names.cell_w, names.cell_h);
                    // Under (or over) the icons, a cell as wide as a slot; on a side, beside them,
                    // a line as long as there's room for.
                    let dest = if g.edge.is_side() {
                        let start = (centre - names.cell_h / 2.0).round();
                        at(start, top, start + names.cell_h, top + names.cell_w)
                    } else {
                        let left = (centre - names.cell_w / 2.0).round();
                        at(left, top, left + names.cell_w, top + names.cell_h)
                    };
                    rt.DrawBitmap(&names.picture, Some(&dest), opacity, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&source));
                }
            }
            unclip();
            // (Beside the icon on a side: its own format, from the icon outward, cut short.)
            let label_format = if g.edge.is_side() { &self.side_format } else { &self.text_format };
            if let (Some((index, text)), Some(format)) = (shown, label_format) {
                if let Some(slot) = self.layout.slot_of(index) {
                    let item = &self.items[index];
                    let opacity = item.hover_t;
                    // (Just past where the grown icon reaches; magnified, the size under the pointer
                    // changes a little as it goes along, and the name stays level.)
                    let (_, y, size) = layout::icon_rect(&g, slot, item.hover_t, item.bounce(g.bounce));
                    let y = y + item.lift() * size;
                    let cx = swell.as_ref().map_or(slot.center(&g), |swell| (slot.center(&g) + swell.shift[index]).round());
                    let gap = if g.edge.is_side() { SIDE_TEXT_GAP } else { 3.0 };
                    // With every icon's name showing, on top or bottom its full name goes among
                    // them, just past its grown icon (the names it runs over have faded out).
                    let mut text_top = y + size + gap * g.scale;
                    if g.names_h > 0.0 && !g.edge.is_side() {
                        text_top = text_top.max(g.names_top);
                    }
                    let text_top = text_top.round();
                    let area = if g.edge.is_side() {
                        // (A line's height even with names off: drop hints still show.)
                        let line = g.label_h.max((24.0 * self.settings.label_size / 12.5 * g.scale).round());
                        at(cx - line / 2.0, text_top, cx + line / 2.0, text_top + g.label_w)
                    } else {
                        at(cx - 200.0, text_top, cx + 200.0, text_top + g.label_h)
                    };
                    // A thin dark outline keeps white text readable on any wallpaper. (Laid out once,
                    // drawn five times: as drawing the text in that area each time does.)
                    let size = (area.right - area.left, area.bottom - area.top);
                    let laid_out = self.label_layout_of(text, format, g.edge.is_side(), size);
                    let draw_at = |dx: f32, dy: f32| match &laid_out {
                        Some(layout) => rt.DrawTextLayout(Vector2 { X: area.left + dx, Y: area.top + dy }, layout, brush, D2D1_DRAW_TEXT_OPTIONS_NONE),
                        None => {
                            let shifted = rect(area.left + dx, area.top + dy, area.right + dx, area.bottom + dy);
                            rt.DrawText(text, format, &shifted, brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL)
                        }
                    };
                    brush.SetColor(&rgba(0.0, 0.0, 0.0, 0.55 * opacity));
                    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                        draw_at(dx, dy);
                    }
                    brush.SetColor(&rgba(1.0, 1.0, 1.0, opacity));
                    draw_at(0.0, 0.0);
                }
            }
            if let (Some(strip), Some(format)) = (&self.strip, &self.text_format) {
                let radius = 6.0 * g.scale;
                brush.SetColor(&rgba(0.08, 0.08, 0.08, 0.84));
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: strip.rect, radiusX: radius, radiusY: radius }, brush);
                let middle = |r: D2D_RECT_F| {
                    let top = ((r.top + r.bottom - g.label_h) / 2.0).round();
                    rect(r.left, top, r.right, top + g.label_h)
                };
                brush.SetColor(&rgba(1.0, 1.0, 1.0, 1.0));
                match (&self.strip_format, strip.wrapped) {
                    (Some(lines), true) => rt.DrawText(&strip.text, lines, &strip.text_rect, brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL),
                    _ => rt.DrawText(&strip.text, format, &middle(strip.text_rect), brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL),
                }
                if let Some(undo_rect) = strip.undo_rect {
                    brush.SetColor(&rgba(0.52, 0.72, 0.92, 1.0));
                    rt.DrawText(&strip.undo, format, &middle(undo_rect), brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                }
            }
            // How many icons the end being dragged gives, beside it: where the strip goes, kept on
            // the screen.
            if let (Some(note), Some(format)) = (&self.length_note, &self.text_format) {
                let pad = 12.0 * g.scale;
                let width = (self.text_width(&note.text) + 2.0 * pad).round();
                let long = if g.edge.is_side() { g.strip_h } else { width };
                let end = if note.end == layout::End::Near { left } else { right };
                let (from, to) = self.span();
                let (margin, screen) = ((68.0 * g.scale).round(), ((from - self.win_x) as f32 + 4.0, (to - self.win_x) as f32 - 4.0));
                let (first, last) = (screen.0.max(left - margin), screen.1.min(right + margin) - long);
                let start = (end - long / 2.0).min(last).max(first).round();
                let area = if g.edge.is_side() { at(start, g.strip_top, start + long, g.strip_top + width) } else { at(start, g.strip_top, start + long, g.strip_top + g.strip_h) };
                brush.SetColor(&rgba(0.08, 0.08, 0.08, 0.84 * note.shown));
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area, radiusX: 6.0 * g.scale, radiusY: 6.0 * g.scale }, brush);
                brush.SetColor(&rgba(1.0, 1.0, 1.0, note.shown));
                let line_h = self.settings.label_size * 1.4 * g.scale;
                let top = ((area.top + area.bottom - line_h) / 2.0).round();
                rt.DrawText(&note.text, format, &rect(area.left, top, area.right, top + line_h), brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
            }
            rt.SetTransform(&translate(0.0, 0.0));
        }
        self.renderer.end()
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

/// A group without an icon of its own: a rounded tile with its first four items, small.
fn draw_group_tile(rt: &ID2D1DCRenderTarget, brush: &ID2D1SolidColorBrush, item: &Item, area: D2D_RECT_F, opacity: f32) {
    let size = area.right - area.left;
    let radius = size * 0.22;
    let margin = size * 0.13;
    let gap = size * 0.07;
    let cell = (size - 2.0 * margin - gap) / 2.0;
    unsafe {
        brush.SetColor(&rgba(1.0, 1.0, 1.0, 0.30 * opacity));
        rt.FillRoundedRectangle(&rounded(area.left, area.top, area.right, area.bottom, radius), brush);
        brush.SetColor(&rgba(1.0, 1.0, 1.0, 0.70 * opacity));
        rt.DrawRoundedRectangle(&rounded(area.left + 0.5, area.top + 0.5, area.right - 0.5, area.bottom - 0.5, radius), brush, 1.0, None);
        for (k, child) in item.children.iter().filter(|child| !child.cfg.is_separator()).take(4).enumerate() {
            let left = area.left + margin + (k % 2) as f32 * (cell + gap);
            let top = area.top + margin + (k / 2) as f32 * (cell + gap);
            let dest = rect(left, top, left + cell, top + cell);
            match child.preview.as_ref().or(child.icon.as_ref()) {
                Some(bitmap) => rt.DrawBitmap(bitmap, Some(&dest), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None),
                None => {
                    brush.SetColor(&rgba(1.0, 1.0, 1.0, 0.35 * opacity));
                    rt.FillRoundedRectangle(&rounded(left, top, left + cell, top + cell, cell * 0.2), brush);
                }
            }
        }
    }
}

/// Room around the drag image for the remove badge, which sits over the icon's corner.
fn drag_image_pad(size: f32) -> f32 {
    (size * 0.16).ceil()
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

fn rounded(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: rect(left, top, right, bottom), radiusX: radius, radiusY: radius }
}

fn translate(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: x, M32: y }
}

fn point_from_lparam(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    ((v & 0xFFFF) as i16 as i32, (v >> 16) as i16 as i32)
}

/// A copy of the item with its paths resolved against the dock folder, for its icon (a bare name
/// is the program Windows would start).
fn resolved(home: &Home, cfg: &ItemConfig) -> ItemConfig {
    let mut item = cfg.clone();
    item.icon = home.resolve(&cfg.icon);
    item.target = home.resolve_for_icon(cfg.launch_target());
    item
}

fn with_dock<R>(f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    DOCK.with(|cell| cell.try_borrow_mut().ok().and_then(|mut dock| dock.as_mut().map(f)))
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // While a menu is open, the dock is already borrowed; nested messages get default handling.
    let (result, action) = with_dock(|dock| dock.handle(msg, wparam, lparam)).unwrap_or((None, None));
    if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&msg) || msg == WM_CAPTURECHANGED {
        with_dock(|dock| dock.sync_capture());
    }
    run_action(hwnd, action);
    result.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
}

/// An open group's pop-up: its mouse messages go to the dock, which draws it.
unsafe extern "system" fn popup_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize); // never takes the focus, even between groups
    }
    if msg == WM_MOUSEWHEEL {
        with_dock(|dock| dock.popup_wheel(wparam));
        return LRESULT(0);
    }
    let (result, action) = with_dock(|dock| dock.handle_popup(msg, lparam)).unwrap_or((None, None));
    if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&msg) || msg == WM_CAPTURECHANGED {
        with_dock(|dock| dock.sync_capture());
    }
    if let Some(dock) = with_dock(|dock| dock.hwnd).flatten() {
        run_action(dock, action);
    }
    result.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
}

/// What a click asked for, done outside the dock's borrow. `hwnd`: the dock's window.
fn run_action(hwnd: HWND, action: Option<Action>) {
    match action {
        Some(Action::Launch(item, index, generation)) => {
            if let Some(home) = with_dock(|dock| dock.home.clone()) {
                let notify = launch::Notify::new(hwnd, WM_APP_HEAL, WM_APP_LAUNCH_FAILED, index, generation);
                launch::launch(&item, &home, Some(notify));
            }
        }
        Some(Action::Menu(pt, item)) => show_menu(hwnd, pt, item),
        Some(Action::ChildMenu(pt, group, child)) => show_child_menu(hwnd, pt, group, child),
        Some(Action::FolderMenu(pt, index, level, k)) => show_folder_menu(hwnd, pt, index, level, k),
        Some(Action::TrayMenu(pt)) => show_tray_menu(hwnd, pt),
        Some(Action::Error(message)) => show_error(&message),
        Some(Action::FileError(message)) => system::warning(message),
        Some(Action::ConfirmReplace(index, label, new)) => confirm_replace(index, &label, &new),
        Some(Action::TestModal(seconds)) => {
            log_info!("TEST a message loop of its own for {seconds} s, as an open menu has");
            let until = Instant::now() + Duration::from_secs(seconds);
            let mut msg = MSG::default();
            unsafe {
                while Instant::now() < until {
                    let _ = MsgWaitForMultipleObjectsEx(None, 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        if msg.message == WM_QUIT {
                            PostQuitMessage(msg.wParam.0 as i32);
                            return;
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            log_info!("TEST message loop done");
        }
        None => {}
    }
}

/// Why a folder shows nothing, in words, for its pop-up.
fn failure_words(failure: folder::Failure, name: &str) -> String {
    match failure {
        folder::Failure::Gone => tr!("{folder} isn't there any more", folder = name).to_string(),
        folder::Failure::Unreachable => tr!("{folder} can't be reached", folder = name).to_string(),
        folder::Failure::Denied => tr!("Windows didn't allow opening {folder}", folder = name).to_string(),
        folder::Failure::Other => tr!("{folder} couldn't be opened", folder = name).to_string(),
    }
}

/// One thing in a folder, as a pop-up's item: its name, what it opens, its icon's sources.
fn child_of(name: String, target: String, sources: Vec<IconSource>) -> Child {
    Child { label: name.encode_utf16().collect(), cfg: ItemConfig::new(name, target), sources, icon: None, preview: None }
}

/// What's in a folder as a pop-up's items, and which of them are folders.
fn folder_children(entries: &[folder::Entry], network: bool) -> (Vec<Child>, Vec<bool>) {
    let children = entries.iter().map(|e| child_of(e.name.clone(), e.path.to_string_lossy().into_owned(), folder::icon_sources(e, network))).collect();
    (children, entries.iter().map(|e| e.is_dir).collect())
}

/// One icon asked for, and one picture kept, for all the items that show the same one (a folder
/// of 140 PDFs needs one): the items sharing each, by the first of them, and what to ask for, in
/// order (so the first ones in sight come first).
fn icon_asks(children: &[Child]) -> (HashMap<usize, Vec<usize>>, Vec<(usize, Vec<IconSource>)>) {
    let mut first_with: HashMap<&[IconSource], usize> = HashMap::new();
    let mut shared: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, c) in children.iter().enumerate() {
        let first = *first_with.entry(c.sources.as_slice()).or_insert(k);
        shared.entry(first).or_default().push(k);
    }
    let mut asks: Vec<(usize, Vec<IconSource>)> = shared.keys().map(|&k| (k, children[k].sources.clone())).collect();
    asks.sort_by_key(|(k, _)| *k);
    (shared, asks)
}

/// Right-click on something in a folder's pop-up: open it, or show where it is. What's in the
/// folder is changed in File Explorer, not here.
fn show_folder_menu(hwnd: HWND, pt: POINT, index: usize, level: usize, k: usize) {
    let facts = with_dock(|dock| {
        let f = dock.group.as_ref()?.folder.as_ref()?;
        let last = level == 0 && f.capped && k + 1 == f.dirs.len();
        let (_, target, _) = dock.list_entry(level, k)?;
        dock.menu_open = true;
        Some((target.to_string_lossy().into_owned(), last))
    })
    .flatten();
    let Some((target, last)) = facts else { return };
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            with_dock(|dock| dock.menu_open = false);
            return;
        };
        let _ = AppendMenuW(menu, MF_STRING, FOLDER_OPEN, &wtr!("Open"));
        if !last {
            let _ = AppendMenuW(menu, MF_STRING, FOLDER_LOCATION, &wtr!("Open file location"));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &wtr!("What's in the folder: change it in File Explorer"));
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0 | TPM_TOPALIGN.0 | TPM_LEFTALIGN.0;
        let choice = TrackPopupMenuEx(menu, flags, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        choice.0 as usize
    };
    with_dock(|dock| dock.menu_open = false);
    match choice {
        FOLDER_OPEN => {
            log_info!("menu: Open (in a folder)");
            let action = with_dock(|dock| if level == 0 { dock.folder_click(index, k, true) } else { dock.list_click(level, k, true) }).flatten();
            run_action(hwnd, action);
        }
        FOLDER_LOCATION => {
            log_info!("menu: Open file location (in a folder)");
            if let Err(e) = system::open_location(&target) {
                show_error(&e);
            }
        }
        _ => {}
    }
}

/// A folder pop-up's menu (`show_folder_menu`).
const FOLDER_OPEN: usize = 1;
const FOLDER_LOCATION: usize = 2;

/// Right-click on an item in a group's pop-up: take it out onto the dock, remove it, or open its
/// properties.
fn show_child_menu(hwnd: HWND, pt: POINT, group: usize, child: usize) {
    let facts = with_dock(|dock| {
        let item = dock.items.get(group)?;
        let inner = item.children.get(child)?;
        dock.menu_open = true;
        Some((edit::label_of(&inner.cfg), edit::label_of(&item.cfg), edit::shown_label_of(&inner.cfg), edit::shown_label_of(&item.cfg), dock.settings.locked, dock.mode))
    })
    .flatten();
    let Some((label, group_label, shown, shown_group, locked, mode)) = facts else { return };
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            with_dock(|dock| dock.menu_open = false);
            return;
        };
        // Nothing to offer that could only fail: say why instead.
        let why = match mode {
            Mode::SafeStart => Some(tr!("Your dock's file has an error (right-click the dock to restore it)")),
            Mode::ReadOnly => Some(tr!("Your dock's file is from a newer Desktop Dock: it's used as it is")),
            Mode::Normal if locked => Some(tr!("Icons are locked (right-click the dock to unlock)")),
            Mode::Normal => None,
        };
        match why {
            Some(why) => {
                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(why));
            }
            None => {
                let take_out = tr!("Take {name} out of {group}", name = shown, group = shown_group);
                let _ = AppendMenuW(menu, MF_STRING, CHILD_TAKE_OUT, &HSTRING::from(take_out.replace('&', "&&")));
                let _ = AppendMenuW(menu, MF_STRING, CHILD_REMOVE, &HSTRING::from(tr!("Remove {name}", name = shown).replace('&', "&&")));
            }
        }
        if mode == Mode::Normal {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CHILD_PROPERTIES, &wtr!("Properties..."));
        }
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0 | TPM_TOPALIGN.0 | TPM_LEFTALIGN.0;
        let choice = TrackPopupMenuEx(menu, flags, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        choice.0 as usize
    };
    with_dock(|dock| dock.menu_open = false);
    if let Some(name) = child_menu_name(choice) {
        log_info!("menu: {name} ({label} in {group_label})");
    }
    let result = match choice {
        CHILD_TAKE_OUT => with_dock(|dock| dock.take_out(group, child, &label, &group_label)),
        CHILD_REMOVE => with_dock(|dock| dock.remove_child(group, child, &label, &group_label)),
        CHILD_PROPERTIES => {
            if let Some(home) = with_dock(|dock| dock.home.clone()) {
                open_window(&home, &["--properties".into(), group.to_string(), "--child".into(), child.to_string()]);
            }
            None
        }
        _ => None,
    };
    if let Some(Err(message)) = result {
        show_error(&message);
    }
}

/// The right-click menu. Put back comes first (harmless); item actions appear only
/// for the item that was right-clicked, never first under the pointer: in particular "Empty
/// Recycle Bin" only on the Recycle Bin.
fn show_menu(hwnd: HWND, pt: POINT, item: Option<usize>) {
    struct Facts {
        safe_start: bool,
        /// Changes can be saved (not in safe start, nor with a newer version's dock.toml): the
        /// menu offers no edit that could only fail.
        editable: bool,
        on_bin: bool,
        /// The right-clicked item: its index and label.
        target: Option<(usize, String)>,
        /// What it's called on screen.
        target_name: String,
        /// Recently removed, newest first: id and menu text.
        removed: Vec<(String, String)>,
        locked: bool,
        auto_hide: bool,
        /// The right-clicked item's kind.
        kind: Option<Kind>,
        has_bin: bool,
        count: usize,
        /// The groups on the dock: index, label and what each is called on screen.
        groups: Vec<(usize, String, String)>,
        /// The right-clicked item's file or folder, if it's one that's there (Open file location).
        location: Option<String>,
    }
    let facts = with_dock(|dock| {
        dock.menu_open = true;
        let picked = item.and_then(|i| dock.items.get(i).map(|it| (i, it)));
        let today = removed_date_today();
        Facts {
            safe_start: dock.mode == Mode::SafeStart,
            editable: dock.mode == Mode::Normal,
            locked: dock.settings.locked,
            auto_hide: dock.settings.auto_hide,
            kind: picked.map(|(_, it)| it.cfg.kind),
            has_bin: dock.items.iter().any(|it| it.cfg.kind == Kind::RecycleBin),
            groups: dock.items.iter().enumerate().filter(|(_, it)| it.cfg.kind == Kind::Group).map(|(i, it)| (i, edit::label_of(&it.cfg), edit::shown_label_of(&it.cfg))).collect(),
            // On a server, it isn't asked (one switched off kept the dock waiting 15 s): there
            // unless the dock's own look, in the background, found it missing.
            location: picked
                .filter(|(_, it)| it.cfg.kind == Kind::App)
                .map(|(i, it)| (i, places::on_disk(&dock.home, it.cfg.launch_target())))
                .filter(|(i, path)| if places::on_network(path) { !dock.missing.contains(i) } else { std::path::Path::new(path).exists() })
                .map(|(_, path)| path),
            count: dock.items.len(),
            on_bin: picked.is_some_and(|(_, it)| it.cfg.kind == Kind::RecycleBin),
            target: picked.map(|(i, it)| (i, edit::label_of(&it.cfg))),
            target_name: picked.map(|(_, it)| edit::shown_label_of(&it.cfg)).unwrap_or_default(),
            removed: dock
                .removed
                .as_ref()
                .map(|r| r.list())
                .unwrap_or_default()
                .into_iter()
                .take(PUT_BACK_SHOWN)
                .map(|entry| {
                    // Today's by their time, older ones by their date, as Windows writes them.
                    let when = crate::text::time_or_day(&entry.removed_at, &today);
                    (entry.removed_at, format!("{}\t{when}", entry.label))
                })
                .collect(),
        }
    });
    let Some(facts) = facts else { return };
    let places = places::all();
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            with_dock(|dock| dock.menu_open = false); // or the dock would never hide again
            return;
        };
        // `open`: the current section has entries, so the next section starts with a line.
        let mut open = false;
        let item = |flags, id: usize, text: &str, open: &mut bool| {
            let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text.replace('&', "&&"))); // & would underline
            *open = true;
        };
        let separate = |open: &mut bool| {
            if *open {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                *open = false;
            }
        };
        if facts.safe_start {
            item(MF_STRING, MENU_RESTORE, tr!("Restore last working version"), &mut open);
        }
        // The right-clicked item. (Changing the dock: not while locked, a locked dock doesn't change;
        // not at all when changes can't be saved.)
        let changeable = facts.editable && !facts.locked;
        separate(&mut open);
        if facts.on_bin {
            item(MF_STRING, MENU_EMPTY_BIN, tr!("Empty Recycle Bin"), &mut open);
        }
        if facts.location.is_some() {
            item(MF_STRING, MENU_OPEN_LOCATION, tr!("Open file location"), &mut open);
        }
        if changeable && facts.kind.is_some_and(|kind| kind != Kind::Separator) {
            item(MF_STRING, MENU_ICON_CHOOSE, tr!("Change icon..."), &mut open);
        }
        // Groups: put an item in one (or make a new one with it), or ungroup a group.
        if changeable && matches!(facts.kind, Some(Kind::App | Kind::RecycleBin)) {
            if let Ok(sub) = CreatePopupMenu() {
                for (k, (_, _, name)) in facts.groups.iter().enumerate() {
                    let _ = AppendMenuW(sub, MF_STRING, MENU_TO_GROUP + k, &HSTRING::from(name.replace('&', "&&")));
                }
                if !facts.groups.is_empty() {
                    let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                }
                let _ = AppendMenuW(sub, MF_STRING, MENU_NEW_GROUP, &wtr!("New group"));
                item(MF_POPUP, sub.0 as usize, tr!("Move to group"), &mut open);
            }
        }
        if changeable && facts.kind == Some(Kind::Group) {
            item(MF_STRING, MENU_UNGROUP, tr!("Ungroup"), &mut open);
        }
        if facts.editable && facts.kind.is_some_and(|kind| kind != Kind::Separator) {
            item(MF_STRING, MENU_PROPERTIES, tr!("Properties..."), &mut open);
        }
        if facts.target.is_some() && facts.editable && !facts.locked {
            item(MF_STRING, MENU_REMOVE, &tr!("Remove {name}", name = facts.target_name), &mut open);
        }
        // Bringing things onto the dock: new ones, or ones taken off (Put back: also while locked,
        // as it only undoes a removal).
        separate(&mut open);
        if changeable {
            if let Ok(sub) = CreatePopupMenu() {
                let _ = AppendMenuW(sub, MF_STRING, MENU_ADD_FILES, &wtr!("File..."));
                let _ = AppendMenuW(sub, MF_STRING, MENU_ADD_FOLDER, &wtr!("Folder..."));
                let _ = AppendMenuW(sub, MF_STRING, MENU_ADD_SEPARATOR, &wtr!("Separator"));
                if !facts.has_bin {
                    // Windows' own name for it (and the new item's).
                    let _ = AppendMenuW(sub, MF_STRING, MENU_ADD_BIN, &HSTRING::from(places::recycle_bin_name().replace('&', "&&")));
                }
                if let Ok(windows) = CreatePopupMenu() {
                    for (k, place) in places.iter().enumerate() {
                        match place {
                            Some(place) => {
                                let _ = AppendMenuW(windows, MF_STRING, MENU_ADD_WINDOWS + k, &HSTRING::from(place.name.replace('&', "&&")));
                            }
                            None => {
                                let _ = AppendMenuW(windows, MF_SEPARATOR, 0, PCWSTR::null());
                            }
                        }
                    }
                    let _ = AppendMenuW(sub, MF_POPUP, windows.0 as usize, &wtr!("Windows item"));
                }
                item(MF_POPUP, sub.0 as usize, tr!("Add"), &mut open);
            }
        }
        if facts.editable && !facts.removed.is_empty() {
            if let Ok(sub) = CreatePopupMenu() {
                for (k, (_, text)) in facts.removed.iter().enumerate() {
                    let _ = AppendMenuW(sub, MF_STRING, MENU_PUT_BACK + k, &HSTRING::from(text.replace('&', "&&")));
                }
                item(MF_POPUP, sub.0 as usize, tr!("Put back"), &mut open);
            }
        }
        // The dock itself. Everything else (its file, folder, Start with Windows) is in its settings.
        separate(&mut open);
        if facts.editable {
            let lock_flags = if facts.locked { MF_STRING | MF_CHECKED } else { MF_STRING };
            item(lock_flags, MENU_LOCK, tr!("Lock icons"), &mut open);
            let hide_flags = if facts.auto_hide { MF_STRING | MF_CHECKED } else { MF_STRING };
            item(hide_flags, MENU_AUTO_HIDE, tr!("Hide automatically"), &mut open);
        }
        item(MF_STRING, MENU_SETTINGS, tr!("Dock settings..."), &mut open);
        separate(&mut open);
        item(MF_STRING, MENU_EXIT, tr!("Exit Desktop Dock"), &mut open);
        // Required for the menu to close when clicking elsewhere (documented TrackPopupMenu quirk).
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0 | TPM_TOPALIGN.0 | TPM_LEFTALIGN.0;
        let choice = TrackPopupMenuEx(menu, flags, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu); // and its submenus with it
        choice.0 as usize
    };
    with_dock(|dock| dock.menu_open = false);
    if let Some(name) = menu_name(choice) {
        log_info!("menu: {name}"); // a breadcrumb for anything that happens next
    }
    let result = match choice {
        MENU_REMOVE => facts.target.as_ref().and_then(|(index, label)| with_dock(|dock| dock.remove_item(*index, label))),
        MENU_LOCK => with_dock(|dock| dock.set_locked(!facts.locked)),
        MENU_AUTO_HIDE => with_dock(|dock| dock.set_auto_hide(!facts.auto_hide)),
        MENU_NEW_GROUP => facts.target.as_ref().and_then(|(index, label)| with_dock(|dock| dock.new_group(*index, label))),
        MENU_UNGROUP => facts.target.as_ref().and_then(|(index, label)| with_dock(|dock| dock.ungroup(*index, label))),
        _ if choice >= MENU_TO_GROUP && choice < MENU_TO_GROUP + facts.groups.len() => {
            let (group, group_label, _) = facts.groups[choice - MENU_TO_GROUP].clone();
            facts.target.as_ref().and_then(|(index, label)| with_dock(|dock| dock.move_into_group(*index, label, group, &group_label)))
        }
        _ if (MENU_ADD_WINDOWS..MENU_ADD_WINDOWS + places.len()).contains(&choice) => {
            // In after the right-clicked item, or at the end.
            let gap = facts.target.as_ref().map_or(facts.count, |(index, _)| index + 1);
            let place = places[choice - MENU_ADD_WINDOWS].clone();
            place.and_then(|place| with_dock(|dock| dock.add_items(gap, &[place])))
        }
        MENU_ADD_FILES | MENU_ADD_FOLDER | MENU_ADD_SEPARATOR | MENU_ADD_BIN => {
            // In after the right-clicked item, or at the end.
            let gap = facts.target.as_ref().map_or(facts.count, |(index, _)| index + 1);
            with_dock(|dock| match choice {
                MENU_ADD_FILES => dock.start_pick(Pick::Files, String::new(), Purpose::Add(gap)),
                MENU_ADD_FOLDER => dock.start_pick(Pick::Folder, String::new(), Purpose::Add(gap)),
                MENU_ADD_SEPARATOR => {
                    let mut separator = ItemConfig::default();
                    separator.kind = Kind::Separator;
                    dock.add_items(gap, &[separator])
                }
                _ => {
                    let mut bin = ItemConfig::new(places::recycle_bin_name(), "");
                    bin.kind = Kind::RecycleBin;
                    dock.add_items(gap, &[bin])
                }
            })
        }
        _ if (MENU_PUT_BACK..MENU_PUT_BACK + PUT_BACK_SHOWN).contains(&choice) => {
            let id = facts.removed.get(choice - MENU_PUT_BACK).map(|(id, _)| id.clone());
            id.and_then(|id| with_dock(|dock| dock.put_back(&id)))
        }
        _ => None,
    };
    if let Some(Err(message)) = result {
        show_error(&message);
    }
    match choice {
        MENU_RESTORE => {
            if let Some(Err(message)) = with_dock(|dock| dock.restore_last_good()) {
                show_error(&message);
            }
        }
        MENU_EMPTY_BIN => {
            // Windows shows its usual confirmation. Afterwards, re-check so the icon updates.
            let hwnd_value = hwnd.0 as isize;
            std::thread::spawn(move || unsafe {
                match launch::empty_recycle_bin() {
                    Ok(()) => log_info!("Recycle Bin emptied"),
                    // No to Windows' question, or nothing in it.
                    Err(e) => log_info!("Recycle Bin not emptied ({})", e.message()),
                }
                let _ = PostMessageW(Some(HWND(hwnd_value as *mut std::ffi::c_void)), WM_APP_RECHECK_BIN, WPARAM(0), LPARAM(0));
            });
        }
        MENU_OPEN_LOCATION => {
            if let Some(path) = facts.location.as_deref() {
                match system::open_location(path) {
                    Ok(()) => log_info!("opened the file location of {path}"),
                    Err(message) => show_error(&message),
                }
            }
        }
        MENU_SETTINGS | MENU_PROPERTIES | MENU_ICON_CHOOSE => {
            // The icon picker is in the settings process (its own, like the windows).
            let open = match (choice, &facts.target) {
                (MENU_PROPERTIES, Some((index, _))) => vec!["--properties".to_string(), index.to_string()],
                (MENU_ICON_CHOOSE, Some((index, _))) => vec!["--properties".to_string(), index.to_string(), "--icon".to_string()],
                _ => vec!["--settings".to_string()],
            };
            if let Some(home) = with_dock(|dock| dock.home.clone()) {
                open_window(&home, &open);
            }
        }
        MENU_EXIT => unsafe { PostQuitMessage(0) },
        _ => {}
    }
}

/// The tray icon's menu: bring the dock out, then the same as the end of the dock's own menu
/// (Lock icons and Hide automatically only when changes can be saved, Dock settings, Exit).
fn show_tray_menu(hwnd: HWND, pt: POINT) {
    let Some((editable, locked, auto_hide)) = with_dock(|dock| {
        dock.menu_open = true;
        (dock.mode == Mode::Normal, dock.settings.locked, dock.settings.auto_hide)
    }) else {
        return;
    };
    let choice = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            with_dock(|dock| dock.menu_open = false);
            return;
        };
        let item = |flags, id: usize, text: &str| {
            let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text.replace('&', "&&")));
        };
        let line = || {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        };
        item(MF_STRING, MENU_SHOW_DOCK, tr!("Show the dock"));
        let _ = SetMenuDefaultItem(menu, MENU_SHOW_DOCK as u32, 0); // what a click does: in bold
        line();
        if editable {
            item(if locked { MF_STRING | MF_CHECKED } else { MF_STRING }, MENU_LOCK, tr!("Lock icons"));
            item(if auto_hide { MF_STRING | MF_CHECKED } else { MF_STRING }, MENU_AUTO_HIDE, tr!("Hide automatically"));
        }
        item(MF_STRING, MENU_SETTINGS, tr!("Dock settings..."));
        line();
        item(MF_STRING, MENU_EXIT, tr!("Exit Desktop Dock"));
        // Opening away from the screen's edges the icon is near (the taskbar's corner).
        let screen = system::screen_at(pt.x, pt.y);
        let lower = screen.is_some_and(|s| pt.y > (s.top + s.bottom) / 2);
        let righter = screen.is_some_and(|s| pt.x > (s.left + s.right) / 2);
        let flags = TPM_RETURNCMD.0
            | TPM_RIGHTBUTTON.0
            | if lower { TPM_BOTTOMALIGN.0 } else { TPM_TOPALIGN.0 }
            | if righter { TPM_RIGHTALIGN.0 } else { TPM_LEFTALIGN.0 };
        // Required for the menu to close when clicking elsewhere (documented TrackPopupMenu quirk).
        let _ = SetForegroundWindow(hwnd);
        let choice = TrackPopupMenuEx(menu, flags, pt.x, pt.y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        choice.0 as usize
    };
    with_dock(|dock| dock.menu_open = false);
    if let Some(name) = menu_name(choice) {
        log_info!("tray menu: {name}");
    }
    let result = match choice {
        MENU_SHOW_DOCK => {
            with_dock(|dock| dock.summon(false));
            None
        }
        MENU_LOCK => with_dock(|dock| dock.set_locked(!locked)),
        MENU_AUTO_HIDE => with_dock(|dock| dock.set_auto_hide(!auto_hide)),
        MENU_SETTINGS => {
            if let Some(home) = with_dock(|dock| dock.home.clone()) {
                open_window(&home, &["--settings".to_string()]);
            }
            None
        }
        MENU_EXIT => {
            unsafe { PostQuitMessage(0) };
            None
        }
        _ => None,
    };
    if let Some(Err(message)) = result {
        show_error(&message);
    }
}

/// Today's date as Recently removed writes it, to show today's removals by time only.
fn removed_date_today() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
/// The group pop-up's menu (`show_child_menu`).
const CHILD_TAKE_OUT: usize = 1;
const CHILD_REMOVE: usize = 2;
const CHILD_PROPERTIES: usize = 3;

/// What the group pop-up's menu entry is called, for the log (and the feature inventory).
pub(crate) fn child_menu_name(choice: usize) -> Option<&'static str> {
    Some(match choice {
        CHILD_TAKE_OUT => "Take out",
        CHILD_REMOVE => "Remove",
        CHILD_PROPERTIES => "Properties",
        _ => return None,
    })
}

/// What the dock's menu entry is called, for the log (and the feature inventory).
pub(crate) fn menu_name(choice: usize) -> Option<&'static str> {
    Some(match choice {
        MENU_EXIT => "Exit",
        MENU_RESTORE => "Restore last working version",
        MENU_EMPTY_BIN => "Empty Recycle Bin",
        MENU_REMOVE => "Remove",
        MENU_LOCK => "Lock icons",
        MENU_AUTO_HIDE => "Hide automatically",
        MENU_SHOW_DOCK => "Show the dock",
        MENU_ICON_CHOOSE => "Change icon",
        MENU_ADD_FILES => "Add file",
        MENU_ADD_FOLDER => "Add folder",
        MENU_ADD_SEPARATOR => "Add separator",
        MENU_ADD_BIN => "Add Recycle Bin",
        _ if (MENU_ADD_WINDOWS..MENU_ADD_WINDOWS + 100).contains(&choice) => "Add Windows item",
        MENU_SETTINGS => "Dock settings",
        MENU_PROPERTIES => "Properties",
        MENU_NEW_GROUP => "New group",
        MENU_UNGROUP => "Ungroup",
        MENU_OPEN_LOCATION => "Open file location",
        _ if choice >= MENU_TO_GROUP => "Move to group",
        _ if (MENU_PUT_BACK..MENU_PUT_BACK + PUT_BACK_SHOWN).contains(&choice) => "Put back",
        _ => return None,
    })
}

/// Opens the settings window or an item's properties window (each its own process, see
/// settings.rs). If one is already open, that one comes forward instead.
fn open_window(home: &Home, which: &[String]) {
    let Ok(exe) = std::env::current_exe() else { return };
    let mut command = std::process::Command::new(exe);
    command.args(which).arg("--home").arg(&home.dir);
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY); // so the window can come to the front
    }
    if let Err(e) = command.spawn() {
        log_warn!("couldn't open {}: {e}", which.join(" "));
        show_error(&tr!("Couldn't open Dock settings: {error}", error = e));
    }
}

/// The one question the dock asks about a drop: replace a program with the one dropped on it
/// (an update that left a new desktop shortcut, say). Asked after the drop has finished, so
/// Explorer isn't waiting.
fn confirm_replace(index: usize, label: &str, new: &ItemConfig) {
    let shown = with_dock(|dock| dock.shown_as(Spot::dock(index), label)).unwrap_or_else(|| label.to_string());
    let text = tr!(
        "Replace {name} with {program}?\n\n{target}\n\nIt keeps its place, name and icon. You can undo this on the dock for a few seconds.",
        name = shown,
        program = edit::shown_label_of(new),
        target = new.target
    );
    let answer = system::message_box(&text, "Desktop Dock", MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST);
    if answer != IDYES {
        log_info!("kept {label} (replace declined)");
        return;
    }
    if let Some(Err(message)) = with_dock(|dock| dock.replace_program(index, label, new)) {
        show_error(&message);
    }
}
/// Reports a problem without changing anything (the dock keeps its current setup) and without
/// blocking the dock.
fn show_error(message: &str) {
    system::warning(message.to_string());
}

/// Windows' drag and drop, for the dock and its drop zone. The shell work of reading what was
/// dropped happens outside the dock's borrow.
fn on_drop(event: drop::Event, from_zone: bool) -> bool {
    match event {
        drop::Event::Enter(_, pt) => {
            let accepted = with_dock(|dock| dock.drop_enter(pt, from_zone)).unwrap_or(false);
            log_info!("a drag arrived over the {} ({})", if from_zone { "drop zone" } else { "dock" }, if accepted { "welcome" } else { "not here" });
            accepted
        }
        drop::Event::Over(pt) => with_dock(|dock| dock.drop_over(pt)).unwrap_or(false),
        drop::Event::Leave => {
            with_dock(|dock| dock.drop_leave());
            log_info!("the drag left the {}", if from_zone { "drop zone" } else { "dock" });
            false
        }
        drop::Event::Drop(data, _) => {
            let Some(home) = with_dock(|dock| dock.home.clone()) else { return false };
            let dropped = drop::read(data, &home);
            log_info!("dropped on the {}: {} item(s), {} file(s)", if from_zone { "drop zone" } else { "dock" }, dropped.items.len(), dropped.paths.len());
            match with_dock(|dock| dock.drop_items(dropped)) {
                Some(Ok(added)) => added,
                Some(Err(message)) => {
                    show_error(&message);
                    false
                }
                None => false,
            }
        }
    }
}

/// The drop zone: a thin strip along the top edge, all but invisible (alpha 1 of 255, which
/// still counts for drag and drop), shown only while a button is held near the edge.
fn create_drop_zone() -> Result<HWND> {
    unsafe extern "system" fn plain(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("DesktopDockDropZone");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(plain),
            hInstance: instance.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let zone = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class_name,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        SetLayeredWindowAttributes(zone, COLORREF(0), 1, LWA_ALPHA)?;
        Ok(zone)
    }
}
/// The small window that carries a dragged icon under the pointer: layered, click-through (so
/// the dock still gets the mouse), never activated. Made hidden at start and reused.
/// The window an open group's pop-up shows in: layered, never activated, owned by the dock.
fn create_popup_window(owner: HWND) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("DesktopDockGroup");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(popup_wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class_name,
            w!("Desktop Dock group"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(owner),
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn create_drag_window() -> Result<HWND> {
    unsafe extern "system" fn plain(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("DesktopDockDragImage");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(plain),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class_name,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}
/// The dock's window: layered (per-pixel transparency), always on top, never takes focus,
/// no taskbar button. Created hidden.
fn create_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("DesktopDock");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class_name,
            w!("Desktop Dock"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

pub fn run(opened: store::Opened, store: Store, home: Home, started: Instant, safe_mode: bool, first_run: bool) -> Result<()> {
    unsafe {
        let hwnd = create_window()?;
        // Names the watchdog on the window, for the About page's memory figure.
        let watchdog = crate::WATCHDOG_PID.load(std::sync::atomic::Ordering::Relaxed);
        if watchdog != 0 {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetPropW(hwnd, system::WATCHDOG_PROP, Some(HANDLE(watchdog as usize as *mut std::ffi::c_void)));
        }

        // A file that couldn't be read as the dock started is usually held for a moment by
        // another program: its notice waits, and is never shown if the file frees up soon.
        let mut held_notice = None;
        match opened.notice {
            Some(notice) if opened.unreadable => held_notice = Some(notice),
            Some(notice) => system::notice(notice),
            None => {}
        }
        // Only rights the rest of the desktop doesn't have are worth a notice: where every
        // program runs as administrator, there's no other way to start the dock, and drops work.
        match system::rights() {
            system::Rights::Normal => {}
            system::Rights::AboveDesktop => {
                log_warn!("running as administrator, unlike the rest of the desktop (started with Run as administrator, or by a program running as administrator)");
                system::notice(
                    tr!("Desktop Dock is running as administrator, so everything it opens runs as administrator too, and Windows won't let you drag files onto it.\n\nStart it the normal way (not \"Run as administrator\") to avoid this.")
                        .into(),
                );
            }
            system::Rights::LikeDesktop => log_info!(
                "running as administrator, like the rest of the desktop (as when User Account Control is off, or on Windows' built-in Administrator account): files can still be dropped onto the dock, so no notice"
            ),
        }
        let mut dock = Dock::new(Some(hwnd), opened.parsed.config, home, Some(store), opened.mode)?;
        if opened.unreadable {
            dock.watch = ChangeWatch::new(None); // read it as soon as it can be
            dock.unreadable_since = Some(started);
            dock.start_notice = held_notice;
            dock.start_timer(TIMER_READ_RETRY, READ_RETRY_MS);
        }
        dock.safe_mode = safe_mode;
        if first_run {
            dock.start_timer(TIMER_WELCOME, WELCOME_AFTER_MS);
        }
        dock.apply_hotkey();
        dock.apply_tray();
        dock.removed = Some(Removed::new(&dock.home));
        dock.drag_window = create_drag_window().inspect_err(|e| log_warn!("no drag window: {}", e.message())).ok();
        dock.popup_window = create_popup_window(hwnd).inspect_err(|e| log_warn!("no group window: {}", e.message())).ok();
        // Dropping files, apps and links onto the dock (and onto the drop zone, while it's hidden).
        if let Err(e) = OleInitialize(None) {
            log_warn!("drag and drop unavailable: {}", e.message());
        } else {
            if let Err(e) = RegisterDragDrop(hwnd, &drop::DropTarget::create(false, on_drop)) {
                log_warn!("the dock can't take drops: {}", e.message());
            }
            dock.drop_zone = create_drop_zone().inspect_err(|e| log_warn!("no drop zone: {}", e.message())).ok();
            if let Some(zone) = dock.drop_zone {
                if let Err(e) = RegisterDragDrop(zone, &drop::DropTarget::create(true, on_drop)) {
                    log_warn!("the drop zone can't take drops: {}", e.message());
                }
            }
        }
        dock.reduced_motion = !system::animations_enabled();
        dock.taskbar_created = system::taskbar_created_message();
        dock.folder_watch = system::watch_folder(&dock.home.dir);
        dock.start_timer(TIMER_HEALTH, HEALTH_EVERY_MS);
        dock.schedule_update_check(true);
        dock.icons = Some(IconWorker::start(&dock.home, hwnd, WM_APP_ICONS, safe_mode));
        dock.relayout();
        dock.watch_bin();
        dock.check_recycle_bin();
        dock.start_heal();
        // Start shown for a moment so it's obvious the dock is running, then tuck away.
        dock.reveal = 1.0;
        dock.reveal_target = 1.0;
        dock.linger_until = Some(Instant::now() + LINGER_AT_START);
        dock.render();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        log_info!(
            "ready: {} items shown {} ms after start (icons arrive as they load)",
            dock.items.len(),
            started.elapsed().as_millis()
        );
        dock.started = Some(started);
        dock.window_visible = true;
        dock.set_poll(50);
        let folder_watch = dock.folder_watch;
        DOCK.with(|cell| *cell.borrow_mut() = Some(dock));
        // Lock/unlock and display on/off messages (pause polling while nobody can see the dock).
        system::watch_presence(hwnd);
        // Started while locked (the watchdog restarted it, say): no lock message will come.
        with_dock(|dock| {
            dock.presence.correct(system::session_state(), false);
            dock.apply_presence();
        });

        let drop_zone = with_dock(|dock| dock.drop_zone).flatten();
        message_loop(folder_watch);
        with_dock(Dock::finish_saves);
        let _ = RevokeDragDrop(hwnd);
        if let Some(zone) = drop_zone {
            let _ = RevokeDragDrop(zone);
        }
        system::unwatch_presence(hwnd);
        if let Some(handle) = folder_watch {
            let _ = FindCloseChangeNotification(handle);
        }
        DOCK.with(|cell| cell.borrow_mut().take());
    }
    Ok(())
}

/// Sleeps when nothing moves (zero CPU) until a message arrives or a file in the dock folder
/// changes. While animating, renders one frame per screen refresh: DwmFlush waits for the
/// compositor, so animation runs at the monitor's rate.
fn message_loop(mut folder_watch: Option<HANDLE>) {
    let mut msg = MSG::default();
    loop {
        let animating = with_dock(|dock| dock.needs_frames()).unwrap_or(false);
        unsafe {
            if animating {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let started = Instant::now();
                with_dock(|dock| dock.frame());
                // (Not while nobody's there: with the display off or the session switched away,
                // Windows may not draw, and waiting for it would stop the dock answering.)
                let away = with_dock(|dock| dock.presence.away()).unwrap_or(false);
                if away || DwmFlush().is_err() || started.elapsed() < Duration::from_millis(2) {
                    std::thread::sleep(Duration::from_millis(4)); // never spin
                }
            } else if let Some(folder) = folder_watch {
                let woke = MsgWaitForMultipleObjectsEx(Some(&[folder]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                if woke == WAIT_OBJECT_0 {
                    // Something in the dock folder changed. Re-arm the signal, then look at
                    // dock.toml once things are quiet (one save can signal several times).
                    if FindNextChangeNotification(folder).is_err() {
                        log_warn!("stopped watching the dock folder; checking dock.toml every second instead");
                        folder_watch = None;
                        with_dock(|dock| dock.folder_watch = None);
                    }
                    with_dock(|dock| dock.start_timer(TIMER_CONFIG, CONFIG_SETTLE_MS));
                    continue;
                }
                if woke != WAIT_OBJECT_0_PLUS_1 {
                    log_warn!("waiting failed; checking dock.toml every second instead");
                    folder_watch = None; // never spin on a broken wait
                    with_dock(|dock| dock.folder_watch = None);
                }
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            } else {
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// MsgWaitForMultipleObjectsEx's answer when messages (not the one handle) woke it.
const WAIT_OBJECT_0_PLUS_1: windows::Win32::Foundation::WAIT_EVENT = windows::Win32::Foundation::WAIT_EVENT(WAIT_OBJECT_0.0 + 1);

/// What one part of the bench took, frame by frame.
struct Timing {
    name: &'static str,
    /// Each frame in milliseconds: working out what moved, drawing it, handing it to Windows.
    frames: Vec<[f64; 3]>,
    /// Frames with nothing to draw (the pointer between two icons, say): the dock itself has none
    /// then, so they aren't among `frames`.
    at_rest: u32,
    /// Frames that couldn't be drawn or shown (not among `frames`), and what the first one said.
    failed: u32,
    error: Option<String>,
    /// Processor time the whole program used over these frames, in milliseconds.
    cpu: Option<f64>,
}

impl Timing {
    /// The frame time that `part` of the frames stay within (0.5: the middle one), in milliseconds.
    fn within(sorted: &[f64], part: f64) -> f64 {
        let nth = (part * sorted.len() as f64).ceil() as usize;
        sorted.get(nth.clamp(1, sorted.len().max(1)) - 1).copied().unwrap_or(0.0)
    }

    fn line(&self) -> String {
        let n = self.frames.len();
        let failed = match &self.error {
            Some(e) => format!("; {} FAILED ({e})", self.failed),
            None => "; 0 failed".into(),
        };
        if n == 0 {
            return format!("{}: nothing measured{failed}", self.name);
        }
        let mut whole: Vec<f64> = self.frames.iter().map(|frame| frame.iter().sum()).collect();
        whole.sort_by(f64::total_cmp);
        let mean = |k: usize| self.frames.iter().map(|frame| frame[k]).sum::<f64>() / n as f64;
        let cpu = self.cpu.map_or("not known".into(), |ms| format!("{:.2} ms/frame", ms / n as f64));
        format!(
            "{}: {n} frames, {} at rest; time per frame p50 {:.2}, p95 {:.2}, p99 {:.2}, max {:.2} ms (on average step {:.3} + draw {:.2} + show {:.2}); processor time {cpu}{failed}",
            self.name,
            self.at_rest,
            Self::within(&whole, 0.5),
            Self::within(&whole, 0.95),
            Self::within(&whole, 0.99),
            whole[n - 1],
            mean(0),
            mean(1),
            mean(2),
        )
    }
}

/// What a bench found: its report, every frame it timed (as CSV), and how many failed.
pub struct Bench {
    pub report: String,
    pub frames: String,
    pub failed: u32,
}

/// Frames drawn before each part is timed (glows, names and bigger icons are made on first use),
/// and frames timed.
const BENCH_WARM_UP: u32 = 60;
const BENCH_FRAMES: u32 = 360;

/// Frame cost (`--bench`): the dock's own frames, each step as long as at 120 a second but one right
/// after the other, drawn into a window that's never shown. Time per frame is how long each took
/// on the clock; processor time is what the program used meanwhile (all its threads, counted by
/// Windows in steps of about 16 ms).
pub fn bench(config: Config, home: Home) -> Result<Bench> {
    let hwnd = create_window()?;
    let mut dock = Dock::new(Some(hwnd), config, home, None, Mode::Normal)?;
    dock.apply_layout();
    let (icons_said, icons_missing) = dock.time_icons(hwnd);
    // (The icons are read directly from here on, and a server that's off would hold that up.)
    let home = dock.home.clone();
    dock.items.retain(|item| !icons::on_network(&icons::sources_for(&resolved(&home, &item.cfg), false)));
    dock.relayout();
    let result = dock.bench(BENCH_WARM_UP, BENCH_FRAMES).map(|bench| Bench { report: bench.report + &icons_said, failed: bench.failed + icons_missing, ..bench });
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    result
}

impl Dock {
    /// How long the icons take to come once they're asked for, as the dock asks for them: with none
    /// kept from before, then again from the cache; and one more behind a tidying of the cache.
    /// Those on a network place are asked for first and not waited for: the others mustn't wait
    /// behind them. And how many never came.
    fn time_icons(&self, hwnd: HWND) -> (String, u32) {
        let (size, zoom) = (self.layout.geo.icon as u32, self.layout.geo.hover_icon as u32);
        let sources = self.items.iter().map(|item| icons::sources_for(&resolved(&self.home, &item.cfg), false));
        let (remote, local): (Vec<_>, Vec<_>) = sources.enumerate().filter(|(_, sources)| !sources.is_empty()).partition(|(_, sources)| icons::on_network(sources));
        let cache = std::env::temp_dir().join(format!("dock-bench-icons-{}", std::process::id()));
        let (mut said, mut missing) = (String::new(), 0);
        if local.is_empty() {
            return (said, missing);
        }
        for name in ["none kept yet", "kept from before"] {
            let worker = IconWorker::start_in(cache.clone(), hwnd, WM_APP_ICONS, false);
            let (asked, mut first, mut came, mut empty) = (Instant::now(), None, 0, 0);
            for (item, sources) in remote.iter().chain(&local) {
                worker.request(Job { generation: 1, item: *item, size, part: Part::Base, sources: sources.clone(), also: (zoom > size).then_some(zoom), ticket: 0 });
            }
            while came < local.len() && asked.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_micros(200));
                let done = worker.done.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
                for icon in done.iter().filter(|icon| local.iter().any(|(item, _)| *item == icon.item)) {
                    first.get_or_insert_with(|| asked.elapsed());
                    came += 1;
                    empty += icon.pixels.is_none() as u32;
                }
            }
            let all = asked.elapsed();
            let keep = remote.iter().chain(&local).flat_map(|(_, sources)| [(sources.clone(), size), (sources.clone(), zoom)]).collect();
            worker.prune(keep);
            std::thread::sleep(Duration::from_millis(50)); // (it's at it by now)
            let (tidied, (item, sources), mut more) = (Instant::now(), &local[0], None);
            worker.request(Job { generation: 1, item: *item, size: zoom, part: Part::Zoom, sources: sources.clone(), also: None, ticket: 0 });
            while more.is_none() && tidied.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_micros(200));
                let done = worker.done.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
                more = done.iter().any(|icon| icon.item == *item).then(|| tidied.elapsed());
            }
            missing += more.is_none() as u32;
            let ms = |time: Duration| time.as_secs_f64() * 1000.0;
            missing += (local.len() - came) as u32;
            said.push_str(&format!(
                "\n  icons, {name}: first after {:.1} ms, {came} of {} within {:.1} ms ({empty} without a picture; {} on a network place asked for first); one more, behind a tidying of the cache, {}",
                first.map_or(f64::NAN, ms),
                local.len(),
                ms(all),
                remote.len(),
                more.map_or("never came".to_string(), |time| format!("after {:.1} ms", ms(time))),
            ));
        }
        let _ = std::fs::remove_dir_all(cache);
        (said, missing)
    }

    fn bench(&mut self, warm_up: u32, frames: u32) -> Result<Bench> {
        let zoom_px = self.layout.geo.hover_icon as u32;
        let loader = IconLoader::new(Some(self.home.icon_cache()))?;
        for item in self.items.iter_mut().filter(|item| !item.cfg.is_separator()) {
            item.zoom = loader.load(&item.sources, zoom_px).map(|p| self.renderer.bitmap(&p)).transpose()?;
        }
        let icons: Vec<usize> = (0..self.items.len()).filter(|&i| !self.items[i].cfg.is_separator()).collect();
        let g = self.layout.geo;
        let started = system::health();
        let settings = self.settings.clone();
        let mut timings = Vec::new();
        let mut skipped = Vec::new();

        // The pointer going along the icons in sight and back, once every three seconds.
        let along = |dock: &Dock, f: u32| {
            let (from, to) = dock.layout.view_span();
            let (from, to) = (from.max(g.panel_left), to.min(g.panel_left + g.panel_w));
            let t = (f % 360) as f32 / 180.0;
            from + (to - from) * if t < 1.0 { t } else { 2.0 - t }
        };
        let point = |dock: &mut Dock, f: u32| {
            let (x, y) = (along(dock, f), dock.layout.geo.pad_top + dock.layout.geo.icon / 2.0);
            dock.hovered = dock.layout.hit_test(x, y);
            dock.pointer_along = x;
            dock.on_separator = dock.hovered.is_none() && dock.layout.separator_at(x, y).is_some();
        };
        let sweeps = [
            ("pointing", (|_| {}) as fn(&mut DockSettings)),
            ("pointing, a glow and its afterglow", |s| (s.hover_glow, s.afterglow) = (HoverGlow::Icon, true)),
            ("magnifying", |s| s.hover_zoom = HoverZoom::Magnify),
            ("magnifying in place", |s| s.hover_zoom = HoverZoom::Flat),
            ("magnifying, icons swinging", |s| (s.hover_zoom, s.hover_move) = (HoverZoom::Magnify, HoverMove::Swing)),
            ("pointing, animation effects off", |_| {}),
        ];
        if icons.is_empty() {
            skipped.push("pointing, magnifying and clicking (the dock has no icons)");
        } else {
            for (name, set) in sweeps {
                set(&mut self.settings);
                self.reduced_motion = name.ends_with("off");
                timings.push(self.time(name, warm_up, frames, point));
                self.reduced_motion = false;
                self.settings = settings.clone();
            }
            // Leaving the dock and coming back, every fifth of a second: the glows left behind fade.
            (self.settings.hover_glow, self.settings.afterglow) = (HoverGlow::Icon, true);
            timings.push(self.time("glows fading", warm_up, frames, |dock, f| {
                if f % 48 < 24 { point(dock, f * 7) } else { (dock.hovered, dock.on_separator) = (None, false) }
            }));
            self.settings = settings.clone();
            // Clicks: each effect in turn, on the icons in sight one after the other.
            let effects = [LaunchEffect::Bounce, LaunchEffect::Glow, LaunchEffect::Swing, LaunchEffect::Spin, LaunchEffect::Flip, LaunchEffect::Zoom];
            timings.push(self.time("click effects", warm_up, frames, |dock, f| {
                if f.is_multiple_of(30) {
                    point(dock, f * 3);
                    dock.settings.launch_effect = effects[(f / 30) as usize % effects.len()];
                    if let Some(index) = dock.hovered {
                        dock.launch_effect(index);
                    }
                }
            }));
            self.settings = settings.clone();
        }
        if self.layout.scroll.is_some() {
            let (shown, far) = (self.scroll_shown, self.layout.max_offset());
            timings.push(self.time("scrolling", warm_up, frames, |dock, _| {
                if dock.scroll_since.is_none() {
                    dock.scroll_from = dock.scroll_shown;
                    dock.scroll_target = if dock.scroll_target > 0.0 { 0.0 } else { far };
                    dock.scroll_since = Some(Instant::now());
                }
            }));
            self.scroll_since = None;
            (self.scroll_target, self.scroll_shown) = (shown, shown);
            self.layout.set_offset(shown);
        } else {
            skipped.push("scrolling (every icon is in sight)");
        }
        let (offset, now) = (self.scroll_target, Instant::now());
        match self.with_plan(|plan| Resize::new(plan, layout::End::Far, 0.0, plan.at_rest(), offset, false, g.scale)) {
            Some(mut pull) => {
                // An end pulled in by a third of the dock and back out, once every three seconds.
                pull.pull(0.0, now);
                self.resize = Some(Resizing { pull, held: true, at: 0.0, changed: true });
                timings.push(self.time("dragging an end", warm_up, frames, |dock, f| {
                    let t = (f % 360) as f32 / 180.0;
                    if let Some(resize) = &mut dock.resize {
                        resize.at = -g.panel_w / 6.0 * if t < 1.0 { t } else { 2.0 - t };
                        resize.pull.pull(resize.at, Instant::now());
                        resize.changed = true;
                    }
                }));
                self.resize = None;
                self.apply_layout();
            }
            None => skipped.push("dragging an end (there's one length only)"),
        }
        let slide = |dock: &mut Dock, f: u32| {
            let t = (f % 240) as f32 / 120.0;
            dock.reveal = if t < 1.0 { t } else { 2.0 - t };
            dock.reveal_target = dock.reveal;
        };
        self.slide_by_moving = false;
        timings.push(self.time("sliding, drawn again", warm_up, frames, slide));
        self.slide_by_moving = true;
        timings.push(self.time("sliding, only the window moving", warm_up, frames, slide));

        let failed = timings.iter().map(|timing| timing.failed).sum();
        let mut report = format!(
            "bench: {} items ({} icons), window {}x{} px, icon {} px, zoom {} px, {warm_up} frames to warm up before each part",
            self.items.len(),
            icons.len(),
            g.win_w,
            g.win_h,
            g.icon,
            g.hover_icon,
        );
        let mut csv = String::from("part,frame,step_ms,draw_ms,show_ms\n");
        for timing in &timings {
            report.push_str(&format!("\n  {}", timing.line()));
            for (f, [step, draw, show]) in timing.frames.iter().enumerate() {
                csv.push_str(&format!("\"{}\",{f},{step:.4},{draw:.4},{show:.4}\n", timing.name));
            }
        }
        for what in skipped {
            report.push_str(&format!("\n  not measured: {what}"));
        }
        if icons.is_empty() {
            report.push_str("\n  not measured: icons coming (there are none)");
        }
        report.push_str(&format!("\n  started with {started}; ended with {}", system::health()));
        Ok(Bench { report, frames: csv, failed })
    }

    /// Times `frames` frames after `warm_up` untimed ones, `before` each of them moving what this
    /// part is about. All the way out unless `before` says otherwise.
    fn time(&mut self, name: &'static str, warm_up: u32, frames: u32, mut before: impl FnMut(&mut Dock, u32)) -> Timing {
        (self.reveal, self.reveal_target) = (1.0, 1.0);
        let mut timing = Timing { name, frames: Vec::with_capacity(frames as usize), at_rest: 0, failed: 0, error: None, cpu: None };
        let mut used = None;
        for f in 0..warm_up + frames {
            if f == warm_up {
                used = system::cpu_ms();
            }
            before(self, f);
            let t0 = Instant::now();
            let redraw = self.step(t0, 1.0 / 120.0);
            let t1 = Instant::now();
            if !redraw && self.reveal == 1.0 {
                timing.at_rest += (f >= warm_up) as u32;
                continue;
            }
            let drawn = if redraw { self.draw() } else { Ok(()) };
            let t2 = Instant::now();
            let shown = drawn.and_then(|()| match self.hwnd {
                Some(hwnd) if redraw => self.renderer.present(hwnd, self.win_x, self.monitor.top - 2000),
                _ => {
                    self.move_window();
                    Ok(())
                }
            });
            let t3 = Instant::now();
            match shown {
                Ok(()) if f >= warm_up => timing.frames.push([t1 - t0, t2 - t1, t3 - t2].map(|part| part.as_secs_f64() * 1000.0)),
                Ok(()) => {}
                Err(e) => {
                    timing.failed += 1;
                    timing.error.get_or_insert_with(|| e.to_string());
                }
            }
        }
        timing.cpu = used.zip(system::cpu_ms()).map(|(before, after)| after - before);
        // Nothing left moving for the next part.
        (self.hovered, self.on_separator, self.wave) = (None, false, Wave::default());
        for item in &mut self.items {
            (item.hover_t, item.after, item.bounce_start, item.pulse_start, item.shake_start) = (0.0, 0.0, None, None, None);
            item.stop_moving();
        }
        timing
    }
}

/// Memory check (`--churn N`): loads every icon cold, round after round, and reports how private
/// memory moves for each kind of icon source, then for the drawing bitmaps made from them.
pub fn churn(config: Config, home: Home, rounds: u32) -> Result<String> {
    let mut dock = Dock::new(None, config, home, None, Mode::Normal)?;
    dock.relayout();
    let size = dock.layout.geo.icon as u32;
    let loader = IconLoader::new(None)?; // no cache: every load is cold
    let kind = |s: &IconSource| match s {
        IconSource::Image(_) => "image file",
        IconSource::Resource(..) => "icon in exe/dll",
        IconSource::Shell(_) => "shell",
        IconSource::RecycleBin { .. } => "recycle bin",
        IconSource::FileType(_) => "file type",
    };
    let mut report = format!("churn: {} items, icon {size} px, {rounds} rounds each\n", dock.items.len());
    for name in ["image file", "icon in exe/dll", "shell", "recycle bin"] {
        let sources: Vec<Vec<IconSource>> = dock
            .items
            .iter()
            .filter(|item| item.sources.first().is_some_and(|s| kind(s) == name))
            .map(|item| item.sources.clone())
            .collect();
        if sources.is_empty() {
            continue;
        }
        for s in &sources {
            let _ = loader.load(s, size); // warm-up round
        }
        let before = system::private_mb();
        for round in 0..rounds {
            for s in &sources {
                let _ = loader.load(s, size + round % 2); // alternate sizes, as resizing the dock does
            }
        }
        let after = system::private_mb();
        report.push_str(&format!(
            "  {name}: {} items, {:+.2} MB over {} loads ({:+.1} KB per load)\n",
            sources.len(),
            after - before,
            sources.len() as u32 * rounds,
            (after - before) * 1024.0 / (sources.len() as u32 * rounds) as f64
        ));
    }
    let pixels: Vec<icons::Pixels> = dock.items.iter().filter_map(|item| loader.load(&item.sources, size)).collect();
    if pixels.is_empty() {
        return Err(Error::new(E_FAIL, "there's no icon on this dock to load"));
    }
    let mut phase = |name: &str, dock: &mut Dock, after_round: &dyn Fn(&mut Dock) -> Result<()>| -> Result<()> {
        let before = system::private_mb();
        for _ in 0..rounds {
            let bitmaps = pixels.iter().map(|p| dock.renderer.bitmap(p)).collect::<Result<Vec<ID2D1Bitmap>>>()?;
            drop(bitmaps);
            after_round(dock)?;
        }
        let after = system::private_mb();
        report.push_str(&format!("  bitmaps, {name}: {:+.2} MB over {} bitmaps\n", after - before, pixels.len() as u32 * rounds));
        Ok(())
    };
    phase("hidden, nothing else", &mut dock, &|_| Ok(()))?;
    phase("hidden, settle() each round", &mut dock, &|dock| {
        dock.renderer.settle();
        Ok(())
    })?;
    phase("shown, a full frame each round", &mut dock, &|dock| dock.draw())?;
    let before = system::private_mb();
    dock.renderer.release();
    let freed = system::private_mb() - before;
    report.push_str(&format!("  (the full-size drawing buffer was {:.2} MB)\n", -freed));
    Ok(report)
}

/// Memory check for pointing along the dock (`--hover-churn N`, development builds): N sweeps
/// across every icon, drawn as the dock draws them (each zoom icon made on its first hover from
/// the icon cache, the last ZOOM_KEEP kept; names; glows), each sweep ending as the dock does
/// when it hides. No window, so it runs anywhere. Reports memory and the heaps before and after.
pub fn hover_churn(config: Config, home: Home, rounds: u32) -> Result<String> {
    let mut dock = Dock::new(None, config, home.clone(), None, Mode::Normal)?;
    if dock.items.iter().all(|item| item.cfg.is_separator()) {
        return Err(Error::new(E_FAIL, "there's no icon on this dock to point at"));
    }
    dock.settings.hover_glow = HoverGlow::Icon;
    dock.relayout();
    let cache = home.icon_cache();
    let (size, zoom_px) = (dock.layout.geo.icon as u32, dock.layout.geo.hover_icon as u32);
    for index in 0..dock.items.len() {
        let pixels = icons::cached(&cache, &dock.items[index].sources, size);
        let tint = pixels.as_ref().and_then(icons::main_colour);
        let sources = dock.items[index].sources.clone();
        dock.tints.insert(sources, tint);
        dock.items[index].base = pixels.map(|p| dock.renderer.bitmap(&p)).transpose()?;
    }
    let steps = 6;
    let (start_mb, start_heap) = (system::private_mb(), system::heap_and_threads());
    let mut frames = 0;
    for _ in 0..rounds {
        for index in 0..dock.items.len() {
            if dock.items[index].zoom.is_none() {
                if let Some(pixels) = icons::cached(&cache, &dock.items[index].sources, zoom_px) {
                    dock.items[index].zoom = Some(dock.renderer.bitmap(&pixels)?);
                    dock.zoom_lru.retain(|&i| i != index);
                    dock.zoom_lru.push_back(index);
                    while dock.zoom_lru.len() > ZOOM_KEEP {
                        if let Some(oldest) = dock.zoom_lru.pop_front() {
                            dock.items[oldest].zoom = None;
                        }
                    }
                }
            }
            dock.hovered = Some(index);
            for step in 1..=steps {
                for (k, item) in dock.items.iter_mut().enumerate() {
                    item.hover_t = if k == index { step as f32 / steps as f32 } else { (item.hover_t - 1.0 / steps as f32).max(0.0) };
                }
                dock.draw()?;
                frames += 1;
            }
        }
        dock.hovered = None;
        for item in &mut dock.items {
            item.hover_t = 0.0;
        }
        dock.tidy_hidden();
    }
    Ok(format!(
        "hover churn: {} items, {rounds} sweeps, {frames} frames\n  private {start_mb:.2} -> {:.2} MB\n  start: {start_heap}\n  end:   {}",
        dock.items.len(),
        system::private_mb(),
        system::heap_and_threads()
    ))
}

/// Renders the dock to image files without showing a window (used to check the look).
pub fn snapshot(config: Config, home: Home, dir: &Path) -> Result<()> {
    let io = |e: std::io::Error| Error::new(E_FAIL, e.to_string());
    // For the group pictures: your first group if you have one, otherwise the first nine programs
    // in a group at the front; and a group with a long name in it (shown in full when pointed at).
    let grouped = {
        let mut grouped = config.clone();
        if !grouped.items.iter().any(|item| item.kind == Kind::Group) {
            let apps: Vec<ItemConfig> = grouped.items.iter().filter(|item| item.kind == Kind::App).take(9).cloned().collect();
            let mut group = ItemConfig::new("Test group", "");
            group.kind = Kind::Group;
            group.items = apps;
            grouped.items.insert(0, group);
        }
        grouped
    };
    let long_named = {
        let mut long_named = config.clone();
        let mut apps: Vec<ItemConfig> = long_named.items.iter().filter(|item| item.kind == Kind::App).take(6).cloned().collect();
        if let Some(app) = apps.get_mut(2) {
            app.name = "A program whose name is far too long for two lines".into();
        }
        let mut group = ItemConfig::new("Long names", "");
        group.kind = Kind::Group;
        group.items = apps;
        long_named.items.insert(0, group);
        long_named
    };
    let group_home = home.clone();
    // An end of the dock being dragged: five icons at a time, of a few more than that.
    let sized = {
        let mut sized = config.clone();
        sized.dock.icons_at_a_time = 5;
        let apps: Vec<ItemConfig> = sized.items.iter().filter(|item| item.kind != Kind::Separator).cloned().collect();
        sized.items = apps.iter().cycle().take(14).cloned().collect();
        sized
    };
    std::fs::create_dir_all(dir).map_err(io)?;
    let mut dock = Dock::new(None, config, home, None, Mode::Normal)?;
    dock.relayout();
    dock.slide_by_moving = false; // so the 'sliding' picture shows the slide
    dock.reveal = 1.0;
    dock.reveal_target = 1.0;
    dock.draw()?;
    dock.renderer.save_bmp(&dir.join("1-shown.bmp")).map_err(io)?;

    let pick = dock
        .items
        .iter()
        .position(|item| item.cfg.name.to_ascii_lowercase().contains("chrome"))
        .or_else(|| dock.items.iter().position(|item| !item.cfg.is_separator()));
    if let Some(index) = pick {
        if let Ok(loader) = IconLoader::new(None) {
            let zoom_px = dock.layout.geo.hover_icon as u32;
            let pixels = loader.load(&dock.items[index].sources, zoom_px);
            dock.items[index].zoom = pixels.and_then(|p| dock.renderer.bitmap(&p).ok());
        }
        dock.hovered = Some(index);
        dock.items[index].hover_t = 1.0;
        dock.draw()?;
        dock.renderer.save_bmp(&dir.join("2-hover.bmp")).map_err(io)?;
        // The hover glow: Windows' accent colour, then the icon's own.
        for (glow, name) in [(HoverGlow::Accent, "2b-glow-accent.bmp"), (HoverGlow::Icon, "2c-glow-icon.bmp")] {
            dock.settings.hover_glow = glow;
            dock.draw()?;
            dock.renderer.save_bmp(&dir.join(name)).map_err(io)?;
        }
        dock.settings.hover_glow = HoverGlow::None;
        dock.hovered = None;
        dock.items[index].hover_t = 0.0;
        // The Glow pulse launch effect at its brightest (with the hover glow off).
        dock.items[index].pulse_start = Instant::now().checked_sub(PULSE.mul_f32(0.15));
        dock.draw()?;
        dock.renderer.save_bmp(&dir.join("2d-glow-pulse.bmp")).map_err(io)?;
        dock.items[index].pulse_start = None;
    }
    // The effects, on each edge: the icons magnified (the dock longer, then as long as it was), and
    // each movement at a telling moment, all at once along the dock.
    for (edge, name) in [(Edge::Top, "top"), (Edge::Bottom, "bottom"), (Edge::Left, "side")] {
        let mut config = sized.clone();
        (config.dock.edge, config.dock.icons_at_a_time, config.dock.hover_zoom) = (edge, 0, HoverZoom::Magnify);
        config.dock.launch_effect = LaunchEffect::Zoom;
        let mut dock = Dock::new(None, config, group_home.clone(), None, Mode::Normal)?;
        dock.relayout();
        (dock.reveal, dock.reveal_target) = (1.0, 1.0);
        if let Ok(loader) = IconLoader::new(None) {
            let zoom_px = dock.layout.geo.hover_icon as u32;
            for index in 0..dock.items.len() {
                let pixels = loader.load(&dock.items[index].sources, zoom_px);
                dock.items[index].zoom = pixels.and_then(|p| dock.renderer.bitmap(&p).ok());
            }
        }
        let (middle, g) = (dock.items.len() / 2, dock.layout.geo);
        let at = dock.layout.slot_of(middle).map_or(0.0, |slot| slot.center(&g)) + 0.2 * g.icon;
        dock.hovered = Some(middle);
        dock.items[middle].hover_t = 1.0;
        for (spread, kind) in [(1.0, "magnify"), (0.0, "flat")] {
            dock.wave = Wave { level: 1.0, at, spread };
            dock.draw()?;
            dock.renderer.save_bmp(&dir.join(format!("2e-{kind}-{name}.bmp"))).map_err(io)?;
        }
        dock.wave = Wave::default();
        dock.settings.hover_zoom = HoverZoom::One;
        (dock.hovered, dock.items[middle].hover_t) = (None, 0.0);
        let now = Instant::now();
        let moments = [(Move::Jump, 0.36), (Move::Rock, 0.12), (Move::Swing, 0.12), (Move::Squish, 0.15), (Move::Spin, 0.3), (Move::Flip, 0.35), (Move::ZoomAway, 0.2)];
        for (k, (what, p)) in moments.into_iter().enumerate() {
            if let Some(item) = dock.items.get_mut(2 * k) {
                item.hover_t = 1.0;
                item.moving = now.checked_sub(what.lasts().mul_f32(p)).map(|since| Moving { what, since, clicked: true });
            }
        }
        dock.draw()?;
        dock.renderer.save_bmp(&dir.join(format!("2f-movements-{name}.bmp"))).map_err(io)?;
    }
    dock.reveal = 0.5;
    dock.draw()?;
    dock.renderer.save_bmp(&dir.join("3-sliding.bmp")).map_err(io)?;
    dock.reveal = 1.0;
    dock.show_strip("Removed Photoshop");
    dock.draw()?;
    dock.renderer.save_bmp(&dir.join("4-undo-strip.bmp")).map_err(io)?;
    // A long notice (on a side it goes on several lines).
    dock.show_notice(LOCKED_ICON_NOTICE);
    dock.draw()?;
    dock.renderer.save_bmp(&dir.join("4b-long-notice.bmp")).map_err(io)?;
    dock.show_strip("Moved Visual Studio Code to Development Tools");
    dock.draw()?;
    dock.renderer.save_bmp(&dir.join("4c-long-undo-strip.bmp")).map_err(io)?;
    dock.strip = None;
    if let Some(index) = pick {
        // An icon picked up and held three places along: the others make room.
        dock.drag = Some(Drag { index, label: String::new(), grab: (0.0, 0.0), size: dock.layout.geo.icon, gap: Some(index + 3), image_off: None, off_since: None, child: None, into: None, in_popup: None, over: None, sprung: false });
        for i in 0..dock.items.len() {
            dock.items[i].shift = dock.shift_target(i);
        }
        dock.draw()?;
        dock.renderer.save_bmp(&dir.join("5-making-room.bmp")).map_err(io)?;
        // The picture that follows the pointer, as it looks over the dock and well away from it.
        dock.draw_drag_image(false);
        dock.renderer.save_drag_bmp(&dir.join("6-drag-image.bmp")).map_err(io)?;
        dock.draw_drag_image(true);
        dock.renderer.save_drag_bmp(&dir.join("7-drag-remove.bmp")).map_err(io)?;
    }
    if let Some(separator) = dock.items.iter().position(|item| item.cfg.is_separator()) {
        // A separator picked up: the bar under the pointer, its place closed up behind it.
        dock.drag = Some(Drag { index: separator, label: String::new(), grab: (0.0, 0.0), size: dock.layout.geo.icon, gap: None, image_off: None, off_since: None, child: None, into: None, in_popup: None, over: None, sprung: false });
        for i in 0..dock.items.len() {
            dock.items[i].shift = dock.shift_target(i);
        }
        dock.draw_drag_image(false);
        dock.renderer.save_drag_bmp(&dir.join("7b-separator-drag.bmp")).map_err(io)?;
        dock.drag = None;
        for item in &mut dock.items {
            item.shift = 0.0;
        }
    }

    for (edge, name) in [(Edge::Top, "7-end-dragged.bmp"), (Edge::Bottom, "7b-end-dragged-bottom.bmp"), (Edge::Left, "7c-end-dragged-side.bmp")] {
        let mut sized = sized.clone();
        sized.dock.edge = edge;
        let mut dock = Dock::new(None, sized, group_home.clone(), None, Mode::Normal)?;
        dock.relayout();
        (dock.reveal, dock.reveal_target) = (1.0, 1.0);
        let (scale, now) = (dock.layout.geo.scale, Instant::now());
        if let Some(mut pull) = dock.with_plan(|plan| Resize::new(plan, layout::End::Far, 0.0, plan.at_rest(), 0.0, true, scale)) {
            pull.pull(50.0 * scale, now);
            let text = tr!("{count} at a time", count = pull.picked().map_or(0, |rest| rest.icons));
            dock.length_note = Some(LengthNote { text: text.encode_utf16().collect(), end: layout::End::Far, leaving: false, shown: 1.0 });
            dock.resize = Some(Resizing { pull, held: true, at: 0.0, changed: true });
            dock.step_resize(now);
            dock.end_grips = dock.end_grip_goal();
            dock.draw()?;
            dock.renderer.save_bmp(&dir.join(name)).map_err(io)?;
        }
    }

    let mut dock = Dock::new(None, grouped, group_home.clone(), None, Mode::Normal)?;
    dock.relayout();
    dock.reveal = 1.0;
    dock.reveal_target = 1.0;
    dock.draw()?;
    dock.renderer.save_bmp(&dir.join("8-group-icon.bmp")).map_err(io)?;
    let first_group = dock.items.iter().position(|item| item.cfg.kind == Kind::Group).unwrap_or(0);
    dock.open_group(first_group);
    if let Some(open) = &mut dock.group {
        open.hovered = Some(2);
    }
    if dock.draw_popup() {
        dock.renderer.save_popup_bmp(&dir.join("9-group.bmp")).map_err(io)?;
    }
    let mut dock = Dock::new(None, long_named, group_home, None, Mode::Normal)?;
    dock.relayout();
    dock.open_group(0);
    if let Some(open) = &mut dock.group {
        open.hovered = Some(2);
    }
    if dock.draw_popup() {
        dock.renderer.save_popup_bmp(&dir.join("10-group-long-name.bmp")).map_err(io)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_in_the_recycle_bin_is_looked_at_soon_and_never_lost() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut bin = BinChecks::default();
        assert!(bin.due(at(0)), "never looked at");
        bin.begin(at(0));
        bin.done(true);
        assert!(!bin.due(at(5_000)), "as the dock comes out: not again so soon");
        assert!(bin.due(at(10_000)));
        assert_eq!(bin.wait(at(5_000), true), None, "nothing new");

        // Windows says it changed, 5 seconds after the last look: soon, whatever the 10 seconds.
        bin.news();
        assert_eq!(bin.wait(at(5_000), true), Some(BIN_SETTLE));
        bin.waiting = true;
        assert_eq!(bin.wait(at(5_100), true), None, "more news doesn't put the look off");
        bin.waiting = false;
        assert!(bin.due(at(5_300)));
        bin.begin(at(5_300));
        assert!(!bin.stale);

        // It changes again while that look is under way: another once it's done, not at once.
        bin.news();
        assert!(!bin.due(at(5_400)), "one at a time");
        assert_eq!(bin.wait(at(5_400), true), None, "one at a time");
        bin.done(true);
        assert_eq!(bin.wait(at(5_800), true), Some(Duration::from_millis(1_500)), "2 s after the last began");
        assert_eq!(bin.wait(at(9_000), true), Some(BIN_SETTLE));
    }

    #[test]
    fn a_hidden_dock_looks_at_the_recycle_bin_only_as_it_comes_out() {
        let start = Instant::now();
        let mut bin = BinChecks::default();
        bin.begin(start);
        bin.done(true);
        bin.news();
        let soon = start + Duration::from_secs(3);
        assert_eq!(bin.wait(soon, false), None, "hidden: nothing is woken");
        assert!(bin.due(soon), "coming out 3 seconds after the last look: it changed since, so it looks");
    }

    #[test]
    fn a_recycle_bin_windows_cant_answer_about_is_asked_again_a_few_times_only() {
        let start = Instant::now();
        let mut now = start;
        let mut bin = BinChecks::default();
        let mut waits = Vec::new();
        loop {
            bin.begin(now);
            bin.done(false);
            let Some(wait) = bin.wait(now, true) else { break };
            assert!(!bin.due(now), "coming out again at once doesn't ask any sooner");
            waits.push(wait.as_secs());
            now += wait;
            assert!(bin.due(now));
        }
        assert_eq!(waits, [4, 8, 16, 32, 64]);
        assert!(bin.due(now + BIN_CHECK_EVERY), "coming out later looks as ever");
        assert_eq!(bin.wait(now, false), None);
        bin.news();
        assert!(bin.wait(now + Duration::from_secs(5), true).is_some(), "and so does a change");
        bin.begin(now);
        bin.done(true);
        assert_eq!((bin.failed, bin.stale), (0, false), "answered: all is as before");
    }

    #[test]
    fn what_changed_on_the_dock_is_the_item_added_or_moved() {
        let dock = |names: &str| names.split(' ').map(|name| (Kind::App, name.to_string(), String::new(), String::new(), 0)).collect::<Vec<ItemKey>>();
        let was = dock("a b c d e");
        assert_eq!(changed_item(&was, &was), None, "nothing changed");
        assert_eq!(changed_item(&was, &dock("a b x c d e")), Some(2), "one added at 2 (put back, dropped in)");
        assert_eq!(changed_item(&was, &dock("a b c d e x")), Some(5), "one added at the end");
        assert_eq!(changed_item(&was, &dock("b c d a e")), Some(3), "a moved on to 3");
        assert_eq!(changed_item(&was, &dock("a e b c d")), Some(1), "e moved back to 1");
        assert_eq!(changed_item(&was, &dock("a b X d e")), Some(2), "one changed");
        assert_eq!(changed_item(&was, &dock("a b d e")), None, "one removed: nothing to show");
    }

    /// The glow's shape: full under the middle of the icon, fading gradually, nothing at the
    /// edge and no rim. It is drawn as one mask; this keeps that mask's shape.
    #[test]
    fn the_glow_is_full_in_the_middle_and_fades_to_nothing() {
        let side = 128;
        let shape = glow_shape(side);
        assert_eq!(shape.data.len(), (side * side * 4) as usize);
        let alpha = |x: u32, y: u32| shape.data[((y * side + x) * 4 + 3) as usize];
        let middle = side / 2;
        assert_eq!(alpha(middle, middle), 255, "full in the middle");
        assert_eq!(alpha(middle + 25, middle), 255, "still full at ~40% of the radius");
        assert!(alpha(middle + 50, middle) < 30, "nearly gone at ~80%");
        assert_eq!(alpha(side - 1, middle), 0, "nothing at the edge");
        assert_eq!(alpha(0, 0), 0, "nothing in the corners");
        let along: Vec<u8> = (middle..side).map(|x| alpha(x, middle)).collect();
        assert!(along.windows(2).all(|pair| pair[1] <= pair[0]), "only ever fades outward (no rim): {along:?}");
        assert!(shape.data.chunks_exact(4).all(|p| p[0] == p[3] && p[1] == p[3] && p[2] == p[3]), "white, premultiplied");
    }

    /// A dock that's never shown, with the Recycle Bin first and two programs after it, and its
    /// icons' answers in the test's hands.
    /// A dock drawn without a window, its icons read from their own files.
    fn dock_for_bench(name: &str, text: &str) -> (Dock, PathBuf) {
        unsafe { _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }; // (pictures are read with it)
        let home = std::env::temp_dir().join(format!("dock-bench-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let mut dock = Dock::new(None, config::parse(text).unwrap().config, Home::new(home.clone()), None, Mode::Normal).unwrap();
        dock.relayout();
        (dock, home)
    }

    const NOTEPAD: &str = "[[item]]\nname = 'Notepad'\ntarget = 'C:\\Windows\\System32\\notepad.exe'\n";

    #[test]
    fn a_dock_without_icons_is_timed_for_what_it_has() {
        for (name, text) in [("empty", ""), ("separators", "[[item]]\nkind = 'separator'\n\n[[item]]\nkind = 'separator'\n")] {
            let (mut dock, home) = dock_for_bench(name, text);
            let bench = dock.bench(1, 6).unwrap();
            assert_eq!(bench.failed, 0, "{name}: {}", bench.report);
            assert!(bench.report.contains("(0 icons)") && bench.report.contains("not measured: pointing, magnifying and clicking"), "{name}: {}", bench.report);
            assert!(bench.report.contains("sliding, drawn again: 6 frames, 0 at rest; "), "{name}: {}", bench.report);
            let _ = std::fs::remove_dir_all(home);
        }
    }

    #[test]
    fn every_part_of_the_bench_is_timed_and_leaves_the_dock_as_it_was() {
        let (mut dock, home) = dock_for_bench("parts", &format!("[dock]\nicons_at_a_time = 4\n\n{}", NOTEPAD.repeat(10)));
        let settings = dock.settings.clone();
        let bench = dock.bench(2, 120).unwrap();
        for part in ["pointing", "pointing, a glow and its afterglow", "magnifying", "magnifying in place", "magnifying, icons swinging", "pointing, animation effects off", "glows fading", "click effects", "scrolling", "dragging an end", "sliding, drawn again", "sliding, only the window moving"] {
            let timed = bench.frames.lines().filter(|line| line.starts_with(&format!("\"{part}\","))).count();
            assert!(timed > 0 && bench.report.contains(&format!("\n  {part}: {timed} frames, {} at rest; ", 120 - timed)), "{part}: {}", bench.report);
        }
        assert!(bench.failed == 0 && !bench.report.contains("not measured"), "{}", bench.report);
        assert!(dock.settings == settings && dock.scroll_target == 0.0 && dock.resize.is_none() && !dock.items.iter().any(Item::effect_running));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn frames_that_cant_be_drawn_are_counted_not_timed() {
        let (mut dock, home) = dock_for_bench("failing", NOTEPAD);
        (dock.layout.geo.win_w, dock.layout.geo.win_h) = (i32::MAX, i32::MAX); // no buffer that big
        let timing = dock.time("pointing", 3, 5, |dock, _| dock.items[0].hover_t = 0.5);
        assert!(timing.failed == 8 && timing.frames.is_empty() && timing.error.is_some(), "{}", timing.line());
        assert!(timing.line().starts_with("pointing: nothing measured; 8 FAILED ("), "{}", timing.line());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_benchs_middle_and_slowest_frames_are_the_real_ones() {
        let frames = (1..=100).map(|ms| [0.0, ms as f64, 0.5]).collect();
        let timing = Timing { name: "x", frames, at_rest: 4, failed: 0, error: None, cpu: Some(5000.0) };
        assert!(timing.line().starts_with("x: 100 frames, 4 at rest; time per frame p50 50.50, p95 95.50, p99 99.50, max 100.50 ms"), "{}", timing.line());
        assert!(timing.line().ends_with("processor time 50.00 ms/frame; 0 failed"), "{}", timing.line());
        let one = Timing { name: "one", frames: vec![[1.0, 2.0, 3.0]], at_rest: 0, failed: 0, error: None, cpu: None };
        assert!(one.line().contains("p50 6.00, p95 6.00, p99 6.00, max 6.00 ms") && one.line().contains("processor time not known"), "{}", one.line());
    }

    #[test]
    fn a_memory_check_with_nothing_to_draw_says_so() {
        for text in ["", "[[item]]\nkind = 'separator'\n"] {
            let (dock, home) = dock_for_bench("nothing", text);
            drop(dock);
            let config = || config::parse(text).unwrap().config;
            let said = |result: Result<String>| result.map_err(|e| e.message().to_string());
            assert_eq!(said(hover_churn(config(), Home::new(home.clone()), 1)), Err("there's no icon on this dock to point at".into()));
            assert_eq!(said(churn(config(), Home::new(home.clone()), 1)), Err("there's no icon on this dock to load".into()));
            let _ = std::fs::remove_dir_all(home);
        }
    }

    #[test]
    fn the_panel_drawn_ahead_is_the_panel_to_the_pixel() {
        let mut compared = 0;
        for edge in ["top", "bottom", "left", "right"] {
            for style in DockStyle::NAMES.iter().map(|(name, _)| name) {
                for opacity in [100, 45] {
                    let text = format!("[dock]\nedge = '{edge}'\nstyle = '{style}'\nbackground_opacity = {opacity}\n\n{}", NOTEPAD.repeat(6));
                    let (mut dock, home) = dock_for_bench("panel", &text);
                    let (g, ink, panel) = (dock.layout.geo, dock.panel_ink(), dock.panel_picture().unwrap());
                    let (width, height) = g.window_size();
                    // At rest, spread out by a wave, and as short as it can be drawn so.
                    let short = 2.0 * (panel.end - panel.past);
                    for (left, right) in [(g.panel_left, g.panel_left + g.panel_w), (g.panel_left - 11.0, g.panel_left + g.panel_w + 7.0), (g.panel_left, g.panel_left + short)] {
                        let (left, right) = (left.round(), right.round());
                        assert!(panel.fits(left, right), "{edge} {style}");
                        let mut drawn = |draw: &dyn Fn(&ID2D1DCRenderTarget)| {
                            dock.renderer.begin(width, height).unwrap();
                            draw(&dock.renderer.rt);
                            dock.renderer.end().unwrap();
                            dock.renderer.shown_pixels().to_vec()
                        };
                        let (whole, ahead) = (drawn(&|rt| ink.draw(rt, left, right)), drawn(&|rt| panel.draw(rt, &g, left, right)));
                        assert!(whole.iter().any(|&byte| byte > 0), "{edge} {style}: nothing drawn");
                        let off = whole.iter().zip(&ahead).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
                        assert_eq!(off, 0, "{edge} {style} at {opacity} %, {left} to {right}: up to {off} of 255 off");
                        compared += 1;
                    }
                    let _ = std::fs::remove_dir_all(home);
                }
            }
        }
        assert!(compared >= 24, "{compared}");
    }

    fn dock_with_bin(name: &str) -> (Dock, icons::Held, PathBuf) {
        let home = std::env::temp_dir().join(format!("dock-bin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let text = r#"
[[item]]
kind = "recycle-bin"
name = "Recycle Bin"

[[item]]
name = "Notepad"
target = 'C:\Windows\notepad.exe'

[[item]]
name = "Explorer"
target = 'C:\Windows\explorer.exe'
"#;
        let config = config::parse(text).unwrap().config;
        let mut dock = Dock::new(None, config, Home::new(home.clone()), None, Mode::Normal).unwrap();
        let (worker, held) = icons::Held::worker();
        dock.icons = Some(worker);
        dock.relayout();
        (dock, held, home)
    }

    impl Dock {
        /// Answers with a one-colour icon this many pixels wide, so a test can tell which it is.
        fn answer(&mut self, job: &Job, side: u32, colour: [u8; 3]) {
            let [red, green, blue] = colour;
            let data = [blue, green, red, 255].repeat((side * side) as usize);
            self.icons.as_ref().unwrap().done.lock().unwrap().push(job.done(Some(icons::Pixels { width: side, height: side, data })));
            self.receive_icons();
        }

        fn bin_is(&mut self, full: bool) {
            *self.bin_result.lock().unwrap() = Some(Ok(full));
            self.receive_bin_state();
        }
    }

    fn width(bitmap: &Option<ID2D1Bitmap>) -> Option<u32> {
        bitmap.as_ref().map(|b| unsafe { b.GetPixelSize() }.width)
    }

    const RED: [u8; 3] = [230, 20, 20];
    const BLUE: [u8; 3] = [20, 20, 230];

    #[test]
    fn an_older_recycle_bin_icon_never_replaces_a_newer_one() {
        let (mut dock, held, home) = dock_with_bin("older");
        let first = held.jobs();
        assert_eq!(first.iter().map(|job| (job.item, job.part)).collect::<Vec<_>>(), [(0, Part::Base), (1, Part::Base), (2, Part::Base)]);
        // Pointed at while its empty icon is still on its way, and then it isn't empty any more.
        dock.request_zoom(0);
        let zoom = held.jobs().remove(0);
        dock.bin_is(true);
        let full = held.jobs();
        assert_eq!((full[0].item, full[0].part), (0, Part::Base));
        dock.answer(&full[0], 9, BLUE);
        assert_eq!(width(&dock.items[0].base), Some(9));
        let tint = dock.tints.get(&dock.items[0].sources).cloned();
        dock.answer(&first[0], 7, RED);
        assert_eq!(width(&dock.items[0].base), Some(9), "the full bin's icon stays");
        assert_eq!(dock.tints.get(&dock.items[0].sources).cloned(), tint, "and its glow");
        dock.answer(&zoom, 7, RED);
        assert_ne!(width(&dock.items[0].zoom), Some(7), "nor is the empty one shown when pointed at");
        assert!(dock.zoom_lru.is_empty(), "nor counted as one of the big icons kept");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_glow_of_a_full_bin_is_never_taken_from_the_empty_ones_icon() {
        let (mut dock, held, home) = dock_with_bin("tint");
        let empty = held.jobs().remove(0);
        dock.bin_is(true);
        dock.answer(&empty, 7, RED);
        assert!(!dock.tints.contains_key(&dock.items[0].sources), "the full one's colour isn't known yet");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_bin_changing_again_and_again_ends_with_the_last_icon() {
        let (mut dock, held, home) = dock_with_bin("again");
        let mut asked = vec![held.jobs().remove(0)];
        for full in [true, false, true, false] {
            dock.bin_is(full);
            asked.push(held.jobs().remove(0));
        }
        // The answers in the worst order: the last asked for comes first.
        let sides = [20, 21, 22, 23, 24];
        for (job, side) in asked.iter().zip(sides).rev() {
            dock.answer(job, side, RED);
        }
        assert_eq!(width(&dock.items[0].base), Some(24));
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn only_icons_still_on_their_way_are_waited_for() {
        // `stamps_due` is over once every icon asked for has come.
        let (mut dock, held, home) = dock_with_bin("count");
        let first = held.jobs();
        dock.answer(&first[0], 7, RED);
        dock.answer(&first[1], 7, RED);
        dock.bin_is(true);
        let full = held.jobs().remove(0);
        dock.answer(&full, 9, RED);
        assert!(dock.stamps_due, "the last program's icon hasn't come");
        dock.answer(&first[2], 7, RED);
        assert!(!dock.stamps_due, "now they all have");
        let _ = std::fs::remove_dir_all(home);
        // And one that's no longer wanted isn't waited for, nor counted when it comes.
        let (mut dock, held, home) = dock_with_bin("count-again");
        let first = held.jobs();
        dock.bin_is(true);
        let full = held.jobs().remove(0);
        dock.answer(&first[1], 7, RED);
        dock.answer(&first[0], 7, RED);
        dock.answer(&full, 9, RED);
        assert!(dock.stamps_due, "the last program's icon hasn't come");
        dock.answer(&first[2], 7, RED);
        assert!(!dock.stamps_due);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_bin_windows_cant_answer_about_keeps_its_icon() {
        let (mut dock, held, home) = dock_with_bin("failed");
        let first = held.jobs();
        dock.bin_is(true);
        let full = held.jobs().remove(0);
        dock.answer(&full, 9, BLUE);
        *dock.bin_result.lock().unwrap() = Some(Err(windows::Win32::Foundation::E_UNEXPECTED.into()));
        dock.receive_bin_state();
        assert!(dock.bin_full && held.jobs().is_empty(), "still full, as far as anyone knows");
        assert_eq!(width(&dock.items[0].base), Some(9));
        assert!(dock.bin_checks.stale && dock.bin_checks.failed == 1, "and asked again later");
        drop(first);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_bin_that_changes_under_the_pointer_gets_its_new_big_icon_too() {
        let (mut dock, held, home) = dock_with_bin("pointed");
        held.jobs();
        dock.request_zoom(0);
        let empty = held.jobs().remove(0);
        dock.bin_is(true);
        let asked = held.jobs();
        assert_eq!(asked.iter().map(|job| job.part).collect::<Vec<_>>(), [Part::Base, Part::Zoom]);
        dock.answer(&asked[1], 30, BLUE);
        dock.answer(&empty, 31, RED);
        assert_eq!(width(&dock.items[0].zoom), Some(30));
        assert_eq!(dock.zoom_lru, [0]);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_bin_taken_off_the_dock_leaves_the_others_icons_alone() {
        let (mut dock, held, home) = dock_with_bin("removed");
        let empty = held.jobs().remove(0);
        dock.bin_is(true);
        let full = held.jobs().remove(0);
        dock.items.remove(0);
        dock.relayout();
        let _ = held.jobs();
        let before = width(&dock.items[0].base);
        dock.answer(&empty, 7, RED);
        dock.answer(&full, 9, BLUE);
        assert_eq!(width(&dock.items[0].base), before, "an answer about the bin isn't for what's in its place");
        assert!(dock.stamps_due, "nor taken for one of theirs");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_big_icon_made_for_the_old_state_never_crowds_out_another() {
        let (mut dock, held, home) = dock_with_bin("crowd");
        held.jobs();
        dock.request_zoom(1);
        let notepad = held.jobs().remove(0);
        dock.answer(&notepad, 30, BLUE);
        dock.request_zoom(0);
        let bin = held.jobs().remove(0);
        dock.bin_is(true);
        held.jobs();
        dock.answer(&bin, 30, RED);
        assert_eq!(dock.zoom_lru, [1], "Notepad's alone");
        assert_eq!(width(&dock.items[1].zoom), Some(30));
        let _ = std::fs::remove_dir_all(home);
    }

    /// A dock of twenty programs, ten at a time, that's never shown but saves its changes.
    fn long_dock(name: &str) -> (Dock, Home) {
        let dir = std::env::temp_dir().join(format!("dock-length-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let home = Home::new(dir);
        let mut text = String::from("version = 1\n\n[dock]\n# mine\nicons_at_a_time = 10 # ten\nspacing = 10\n");
        for i in 0..20 {
            text.push_str(&format!("\n[[item]]\nname = \"Item {i}\"\ntarget = 'C:\\Windows\\notepad.exe'\nargs = 'n{i}'\n"));
        }
        std::fs::write(home.config(), &text).unwrap();
        let store = Store::new(&home);
        let mut dock = Dock::new(None, config::parse(&text).unwrap().config, home.clone(), Some(store), Mode::Normal).unwrap();
        dock.removed = Some(Removed::new(&home));
        let (worker, _) = icons::Held::worker();
        dock.icons = Some(worker);
        dock.relayout();
        (dock, home)
    }

    impl Dock {
        /// Takes hold of the far end, and drags it to where it would settle on `icons` at a time.
        fn drag_end_to(&mut self, icons: u32) {
            let (offset, scale) = (self.scroll_target, self.layout.geo.scale);
            let mut pull = self.with_plan(|plan| Resize::new(plan, layout::End::Far, 0.0, plan.at_rest(), offset, true, scale)).unwrap();
            let step = if icons > self.settings.icons_at_a_time { 1.0 } else { -1.0 };
            let mut along = 0.0;
            while pull.picked().is_none_or(|rest| rest.icons != icons) {
                along += step;
                assert!(f32::abs(along) < 4000.0, "{icons} at a time is out of reach");
                pull.pull(along, Instant::now());
            }
            self.resize = Some(Resizing { pull, held: true, at: along, changed: true });
        }

        /// The dock as it's drawn once it has settled.
        fn settle_now(&mut self) -> Option<Action> {
            self.step_resize(Instant::now());
            self.finish_resize()
        }

        fn at_a_time(&self) -> (u32, usize) {
            (self.settings.icons_at_a_time, self.layout.scroll.as_ref().map_or(0, |s| ((s.view_end - s.view_start) / (self.layout.geo.icon + self.layout.geo.gap)).round() as usize))
        }
    }

    fn saved_length(home: &Home) -> Option<u32> {
        config::read_text(&home.config()).ok().and_then(|text| config::parse(&text).ok()).map(|parsed| parsed.config.dock.icons_at_a_time)
    }

    impl Dock {
        /// Waits for what's being saved, and hears what came of it.
        fn saves_come(&mut self) -> Option<Action> {
            assert!(self.saves.finish(Duration::from_secs(20)));
            self.receive_length_saves()
        }
    }

    #[test]
    fn letting_go_of_an_end_never_waits_for_another_windows_save() {
        let (mut dock, home) = long_dock("busy");
        assert_eq!(dock.at_a_time(), (10, 10));
        dock.drag_end_to(12);
        let busy = crate::store::another_program_saves_in(&home.dir);
        let since = Instant::now();
        let said = dock.let_go_of_end(true);
        let took = since.elapsed();
        assert!(dock.settle_now().is_none());
        assert_eq!((dock.at_a_time(), saved_length(&home)), ((12, 12), Some(10)), "settled, and not in the file yet");
        drop(busy);
        assert!(said.is_none(), "nothing went wrong yet");
        assert!(took < Duration::from_millis(500), "the dock stood still for {} ms", took.as_millis());
        assert!(dock.saves_come().is_none());
        assert_eq!((dock.at_a_time(), saved_length(&home)), ((12, 12), Some(12)));
        let text = config::read_text(&home.config()).unwrap();
        assert!(text.contains("# mine\nicons_at_a_time = 12 # ten\nspacing = 10"), "{text}");
        assert_eq!(dock.loaded_text, Some(fingerprint(&text)), "read back");
        let _ = std::fs::remove_dir_all(&home.dir);
    }

    #[test]
    fn a_length_that_cant_be_saved_goes_back_and_says_why() {
        let _alone = store::one_test(); // (a save refused is tried for a second)
        let (mut dock, home) = long_dock("refused");
        let set_read_only = |on: bool| {
            let mut permissions = std::fs::metadata(home.config()).unwrap().permissions();
            permissions.set_readonly(on);
            std::fs::set_permissions(home.config(), permissions).unwrap();
        };
        dock.drag_end_to(12);
        set_read_only(true);
        assert!(dock.let_go_of_end(true).is_none());
        dock.settle_now();
        let said = dock.saves_come();
        set_read_only(false);
        assert!(matches!(said, Some(Action::Error(why)) if why.starts_with("Couldn't save your dock")));
        assert_eq!((dock.at_a_time(), saved_length(&home)), ((10, 10), Some(10)));
        // And an end can be dragged again.
        dock.drag_end_to(8);
        dock.let_go_of_end(true);
        dock.settle_now();
        dock.saves_come();
        assert_eq!((dock.at_a_time(), saved_length(&home)), ((8, 8), Some(8)));
        let _ = std::fs::remove_dir_all(&home.dir);
    }

    #[test]
    fn a_second_drag_is_never_undone_by_the_first_ones_save() {
        let (mut dock, home) = long_dock("second");
        let busy = crate::store::another_program_saves_in(&home.dir);
        for icons in [12, 7] {
            dock.drag_end_to(icons);
            dock.let_go_of_end(true);
            dock.settle_now();
        }
        // What came of the first is heard while the second is still being held up.
        dock.length_saved.lock().unwrap().push((dock.length_save.as_ref().unwrap().ticket - 1, LengthSaved::Failed("busy".into())));
        assert!(dock.receive_length_saves().is_none(), "nothing to say about a length nobody wants any more");
        assert_eq!(dock.at_a_time(), (7, 7));
        drop(busy);
        assert!(dock.saves_come().is_none());
        assert_eq!((dock.at_a_time(), saved_length(&home)), ((7, 7), Some(7)));
        let _ = std::fs::remove_dir_all(&home.dir);
    }

    #[test]
    fn a_change_made_elsewhere_while_a_length_is_saved_is_kept() {
        let (mut dock, home) = long_dock("elsewhere");
        let store = Store::new(&home);
        // Dock settings has the folder; the end is let go of; Dock settings saves another setting,
        // and the dock reads it, all before the dock's turn to save.
        let busy = crate::store::another_program_saves_in(&home.dir);
        dock.drag_end_to(12);
        dock.let_go_of_end(true);
        dock.settle_now();
        let text = config::read_text(&home.config()).unwrap();
        std::fs::write(home.config(), text.replace("spacing = 10", "spacing = 14")).unwrap();
        dock.reload().unwrap();
        assert_eq!((dock.settings.spacing, dock.settings.icons_at_a_time), (14.0, 12), "the length chosen stays while it's on its way");
        drop(busy);
        assert!(dock.saves_come().is_none());
        assert_eq!((dock.settings.spacing, dock.at_a_time(), saved_length(&home)), (14.0, (12, 12), Some(12)));
        // The same, and Dock settings chose the length: that's the newer choice.
        let busy = crate::store::another_program_saves_in(&home.dir);
        dock.drag_end_to(9);
        dock.let_go_of_end(true);
        dock.settle_now();
        std::thread::sleep(Duration::from_millis(30));
        let text = config::read_text(store.config_path()).unwrap();
        std::fs::write(home.config(), text.replace("icons_at_a_time = 12", "icons_at_a_time = 5")).unwrap();
        drop(busy);
        assert!(dock.saves_come().is_none());
        assert_eq!((dock.at_a_time(), saved_length(&home)), ((5, 5), Some(5)));
        let _ = std::fs::remove_dir_all(&home.dir);
    }

    #[test]
    fn a_length_is_saved_only_when_its_wanted_and_the_file_may_change() {
        let (mut dock, home) = long_dock("unwanted");
        let text = config::read_text(&home.config()).unwrap();
        dock.drag_end_to(12);
        assert!(dock.let_go_of_end(false).is_none(), "Esc, or a right-click");
        dock.settle_now();
        assert!(dock.length_save.is_none());
        dock.drag_end_to(12);
        dock.mode = Mode::ReadOnly;
        assert!(matches!(dock.let_go_of_end(true), Some(Action::Error(_))), "a newer dock's file: said at once");
        dock.settle_now();
        assert!(dock.length_save.is_none());
        assert_eq!((dock.at_a_time(), config::read_text(&home.config()).unwrap()), ((10, 10), text));
        let _ = std::fs::remove_dir_all(&home.dir);
    }

    #[test]
    fn a_length_just_chosen_is_saved_before_the_dock_ends() {
        let (mut dock, home) = long_dock("ending");
        let busy = crate::store::another_program_saves_in(&home.dir);
        dock.drag_end_to(12);
        dock.let_go_of_end(true);
        assert_eq!(saved_length(&home), Some(10));
        let free = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(busy);
        });
        dock.finish_saves();
        assert_eq!(saved_length(&home), Some(12));
        free.join().unwrap();
        let _ = std::fs::remove_dir_all(&home.dir);
    }

    #[test]
    fn a_saved_length_is_read_back_only_when_nothing_is_in_use() {
        let (mut dock, home) = long_dock("in-use");
        dock.drag_end_to(12);
        dock.let_go_of_end(true);
        dock.settle_now();
        dock.menu_open = true;
        assert!(dock.saves_come().is_none());
        assert!(dock.length_read && dock.loaded_text.is_none(), "not under the open menu");
        assert!(dock.check_config_now().is_none() && dock.length_read);
        dock.menu_open = false;
        assert!(dock.check_config_now().is_none());
        assert!(!dock.length_read && dock.loaded_text.is_some());
        assert_eq!(dock.at_a_time(), (12, 12));
        let _ = std::fs::remove_dir_all(&home.dir);
    }
}
