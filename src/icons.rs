//! Icons, loaded at exactly the pixel size they're drawn so they stay sharp at any scaling.
//!
//! Sources, tried in order until one works (fail soft):
//! - an image file (PNG, ICO, JPG, …), or an icon inside a file (`file,-id` / `file,index`);
//! - Windows' own icon for the target (the same lookup Explorer uses);
//! - for the Recycle Bin, Windows' stock empty/full icons.
//!
//! Loading happens on a worker thread (Microsoft: icon extraction must not run on the UI
//! thread). Results are cached in `cache\icons\` as raw pre-scaled pixels, so the next start
//! reads small files instead of decoding 2048 px images or asking the shell again.

use crate::config::{ItemConfig, Kind, RECYCLE_BIN};
use crate::home::Home;
use crate::log_warn;
use crate::places;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{GENERIC_READ, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, ReleaseDC,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Controls::IImageList;
use windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItemImageFactory, SHCreateItemFromParsingName, SHDefExtractIconW, SHFILEINFOW, SHGFI_SYSICONINDEX,
    SHGFI_USEFILEATTRIBUTES, SHGSI_ICONLOCATION, SHGetFileInfoW, SHGetImageList, SHGetStockIconInfo, SHIL_EXTRALARGE, SHIL_JUMBO,
    SHSTOCKICONINFO, SIID_RECYCLER, SIID_RECYCLERFULL, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PostMessageW};
use windows::core::{Error, HSTRING, Interface, Result};

/// Bump when the cache format or scaling changes, so old cache files are ignored.
/// 2: icons inside files are see-through where their mask says (they were opaque black there).
/// 3: named by the icon, then by its files down to when in the second they changed.
const CACHE_VERSION: u32 = 3;
const IMAGE_EXTENSIONS: &[&str] = &["png", "ico", "jpg", "jpeg", "bmp", "gif", "tif", "tiff"];

/// Premultiplied BGRA pixels, top-down, stride = width * 4.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// An icon's main colour, for the hover glow: the most common vivid hue among its solid pixels,
/// brightened so it glows. None when the icon has hardly any colour (greys, black and white).
pub fn main_colour(pixels: &Pixels) -> Option<[f32; 3]> {
    const BINS: usize = 24;
    let mut weight = [0f32; BINS];
    let mut sum = [[0f32; 3]; BINS];
    let mut solid = 0f32;
    for p in pixels.data.chunks_exact(4) {
        let a = p[3] as f32 / 255.0;
        if a < 0.5 {
            continue;
        }
        solid += 1.0;
        // Premultiplied BGRA.
        let (r, g, b) = (p[2] as f32 / 255.0 / a, p[1] as f32 / 255.0 / a, p[0] as f32 / 255.0 / a);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        if saturation < 0.25 || max < 0.2 {
            continue;
        }
        let d = max - min;
        let hue = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } / 6.0;
        let bin = ((hue * BINS as f32) as usize).min(BINS - 1);
        let w = saturation * max;
        weight[bin] += w;
        for (total, c) in sum[bin].iter_mut().zip([r, g, b]) {
            *total += c * w;
        }
    }
    // The strongest hue, with its neighbours (a hue split across two bins counts once).
    let around = |bin: usize| [(bin + BINS - 1) % BINS, bin, (bin + 1) % BINS];
    let best = (0..BINS).max_by(|&a, &b| {
        let w = |bin: usize| around(bin).iter().map(|&k| weight[k]).sum::<f32>();
        w(a).total_cmp(&w(b))
    })?;
    let w: f32 = around(best).iter().map(|&k| weight[k]).sum();
    if solid == 0.0 || w < solid * 0.05 {
        return None; // hardly any colour
    }
    let mut colour = [0f32; 3];
    for k in around(best) {
        for (c, total) in colour.iter_mut().zip(sum[k]) {
            *c += total / w;
        }
    }
    Some(glow_bright(colour))
}

/// A colour made bright enough to glow (its brightest channel at least 85%).
pub fn glow_bright(colour: [f32; 3]) -> [f32; 3] {
    let max = colour[0].max(colour[1]).max(colour[2]);
    if max <= 0.0 {
        return [0.85, 0.85, 0.85];
    }
    let scale = max.max(0.85) / max;
    colour.map(|c| (c * scale).min(1.0))
}

/// What an icon is made from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconSource {
    Image(String),
    /// An icon inside a file. Negative = resource id, otherwise index (Windows' convention).
    Resource(String, i32),
    /// Windows' own icon for a target: app, file, folder or shell location.
    Shell(String),
    RecycleBin { full: bool },
    /// Windows' icon for a kind of file (".pdf"), for a folder (`folder::FOLDER_TYPE`), or for
    /// a file with no extension (empty): it needs no look at any file.
    FileType(String),
}

/// Splits `C:\x\imageres.dll,-109` into the file and the icon number; plain paths have none.
pub fn parse_icon_ref(icon: &str) -> (String, Option<i32>) {
    let icon = icon.trim();
    if let Some((file, number)) = icon.rsplit_once(',') {
        if let Ok(n) = number.trim().parse::<i32>() {
            return (file.trim().to_string(), Some(n));
        }
    }
    (icon.to_string(), None)
}

/// The sources to try for an item, best first. `item` must already have its paths resolved.
pub fn sources_for(item: &ItemConfig, bin_full: bool) -> Vec<IconSource> {
    let mut sources = Vec::new();
    if !item.icon.trim().is_empty() {
        let (file, number) = parse_icon_ref(&item.icon);
        let is_image = Path::new(&file)
            .extension()
            .is_some_and(|ext| IMAGE_EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)));
        match number {
            Some(n) if !is_image => sources.push(IconSource::Resource(file, n)),
            _ if is_image => sources.push(IconSource::Image(file)),
            _ => sources.push(IconSource::Resource(file, 0)),
        }
    }
    match item.kind {
        Kind::RecycleBin => {
            sources.push(IconSource::RecycleBin { full: bin_full });
            sources.push(IconSource::Shell(RECYCLE_BIN.into()));
        }
        _ if !item.target.trim().is_empty() => {
            let target = item.target.trim();
            // A program's icon straight from its file: Windows' own icon cache keeps the old one
            // for a program updated in place, even after it's told. (Windows' icon if it has none.)
            if Path::new(target).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) {
                sources.push(IconSource::Resource(target.into(), 0));
            }
            sources.push(IconSource::Shell(target.into()));
        }
        _ => {}
    }
    sources
}

/// What a source's file was like when looked at: its size, and when it was last changed (in
/// nanoseconds, as finely as the disk keeps it).
type Facts = Option<(u64, u128)>;

/// Looks at each source's file, in order. Nothing for a source that has no file, one that isn't
/// there, or a server that doesn't answer (which can take many seconds to find out).
fn facts(sources: &[IconSource]) -> Vec<Facts> {
    let look = |source: &IconSource| {
        let file = match source {
            IconSource::Image(f) | IconSource::Resource(f, _) | IconSource::Shell(f) => f,
            IconSource::RecycleBin { .. } | IconSource::FileType(_) => return None,
        };
        #[cfg(test)]
        looks::at(file);
        let meta = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
        let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        Some((meta.len(), modified.map_or(0, |d| d.as_nanos())))
    };
    sources.iter().map(look).collect()
}

/// A stable cache file name for these sources at this size: which icon it is, then what its files
/// were like when it was made (their size and modified time), so an updated app or edited image
/// gets a fresh icon.
pub fn cache_key(sources: &[IconSource], size: u32) -> String {
    key_with(sources, size, &facts(sources))
}

/// The same, with the files already looked at.
fn key_with(sources: &[IconSource], size: u32, facts: &[Facts]) -> String {
    format!("{}-{:016x}", icon_name(sources, size), fnv1a(format!("{facts:?}").as_bytes()))
}

/// The first half of an icon's cache file name: the same whatever its files are like, so it's
/// known without asking a server for them.
fn icon_name(sources: &[IconSource], size: u32) -> String {
    format!("{:016x}", fnv1a(format!("v{CACHE_VERSION}|{size}|{sources:?}").as_bytes()))
}

/// A fingerprint of the files these sources come from (each one's size and modified time). It
/// changes when a program is updated or an image edited, so a dock that's been running all along
/// knows that icon is out of date.
pub fn source_stamp(sources: &[IconSource]) -> u64 {
    fnv1a(format!("{:?}", facts(sources)).as_bytes())
}

/// Takes fresh fingerprints (see `source_stamp`): records the ones seen for the first time, and
/// returns the sources whose files changed since they were last seen (their icons are old).
pub fn changed_since(recorded: &mut HashMap<Vec<IconSource>, u64>, fresh: Vec<(Vec<IconSource>, u64)>) -> Vec<Vec<IconSource>> {
    let mut changed = Vec::new();
    for (sources, stamp) in fresh {
        if recorded.insert(sources.clone(), stamp).is_some_and(|before| before != stamp) {
            changed.push(sources);
        }
    }
    changed
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

// ---- Cache files: "DDI1" + width + height + raw premultiplied BGRA --------------------------

fn read_cached(path: &Path, size: u32) -> Option<Pixels> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 12 || &bytes[..4] != b"DDI1" {
        return None;
    }
    let width = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let height = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let ok = width == size && height == size && bytes.len() == 12 + (width * height * 4) as usize;
    ok.then(|| Pixels { width, height, data: bytes[12..].to_vec() })
}

fn write_cached(path: &Path, pixels: &Pixels) {
    let mut bytes = Vec::with_capacity(12 + pixels.data.len());
    bytes.extend_from_slice(b"DDI1");
    bytes.extend_from_slice(&pixels.width.to_le_bytes());
    bytes.extend_from_slice(&pixels.height.to_le_bytes());
    bytes.extend_from_slice(&pixels.data);
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, &bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// The icons a dock needs in its cache: each one's sources, and its size.
type Keep = Vec<(Vec<IconSource>, u32)>;

/// An icon being written has another name until it's whole; one still there after this long was
/// left by a helper that was stopped.
const LEFT_BEHIND: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Whether a file in the cache folder is one of the dock's icons, by its name: two numbers, or
/// one as older versions named them.
fn is_icon_name(stem: &str) -> bool {
    let number = |text: &str| text.len() == 16 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    stem.split_once('-').map_or(number(stem), |(icon, files)| number(icon) && number(files))
}

/// Deletes the icons in the cache that aren't in `keep` (no longer on the dock, old sizes, made
/// before their program was updated). Anything else in the folder is left alone. An icon from a
/// server is kept whatever its file is like now: finding out could take many seconds, and one
/// that's away for now has its icon there when it's back. Stops when `waiting` says there's
/// something better to do, and says whether it finished.
fn prune_cache(dir: &Path, keep: &Keep, mut waiting: impl FnMut() -> bool) -> bool {
    let (mut whole, mut any) = (HashSet::new(), HashSet::new());
    for (sources, size) in keep {
        if on_network(sources) {
            any.insert(icon_name(sources, *size));
        } else {
            whole.insert(cache_key(sources, *size));
        }
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if waiting() {
            return false;
        }
        let path = entry.path();
        let part = |part: Option<&std::ffi::OsStr>| part.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (stem, kind) = (part(path.file_stem()), part(path.extension()));
        let unwanted = match kind.as_str() {
            "bgra" => !whole.contains(&stem) && !stem.split_once('-').is_some_and(|(icon, _)| any.contains(icon)),
            "tmp" => entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > LEFT_BEHIND)),
            _ => false,
        };
        if unwanted && is_icon_name(&stem) {
            let _ = std::fs::remove_file(path);
        }
    }
    true
}

/// Deletes what a server's icon looked like before its file changed. (`prune_cache` can't tell.)
fn forget_older(dir: &Path, key: &str) {
    let Some((icon, _)) = key.split_once('-') else { return };
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(".bgra").is_some_and(|stem| stem != key && stem.split_once('-').is_some_and(|(other, _)| other == icon)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// How many icons a file (.exe, .dll, .ico) contains; 0 if none or unreadable.
pub fn icon_count(path: &str) -> u32 {
    unsafe { ExtractIconExW(&HSTRING::from(path), -1, None, None, 0) }
}

// ---- Loading (any thread with COM initialised) ---------------------------------------------

pub struct IconLoader {
    wic: IWICImagingFactory,
    cache_dir: Option<PathBuf>,
    /// Safe mode: only use cached icons; never decode images or ask the shell.
    cache_only: bool,
}

impl IconLoader {
    pub fn new(cache_dir: Option<PathBuf>) -> Result<Self> {
        let wic = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        if let Some(dir) = &cache_dir {
            let _ = std::fs::create_dir_all(dir);
        }
        Ok(Self { wic, cache_dir, cache_only: false })
    }

    /// The icon at `size` x `size`: from the cache if possible, otherwise built from the first
    /// source that works (and then cached).
    pub fn load(&self, sources: &[IconSource], size: u32) -> Option<Pixels> {
        let cache_file = self.cache_dir.as_ref().map(|dir| dir.join(format!("{}.bgra", cache_key(sources, size))));
        if let Some(pixels) = cache_file.as_deref().and_then(|f| read_cached(f, size)) {
            return Some(pixels);
        }
        if self.cache_only {
            return None;
        }
        let pixels = sources.iter().find_map(|source| match self.source(source) {
            Ok(image) => self.render(&image, size).ok(),
            Err(_) => None,
        })?;
        if let Some(file) = &cache_file {
            write_cached(file, &pixels);
        }
        Some(pixels)
    }

    fn source(&self, source: &IconSource) -> Result<IWICBitmapSource> {
        match source {
            IconSource::Image(path) => self.from_file(path),
            IconSource::Resource(path, index) => self.from_resource(path, *index),
            IconSource::Shell(target) => self.from_shell(target),
            IconSource::RecycleBin { full } => {
                let mut info = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
                let id = if *full { SIID_RECYCLERFULL } else { SIID_RECYCLER };
                unsafe { SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info)? };
                let len = info.szPath.iter().position(|&c| c == 0).unwrap_or(info.szPath.len());
                self.from_resource(&String::from_utf16_lossy(&info.szPath[..len]), info.iIcon)
            }
            IconSource::FileType(kind) => self.from_file_type(kind),
        }
    }

    /// Windows' icon for a kind of file, as Explorer shows it, from the name alone: no file is
    /// opened, so a file kept online isn't downloaded and a slow drive isn't asked.
    fn from_file_type(&self, kind: &str) -> Result<IWICBitmapSource> {
        const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        const ILD_TRANSPARENT: u32 = 0x1;
        let (name, attributes) = match kind {
            crate::folder::FOLDER_TYPE => ("folder", FILE_ATTRIBUTE_DIRECTORY),
            "" => ("file", FILE_ATTRIBUTE_NORMAL),
            ext => (ext, FILE_ATTRIBUTE_NORMAL),
        };
        unsafe {
            let mut info = SHFILEINFOW::default();
            let found = SHGetFileInfoW(
                &HSTRING::from(name),
                FILE_FLAGS_AND_ATTRIBUTES(attributes),
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_USEFILEATTRIBUTES | SHGFI_SYSICONINDEX,
            );
            if found == 0 {
                return Err(Error::empty());
            }
            // The 256 px image, unless the kind only has a small one: then Windows puts that in
            // the corner of the big image, and the 48 px image is the better start.
            let mut best = None;
            for list_size in [SHIL_JUMBO, SHIL_EXTRALARGE] {
                let Ok(list) = SHGetImageList::<IImageList>(list_size as i32) else { continue };
                let Ok(icon) = list.GetIcon(info.iIcon, ILD_TRANSPARENT) else { continue };
                let pixels = icon_pixels(icon);
                let _ = DestroyIcon(icon);
                let Ok(pixels) = pixels else { continue };
                if list_size == SHIL_JUMBO && filled_extent(&pixels) < pixels.width / 3 {
                    continue;
                }
                best = Some(pixels);
                break;
            }
            let pixels = best.ok_or_else(Error::empty)?;
            self.wic
                .CreateBitmapFromMemory(pixels.width, pixels.height, &GUID_WICPixelFormat32bppPBGRA, pixels.width * 4, &pixels.data)?
                .cast()
        }
    }

    /// Scales a source to fit a `size` x `size` square (aspect ratio kept, centred).
    fn render(&self, source: &IWICBitmapSource, size: u32) -> Result<Pixels> {
        unsafe {
            let (mut w, mut h) = (0u32, 0u32);
            source.GetSize(&mut w, &mut h)?;
            if w == 0 || h == 0 || size == 0 {
                return Err(Error::empty());
            }
            let fit = size as f32 / w.max(h) as f32;
            let tw = ((w as f32 * fit).round() as u32).clamp(1, size);
            let th = ((h as f32 * fit).round() as u32).clamp(1, size);

            let scaler = self.wic.CreateBitmapScaler()?;
            scaler.Initialize(source, tw, th, WICBitmapInterpolationModeHighQualityCubic)?;
            let mut scaled = vec![0u8; (tw * th * 4) as usize];
            scaler.CopyPixels(std::ptr::null(), tw * 4, &mut scaled)?;

            let mut data = vec![0u8; (size * size * 4) as usize];
            let (ox, oy) = ((size - tw) / 2, (size - th) / 2);
            for row in 0..th {
                let src = (row * tw * 4) as usize;
                let dst = (((oy + row) * size + ox) * 4) as usize;
                data[dst..dst + (tw * 4) as usize].copy_from_slice(&scaled[src..src + (tw * 4) as usize]);
            }
            Ok(Pixels { width: size, height: size, data })
        }
    }

    fn from_file(&self, path: &str) -> Result<IWICBitmapSource> {
        unsafe {
            let decoder =
                self.wic.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            // .ico files hold several sizes; take the largest.
            let mut best = None;
            let mut best_area = 0u64;
            for index in 0..decoder.GetFrameCount()? {
                let frame = decoder.GetFrame(index)?;
                let (mut w, mut h) = (0u32, 0u32);
                frame.GetSize(&mut w, &mut h)?;
                if (w as u64) * (h as u64) > best_area {
                    best_area = (w as u64) * (h as u64);
                    best = Some(frame);
                }
            }
            let frame = best.ok_or_else(Error::empty)?;
            self.to_pbgra(&frame.cast()?)
        }
    }

    /// An icon inside an .exe/.dll/.ico, at 256 px (Windows picks the best frame it has).
    fn from_resource(&self, path: &str, index: i32) -> Result<IWICBitmapSource> {
        unsafe {
            let mut icon = HICON::default();
            SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, 256).ok()?;
            if icon.is_invalid() {
                return Err(Error::empty());
            }
            let pixels = icon_pixels(icon);
            let bitmap = if pixels.is_err() { Some(self.wic.CreateBitmapFromHICON(icon)) } else { None };
            let _ = DestroyIcon(icon);
            match (pixels, bitmap) {
                (Ok(pixels), _) => self
                    .wic
                    .CreateBitmapFromMemory(pixels.width, pixels.height, &GUID_WICPixelFormat32bppPBGRA, pixels.width * 4, &pixels.data)?
                    .cast(),
                (Err(_), Some(bitmap)) => self.to_pbgra(&bitmap?.cast()?),
                (Err(e), None) => Err(e),
            }
        }
    }

    fn from_shell(&self, target: &str) -> Result<IWICBitmapSource> {
        unsafe {
            let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
            let hbitmap = factory.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY)?;
            let pixels = hbitmap_pixels(hbitmap);
            let _ = DeleteObject(hbitmap.into());
            let pixels = pixels?;
            let bitmap = self.wic.CreateBitmapFromMemory(
                pixels.width,
                pixels.height,
                &GUID_WICPixelFormat32bppPBGRA,
                pixels.width * 4,
                &pixels.data,
            )?;
            bitmap.cast()
        }
    }

    fn to_pbgra(&self, source: &IWICBitmapSource) -> Result<IWICBitmapSource> {
        unsafe {
            let converter = self.wic.CreateFormatConverter()?;
            converter.Initialize(
                source,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            converter.cast()
        }
    }
}

/// An icon's pixels, premultiplied. An icon with no alpha (older programs' icons, and Windows'
/// blank ones) is see-through where its mask says, as Windows draws it; WIC's own conversion
/// leaves those parts opaque black. Monochrome icons are left to WIC.
unsafe fn icon_pixels(icon: HICON) -> Result<Pixels> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info)?;
        let pixels = if info.hbmColor.is_invalid() {
            Err(Error::empty())
        } else {
            bitmap_bits(info.hbmColor).and_then(|(width, height, mut data)| {
                if data.chunks_exact(4).all(|p| p[3] == 0) {
                    let (mask_width, mask_height, mask) = bitmap_bits(info.hbmMask)?;
                    if mask_width != width || mask_height < height {
                        return Err(Error::empty());
                    }
                    // A white mask pixel is see-through.
                    for (p, m) in data.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                        if m[0] != 0 {
                            p.copy_from_slice(&[0, 0, 0, 0]);
                        } else {
                            p[3] = 255;
                        }
                    }
                } else {
                    // Icons' alpha is straight.
                    for p in data.chunks_exact_mut(4) {
                        let a = p[3] as u32;
                        for c in &mut p[..3] {
                            *c = ((*c as u32 * a + 127) / 255) as u8;
                        }
                    }
                }
                Ok(Pixels { width: width as u32, height: height as u32, data })
            })
        };
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        pixels
    }
}

/// How far an icon's visible pixels reach from its top-left corner (the larger of across and
/// down), in pixels.
fn filled_extent(pixels: &Pixels) -> u32 {
    let mut extent = 0;
    for y in 0..pixels.height {
        for x in 0..pixels.width {
            if pixels.data[((y * pixels.width + x) * 4 + 3) as usize] > 0 {
                extent = extent.max(x + 1).max(y + 1);
            }
        }
    }
    extent
}

/// A bitmap's pixels as 32-bit BGRA, top-down: width, height, bytes.
unsafe fn bitmap_bits(hbitmap: HBITMAP) -> Result<(i32, i32, Vec<u8>)> {
    unsafe {
        let mut info = BITMAP::default();
        let read = GetObjectW(hbitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut BITMAP as *mut c_void));
        if read == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
            return Err(Error::empty());
        }
        let (width, height) = (info.bmWidth, info.bmHeight.abs());
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (width * height * 4) as usize];
        let screen = GetDC(None);
        let lines =
            GetDIBits(screen, hbitmap, 0, height as u32, Some(data.as_mut_ptr() as *mut c_void), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        if lines == 0 {
            return Err(Error::empty());
        }
        Ok((width, height, data))
    }
}

/// Reads a 32-bit shell bitmap and normalises it to premultiplied alpha. The shell doesn't
/// document whether its alpha is premultiplied, so this checks the pixels: any colour channel
/// brighter than its alpha means straight alpha.
unsafe fn hbitmap_pixels(hbitmap: HBITMAP) -> Result<Pixels> {
    unsafe {
        let (width, height, mut data) = bitmap_bits(hbitmap)?;
        let no_alpha = data.chunks_exact(4).all(|p| p[3] == 0);
        let straight = data.chunks_exact(4).any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]);
        for p in data.chunks_exact_mut(4) {
            if no_alpha {
                p[3] = 255;
            } else if straight {
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
        }
        Ok(Pixels { width: width as u32, height: height as u32, data })
    }
}

// ---- The worker thread -----------------------------------------------------------------------

/// Which of an item's icons a job is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Its icon on the dock.
    Base,
    /// The bigger one for when it's pointed at.
    Zoom,
    /// A group's item, for its pop-up.
    Child(usize),
    /// One of the first four in a group, small, for the group's icon.
    Preview(usize),
}

pub struct Job {
    /// Which load this belongs to; results from an older layout are thrown away.
    pub generation: u64,
    pub item: usize,
    pub size: u32,
    pub part: Part,
    pub sources: Vec<IconSource>,
    /// Also get this size into the cache (the hover size), so a first hover needn't wait.
    pub also: Option<u32>,
    /// Which asking this was, so an answer can be told from one to an earlier asking (0 where the
    /// generation is enough).
    pub ticket: u64,
}

impl Job {
    /// What came of it.
    pub fn done(&self, pixels: Option<Pixels>) -> Done {
        Done { generation: self.generation, item: self.item, part: self.part, ticket: self.ticket, pixels }
    }
}

pub struct Done {
    pub generation: u64,
    pub item: usize,
    pub part: Part,
    pub ticket: u64,
    pub pixels: Option<Pixels>,
}

enum Task {
    Load(Job),
    /// Keep only these icons in the cache; delete the rest.
    Prune(Keep),
}

/// Loads icons in the background and wakes the dock window with `message` when results arrive.
pub struct IconWorker {
    tasks: Sender<Task>,
    /// Icons from network places, made on a thread of their own (started when first needed): a
    /// server that's switched off keeps the helper waiting until it's stopped (`HELPER_LIMIT`),
    /// and every other icon mustn't wait behind it.
    network: OnceLock<Sender<Task>>,
    setup: WorkerSetup,
    pub done: Arc<Mutex<Vec<Done>>>,
}

/// What a worker thread needs.
#[derive(Clone)]
struct WorkerSetup {
    done: Arc<Mutex<Vec<Done>>>,
    cache: PathBuf,
    hwnd: isize,
    message: u32,
    cache_only: bool,
}

impl WorkerSetup {
    fn spawn(&self) -> Sender<Task> {
        let (tasks, receiver) = std::sync::mpsc::channel::<Task>();
        let s = self.clone();
        std::thread::spawn(move || worker(receiver, s.done, s.cache, s.hwnd, s.message, s.cache_only));
        tasks
    }
}

impl IconWorker {
    pub fn start(home: &Home, hwnd: HWND, message: u32, cache_only: bool) -> Self {
        Self::start_in(home.icon_cache(), hwnd, message, cache_only)
    }

    /// The same, keeping its icons in `cache` (a folder's contents keep theirs apart, so the
    /// dock's pruning leaves them alone).
    pub fn start_in(cache: PathBuf, hwnd: HWND, message: u32, cache_only: bool) -> Self {
        let done = Arc::new(Mutex::new(Vec::new()));
        let setup = WorkerSetup { done: done.clone(), cache, hwnd: hwnd.0 as isize, message, cache_only };
        Self { tasks: setup.spawn(), network: OnceLock::new(), setup, done }
    }

    pub fn request(&self, job: Job) {
        let queue = if on_network(&job.sources) { self.network.get_or_init(|| self.setup.spawn()) } else { &self.tasks };
        let _ = queue.send(Task::Load(job));
    }

    /// Once nothing's waiting to be loaded, deletes cache files not needed for `keep`: the whole
    /// list for the newest layout, which replaces any given before.
    pub fn prune(&self, keep: Keep) {
        let _ = self.tasks.send(Task::Prune(keep));
    }
}

/// A worker that does nothing by itself: a test answers what was asked of it, in any order.
#[cfg(test)]
pub(crate) struct Held(Receiver<Task>);

#[cfg(test)]
impl Held {
    pub fn worker() -> (IconWorker, Self) {
        let (tasks, asked) = std::sync::mpsc::channel();
        let network = OnceLock::new();
        let _ = network.set(tasks.clone());
        let done = Arc::new(Mutex::new(Vec::new()));
        let setup = WorkerSetup { done: done.clone(), cache: PathBuf::new(), hwnd: 0, message: 0, cache_only: true };
        (IconWorker { tasks, network, setup, done }, Self(asked))
    }

    /// The icons asked for since the last time.
    pub fn jobs(&self) -> Vec<Job> {
        self.0.try_iter().filter_map(|task| match task { Task::Load(job) => Some(job), Task::Prune(_) => None }).collect()
    }
}

/// An icon straight from the cache, if it's there.
pub fn cached(cache: &Path, sources: &[IconSource], size: u32) -> Option<Pixels> {
    read_cached(&cache.join(format!("{}.bgra", cache_key(sources, size))), size)
}

/// An icon to be made, and the cache file it goes to if its own files stay as they are now.
struct Wanted {
    sources: Vec<IconSource>,
    size: u32,
    file: PathBuf,
    /// From a server, and all its files were there: any other icon of its name is an older one.
    newest: bool,
}

/// The dock's side: icons come only from the cache. What's missing is made by a short-lived
/// helper process (`make_with_helper`), so Windows' icon machinery (~11 MB, kept for good once
/// loaded) and any shell extension's bugs stay out of the dock.
///
/// A source's files are looked at once as its icon is asked for, and once more for an icon that
/// didn't turn up where it should: a server that's away answers each look only after a while.
fn worker(tasks: Receiver<Task>, done: Arc<Mutex<Vec<Done>>>, cache: PathBuf, hwnd: isize, message: u32, cache_only: bool) {
    let _ = std::fs::create_dir_all(&cache);
    let deliver = |results: Vec<Done>| {
        if results.is_empty() {
            return;
        }
        if let Ok(mut list) = done.lock() {
            list.extend(results);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut c_void)), message, WPARAM(0), LPARAM(0));
        }
    };
    // What the newest layout keeps. The cache is tidied only when nothing's waiting: an icon asked
    // for since then may belong to a newer layout, whose own list is still to come.
    let mut keep: Option<Keep> = None;
    let mut next: Option<Task> = None;
    loop {
        if next.is_none() {
            next = tasks.try_recv().ok();
        }
        if next.is_none() && let Some(list) = keep.take() {
            let whole = prune_cache(&cache, &list, || {
                next = tasks.try_recv().ok();
                next.is_some()
            });
            if !whole {
                keep = Some(list);
            }
        }
        let Some(first) = next.take().or_else(|| tasks.recv().ok()) else { return };
        // Take everything already waiting, so a whole relayout's icons go in one batch.
        let mut batch = vec![first];
        while let Ok(more) = tasks.try_recv() {
            batch.push(more);
        }
        let (mut ready, mut missing, mut wanted) = (Vec::new(), Vec::new(), Vec::new());
        let mut extra = Vec::new();
        for task in batch {
            let job = match task {
                Task::Load(job) => job,
                Task::Prune(list) => {
                    keep = Some(list);
                    continue;
                }
            };
            let facts = facts(&job.sources);
            let newest = on_network(&job.sources) && facts.iter().all(Option::is_some);
            let place = |size: u32| Wanted { sources: job.sources.clone(), size, file: cache.join(format!("{}.bgra", key_with(&job.sources, size, &facts))), newest };
            if let Some(also) = job.also.filter(|_| !cache_only).map(place).filter(|also| !also.file.is_file()) {
                extra.push(also);
            }
            let icon = place(job.size);
            match read_cached(&icon.file, job.size) {
                Some(pixels) => ready.push(job.done(Some(pixels))),
                None if cache_only => ready.push(job.done(None)),
                None => {
                    missing.push((job, icon.file.clone()));
                    wanted.push(icon);
                }
            }
        }
        deliver(ready);
        if wanted.is_empty() && extra.is_empty() {
            continue;
        }
        wanted.extend(extra);
        // Several reloads' worth can be waiting: each icon once.
        let mut seen = HashSet::new();
        wanted.retain(|icon| seen.insert(icon.file.clone()));
        // Each one shows as soon as it's made, not when the last one is.
        make_with_helpers(&wanted, &cache, || {
            let mut now = Vec::new();
            missing.retain(|(job, file)| match file.is_file().then(|| read_cached(file, job.size)).flatten() {
                Some(pixels) => {
                    now.push(job.done(Some(pixels)));
                    false
                }
                None => true,
            });
            deliver(now);
        });
        // One that isn't there by now can't be made, or its file changed while it was.
        let last = missing.into_iter().map(|(job, _)| {
            let pixels = cached(&cache, &job.sources, job.size);
            if pixels.is_none() {
                log_warn!("no icon from {:?}; showing a placeholder", job.sources);
            }
            job.done(pixels)
        });
        deliver(last.collect());
        for icon in wanted.iter().filter(|icon| icon.newest && icon.file.is_file()) {
            forget_older(&cache, &icon.file.file_stem().unwrap_or_default().to_string_lossy());
        }
    }
}

/// Whether making this icon means asking a network place (see `places::on_network`).
pub fn on_network(sources: &[IconSource]) -> bool {
    sources.iter().any(|source| match source {
        IconSource::Image(path) | IconSource::Resource(path, _) | IconSource::Shell(path) => places::on_network(path),
        IconSource::RecycleBin { .. } | IconSource::FileType(_) => false,
    })
}

// ---- The helper process ----------------------------------------------------------------------

/// How long the helper may go without making another icon before it's stopped (a shell
/// extension that hangs, say). Icons not made show a placeholder; the dock carries on. Counted
/// per icon, so a long list on a slow PC still gets through.
const HELPER_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// A long list of icons to make is shared out among up to `MAX_HELPERS` helpers working side by
/// side, about this many each (a folder's pop-up of a few dozen shortcuts, say).
const ICONS_PER_HELPER: usize = 8;
const MAX_HELPERS: usize = 3;

/// Runs `desktop-dock.exe --make-icons <list> <cache>` for these icons, in up to `MAX_HELPERS`
/// processes at once, and waits for them. Each takes every so-many'th icon from the first, so the
/// first ones (those in sight) come first. `made` is called every little while as icons land in
/// the cache, and once at the end.
fn make_with_helpers(wanted: &[Wanted], cache: &Path, mut made: impl FnMut()) {
    use std::time::{Duration, Instant};
    struct Helper {
        child: std::process::Child,
        list: PathBuf,
        share: Vec<usize>,
        made: usize,
        progress: Instant,
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let helpers = (wanted.len() / ICONS_PER_HELPER).clamp(1, MAX_HELPERS);
    let mut running = Vec::new();
    for first in 0..helpers {
        let share: Vec<usize> = (first..wanted.len()).step_by(helpers).collect();
        let list = std::env::temp_dir().join(format!("desktop-dock-icons-{}-{}.txt", std::process::id(), unique()));
        let text: String = share.iter().map(|&i| encode_job(wanted[i].size, &wanted[i].sources) + "\n").collect();
        if std::fs::write(&list, text).is_err() {
            log_warn!("couldn't hand icons to the helper");
            continue;
        }
        match std::process::Command::new(&exe).arg("--make-icons").arg(&list).arg(cache).spawn() {
            Ok(child) => running.push(Helper { child, list, share, made: 0, progress: Instant::now() }),
            Err(e) => {
                log_warn!("couldn't start the icon helper: {e}");
                let _ = std::fs::remove_file(&list);
            }
        }
    }
    let mut counted = Instant::now();
    while !running.is_empty() {
        std::thread::sleep(Duration::from_millis(25));
        made();
        let count = counted.elapsed() >= Duration::from_secs(1);
        if count {
            counted = Instant::now();
        }
        running.retain_mut(|helper| {
            let done = match helper.child.try_wait() {
                Ok(Some(_)) => true,
                Ok(None) => {
                    // Each icon it makes lands in the cache: that's its progress.
                    if count {
                        let now_made = helper.share.iter().filter(|&&i| wanted[i].file.is_file()).count();
                        if now_made > helper.made {
                            (helper.made, helper.progress) = (now_made, Instant::now());
                        }
                    }
                    if helper.progress.elapsed() < HELPER_LIMIT {
                        return true;
                    }
                    log_warn!("the icon helper made no icon for {} s ({} of {} made); stopped it", HELPER_LIMIT.as_secs(), helper.made, helper.share.len());
                    let _ = helper.child.kill();
                    let _ = helper.child.wait();
                    true
                }
                Err(_) => {
                    let _ = helper.child.kill();
                    true
                }
            };
            if done {
                let _ = std::fs::remove_file(&helper.list);
            }
            !done
        });
    }
    made();
}

fn unique() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The helper's whole job (`--make-icons <list> <cache>`): make each listed icon into the cache.
/// Runs in its own short-lived process, with its own COM.
pub fn make_icons(list: &Path, cache: &Path) -> usize {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let Ok(loader) = IconLoader::new(Some(cache.to_path_buf())) else { return 0 };
    let text = std::fs::read_to_string(list).unwrap_or_default();
    text.lines().filter_map(decode_job).filter(|(size, sources)| loader.load(sources, *size).is_some()).count()
}

/// One icon to make, as a line: the size, then each source, tab-separated (Windows paths
/// can't contain tabs or line breaks).
pub fn encode_job(size: u32, sources: &[IconSource]) -> String {
    let mut line = size.to_string();
    for source in sources {
        line.push('\t');
        line.push_str(&match source {
            IconSource::Image(path) => format!("I:{path}"),
            IconSource::Resource(path, index) => format!("R:{index}:{path}"),
            IconSource::Shell(target) => format!("S:{target}"),
            IconSource::RecycleBin { full } => format!("B:{}", u8::from(*full)),
            IconSource::FileType(kind) => format!("T:{kind}"),
        });
    }
    line
}

pub fn decode_job(line: &str) -> Option<(u32, Vec<IconSource>)> {
    let mut fields = line.split('\t');
    let size = fields.next()?.trim().parse().ok()?;
    let sources = fields
        .map(|field| match field.split_once(':')? {
            ("I", path) => Some(IconSource::Image(path.into())),
            ("R", rest) => {
                let (index, path) = rest.split_once(':')?;
                Some(IconSource::Resource(path.into(), index.parse().ok()?))
            }
            ("S", target) => Some(IconSource::Shell(target.into())),
            ("B", full) => Some(IconSource::RecycleBin { full: full == "1" }),
            ("T", kind) => Some(IconSource::FileType(kind.into())),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    (!sources.is_empty()).then_some((size, sources))
}
/// The looks at icons' files during the tests: which thread asked, and a server that doesn't
/// answer until it's let.
#[cfg(test)]
pub(crate) mod looks {
    use std::sync::{Condvar, Mutex};

    #[derive(Default)]
    struct State {
        asked: Vec<(String, std::thread::ThreadId)>,
        silent: Vec<String>,
    }

    static STATE: Mutex<State> = Mutex::new(State { asked: Vec::new(), silent: Vec::new() });
    static ANSWERED: Condvar = Condvar::new();

    /// Someone looks at `path`: noted, and kept waiting while its server is silent.
    pub fn at(path: &str) {
        let mut state = STATE.lock().unwrap();
        state.asked.push((path.to_string(), std::thread::current().id()));
        ANSWERED.notify_all();
        while state.silent.iter().any(|server| path.starts_with(server.as_str())) {
            state = ANSWERED.wait(state).unwrap();
        }
    }

    /// A server that keeps whoever asks waiting, until this is dropped.
    pub struct Silent(String);

    impl Silent {
        pub fn server(name: &str) -> Self {
            STATE.lock().unwrap().silent.push(name.to_string());
            Self(name.to_string())
        }
    }

    impl Drop for Silent {
        fn drop(&mut self) {
            STATE.lock().unwrap().silent.retain(|server| *server != self.0);
            ANSWERED.notify_all();
        }
    }

    /// The threads that looked at anything on `server` so far.
    pub fn askers(server: &str) -> Vec<std::thread::ThreadId> {
        STATE.lock().unwrap().asked.iter().filter(|(path, _)| path.starts_with(server)).map(|(_, thread)| *thread).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test icon: `n` pixels of each (colour, alpha), premultiplied.
    fn icon(parts: &[([u8; 3], u8, usize)]) -> Pixels {
        let mut data = Vec::new();
        for &([r, g, b], a, n) in parts {
            let pre = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
            for _ in 0..n {
                data.extend_from_slice(&[pre(b), pre(g), pre(r), a]);
            }
        }
        let width = data.len() as u32 / 4;
        Pixels { width, height: 1, data }
    }

    #[test]
    fn an_icons_main_colour_is_its_strongest_vivid_hue_brightened() {
        let red = main_colour(&icon(&[([220, 30, 30], 255, 100)])).unwrap();
        assert!(red[0] > 0.8 && red[1] < 0.2 && red[2] < 0.2, "{red:?}");
        // Mostly blue with a little orange and a lot of white and see-through: blue.
        let blue = main_colour(&icon(&[([20, 90, 200], 255, 60), ([250, 140, 20], 255, 15), ([255, 255, 255], 255, 80), ([0, 0, 0], 0, 200)])).unwrap();
        assert!(blue[2] > blue[0] && blue[2] > blue[1], "{blue:?}");
        // A dark navy still glows: brightened.
        let navy = main_colour(&icon(&[([10, 30, 90], 255, 50)])).unwrap();
        assert!((navy[2] - 0.85).abs() < 0.02, "{navy:?}");
        // Greys, black and white have no colour of their own; a speck of colour isn't enough.
        assert_eq!(main_colour(&icon(&[([128, 128, 128], 255, 50), ([255, 255, 255], 255, 50), ([0, 0, 0], 255, 50)])), None);
        assert_eq!(main_colour(&icon(&[([200, 200, 200], 255, 100), ([255, 0, 0], 255, 2)])), None);
        assert_eq!(main_colour(&icon(&[([255, 0, 0], 0, 100)])), None, "see-through pixels don't count");
    }

    fn item(icon: &str, target: &str) -> ItemConfig {
        let mut item = ItemConfig::default();
        item.icon = icon.into();
        item.target = target.into();
        item
    }

    #[test]
    fn icon_refs_split_file_and_number() {
        assert_eq!(parse_icon_ref(r"C:\Windows\System32\imageres.dll,-109"), (r"C:\Windows\System32\imageres.dll".into(), Some(-109)));
        assert_eq!(parse_icon_ref(r"C:\x\app.exe,3"), (r"C:\x\app.exe".into(), Some(3)));
        assert_eq!(parse_icon_ref(r"C:\Pictures\icon.png"), (r"C:\Pictures\icon.png".into(), None));
        // A comma inside a folder name isn't an icon number.
        assert_eq!(parse_icon_ref(r"C:\a,b\icon.png"), (r"C:\a,b\icon.png".into(), None));
    }

    #[test]
    fn custom_image_first_then_the_targets_own_icon() {
        let sources = sources_for(&item(r"C:\Pictures\tb.png", r"C:\tb.exe"), false);
        assert_eq!(
            sources,
            vec![IconSource::Image(r"C:\Pictures\tb.png".into()), IconSource::Resource(r"C:\tb.exe".into(), 0), IconSource::Shell(r"C:\tb.exe".into())]
        );
    }

    #[test]
    fn a_programs_icon_comes_from_its_file_and_anything_elses_from_windows() {
        let program = sources_for(&item("", r"C:\Tools\App.EXE"), false);
        assert_eq!(program, vec![IconSource::Resource(r"C:\Tools\App.EXE".into(), 0), IconSource::Shell(r"C:\Tools\App.EXE".into())]);
        let document = sources_for(&item("", r"C:\Users\alex\Documents\notes.txt"), false);
        assert_eq!(document, vec![IconSource::Shell(r"C:\Users\alex\Documents\notes.txt".into())]);
    }

    #[test]
    fn icons_inside_files_use_the_resource_route() {
        let sources = sources_for(&item(r"C:\Windows\System32\imageres.dll,-113", r"C:\Users\alex\Pictures"), false);
        assert_eq!(sources[0], IconSource::Resource(r"C:\Windows\System32\imageres.dll".into(), -113));
        // An exe given without a number means its first icon.
        assert_eq!(sources_for(&item(r"C:\x\app.exe", ""), false)[0], IconSource::Resource(r"C:\x\app.exe".into(), 0));
    }

    #[test]
    fn recycle_bin_follows_empty_and_full() {
        let mut bin = ItemConfig::default();
        bin.kind = Kind::RecycleBin;
        assert_eq!(sources_for(&bin, false)[0], IconSource::RecycleBin { full: false });
        assert_eq!(sources_for(&bin, true)[0], IconSource::RecycleBin { full: true });
    }

    #[test]
    fn jobs_for_the_helper_survive_the_trip() {
        let sources = vec![
            IconSource::Image(r"C:\Users\alex\Pictures\Icons\a b.png".into()),
            IconSource::Resource(r"C:\Windows\System32\imageres.dll".into(), -109),
            IconSource::Shell(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()),
            IconSource::RecycleBin { full: true },
        ];
        let line = encode_job(108, &sources);
        assert_eq!(decode_job(&line), Some((108, sources)));
        assert_eq!(decode_job("80\tS:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), Some((80, vec![IconSource::Shell("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into())])));
        assert_eq!(decode_job("nonsense"), None);
        assert_eq!(decode_job("80\tX:what"), None);
    }
    #[test]
    fn cache_key_depends_on_size_and_source() {
        let a = vec![IconSource::Shell("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into())];
        let b = vec![IconSource::Shell("::{645FF040-5081-101B-9F08-00AA002F954E}".into())];
        assert_eq!(cache_key(&a, 80), cache_key(&a, 80), "stable");
        assert_ne!(cache_key(&a, 80), cache_key(&a, 96));
        assert_ne!(cache_key(&a, 80), cache_key(&b, 80));
    }

    #[test]
    fn cache_key_changes_when_the_source_file_changes() {
        let file = std::env::temp_dir().join(format!("dock-icon-key-{}.png", std::process::id()));
        std::fs::write(&file, b"one").unwrap();
        let sources = vec![IconSource::Image(file.to_string_lossy().into_owned())];
        let before = cache_key(&sources, 80);
        std::fs::write(&file, b"one plus more").unwrap();
        assert_ne!(cache_key(&sources, 80), before);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn an_icon_whose_program_was_updated_is_found_out_of_date() {
        let file = std::env::temp_dir().join(format!("dock-icon-stamp-{}.exe", std::process::id()));
        std::fs::write(&file, b"version 1").unwrap();
        let program = vec![IconSource::Shell(file.to_string_lossy().into_owned())];
        let bin = vec![IconSource::RecycleBin { full: false }];
        let mut recorded = HashMap::new();
        let first = icons_seen(&mut recorded, &[&program, &bin]);
        assert!(first.is_empty(), "the first look only records");
        assert!(icons_seen(&mut recorded, &[&program, &bin]).is_empty(), "nothing changed");
        std::fs::write(&file, b"version 2, a bigger program").unwrap();
        assert_eq!(icons_seen(&mut recorded, &[&program, &bin]), vec![program.clone()], "updated: its icon is old");
        assert!(icons_seen(&mut recorded, &[&program, &bin]).is_empty(), "and found once");
        let _ = std::fs::remove_file(file);
    }

    fn icons_seen(recorded: &mut HashMap<Vec<IconSource>, u64>, all: &[&Vec<IconSource>]) -> Vec<Vec<IconSource>> {
        changed_since(recorded, all.iter().map(|sources| ((*sources).clone(), source_stamp(sources))).collect())
    }

    #[test]
    fn cache_files_round_trip_and_reject_wrong_sizes() {
        let file = std::env::temp_dir().join(format!("dock-icon-cache-{}.bgra", std::process::id()));
        let pixels = Pixels { width: 2, height: 2, data: (0..16).collect() };
        write_cached(&file, &pixels);
        let back = read_cached(&file, 2).unwrap();
        assert_eq!(back.data, pixels.data);
        assert!(read_cached(&file, 3).is_none(), "different size");
        std::fs::write(&file, b"DDI1junk").unwrap();
        assert!(read_cached(&file, 2).is_none(), "truncated file");
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn icons_from_network_places_are_told_apart() {
        let shell = |path: &str| vec![IconSource::Shell(path.into())];
        assert!(on_network(&shell(r"\\nas\share\tool.exe")));
        assert!(on_network(&shell("//nas/share/tool.exe")));
        assert!(on_network(&shell(r"\\?\UNC\nas\share\tool.exe")));
        assert!(on_network(&[IconSource::Resource(r"\\nas\share\icons.dll".into(), 3)]));
        assert!(!on_network(&shell(r"C:\Windows\notepad.exe")));
        assert!(!on_network(&shell(r"\\?\C:\Windows\notepad.exe")));
        assert!(!on_network(&shell(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")));
        assert!(!on_network(&shell("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}")));
        assert!(!on_network(&[IconSource::RecycleBin { full: false }]));
    }

    /// A new folder in %TEMP% for one test's files.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dock-icons-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes `bytes` and dates the file this many milliseconds into a second.
    fn write_at(file: &Path, bytes: &[u8], millis: u64) {
        std::fs::write(file, bytes).unwrap();
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_700_000_000_000 + millis);
        std::fs::File::options().write(true).open(file).unwrap().set_modified(when).unwrap();
        assert_eq!(std::fs::metadata(file).unwrap().modified().unwrap(), when, "this disk keeps times to the millisecond");
    }

    #[test]
    fn review_same_length_subsecond_replacement_must_change_cache_key() {
        let dir = scratch("subsecond");
        let file = dir.join("icon.png");
        let sources = vec![IconSource::Image(file.to_string_lossy().into_owned())];
        write_at(&file, b"one", 100);
        let (key, stamp) = (cache_key(&sources, 80), source_stamp(&sources));
        write_at(&file, b"two", 900);
        assert_ne!(source_stamp(&sources), stamp, "seen as changed");
        assert_ne!(cache_key(&sources, 80), key, "so it's a different icon in the cache");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A one-colour picture (always the same length).
    fn picture(blue: u8, green: u8, red: u8) -> Vec<u8> {
        let mut bytes = b"BM".to_vec();
        for field in [54u32 + 4 * 16, 0, 54, 40, 4, 4] {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
        bytes.extend_from_slice(&[1, 0, 32, 0]);
        bytes.extend_from_slice(&[0; 24]);
        bytes.extend([blue, green, red, 255].repeat(16));
        bytes
    }

    #[test]
    fn a_picture_replaced_within_the_second_shows_without_clearing_the_cache() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let dir = scratch("replaced");
        let cache = dir.join("cache");
        let loader = IconLoader::new(Some(cache.clone())).unwrap();
        let (file, other) = (dir.join("icon.bmp"), dir.join("other.bmp"));
        let of = |file: &Path| vec![IconSource::Image(file.to_string_lossy().into_owned())];
        write_at(&other, &picture(0, 255, 0), 100);
        write_at(&file, &picture(255, 0, 0), 100);
        assert!(loader.load(&of(&other), 4).is_some());
        assert_eq!(&loader.load(&of(&file), 4).unwrap().data[..3], &[255, 0, 0], "blue");
        write_at(&file, &picture(0, 0, 255), 900);
        assert_eq!(&loader.load(&of(&file), 4).unwrap().data[..3], &[0, 0, 255], "red now");
        assert!(cached(&cache, &of(&other), 4).is_some(), "the other icon is still in the cache");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Puts a 1 px icon for a made-up place in the cache, and gives where it comes from.
    fn seed(cache: &Path, name: &str) -> Vec<IconSource> {
        let sources = vec![IconSource::Shell(name.to_string())];
        write_cached(&cache.join(format!("{}.bgra", cache_key(&sources, 1))), &Pixels { width: 1, height: 1, data: vec![1, 2, 3, 255] });
        assert!(cached(cache, &sources, 1).is_some());
        sources
    }

    /// Runs a worker over these tasks, all waiting before it starts, until it has done them.
    fn work_through(cache: &Path, tasks: Vec<Task>) -> Vec<Done> {
        let (send, receive) = std::sync::mpsc::channel();
        for task in tasks {
            send.send(task).unwrap();
        }
        drop(send);
        let done = Arc::new(Mutex::new(Vec::new()));
        worker(receive, done.clone(), cache.to_path_buf(), 0, 0, true);
        std::mem::take(&mut *done.lock().unwrap())
    }

    /// The names of what's in the cache afterwards, of these.
    fn left<'a>(cache: &Path, all: &[(&'a str, &Vec<IconSource>)]) -> Vec<&'a str> {
        all.iter().filter(|(_, sources)| cached(cache, sources, 1).is_some()).map(|(name, _)| *name).collect()
    }

    #[test]
    fn review_pruning_two_snapshots_must_retain_newest() {
        let keep = |all: &[&Vec<IconSource>]| Task::Prune(all.iter().map(|sources| ((*sources).clone(), 1)).collect());
        let cache = scratch("prune");
        let seeded = |cache: &Path| (seed(cache, "::{A}"), seed(cache, "::{B}"), seed(cache, "::{C}"));
        let (a, b, c) = seeded(&cache);
        let all = [("a", &a), ("b", &b), ("c", &c)];
        work_through(&cache, vec![keep(&[&a]), keep(&[&b])]);
        assert_eq!(left(&cache, &all), ["b"], "the newest alone says what's kept");
        seeded(&cache);
        work_through(&cache, vec![keep(&[&a, &b]), keep(&[&b, &c])]);
        assert_eq!(left(&cache, &all), ["b", "c"], "overlapping");
        seeded(&cache);
        work_through(&cache, vec![keep(&[&a, &c]), keep(&[&a, &c])]);
        assert_eq!(left(&cache, &all), ["a", "c"], "the same twice");
        seeded(&cache);
        work_through(&cache, vec![keep(&[&a, &b]), keep(&[])]);
        assert!(left(&cache, &all).is_empty(), "an empty dock keeps none");
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn a_newer_layouts_icon_is_there_whatever_was_kept_before_it() {
        // Kept for an older layout, then the newer one asks for B before saying it keeps it.
        let cache = scratch("prune-load");
        let (a, b) = (seed(&cache, "::{A}"), seed(&cache, "::{B}"));
        let job = Job { generation: 2, item: 0, size: 1, part: Part::Base, sources: b.clone(), also: None, ticket: 0 };
        let done = work_through(&cache, vec![Task::Prune(vec![(a.clone(), 1)]), Task::Load(job), Task::Prune(vec![(b.clone(), 1)])]);
        assert!(done.len() == 1 && done[0].pixels.is_some());
        assert_eq!(left(&cache, &[("a", &a), ("b", &b)]), ["b"]);
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn pruning_leaves_what_isnt_a_finished_icon_alone() {
        let cache = scratch("prune-others");
        let a = seed(&cache, "::{A}");
        // Someone's own file, a folder, and an icon a helper is writing right now.
        let own = cache.join("notes.txt");
        let writing = cache.join("0123456789abcdef.tmp");
        std::fs::write(&own, b"mine").unwrap();
        std::fs::write(&writing, b"half").unwrap();
        std::fs::create_dir(cache.join("folder")).unwrap();
        work_through(&cache, vec![Task::Prune(Vec::new())]);
        assert!(cached(&cache, &a, 1).is_none(), "an icon not kept goes");
        assert!(own.is_file() && cache.join("folder").is_dir(), "a file that isn't the dock's stays");
        assert!(writing.is_file(), "one being written stays");
        // One left by a helper that was stopped long ago goes.
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60);
        std::fs::File::options().write(true).open(&writing).unwrap().set_modified(old).unwrap();
        work_through(&cache, vec![Task::Prune(Vec::new())]);
        assert!(!writing.exists());
        let _ = std::fs::remove_dir_all(cache);
    }

    /// Waits for `ready`, `seconds` at most.
    fn comes(seconds: u64, mut ready: impl FnMut() -> bool) -> bool {
        let since = std::time::Instant::now();
        while since.elapsed().as_secs() < seconds {
            if ready() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_silent_server_holds_up_no_icon_from_this_pc() {
        let server = r"\\dd-silent-prune\";
        let cache = scratch("silent");
        let local = seed(&cache, "::{LOCAL}");
        let remote = vec![IconSource::Shell(format!(r"{server}share\tool.exe"))];
        let worker = IconWorker::start_in(cache.clone(), HWND::default(), 0, true);
        let silent = looks::Silent::server(server);
        // A layout with the server's icon in it: the clean-up after it, then a hover.
        worker.prune(vec![(remote.clone(), 1), (local.clone(), 1)]);
        comes(1, || !looks::askers(server).is_empty());
        worker.request(Job { generation: 1, item: 0, size: 1, part: Part::Zoom, sources: local.clone(), also: None, ticket: 0 });
        let came = comes(3, || !worker.done.lock().unwrap().is_empty());
        drop(silent);
        assert!(came, "the hover's icon came while the server said nothing");
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn a_servers_icon_stays_in_the_cache_while_the_server_is_away() {
        // The key it had with the server there: with the file's size and time in it.
        let dir = scratch("away");
        let cache = dir.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let file = dir.join("tool.exe");
        write_at(&file, b"a program", 100);
        // (Written this way it's taken for a server's file, though it's on this PC.)
        let sources = vec![IconSource::Shell(format!("//?/{}", file.to_string_lossy().replace('\\', "/")))];
        assert!(on_network(&sources));
        let key = cache_key(&sources, 1);
        let icon = cache.join(format!("{key}.bgra"));
        write_cached(&icon, &Pixels { width: 1, height: 1, data: vec![1, 2, 3, 255] });
        std::fs::rename(&file, dir.join("away")).unwrap();
        assert_ne!(cache_key(&sources, 1), key, "nothing's known of the file now");
        work_through(&cache, vec![Task::Prune(vec![(sources.clone(), 1)])]);
        assert!(icon.is_file(), "its icon is kept for when it's back");
        std::fs::rename(dir.join("away"), &file).unwrap();
        assert!(cached(&cache, &sources, 1).is_some(), "and shows at once then");
        work_through(&cache, vec![Task::Prune(Vec::new())]);
        assert!(!icon.exists(), "taken off the dock, it goes");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_servers_updated_icon_replaces_the_one_it_had() {
        let cache = scratch("older");
        let name = "0123456789abcdef";
        let (old, new, other) = (format!("{name}-{}", "1".repeat(16)), format!("{name}-{}", "2".repeat(16)), format!("{}-{}", "f".repeat(16), "1".repeat(16)));
        for key in [&old, &new, &other] {
            std::fs::write(cache.join(format!("{key}.bgra")), b"icon").unwrap();
        }
        forget_older(&cache, &new);
        let there = |key: &str| cache.join(format!("{key}.bgra")).is_file();
        assert!(!there(&old) && there(&new) && there(&other));
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn a_servers_file_is_asked_about_a_few_times_only_and_never_by_the_asker() {
        // Its icon can't be made here (the helper is this test program, which makes none).
        let server = r"\\dd-counted\";
        let cache = scratch("counted");
        let worker = IconWorker::start_in(cache.clone(), HWND::default(), 0, false);
        let sources = vec![IconSource::Shell(format!(r"{server}share\tool.exe"))];
        worker.prune(vec![(sources.clone(), 1)]);
        worker.request(Job { generation: 1, item: 0, size: 1, part: Part::Base, sources, also: Some(2), ticket: 0 });
        assert!(comes(20, || !worker.done.lock().unwrap().is_empty()), "answered, with nothing to show");
        let askers = looks::askers(server);
        assert!(!askers.contains(&std::thread::current().id()));
        assert!(askers.windows(2).all(|two| two[0] == two[1]), "one thread asks: the network's own");
        assert_eq!(askers.len(), 2, "once as it's asked for, once when it didn't turn up");
        let _ = std::fs::remove_dir_all(cache);
    }
}
