//! The dock's icon in the system tray (`[dock] tray_icon`, on unless turned off). A click brings
//! the dock out, as the keyboard shortcut does; a right-click shows a short menu (dock.rs,
//! `show_tray_menu`). Windows puts a new program's icon under the taskbar's ^ until someone
//! drags it onto the taskbar; a program can't choose that for itself.
//!
//! The icon is known by the dock's window and a number, not by a GUID: Windows ties a GUID to
//! one exe path, and the dock can be moved to another folder.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, WM_CONTEXTMENU};
use windows::core::PCWSTR;

/// The dock has one icon: this is its number.
const ID: u32 = 1;
/// The program's icon in its resources (desktop-dock.rc: `1 ICON "dock.ico"`).
const ICON_RESOURCE: usize = 1;
/// Chosen with the keyboard (shellapi.h: NIN_SELECT | NINF_KEY; the crate doesn't name it).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// What pointing at it says. The program's name, the same in every language.
const TIP: &str = "Desktop Dock";

/// What someone did to the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Clicked, or chosen with the keyboard (Win+B, the arrows, then Enter or Space).
    Select,
    /// Right-clicked, or the menu key pressed on it: the menu, at this point on the screen.
    Menu(i32, i32),
    /// Anything else (the pointer moving over it, the second half of a double click...).
    Other,
}

/// Reads the icon's message (NOTIFYICON_VERSION_4: what happened in `lparam`'s low word, the
/// point on the screen in `wparam`).
pub fn event(wparam: WPARAM, lparam: LPARAM) -> Event {
    let what = (lparam.0 as u32) & 0xFFFF;
    let x = i32::from((wparam.0 & 0xFFFF) as u16 as i16);
    let y = i32::from(((wparam.0 >> 16) & 0xFFFF) as u16 as i16);
    match what {
        NIN_SELECT | NIN_KEYSELECT => Event::Select,
        WM_CONTEXTMENU => Event::Menu(x, y),
        _ => Event::Other,
    }
}

/// The icon while it's in the tray. Dropping it takes it out.
pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: ID, ..Default::default() }
}

/// The program's icon, at the size the tray shows for the screen's scale.
fn small_icon() -> Option<HICON> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        LoadIconMetric(Some(module.into()), PCWSTR(ICON_RESOURCE as *const u16), LIM_SMALL).ok()
    }
}

impl Tray {
    /// Puts the icon in the tray, its messages coming to `hwnd` as `message`. None if Windows
    /// didn't take it (no taskbar yet, or Explorer busy just after signing in): try again later,
    /// or when Explorer says it has started.
    pub fn add(hwnd: HWND, message: u32) -> Option<Tray> {
        let icon = small_icon()?;
        let mut shown = data(hwnd);
        shown.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        shown.uCallbackMessage = message;
        shown.hIcon = icon;
        for (slot, unit) in shown.szTip.iter_mut().zip(TIP.encode_utf16()) {
            *slot = unit;
        }
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &shown).as_bool() {
                // Explorer may be keeping one from before (a dock that didn't close properly), or
                // may have added it and been too busy to say so: a change says which.
                if !Shell_NotifyIconW(NIM_MODIFY, &shown).as_bool() {
                    let _ = DestroyIcon(icon);
                    return None;
                }
            }
            shown.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &shown);
        }
        Some(Tray { hwnd, icon })
    }

    /// The screen's scale changed: the icon again, at the new size.
    pub fn refresh(&mut self) {
        let Some(icon) = small_icon() else { return };
        let mut changed = data(self.hwnd);
        changed.uFlags = NIF_ICON;
        changed.hIcon = icon;
        unsafe {
            if Shell_NotifyIconW(NIM_MODIFY, &changed).as_bool() {
                let _ = DestroyIcon(std::mem::replace(&mut self.icon, icon));
            } else {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data(self.hwnd));
            let _ = DestroyIcon(self.icon);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(what: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
        let point = ((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF);
        (WPARAM(point as usize), LPARAM(((ID << 16) | what) as isize))
    }

    #[test]
    fn a_click_or_the_keyboard_selects_and_a_right_click_asks_for_the_menu_where_it_was() {
        let (w, l) = message(NIN_SELECT, 1800, 1050);
        assert_eq!(event(w, l), Event::Select);
        let (w, l) = message(NIN_KEYSELECT, 0, 0);
        assert_eq!(event(w, l), Event::Select);
        let (w, l) = message(WM_CONTEXTMENU, 1800, 1050);
        assert_eq!(event(w, l), Event::Menu(1800, 1050));
        // A screen left of or above the main one: the point is negative.
        let (w, l) = message(WM_CONTEXTMENU, -300, -20);
        assert_eq!(event(w, l), Event::Menu(-300, -20));
        let (w, l) = message(0x0200, 5, 5); // WM_MOUSEMOVE
        assert_eq!(event(w, l), Event::Other);
    }
}
