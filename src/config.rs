//! Dock configuration: a plain, human-readable TOML file you can also edit by hand.
//! Format version 1 is described in docs/config-format.md. Older files (no `version` line)
//! still load, and `migrate` upgrades them in place, keeping comments.

use serde::Deserialize;
use toml_edit::{DocumentMut, Item as TomlItem, Table, value};

pub const CURRENT_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct DockSettings {
    /// Icon size in logical pixels (RocketDock's "IconMin").
    pub icon_size: f32,
    /// How big a hovered icon gets, in logical pixels (RocketDock's "IconMax"). Never below icon_size.
    pub zoom_size: f32,
    /// How long the zoom in/out takes.
    pub zoom_ms: u64,
    /// Gap between icons, in logical pixels.
    pub spacing: f32,
    /// How long the pointer must rest at the screen edge before the dock appears.
    pub popup_delay_ms: u64,
    /// How long after the pointer leaves before the dock hides.
    pub hide_delay_ms: u64,
    /// How long the slide down onto the screen takes. 0 = appear instantly.
    pub slide_in_ms: u64,
    /// How long the slide back up takes. 0 = vanish instantly.
    pub slide_out_ms: u64,
    pub show_labels: bool,
    /// Every icon's name under it all the time, not only the one under the pointer (with
    /// `show_labels` on). Long names are cut short with "…".
    pub always_show_labels: bool,
    /// Label text size, in logical pixels.
    pub label_size: f32,
    /// How solid the dock's background (panel, edge and shadow) is, in percent. 0 = icons only.
    pub background_opacity: u32,
    /// How solid icons are, in percent; the one under the pointer becomes fully solid.
    pub icon_opacity: u32,
    pub launch_effect: LaunchEffect,
    /// How icons grow under the pointer: only the one pointed at (the default), or those beside it
    /// too, the dock making room for them or not.
    pub hover_zoom: HoverZoom,
    /// How the icon pointed at moves, once: not at all (the default), or one of these.
    pub hover_move: HoverMove,
    /// Icons can't be dragged around or off the dock (right-click → Lock icons).
    pub locked: bool,
    /// An item opens with a double click, not one click (Dock settings > Behaviour). A group
    /// still opens with one click; the items in it need a double click too.
    pub double_click: bool,
    /// The dock's panel: light (CrystalXP-style, the default) or dark. Used by the classic style.
    pub look: DockLook,
    /// The panel's style: classic (the light or dark panel of `look`, the default), glass,
    /// frosted, or capsule (floating, light or dark with Windows' app mode).
    pub style: DockStyle,
    /// A soft glow behind the icon under the pointer: none (the default), Windows' accent
    /// colour, or each icon's own main colour.
    pub hover_glow: HoverGlow,
    /// The hover glow stays a moment after the pointer has moved on.
    pub afterglow: bool,
    /// Which screen the dock is on: "main" (Windows' main screen, the default) or a screen's id
    /// (Settings > Screen sets it). A screen that isn't plugged in gives the main one.
    pub monitor: String,
    /// A keyboard shortcut that brings the dock out, like "Ctrl+Shift+D"; empty for none (the
    /// default). See `hotkey::parse`.
    pub hotkey: String,
    /// Ask GitHub once a day whether there's a newer version, and say so once if there is
    /// (Dock settings > About). Off unless ticked: the dock goes online only for this.
    pub check_updates: bool,
    /// The dock's icon in the system tray (Dock settings > Behaviour): a click brings the dock
    /// out, a right-click shows its menu. On unless turned off.
    pub tray_icon: bool,
    /// The dock slides out of sight when you're not using it (the default; RocketDock's
    /// AutoHide). Off: it stays out, in the way `stay_out` says (right-click > Hide automatically).
    pub auto_hide: bool,
    /// How it stays out when it doesn't hide: behind windows (they cover it; resting the pointer
    /// at the edge brings it over them), always behind them, or on top of them.
    pub stay_out: StayOut,
    /// The screen edge the dock is on (Settings > Screen): top (the default), bottom, left or right.
    pub edge: Edge,
    /// When the icons at their size don't fit along the screen (Settings > Screen): they shrink
    /// until they do (the default), or keep their size and scroll, with arrows at the dock's ends.
    pub overflow: Overflow,
    /// How many icons show at a time (Settings > Screen, or an end of the dock dragged): 0 (the
    /// default) for as many as fit. With a number, the dock is only that long: the icons keep
    /// their size and scroll, as with `overflow = "scroll"`.
    pub icons_at_a_time: u32,
    /// The dock's ends can be dragged to change that (Settings > Screen). On unless turned off.
    pub drag_to_resize: bool,
    /// A folder showing what's inside (Dock settings > Screen): at most this many across, and
    /// this many rows in sight before it scrolls ("without scrolling": as many as fit those).
    pub folder_columns: u32,
    pub folder_rows: u32,
    /// The language the dock speaks (Dock settings > Look > Language): "auto" (the default) for
    /// Windows' own display language, or one of `text::LANGUAGES`' codes ("de", "pt-BR").
    pub language: String,
}

/// A screen edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Edge {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub const NAMES: &[(&str, Edge)] = &[("top", Edge::Top), ("bottom", Edge::Bottom), ("left", Edge::Left), ("right", Edge::Right)];

    /// Along the left or right edge: the dock runs down the screen.
    pub fn is_side(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

/// What the dock does when its icons don't fit along the screen (see `DockSettings::overflow`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Overflow {
    /// Icons, gaps and padding shrink together until the dock fits (like RocketDock).
    #[default]
    Shrink,
    /// Icons keep their size; the dock reaches across the screen with an arrow at each end, and
    /// the icons scroll between them.
    Scroll,
}

impl Overflow {
    pub const NAMES: &[(&str, Overflow)] = &[("shrink", Overflow::Shrink), ("scroll", Overflow::Scroll)];
}

/// How the dock stays out when it doesn't hide (see `DockSettings::stay_out`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StayOut {
    /// On the desktop: windows cover it; resting the pointer at the edge brings it over them
    /// until the pointer leaves (RocketDock's Normal layering with Popup on Mouseover).
    #[default]
    BehindWindows,
    /// On the desktop, and the pointer never brings it over the windows covering it; only the
    /// keyboard shortcut does, for a moment (RocketDock's Always on bottom). A full-screen program
    /// covers it like any window, rather than sending it away.
    AlwaysBehind,
    /// Over every window (RocketDock's Always on top).
    OnTop,
}

impl StayOut {
    pub const NAMES: &[(&str, StayOut)] =
        &[("behind-windows", StayOut::BehindWindows), ("always-behind", StayOut::AlwaysBehind), ("on-top", StayOut::OnTop)];

    /// Rests at the bottom of the windows, so any window covers it.
    pub fn behind(self) -> bool {
        matches!(self, StayOut::BehindWindows | StayOut::AlwaysBehind)
    }

    /// The pointer at the edge brings it over the windows covering it.
    pub fn comes_up_at_edge(self) -> bool {
        self == StayOut::BehindWindows
    }
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            icon_size: 53.0,
            zoom_size: 64.0,
            zoom_ms: 120,
            spacing: 10.0,
            popup_delay_ms: 350,
            hide_delay_ms: 250,
            slide_in_ms: 250, // RocketDock's "AutoHideTicks"
            slide_out_ms: 250,
            show_labels: true,
            always_show_labels: false,
            label_size: 12.5,
            background_opacity: 100,
            icon_opacity: 100,
            launch_effect: LaunchEffect::Bounce,
            hover_zoom: HoverZoom::One,
            hover_move: HoverMove::None,
            locked: false,
            double_click: false,
            look: DockLook::Light,
            style: DockStyle::Classic,
            hover_glow: HoverGlow::None,
            afterglow: false,
            monitor: "main".into(),
            hotkey: String::new(),
            check_updates: false,
            tray_icon: true,
            auto_hide: true,
            stay_out: StayOut::BehindWindows,
            edge: Edge::Top,
            overflow: Overflow::Shrink,
            icons_at_a_time: 0,
            drag_to_resize: true,
            folder_columns: 4,
            folder_rows: 5,
            language: "auto".into(),
        }
    }
}

/// The fewest and most icons that can be asked for at a time (`icons_at_a_time`; 0 is as many as fit).
pub const ICONS_AT_A_TIME: (u32, u32) = (3, 99);

/// The least and most a folder's grid can be across or down (`folder_columns`, `folder_rows`).
pub const FOLDER_GRID: (u32, u32) = (2, 8);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    App,
    Separator,
    Group,
    RecycleBin,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    #[default]
    Normal,
    Minimized,
    Maximized,
}

/// The dock's look: a light panel (the default) or a dark one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DockLook {
    #[default]
    Light,
    Dark,
}

impl DockLook {
    pub const NAMES: &[(&str, DockLook)] = &[("light", DockLook::Light), ("dark", DockLook::Dark)];
}

/// The panel's style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DockStyle {
    /// The light or dark panel of `look`, hanging from the screen edge.
    #[default]
    Classic,
    /// Almost clear, with a bright rim and rounder corners.
    Glass,
    /// Milky white, readable on any wallpaper.
    Frosted,
    /// Floats just below the screen edge, with round ends; light or dark with Windows' app mode.
    Capsule,
}

impl DockStyle {
    pub const NAMES: &[(&str, DockStyle)] =
        &[("classic", DockStyle::Classic), ("glass", DockStyle::Glass), ("frosted", DockStyle::Frosted), ("capsule", DockStyle::Capsule)];
}

/// A word from a list (`look`, `style`): one the dock doesn't know (a typo, or a choice from a
/// newer version) gives the default with a warning, so the file still loads.
fn choice<T: Copy>(key: &str, word: Option<&str>, names: &[(&str, T)], default: T, warnings: &mut Vec<String>) -> T {
    let Some(word) = word else { return default };
    match names.iter().find(|(name, _)| name.eq_ignore_ascii_case(word.trim())) {
        Some(&(_, value)) => value,
        None => {
            let known: Vec<&str> = names.iter().map(|(name, _)| *name).collect();
            warnings.push(format!("[dock] {key} = \"{word}\" isn't one of {}; using {}", known.join(", "), names[0].0));
            default
        }
    }
}

/// What a clicked icon does (see `effects::Move` for the movements).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LaunchEffect {
    #[default]
    Bounce,
    None,
    /// The clicked icon glows up for a moment (in the hover glow's colour).
    Glow,
    Jump,
    Rock,
    Swing,
    Squish,
    Spin,
    Flip,
    /// A copy of it grows and fades.
    Zoom,
}

impl LaunchEffect {
    pub const NAMES: &[(&str, LaunchEffect)] = &[
        ("bounce", LaunchEffect::Bounce),
        ("none", LaunchEffect::None),
        ("glow", LaunchEffect::Glow),
        ("jump", LaunchEffect::Jump),
        ("rock", LaunchEffect::Rock),
        ("swing", LaunchEffect::Swing),
        ("squish", LaunchEffect::Squish),
        ("spin", LaunchEffect::Spin),
        ("flip", LaunchEffect::Flip),
        ("zoom", LaunchEffect::Zoom),
    ];
}

/// The word a choice is written as in the file.
pub fn word<T: Copy + PartialEq>(names: &[(&'static str, T)], value: T) -> &'static str {
    names.iter().find(|(_, choice)| *choice == value).map_or("", |(word, _)| word)
}

/// How the icons under and beside the pointer grow (to `zoom_size`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HoverZoom {
    /// Only the one pointed at.
    #[default]
    One,
    /// Those beside it too, less and less, and the dock grows longer to make room for them.
    Magnify,
    /// Those beside it too, but the dock stays as long as it is: they overlap.
    Flat,
}

impl HoverZoom {
    pub const NAMES: &[(&str, HoverZoom)] = &[("one", HoverZoom::One), ("magnify", HoverZoom::Magnify), ("flat", HoverZoom::Flat)];
}

/// How the icon pointed at moves, once (see `effects::Move`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HoverMove {
    #[default]
    None,
    Jump,
    Rock,
    Swing,
    Squish,
}

impl HoverMove {
    pub const NAMES: &[(&str, HoverMove)] =
        &[("none", HoverMove::None), ("jump", HoverMove::Jump), ("rock", HoverMove::Rock), ("swing", HoverMove::Swing), ("squish", HoverMove::Squish)];
}

/// The glow behind the icon under the pointer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HoverGlow {
    #[default]
    None,
    /// Windows' accent colour (Settings > Personalisation > Colours).
    Accent,
    /// Each icon's own main colour.
    Icon,
}

impl HoverGlow {
    pub const NAMES: &[(&str, HoverGlow)] = &[("none", HoverGlow::None), ("accent", HoverGlow::Accent), ("icon", HoverGlow::Icon)];
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ItemConfig {
    pub kind: Kind,
    pub name: String,
    /// What to open: an app, file, folder, URL, or a shell location such as `::{CLSID}`.
    pub target: String,
    /// Store/packaged app identity.
    pub app_id: String,
    pub args: String,
    pub start_in: String,
    /// Image file, or an icon inside a file: `file,-resource id` / `file,index`.
    pub icon: String,
    pub run: RunState,
    pub admin: bool,
    /// For a folder: what a click shows (`View`). Read as text, so a value from a newer
    /// version just opens the folder.
    pub view: String,
    /// Children of a group.
    pub items: Vec<ItemConfig>,
    /// Version 0 spelling of `kind = "separator"`; read, never written.
    separator: bool,
}

/// What a click on a folder shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    /// The folder in File Explorer, as for any item.
    #[default]
    Folder,
    /// What's inside, in a pop-up like a group's, read when clicked; past `folder_rows` rows it
    /// scrolls.
    Grid,
    /// The same without scrolling: as many as fit (`folder_columns` x `folder_rows`), the last
    /// tile opening the folder in File Explorer for the rest.
    GridFit,
    /// What's inside as a list, like a menu: a row each, small icons, and a subfolder's list
    /// opening beside it when pointed at.
    List,
}

impl View {
    pub fn shows_inside(self) -> bool {
        self != View::Folder
    }
}

/// The Recycle Bin's shell location.
pub const RECYCLE_BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";

impl ItemConfig {
    /// A plain item that opens `target`.
    pub fn new(name: impl Into<String>, target: impl Into<String>) -> Self {
        Self { name: name.into(), target: target.into(), ..Default::default() }
    }

    pub fn is_separator(&self) -> bool {
        self.kind == Kind::Separator
    }

    /// What a click on this folder shows. Anything but a plain item opens as it always has.
    pub fn view(&self) -> View {
        if self.kind != Kind::App {
            return View::Folder;
        }
        match self.view.trim().to_ascii_lowercase().as_str() {
            "grid" => View::Grid,
            // ("grid-30": its name in builds before the grid's size could be chosen.)
            "grid-fit" | "grid-30" => View::GridFit,
            "list" => View::List,
            _ => View::Folder,
        }
    }

    /// What clicking opens. The Recycle Bin needs no target in the file.
    pub fn launch_target(&self) -> &str {
        if self.kind == Kind::RecycleBin && self.target.trim().is_empty() { RECYCLE_BIN } else { &self.target }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Config {
    #[allow(dead_code)] // kept for diagnostics and future migrations
    pub version: i64,
    pub dock: DockSettings,
    pub items: Vec<ItemConfig>,
}

/// The result of reading a file: the settings to use plus anything worth telling the user.
#[derive(Debug, Clone, Default)]
pub struct Parsed {
    pub config: Config,
    pub warnings: Vec<String>,
    /// The file is an older format that `migrate` can upgrade.
    pub needs_migration: bool,
    /// The file comes from a newer dock; use it but never save over it.
    pub read_only: bool,
}

/// The file exactly as written, before defaults and checks.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawConfig {
    version: Option<i64>,
    dock: RawDock,
    #[serde(rename = "item")]
    items: Vec<ItemConfig>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawDock {
    icon_size: Option<f32>,
    zoom_size: Option<f32>,
    zoom_ms: Option<u64>,
    spacing: Option<f32>,
    popup_delay_ms: Option<u64>,
    hide_delay_ms: Option<u64>,
    slide_in_ms: Option<u64>,
    slide_out_ms: Option<u64>,
    show_labels: Option<bool>,
    always_show_labels: Option<bool>,
    label_size: Option<f32>,
    background_opacity: Option<u32>,
    icon_opacity: Option<u32>,
    launch_effect: Option<String>,
    hover_zoom: Option<String>,
    hover_move: Option<String>,
    locked: Option<bool>,
    double_click: Option<bool>,
    look: Option<String>,
    style: Option<String>,
    hover_glow: Option<String>,
    afterglow: Option<bool>,
    monitor: Option<String>,
    hotkey: Option<String>,
    check_updates: Option<bool>,
    tray_icon: Option<bool>,
    auto_hide: Option<bool>,
    stay_out: Option<String>,
    edge: Option<String>,
    overflow: Option<String>,
    icons_at_a_time: Option<u32>,
    drag_to_resize: Option<bool>,
    folder_columns: Option<u32>,
    folder_rows: Option<u32>,
    language: Option<String>,
    /// Version 0: zoom as a multiple of icon_size.
    hover_scale: Option<f32>,
}

const ROOT_KEYS: &[&str] = &["version", "dock", "item"];
pub(crate) const DOCK_KEYS: &[&str] = &[
    "icon_size", "zoom_size", "zoom_ms", "spacing", "popup_delay_ms", "hide_delay_ms",
    "slide_in_ms", "slide_out_ms", "show_labels", "always_show_labels", "label_size", "background_opacity", "icon_opacity",
    "launch_effect", "hover_zoom", "hover_move", "locked", "double_click", "look", "style", "hover_glow", "afterglow", "monitor", "hotkey", "check_updates", "tray_icon", "auto_hide", "stay_out",
    "edge", "overflow", "icons_at_a_time", "drag_to_resize", "folder_columns", "folder_rows", "language", "hover_scale",
];
pub(crate) const ITEM_KEYS: &[&str] = &[
    "kind", "name", "target", "app_id", "args", "start_in", "icon", "run", "admin", "view", "items", "separator",
];

/// What's said about a file that isn't text the dock can read (in English: said with `text::t`).
pub const NOT_TEXT: &str =
    n!("It isn't saved as UTF-8 text, the kind the dock reads. If you edited it, save it again with the encoding set to UTF-8.");

/// Reads a dock file as text: UTF-8, with or without a byte-order mark, or UTF-16 with one
/// (Notepad's "Unicode", and what Windows PowerShell's `>` writes). Anything else is
/// `InvalidData`, said in plain words (`NOT_TEXT`, in the language in use).
pub fn read_text(path: &std::path::Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    decode(bytes).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, crate::text::t(NOT_TEXT)))
}

fn decode(bytes: Vec<u8>) -> Option<String> {
    fn utf16(rest: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
        let (pairs, odd) = rest.as_chunks::<2>();
        if !odd.is_empty() {
            return None;
        }
        String::from_utf16(&pairs.iter().map(|&pair| unit(pair)).collect::<Vec<u16>>()).ok()
    }
    match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8(bytes).ok(),
    }
}

pub fn load(path: &std::path::Path) -> Result<Parsed, String> {
    let text = read_text(path).map_err(|e| tr!("Could not read {file}: {why}", file = path.display(), why = e))?;
    parse(&text).map_err(|e| tr!("{file} has an error:\n\n{why}", file = path.display(), why = e))
}

/// Parses config text. Missing values get defaults; out-of-range values are clamped with a
/// warning; unknown keys are warned about and otherwise ignored.
pub fn parse(text: &str) -> Result<Parsed, String> {
    let raw: RawConfig = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut warnings = unknown_keys(text);
    let version = raw.version.unwrap_or(0);

    let d = DockSettings::default();
    let r = &raw.dock;
    // A value that isn't a real number (`nan`, `inf`, `1e999`) gets the default; one out of
    // range is brought into it.
    let mut clamp = |key: &str, value: f32, default: f32, lo: f32, hi: f32| -> f32 {
        if !value.is_finite() {
            warnings.push(format!("[dock] {key} = {value} isn't a usable number; using {default}"));
            return default;
        }
        let clamped = value.clamp(lo, hi);
        if clamped != value {
            warnings.push(format!("[dock] {key} = {value} is out of range ({lo}–{hi}); using {clamped}"));
        }
        clamped
    };
    let icon_size = clamp("icon_size", r.icon_size.unwrap_or(d.icon_size), d.icon_size, 16.0, 256.0);
    let usual_zoom = (icon_size * 1.2).round();
    let zoom = r.zoom_size.or(r.hover_scale.map(|scale| (icon_size * scale).round())).unwrap_or(usual_zoom);
    let zoom_size = clamp("zoom_size", zoom, usual_zoom, icon_size, 512.0);
    let spacing = clamp("spacing", r.spacing.unwrap_or(d.spacing), d.spacing, 0.0, 64.0);
    let label_size = clamp("label_size", r.label_size.unwrap_or(d.label_size), d.label_size, 8.0, 24.0);
    let background_opacity = clamp("background_opacity", r.background_opacity.unwrap_or(d.background_opacity) as f32, 100.0, 0.0, 100.0) as u32;
    let icon_opacity = clamp("icon_opacity", r.icon_opacity.unwrap_or(d.icon_opacity) as f32, 100.0, 10.0, 100.0) as u32;
    let icons_at_a_time = match r.icons_at_a_time.unwrap_or(d.icons_at_a_time) {
        0 => 0, // as many as fit
        n => clamp("icons_at_a_time", n as f32, d.icons_at_a_time as f32, ICONS_AT_A_TIME.0 as f32, ICONS_AT_A_TIME.1 as f32) as u32,
    };
    let (least, most) = (FOLDER_GRID.0 as f32, FOLDER_GRID.1 as f32);
    let folder_columns = clamp("folder_columns", r.folder_columns.unwrap_or(d.folder_columns) as f32, d.folder_columns as f32, least, most) as u32;
    let folder_rows = clamp("folder_rows", r.folder_rows.unwrap_or(d.folder_rows) as f32, d.folder_rows as f32, least, most) as u32;
    let mut clamp_ms = |key: &str, value: Option<u64>, default: u64, hi: u64| -> u64 {
        let value = value.unwrap_or(default);
        if value > hi {
            warnings.push(format!("[dock] {key} = {value} is out of range (0–{hi}); using {hi}"));
        }
        value.min(hi)
    };
    let dock = DockSettings {
        icon_size,
        zoom_size,
        zoom_ms: clamp_ms("zoom_ms", r.zoom_ms, d.zoom_ms, 2000),
        spacing,
        popup_delay_ms: clamp_ms("popup_delay_ms", r.popup_delay_ms, d.popup_delay_ms, 5000),
        hide_delay_ms: clamp_ms("hide_delay_ms", r.hide_delay_ms, d.hide_delay_ms, 5000),
        slide_in_ms: clamp_ms("slide_in_ms", r.slide_in_ms, d.slide_in_ms, 2000),
        slide_out_ms: clamp_ms("slide_out_ms", r.slide_out_ms, d.slide_out_ms, 2000),
        show_labels: r.show_labels.unwrap_or(d.show_labels),
        always_show_labels: r.always_show_labels.unwrap_or(d.always_show_labels),
        label_size,
        background_opacity,
        icon_opacity,
        launch_effect: choice("launch_effect", r.launch_effect.as_deref(), LaunchEffect::NAMES, d.launch_effect, &mut warnings),
        hover_zoom: choice("hover_zoom", r.hover_zoom.as_deref(), HoverZoom::NAMES, d.hover_zoom, &mut warnings),
        hover_move: choice("hover_move", r.hover_move.as_deref(), HoverMove::NAMES, d.hover_move, &mut warnings),
        locked: r.locked.unwrap_or(d.locked),
        double_click: r.double_click.unwrap_or(d.double_click),
        look: choice("look", r.look.as_deref(), DockLook::NAMES, d.look, &mut warnings),
        style: choice("style", r.style.as_deref(), DockStyle::NAMES, d.style, &mut warnings),
        hover_glow: choice("hover_glow", r.hover_glow.as_deref(), HoverGlow::NAMES, d.hover_glow, &mut warnings),
        afterglow: r.afterglow.unwrap_or(d.afterglow),
        monitor: r.monitor.clone().filter(|m| !m.trim().is_empty()).unwrap_or(d.monitor),
        hotkey: match r.hotkey.as_deref().map(crate::hotkey::parse) {
            Some(Ok(Some(hotkey))) => crate::hotkey::format(hotkey),
            Some(Err(e)) => {
                warnings.push(format!("[dock] hotkey: {e}; no shortcut for now"));
                String::new()
            }
            _ => String::new(),
        },
        check_updates: r.check_updates.unwrap_or(d.check_updates),
        tray_icon: r.tray_icon.unwrap_or(d.tray_icon),
        auto_hide: r.auto_hide.unwrap_or(d.auto_hide),
        stay_out: choice("stay_out", r.stay_out.as_deref(), StayOut::NAMES, d.stay_out, &mut warnings),
        edge: choice("edge", r.edge.as_deref(), Edge::NAMES, d.edge, &mut warnings),
        overflow: choice("overflow", r.overflow.as_deref(), Overflow::NAMES, d.overflow, &mut warnings),
        icons_at_a_time,
        drag_to_resize: r.drag_to_resize.unwrap_or(d.drag_to_resize),
        folder_columns,
        folder_rows,
        language: match r.language.as_deref().map(str::trim) {
            None | Some("") => d.language,
            Some(word) if word.eq_ignore_ascii_case("auto") => d.language,
            Some(word) => match crate::text::LANGUAGES.iter().find(|language| language.code.eq_ignore_ascii_case(word)) {
                Some(language) => language.code.to_string(),
                None => {
                    let codes: Vec<&str> = crate::text::LANGUAGES.iter().map(|language| language.code).collect();
                    warnings.push(format!("[dock] language = \"{word}\" isn't one the dock has ({}, or \"auto\"); using Windows' language", codes.join(", ")));
                    d.language
                }
            },
        },
    };

    let mut items = raw.items;
    normalize_items(&mut items);
    let needs_migration = version < CURRENT_VERSION;
    let read_only = version > CURRENT_VERSION;
    if read_only {
        warnings.push(format!(
            "this file is version {version}, newer than this dock understands ({CURRENT_VERSION}); it won't be saved over"
        ));
    }
    Ok(Parsed { config: Config { version, dock, items }, warnings, needs_migration, read_only })
}

fn normalize_items(items: &mut [ItemConfig]) {
    for item in items {
        if item.separator {
            item.kind = Kind::Separator;
            item.separator = false;
        }
        normalize_items(&mut item.items);
    }
}

/// Warnings for keys the dock doesn't know (typos, settings from a newer version), with line numbers.
fn unknown_keys(text: &str) -> Vec<String> {
    let Ok(doc) = toml_edit::Document::parse(text) else { return Vec::new() };
    let line = |span: Option<std::ops::Range<usize>>| span.map(|s| text[..s.start].matches('\n').count() + 1);
    let mut warnings = Vec::new();
    let mut check = |table: &Table, allowed: &[&str], place: &str| {
        for (key, _) in table.iter() {
            if !allowed.contains(&key) {
                let at = table.key(key).and_then(|k| line(k.span())).map(|n| format!("line {n}: ")).unwrap_or_default();
                warnings.push(format!("{at}unknown setting '{key}' in {place} (ignored)"));
            }
        }
    };
    check(doc.as_table(), ROOT_KEYS, "the file");
    if let Some(dock) = doc.get("dock").and_then(TomlItem::as_table) {
        check(dock, DOCK_KEYS, "[dock]");
    }
    fn items<'a>(item: Option<&'a TomlItem>) -> Vec<&'a Table> {
        item.and_then(TomlItem::as_array_of_tables).map(|a| a.iter().collect()).unwrap_or_default()
    }
    for table in items(doc.get("item")) {
        check(table, ITEM_KEYS, "an [[item]]");
        for child in items(table.get("items")) {
            check(child, ITEM_KEYS, "a group's item");
        }
    }
    warnings
}

/// Upgrades older files to the current format, keeping comments and layout:
/// adds `version`, turns `hover_scale` into `zoom_size`, `separator = true` into `kind = "separator"`.
pub fn migrate(text: &str) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    if doc.get("version").is_none() {
        doc.insert("version", value(CURRENT_VERSION));
    }
    if let Some(dock) = doc.get_mut("dock").and_then(TomlItem::as_table_mut) {
        if let Some(scale) = dock.remove("hover_scale").and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64))) {
            if !dock.contains_key("zoom_size") {
                let icon = dock
                    .get("icon_size")
                    .and_then(|v| v.as_float().or(v.as_integer().map(|i| i as f64)))
                    .unwrap_or(53.0);
                let mut zoom = value((icon * scale).round() as i64);
                if let Some(v) = zoom.as_value_mut() {
                    v.decor_mut().set_suffix("  # how big a hovered icon gets (was hover_scale)");
                }
                dock.insert("zoom_size", zoom);
            }
        }
    }
    fn fix_items(item: Option<&mut TomlItem>) {
        let Some(array) = item.and_then(TomlItem::as_array_of_tables_mut) else { return };
        for table in array.iter_mut() {
            if let Some(separator) = table.remove("separator") {
                if separator.as_bool() == Some(true) && !table.contains_key("kind") {
                    table.insert("kind", value("separator"));
                }
            }
            fix_items(table.get_mut("items"));
        }
    }
    fix_items(doc.get_mut("item"));
    Ok(doc.to_string())
}

/// Decides when a saved dock.toml should be reloaded. A new file date must be seen on two
/// checks in a row, so a file that's still being written is never read half-finished.
#[derive(Debug, Default)]
pub struct ChangeWatch<T> {
    loaded: Option<T>,
    pending: Option<T>,
}

impl<T: PartialEq + Copy> ChangeWatch<T> {
    pub fn new(loaded: Option<T>) -> Self {
        Self { loaded, pending: None }
    }

    /// Records the version just loaded (or just tried, so a broken file is reported once).
    pub fn loaded(&mut self, stamp: Option<T>) {
        self.loaded = stamp;
        self.pending = None;
    }

    /// A new version has been seen once and is waiting for its second look.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Feed the current file date; returns true when it's time to reload.
    pub fn observe(&mut self, stamp: T) -> bool {
        if Some(stamp) == self.loaded {
            self.pending = None;
            false
        } else if self.pending != Some(stamp) {
            self.pending = Some(stamp);
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V0: &str = r#"# Desktop Dock test config
[dock]
icon_size = 53        # same as RocketDock
hover_scale = 1.2     # old name
spacing = 10

[[item]]
name = "Chrome"
target = 'C:\chrome.exe'

[[item]]
separator = true

[[item]]
name = "Discord"   # chat
target = 'C:\Discord\Update.exe'
"#;

    fn ok(text: &str) -> Parsed {
        parse(text).unwrap()
    }

    #[test]
    fn a_folder_shows_whats_inside_only_when_asked() {
        let parsed = ok("version = 1\n[[item]]\nname = 'F'\ntarget = 'C:\\F'\nview = \"grid\"\n\n[[item]]\nname = 'G'\ntarget = 'C:\\G'\n");
        assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
        assert_eq!(parsed.config.items[0].view(), View::Grid);
        assert_eq!(parsed.config.items[1].view(), View::Folder, "no key: it opens File Explorer, as before");
        let item = |view: &str| ItemConfig { view: view.into(), ..ItemConfig::new("F", r"C:\F") };
        assert_eq!(item(" Grid-Fit ").view(), View::GridFit);
        assert_eq!(item("grid-30").view(), View::GridFit, "as the hand-check builds wrote it");
        assert_eq!(item("folder").view(), View::Folder);
        assert_eq!(item(" List ").view(), View::List);
        assert_eq!(item("tiles").view(), View::Folder, "a view from a newer version just opens the folder");
        assert_eq!(ItemConfig { kind: Kind::Group, ..item("grid") }.view(), View::Folder, "only a plain item shows a folder");
        assert_eq!(ItemConfig { kind: Kind::Group, ..item("list") }.view(), View::Folder);
        assert!(!View::Folder.shows_inside() && View::Grid.shows_inside() && View::GridFit.shows_inside() && View::List.shows_inside());
        // The grid's size: 4 across and 5 rows unless chosen, always 2 to 8.
        let dock = |toml: &str| parse(&format!("version = 1\n[dock]\n{toml}\n")).unwrap().config.dock;
        assert_eq!((dock("").folder_columns, dock("").folder_rows), (4, 5));
        assert_eq!((dock("folder_columns = 6\nfolder_rows = 3").folder_columns, dock("folder_columns = 6\nfolder_rows = 3").folder_rows), (6, 3));
        assert_eq!((dock("folder_columns = 1").folder_columns, dock("folder_rows = 40").folder_rows), (2, 8), "kept within 2 to 8");
        // Saved as it was set, and not at all when it isn't.
        let table = crate::edit::item_table(&item("grid"));
        assert_eq!(table.get("view").and_then(|v| v.as_str()), Some("grid"));
        assert!(crate::edit::item_table(&item("")).get("view").is_none());
    }

    #[test]
    fn empty_file_gives_rocketdock_like_defaults() {
        let parsed = ok("");
        let dock = &parsed.config.dock;
        assert_eq!(dock.icon_size, 53.0);
        assert_eq!(dock.zoom_size, 64.0);
        assert_eq!(dock.popup_delay_ms, 350);
        assert_eq!(dock.hide_delay_ms, 250);
        assert_eq!(dock.slide_in_ms, 250);
        assert_eq!(dock.launch_effect, LaunchEffect::Bounce);
        assert!(parsed.config.items.is_empty());
        assert!(parsed.needs_migration, "no version line = version 0");
    }

    #[test]
    fn the_example_file_shows_every_setting_and_reads_cleanly() {
        let example = include_str!("../dock.example.toml");
        let parsed = ok(example);
        assert!(parsed.warnings.is_empty() && !parsed.needs_migration, "{:?}", parsed.warnings);
        for key in DOCK_KEYS.iter().filter(|&&key| key != "hover_scale") {
            assert!(example.contains(&format!("
{key} =")), "the example shows [dock] {key}");
        }
        for key in ITEM_KEYS.iter().filter(|&&key| !["app_id", "items", "separator"].contains(&key)) {
            assert!(example.contains(&format!("
{key} =")), "the example shows the item key {key}");
        }
    }

    #[test]
    fn icons_shrink_to_fit_unless_scrolling_is_chosen() {
        assert_eq!(ok("").config.dock.overflow, Overflow::Shrink, "as always");
        let parsed = ok("version = 1\n[dock]\noverflow = \"scroll\"");
        assert_eq!(parsed.config.dock.overflow, Overflow::Scroll);
        assert!(parsed.warnings.is_empty(), "a known setting: {:?}", parsed.warnings);
        let odd = ok("version = 1\n[dock]\noverflow = \"wrap\"");
        assert_eq!(odd.config.dock.overflow, Overflow::Shrink, "a word it doesn't know: the default");
        assert!(odd.warnings.iter().any(|w| w.contains("overflow")), "{:?}", odd.warnings);
    }

    #[test]
    fn as_many_icons_as_fit_show_unless_a_number_is_chosen() {
        let dock = |lines: &str| ok(&format!("version = 1\n[dock]\n{lines}"));
        assert_eq!(ok("").config.dock.icons_at_a_time, 0, "as always: as many as fit");
        for n in [0, 3, 10, 99] {
            let parsed = dock(&format!("icons_at_a_time = {n}"));
            assert_eq!(parsed.config.dock.icons_at_a_time, n);
            assert!(parsed.warnings.is_empty(), "{n}: {:?}", parsed.warnings);
        }
        for (asked, given) in [(1, 3), (2, 3), (500, 99)] {
            let parsed = dock(&format!("icons_at_a_time = {asked}"));
            assert_eq!(parsed.config.dock.icons_at_a_time, given, "kept within 3 to 99");
            assert!(parsed.warnings.iter().any(|w| w.contains("icons_at_a_time")), "{:?}", parsed.warnings);
        }
    }

    #[test]
    fn the_docks_ends_can_be_dragged_unless_turned_off() {
        assert!(ok("").config.dock.drag_to_resize, "a new dock's can");
        let off = ok("version = 1\n[dock]\ndrag_to_resize = false");
        assert!(!off.config.dock.drag_to_resize);
        assert!(off.warnings.is_empty(), "a known setting: {:?}", off.warnings);
    }

    #[test]
    fn the_tray_icon_is_there_unless_turned_off() {
        assert!(ok("").config.dock.tray_icon, "a new dock has it");
        assert!(!ok("version = 1\n[dock]\ntray_icon = false").config.dock.tray_icon);
        assert!(ok("version = 1\n[dock]\ntray_icon = true").config.dock.tray_icon);
    }

    #[test]
    fn double_click_is_off_unless_chosen() {
        assert!(!ok("").config.dock.double_click, "one click opens, as always");
        let parsed = ok("version = 1\n[dock]\ndouble_click = true");
        assert!(parsed.config.dock.double_click);
        assert!(parsed.warnings.is_empty(), "a known setting: {:?}", parsed.warnings);
    }

    #[test]
    fn hover_glow_and_the_glow_launch_effect() {
        assert_eq!(ok("").config.dock.hover_glow, HoverGlow::None, "off unless chosen");
        let dock = ok("version = 1\n[dock]\nhover_glow = \"icon\"\nlaunch_effect = \"glow\"").config.dock;
        assert_eq!(dock.hover_glow, HoverGlow::Icon);
        assert_eq!(dock.launch_effect, LaunchEffect::Glow);
        assert_eq!(ok("version = 1\n[dock]\nhover_glow = \"accent\"").config.dock.hover_glow, HoverGlow::Accent);
        assert!(ok("version = 1\n[dock]\nhover_glow = \"accent\"").warnings.is_empty(), "a known setting");
    }

    #[test]
    fn the_effects_are_calm_unless_chosen_and_an_unknown_one_is_only_a_warning() {
        let dock = ok("").config.dock;
        assert_eq!((dock.hover_zoom, dock.hover_move, dock.afterglow), (HoverZoom::One, HoverMove::None, false));
        let of = |line: &str| ok(&format!("version = 1\n[dock]\n{line}"));
        for (word, effect) in LaunchEffect::NAMES {
            let parsed = of(&format!("launch_effect = \"{word}\""));
            assert_eq!((parsed.config.dock.launch_effect, parsed.warnings.len()), (*effect, 0), "{word}");
        }
        for (word, zoom) in HoverZoom::NAMES {
            let parsed = of(&format!("hover_zoom = \"{word}\""));
            assert_eq!((parsed.config.dock.hover_zoom, parsed.warnings.len()), (*zoom, 0), "{word}");
        }
        for (word, movement) in HoverMove::NAMES {
            let parsed = of(&format!("hover_move = \"{word}\""));
            assert_eq!((parsed.config.dock.hover_move, parsed.warnings.len()), (*movement, 0), "{word}");
        }
        assert!(of("afterglow = true").config.dock.afterglow);
        // A choice from a newer version, or a typo: the file still loads.
        for line in ["launch_effect = \"explode\"", "hover_zoom = \"huge\"", "hover_move = \"spin\"", "hover_glow = \"rainbow\""] {
            let parsed = of(line);
            assert_eq!(parsed.warnings.len(), 1, "{line}: {:?}", parsed.warnings);
            let dock = parsed.config.dock;
            assert_eq!((dock.launch_effect, dock.hover_zoom, dock.hover_move, dock.hover_glow), (LaunchEffect::Bounce, HoverZoom::One, HoverMove::None, HoverGlow::None), "{line}");
        }
    }

    #[test]
    fn missing_settings_keep_their_defaults() {
        let dock = ok("version = 1\n[dock]\nicon_size = 64").config.dock;
        assert_eq!(dock.icon_size, 64.0);
        assert_eq!(dock.zoom_size, 77.0, "default zoom follows icon size (x1.2)");
        assert_eq!(dock.spacing, 10.0);
    }

    #[test]
    fn version_0_hover_scale_becomes_zoom_size() {
        assert_eq!(ok("[dock]\nicon_size = 53\nhover_scale = 2.2").config.dock.zoom_size, 117.0);
    }

    #[test]
    fn zoom_size_never_below_icon_size() {
        let parsed = ok("version = 1\n[dock]\nicon_size = 64\nzoom_size = 40");
        assert_eq!(parsed.config.dock.zoom_size, 64.0);
        assert!(parsed.warnings.iter().any(|w| w.contains("zoom_size")));
    }

    #[test]
    fn items_kinds_and_options_are_read() {
        let text = r#"
            version = 1
            [[item]]
            name = "Chrome"
            target = 'C:\Program Files\Google\Chrome\Application\chrome.exe'
            run = "maximized"
            admin = true

            [[item]]
            kind = "separator"

            [[item]]
            name = "Bin"
            kind = "recycle-bin"

            [[item]]
            name = "Adobe"
            kind = "group"
              [[item.items]]
              name = "Photoshop"
              target = 'C:\ps.exe'
        "#;
        let items = ok(text).config.items;
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].run, RunState::Maximized);
        assert!(items[0].admin);
        assert!(items[1].is_separator());
        assert_eq!(items[2].kind, Kind::RecycleBin);
        assert_eq!(items[3].kind, Kind::Group);
        assert_eq!(items[3].items[0].name, "Photoshop");
    }

    #[test]
    fn version_0_separator_is_still_understood() {
        assert!(ok("[[item]]\nseparator = true").config.items[0].is_separator());
    }

    #[test]
    fn out_of_range_values_are_clamped_with_warnings() {
        let text = "version = 1\n[dock]\nicon_size = 5000\nslide_in_ms = 99999\npopup_delay_ms = 99999";
        let parsed = ok(text);
        assert_eq!(parsed.config.dock.icon_size, 256.0);
        assert_eq!(parsed.config.dock.slide_in_ms, 2000);
        assert_eq!(parsed.config.dock.popup_delay_ms, 5000);
        assert_eq!(parsed.warnings.len(), 3);
    }

    #[test]
    fn the_shortcut_is_off_unless_set_and_a_bad_one_is_reported() {
        assert_eq!(ok("version = 1\n[dock]\n").config.dock.hotkey, "");
        assert_eq!(ok("version = 1\n[dock]\nhotkey = \"shift+ctrl+d\"\n").config.dock.hotkey, "Ctrl+Shift+D");
        let bad = ok("version = 1\n[dock]\nhotkey = \"D\"\n");
        assert_eq!(bad.config.dock.hotkey, "");
        assert!(bad.warnings.iter().any(|w| w.contains("hotkey") && w.contains("Ctrl or Alt")), "{:?}", bad.warnings);
    }

    #[test]
    fn the_screen_is_the_main_one_unless_one_is_chosen() {
        assert_eq!(ok("version = 1\n[dock]\n").config.dock.monitor, "main");
        assert_eq!(ok("version = 1\n[dock]\nmonitor = \"\"\n").config.dock.monitor, "main");
        let chosen = ok(r"version = 1
[dock]
monitor = '\\?\DISPLAY#DEL40A3#2'
");
        assert_eq!(chosen.config.dock.monitor, r"\\?\DISPLAY#DEL40A3#2");
        assert!(chosen.warnings.is_empty(), "{:?}", chosen.warnings);
    }

    #[test]
    fn numbers_that_arent_numbers_get_the_default() {
        let d = DockSettings::default();
        for bad in ["nan", "+nan", "-nan", "inf", "+inf", "-inf", "1e39", "-1e39"] {
            let text = format!("version = 1
[dock]
icon_size = {bad}
zoom_size = {bad}
spacing = {bad}
label_size = {bad}
");
            let parsed = ok(&text);
            let dock = &parsed.config.dock;
            assert_eq!((dock.icon_size, dock.zoom_size, dock.spacing, dock.label_size), (d.icon_size, (d.icon_size * 1.2).round(), d.spacing, d.label_size), "{bad}");
            assert_eq!(parsed.warnings.len(), 4, "{bad}: {:?}", parsed.warnings);
            let old = ok(&format!("[dock]
icon_size = 40
hover_scale = {bad}
"));
            assert_eq!(old.config.dock.zoom_size, 48.0, "{bad}: version 0 hover_scale");
        }
        // Too big even for the file reader: an error that says where, like any typo.
        assert!(parse("version = 1\n[dock]\nicon_size = 1e999\n").is_err_and(|e| e.contains("line 3")));
    }

    #[test]
    fn look_settings_default_to_todays_look_and_stay_in_range() {
        let plain = ok("version = 1
[dock]
icon_size = 53");
        assert_eq!((plain.config.dock.label_size, plain.config.dock.background_opacity, plain.config.dock.icon_opacity), (12.5, 100, 100));
        let set = ok("version = 1
[dock]
label_size = 16
background_opacity = 40
icon_opacity = 80");
        assert_eq!((set.config.dock.label_size, set.config.dock.background_opacity, set.config.dock.icon_opacity), (16.0, 40, 80));
        assert!(set.warnings.is_empty(), "{:?}", set.warnings);
        let wild = ok("version = 1
[dock]
label_size = 2
background_opacity = 250
icon_opacity = 0");
        assert_eq!((wild.config.dock.label_size, wild.config.dock.background_opacity, wild.config.dock.icon_opacity), (8.0, 100, 10));
        assert_eq!(wild.warnings.len(), 3, "an icon can't vanish entirely: {:?}", wild.warnings);
    }

    #[test]
    fn styles_and_always_shown_names() {
        let plain = ok("version = 1\n[dock]\nicon_size = 53");
        assert_eq!((plain.config.dock.style, plain.config.dock.look, plain.config.dock.always_show_labels), (DockStyle::Classic, DockLook::Light, false));
        for (word, style) in [("classic", DockStyle::Classic), ("glass", DockStyle::Glass), ("Frosted", DockStyle::Frosted), (" capsule ", DockStyle::Capsule)] {
            let parsed = ok(&format!("version = 1\n[dock]\nstyle = \"{word}\"\nlook = \"dark\"\nalways_show_labels = true"));
            assert_eq!((parsed.config.dock.style, parsed.config.dock.look, parsed.config.dock.always_show_labels), (style, DockLook::Dark, true), "{word}");
            assert!(parsed.warnings.is_empty(), "{word}: {:?}", parsed.warnings);
        }
    }

    #[test]
    fn hiding_by_default_or_staying_out_behind_windows_or_on_top() {
        let plain = ok("version = 1\n[dock]\nicon_size = 53");
        assert_eq!((plain.config.dock.auto_hide, plain.config.dock.stay_out), (true, StayOut::BehindWindows));
        let on_top = ok("version = 1\n[dock]\nauto_hide = false\nstay_out = \"on-top\"");
        assert_eq!((on_top.config.dock.auto_hide, on_top.config.dock.stay_out), (false, StayOut::OnTop));
        assert!(on_top.warnings.is_empty(), "{:?}", on_top.warnings);
        let always = ok("version = 1\n[dock]\nauto_hide = false\nstay_out = \"always-behind\"");
        assert_eq!((always.config.dock.auto_hide, always.config.dock.stay_out), (false, StayOut::AlwaysBehind));
        assert!(always.warnings.is_empty(), "{:?}", always.warnings);
        // Behind windows comes up at the edge; always behind never does; both rest under windows.
        assert!(StayOut::BehindWindows.behind() && StayOut::BehindWindows.comes_up_at_edge());
        assert!(StayOut::AlwaysBehind.behind() && !StayOut::AlwaysBehind.comes_up_at_edge());
        assert!(!StayOut::OnTop.behind());
        let odd = ok("version = 1\n[dock]\nauto_hide = false\nstay_out = \"floating\"");
        assert_eq!((odd.config.dock.auto_hide, odd.config.dock.stay_out), (false, StayOut::BehindWindows));
        assert_eq!(odd.warnings.len(), 1, "{:?}", odd.warnings);
    }

    #[test]
    fn the_dock_is_on_the_top_edge_unless_another_is_chosen() {
        assert_eq!(ok("version = 1\n[dock]\nicon_size = 53").config.dock.edge, Edge::Top);
        for (name, edge) in Edge::NAMES {
            let parsed = ok(&format!("version = 1\n[dock]\nedge = \"{name}\""));
            assert_eq!(parsed.config.dock.edge, *edge);
            assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
        }
        // A newer dock's edge, or a typo: the top, with a warning, and the rest still loads.
        let odd = ok("version = 1\n[dock]\nedge = \"middle\"\nicon_size = 53");
        assert_eq!((odd.config.dock.edge, odd.config.dock.icon_size), (Edge::Top, 53.0));
        assert_eq!(odd.warnings.len(), 1, "{:?}", odd.warnings);
        assert!(Edge::Left.is_side() && Edge::Right.is_side() && !Edge::Top.is_side() && !Edge::Bottom.is_side());
    }

    #[test]
    fn the_language_is_windows_unless_one_the_dock_has_is_chosen() {
        assert_eq!(ok("version = 1\n[dock]\n").config.dock.language, "auto");
        assert_eq!(ok("version = 1\n[dock]\nlanguage = \"Auto\"").config.dock.language, "auto");
        // Any case, kept as the dock writes it.
        let german = ok("version = 1\n[dock]\nlanguage = \"DE\"");
        assert_eq!((german.config.dock.language.as_str(), german.warnings.len()), ("de", 0));
        assert_eq!(ok("version = 1\n[dock]\nlanguage = \"pt-br\"").config.dock.language, "pt-BR");
        // One it doesn't have: Windows' language, with a warning that names those it has.
        let odd = ok("version = 1\n[dock]\nlanguage = \"tlh\"");
        assert_eq!(odd.config.dock.language, "auto");
        assert!(odd.warnings.len() == 1 && odd.warnings[0].contains("ja"), "{:?}", odd.warnings);
    }

    #[test]
    fn a_style_or_look_this_dock_doesnt_know_gives_the_default_with_a_warning() {
        // A newer dock's style, or a typo: the file still loads, so going back a version works.
        let parsed = ok("version = 1\n[dock]\nstyle = \"neon\"\nlook = \"purple\"");
        assert_eq!((parsed.config.dock.style, parsed.config.dock.look), (DockStyle::Classic, DockLook::Light));
        assert_eq!(parsed.warnings.len(), 2, "{:?}", parsed.warnings);
        assert!(parsed.warnings.iter().any(|w| w.contains("style") && w.contains("neon") && w.contains("classic, glass, frosted, capsule")), "{:?}", parsed.warnings);
    }

    #[test]
    fn unknown_keys_are_warned_about_with_line_numbers() {
        let text = "version = 1\n[dock]\nicon_size = 53\nicon_sise = 60\n\n[[item]]\nname = \"x\"\ntraget = 'C:\\x.exe'\n";
        let warnings = ok(text).warnings;
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].starts_with("line 4:") && warnings[0].contains("icon_sise"));
        assert!(warnings[1].starts_with("line 8:") && warnings[1].contains("traget"));
    }

    #[test]
    fn typos_in_values_are_errors_that_say_where() {
        let error = parse("version = 1\n[dock]\nicon_size = 53\nthis line is not valid\n").unwrap_err();
        assert!(error.contains('4'), "mentions line 4: {error}");
        assert!(parse("version = 1\n[[item]]\nkind = \"grop\"").is_err());
        assert!(parse("[dock]\nicon_size = \"big\"").is_err());
    }

    #[test]
    fn newer_files_are_read_only() {
        let parsed = ok("version = 99");
        assert!(parsed.read_only);
        assert!(!parsed.needs_migration);
    }

    #[test]
    fn migration_upgrades_and_keeps_comments() {
        let migrated = migrate(V0).unwrap();
        let parsed = ok(&migrated);
        assert!(!parsed.needs_migration);
        assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
        assert_eq!(parsed.config.dock.zoom_size, 64.0);
        assert!(parsed.config.items[1].is_separator());
        assert!(!migrated.contains("hover_scale ="), "old key removed");
        assert!(!migrated.contains("separator = true"));
        for comment in ["# Desktop Dock test config", "# same as RocketDock", "# chat"] {
            assert!(migrated.contains(comment), "kept {comment}");
        }
        assert_eq!(parsed.config.items, ok(V0).config.items, "same items before and after");
    }

    #[test]
    fn migration_is_idempotent() {
        let once = migrate(V0).unwrap();
        assert_eq!(migrate(&once).unwrap(), once);
    }

    #[test]
    fn unchanged_file_never_reloads() {
        let mut watch = ChangeWatch::new(Some(1));
        assert!(!watch.observe(1));
        assert!(!watch.observe(1));
    }

    #[test]
    fn saved_file_reloads_on_the_second_matching_check() {
        let mut watch = ChangeWatch::new(Some(1));
        assert!(!watch.observe(2), "first sighting: maybe still being written");
        assert!(watch.observe(2), "unchanged a second later: reload");
        watch.loaded(Some(2));
        assert!(!watch.observe(2), "after reloading, quiet again");
    }

    #[test]
    fn file_still_changing_waits_until_it_settles() {
        let mut watch = ChangeWatch::new(Some(1));
        assert!(!watch.observe(2));
        assert!(!watch.observe(3), "changed again: wait");
        assert!(watch.observe(3));
    }

    #[test]
    fn broken_file_is_reported_once() {
        let mut watch = ChangeWatch::new(Some(1));
        watch.observe(2);
        assert!(watch.observe(2));
        watch.loaded(Some(2)); // recorded even though it failed to parse
        assert!(!watch.observe(2));
        assert!(!watch.observe(2));
    }

    #[test]
    fn files_saved_as_utf16_read_like_utf8() {
        let text = "[dock]\r\nicon_size = 48\r\n\r\n[[item]]\r\nname = 'Tést'\r\n";
        let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        assert_eq!(decode(le).as_deref(), Some(text));
        assert_eq!(decode(be).as_deref(), Some(text));
        assert_eq!(decode(text.as_bytes().to_vec()).as_deref(), Some(text));
        // Cut off mid-character, or not text at all (ANSI "é"): said in plain words.
        assert_eq!(decode(vec![0xFF, 0xFE, b'a']), None);
        assert_eq!(decode(b"name = 'T\xe9st'".to_vec()), None);
        let dir = std::env::temp_dir().join(format!("dd-read-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dock.toml");
        std::fs::write(&path, [0x93, 0x94]).unwrap();
        let error = read_text(&path).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(error.to_string(), NOT_TEXT);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
