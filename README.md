# Desktop Dock

A lightweight dock for Windows 11. It stays hidden at the top of your screen (or the bottom, or either side) and slides out on demand, keeping your programs, folders and files one click away. Inspired by the original RocketDock and its creators at Punk Labs ♥

![Desktop Dock at the top of the screen](docs/images/dock.png)

**[Download the latest release](https://github.com/MichaelPawluk/DesktopDock/releases/latest)** · Windows 11, 64-bit · free and open source (MIT) · use at your own risk

## Features

- **Out of the way until you need it:** move your mouse to the top of the screen and the dock slides down. It can sit on the bottom or either side instead, beside the taskbar if it's there too, and it can stay out instead of hiding. Icons grow as you hover over them and show their names. It stays hidden while you're in a fullscreen game or video.
- **Drag and drop:** add files, folders, programs and links by dragging them from File Explorer, the Start menu or a browser. Drop a file on a program's icon to open it with that program, or on the Recycle Bin to delete it.
- **Groups:** put related items together under one icon that opens a pop-up.
- **Folders that open in place:** a folder on the dock can show what's inside in a pop-up, subfolders and all, instead of opening File Explorer.
- **Windows items:** add This PC, Downloads, Control Panel, Settings, Show desktop and more.
- **Hard to break:** every change can be undone, recently removed items can be put back, and your dock is backed up automatically.
- **Finds moved programs:** when an update moves a program, for example Photoshop 2026 being replaced by Photoshop 2027, the dock finds the new version on its own.
- **Easy switch from RocketDock:** import your existing RocketDock setup, icons and all.
- **Your look:** a light or dark panel, clear glass, frosted, or a floating capsule that follows Windows' light or dark mode, with an optional hover glow in your accent colour. If you like, icons magnify, jump, rock, swing or squish a little as you point at them, and do that or a slow spin or flip when you click. Names can show for the icon you point at, for every icon, or not at all.
- **In your language:** English, Deutsch, Français, Español, Português (Brasil), Русский, 中文(简体) and 日本語. It follows Windows' display language, or choose one in Dock settings > Look > Language. The translations are new: if something reads oddly, corrections are welcome ([how](lang/README.md)).
- **Lightweight:** uses about 9 MB of memory and collects no data. It goes online only to check for a new version when you ask (Dock settings > About), or once a day if you tick that box, and then it only asks GitHub which version is the newest; Update now downloads it from there. It sends nothing about you or your PC, and its log stays on your PC.

<p align="center">
  <img src="docs/images/group.png" alt="A group's pop-up" width="49%">
  <img src="docs/images/menu.png" alt="The right-click menu" width="49%">
</p>
<p align="center">
  <img src="docs/images/settings-light.png" alt="Dock settings, light" width="49%">
  <img src="docs/images/settings-dark.png" alt="Dock settings, dark" width="49%">
</p>

## Install

**Requirements:** Windows 11, 64-bit (x64). No other software or administrator rights are needed.

1. Download `DesktopDock-<version>.zip` from [Releases](https://github.com/MichaelPawluk/DesktopDock/releases/latest) and unzip it.
2. Run `desktop-dock.exe` and click **Install**.

The program isn't digitally signed (a code-signing certificate costs money every year), so Windows shows a warning the first time you run it. If you see "Unknown Publisher", click **Run**. If you see "Windows protected your PC", click **More info**, then **Run anyway**.

Desktop Dock installs for your user account only, in `%LOCALAPPDATA%\Programs\Desktop Dock` (or another folder you choose with **Change…**). To move it later, run the `desktop-dock.exe` you downloaded again (the one from the zip: the installed copy just opens your dock), choose another folder with **Change…**, then click **Move**: the program and your dock move there together, and Start with Windows, the Start menu and icons you pinned to the taskbar or desktop follow. It adds a Start menu shortcut and an entry in Settings > Apps > Installed apps, and starts with Windows unless you untick that option. Starting with Windows is a sign-in task of your own in Task Scheduler, so the dock appears within seconds of signing in instead of waiting behind other startup apps; turn it on or off in Dock settings > Behaviour.

![Setup](docs/images/setup.png)

- **Updating:** Dock settings > About > **Check now**, then **Update now** (from 1.1). Or run the newer `desktop-dock.exe` and click **Update**. Either way, your icons and settings are kept.
- **If you closed the dock:** start Desktop Dock from the Start menu. Starting it while it's already running opens its settings.
- **Uninstalling:** Settings > Apps > Installed apps > Desktop Dock > Uninstall. Your dock is kept in case you reinstall, unless you tick *Also remove my dock*. Only Desktop Dock's own files are removed: anything else you put in its folder stays. An icon you pinned to the taskbar yourself stays too; unpin it with a right-click.
- **Installing from a script:** `desktop-dock.exe --install --quiet` installs (or updates) with no window.
  - `--dir "D:\Apps"` puts it in a Desktop Dock folder there, checked as **Change…** checks a folder, and moves it there if it's installed elsewhere.
  - `--no-start` leaves the dock closed afterwards.
  - `--no-startup` leaves Start with Windows as it was.
  - `--uninstall --quiet` removes it, keeping your dock; add `--remove-dock` to remove that too.

  It has no console. To wait for it and read its exit code, use `start /wait` in Command Prompt or `Start-Process -Wait -PassThru` in PowerShell. 0 means it worked, and 3 means it can't use that folder (the reason is in `%TEMP%\desktop-dock-setup.log`).

## How to use it

- **Open something:** click its icon. To open things with a double click instead, tick Dock settings > Behaviour > *Open items with a double click* (a group still opens with one click).
- **Add something:** drag it onto the dock, or right-click the dock and choose Add (File, Folder, Separator, Recycle Bin, or a Windows item).
- **Rearrange:** drag icons to new spots. To remove one, drag it off the dock. An Undo button appears for a few seconds, and right-click > Put back restores anything removed recently.
- **Groups:** right-click an icon > Move to group > New group, or drag an icon onto an existing group. Click a group to open it, then drag items in, out or around inside it. To fill a group from a folder, select the folder's files in File Explorer (Ctrl+A) and drag them onto the group's icon together.
- **See what's in a folder:** right-click a folder on the dock > Properties > When clicked > *Show what's inside*. A click on it then shows its contents in a pop-up instead of opening File Explorer:
  - Click a subfolder to go inside it, and the arrow at the top left to go back. The button at the top right opens the folder you're looking at in File Explorer.
  - It's 4 across, and past 5 rows it scrolls: use the mouse wheel, or drag the thin bar on the right. Dock settings > Screen > Folders that show what's inside sets how many across and how many rows.
  - *Show what's inside, without scrolling* shows as many as fit, with a last tile that opens the rest in File Explorer.
  - *Show what's inside as a list* shows it as a list, like a menu: a row each, with a small icon. Rest the pointer on a subfolder, or click it, and its own list opens beside it.
  - The button beside the one for File Explorer switches a folder between a list and icons, and it stays that way.

  The folder is read each time you click it, so it's always up to date, and nothing is kept about its files. Each file shows its type's icon, not a preview (programs and shortcuts on this PC show their own). Files kept only online, in OneDrive for example, aren't downloaded to show them. What's in the folder is changed in File Explorer, not on the dock. Dock settings > Items has the same choice.

  <img src="docs/images/folder.png" alt="Documents showing what's inside" width="70%">
- **Lock icons:** right-click > Lock icons prevents accidental dragging. Hold Ctrl to move an icon anyway.
- **Keep it out:** right-click > Hide automatically (untick it) and the dock stays out instead of hiding. Dock settings > Behaviour chooses whether it stays behind your windows (rest the pointer at the edge to bring it over them, or push it against the edge where the taskbar is), always behind them, full-screen programs included (only the keyboard shortcut brings it over them) or on top of them.
- **More icons than fit:** they shrink until the dock fits the screen. To keep their size instead, choose Dock settings > Screen > When they don't fit > *Keep their size, scroll with arrows*: the arrows at the dock's ends, or the mouse wheel, move along, and holding a dragged icon on an arrow scrolls so you can drop it anywhere.
- **A shorter dock:** drag either end of the dock in or out to choose how many icons show at a time; let go and it settles on whole icons, and the rest scroll. Drag it all the way out to see as many as fit again. Dock settings > Screen has the same as a list (*Icons at a time*), and *Drag the dock's ends to change it* turns the dragging off.
- **Move it to another edge:** Dock settings > Screen > Screen edge: Top, Bottom, Left or Right. On an edge the taskbar shares, the dock sits just inside the taskbar and comes out when you push the pointer on into the screen's edge: resting there is for the taskbar's buttons, so it leaves the dock where it is.
- **Keyboard shortcut:** set one in Dock settings > Screen (for example Ctrl+Shift+D) to show the dock. Press it again, or Esc, to hide it.
- **Tray icon:** click the dock's icon in the system tray to show the dock, and click it again to hide it. Right-click it for Lock icons, Hide automatically, Dock settings and Exit. Windows puts a new program's icon under the taskbar's ^ at first: drag it onto the taskbar to keep it in sight. Dock settings > Behaviour > *Icon in the system tray* turns it off.
- **Change an icon:** right-click > Change icon… and pick your own image, one of the program's icons, or a Windows icon.
- **Everything else:** right-click > Dock settings…

Changes in Dock settings show on the dock straight away, and **Revert all changes** puts everything back the way it was when you opened the window. The settings are split into Look, Effects, Behaviour, Screen, Items, Recently removed, Versions, Files and About.

## Switching from RocketDock

Go to Dock settings > Files > **Import from RocketDock**. You can import straight from RocketDock on this PC, or from a `.reg` export of its settings (`reg export HKCU\Software\RocketDock rocketdock.reg`). Your icons, their order, RocketDock's sizes and timings, the screen edge it was on and whether it hid are brought over. Your current dock is saved in Versions first, so you can always go back.

## Where your files are

Everything is kept in the install folder:

| | |
|---|---|
| `desktop-dock.exe` | the program |
| `dock.toml` | your dock's items and settings, in plain text ([format](docs/config-format.md)); changes you make by hand are picked up when you save the file |
| `backups\` | automatic backups and snapshots |
| `removed.toml` | items you removed recently |
| `shortcuts\` | copies of shortcuts you dropped on the dock, so they keep working if the original is deleted |
| `cache\icons\` | cached icons (safe to delete) |
| `logs\` | a log of what the dock did (the most recent 512 KB) |

## Known issues

- If you press Esc at the exact moment you drop an icon, while another program's message box is in front and catches the keypress, the icon may be moved instead of the drag being cancelled. Undo puts it back.
- If the taskbar hides itself on the same edge as the dock, the two come out together. Put the dock on another edge, turn off the taskbar's hiding (Dock settings > Screen > Taskbar settings), or use a keyboard shortcut to bring out just the dock.
- Windows on ARM hasn't been tested.

## Building from source

You'll need Rust (stable) and the Visual Studio C++ build tools (for the Windows SDK's resource compiler).

```
cargo build --release      # target\release\desktop-dock.exe
cargo test
.\tools\package.ps1        # the release: dist\DesktopDock-<version>.zip
```

Builds are reproducible: the same source, built with the same Rust and Visual Studio versions (listed in each release's notes), produces a byte-identical `desktop-dock.exe`. You can check a release against its source using the SHA-256 published with it.

## Licence

MIT. See [LICENSE](LICENSE). Desktop Dock is provided as is, without warranty of any kind, so use it at your own risk. It isn't affiliated with RocketDock or Punk Labs. The open-source libraries it uses, and their licences, are listed in `THIRD-PARTY-NOTICES.txt` in each release.
