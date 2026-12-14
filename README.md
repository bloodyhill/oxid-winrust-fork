<p align="center"><img src="oxid/logo.png" alt="Oxid" width="132"></p>

<h1 align="center">Oxid</h1>

<p align="center"><b>A Liquid Glass dock for Windows.</b><br>Slim, dark, real refracting glass, drawn on the GPU. Built on <a href="https://github.com/Lemxy/WinRust">WinRust</a>.</p>

<p align="center">
  <a href="https://github.com/bloodyhill/oxid/releases/latest"><b>Download</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#settings">Settings</a> ·
  <a href="#build-it-yourself">Build</a> ·
  <a href="https://mayounis.com/oxid/">Website</a>
</p>

<p align="center"><img src="oxid/screenshots/dock.png" alt="The Oxid dock: Start, search, Task View, apps, tray, notifications and the clock on one strip of glass"></p>

Oxid replaces the look and the feel of the WinRust bar with a dock: one slim strip of glass close to the bottom
edge, your apps in the middle, the things you reach for all day on both ends. Start, the Control Center, the calendar
and every menu are drawn on the same glass.

It is a build of WinRust's bar with one more style in it and a settings app of its own. Everything WinRust's bar does
still works.

> [!NOTE]
> Oxid is an independent project. It is not part of WinRust and is not affiliated with its author. Download it only
> from this repository's [Releases](https://github.com/bloodyhill/oxid/releases).

## What you get

- **Liquid Glass.** The dock and its panels refract and blur what is behind them, with a rim of light, rendered by
  [rust-glass](https://github.com/MasterKPG/rust-glass). Light, dark or following Windows. Tint and clarity are yours.
- **A slim dock.** Start, search (a pill, just an icon, or nothing), Task View, your apps with a line under the
  running ones, the tray, a notification bell and the clock on one line.
- **Full screen your way.** Maximized apps either stop above the dock or take the whole screen, and you choose the
  opposite for single apps. Over a full-screen app the dock slides away and comes back at the bottom edge, or stays.
- **Start with quick access.** Pinned apps as tiles over the list, in up to three rows, with the apps you open most
  filling the last one.
- **Show the desktop** with a click in the empty bottom right corner. Click again and your windows are back.
- **Real names and icons.** Store apps show their own logo and the name they have in the Start menu.
- **Shortcuts** (the "Oxid shortcuts" mod): `Win+Alt+N` next window of the app in front, `Win+Alt+H` hide the
  others, `Ctrl+Alt+Q` quit the app with all its windows.

<p align="center"><img src="oxid/screenshots/settings.png" alt="Oxid's settings window" width="720"></p>

## Install

You need Windows 10 or 11 (x64) and [WinRust](https://github.com/Lemxy/WinRust) installed with its bar. Oxid is built
from WinRust 0.8.2.

1. Download `oxid-…-windows-x64.zip` from [Releases](https://github.com/bloodyhill/oxid/releases/latest) and extract it.
2. Double-click `install.cmd` and approve the administrator prompt.

The installer swaps WinRust's `topbar.exe` for Oxid's (the stock one is kept next to it as `topbar.stock.exe`), adds
the settings app, the Inter font and the shortcuts mod, and switches the bar's style to Oxid. Your previous style and
colors are kept.

**Uninstall:** double-click `uninstall.cmd`. The stock bar, your previous style and your colors come back.

> [!WARNING]
> The programs are not code-signed, so SmartScreen may warn before running them. A WinRust update puts the stock bar
> back: run `install.cmd` again after one.

## Settings

Right-click the dock and choose **Oxid settings**, or open **Oxid** from the Start menu. Changes apply at once.

| Page | What you can set |
| --- | --- |
| Appearance | Liquid Glass on or off, light / dark / auto, tint, clarity, accent color, font (Inter, Segoe UI Variable, Segoe UI) |
| Dock | Icon size, roundness, maximized apps (with the dock below or full screen, and the apps that do the opposite), what the dock does over a full-screen app, search (off / icon / pill), Task View, notifications, the line under running apps |
| Start & Clock | The quick access row, seconds in the clock |

The settings are plain text files in `%ProgramData%\WinRust` (`glass.txt`, `dock-apps.txt`), read again every second.

## Good to know

- The Windows key still opens Windows' own Start menu. Click the dock's Start button for Oxid's.
- The number on the notification bell appears only when Windows lets the bar read your notifications.
- With any app set to full screen, the dock keeps no strip of the screen, so snapped windows also reach under it.
- Liquid Glass needs a GPU. Switched off, the dock is a plain dark surface that costs almost nothing.
- The bar uses about 230 MB of memory with Liquid Glass on, and next to no CPU while idle.

## Build it yourself

With [Rust](https://rustup.rs) (stable, MSVC toolchain) on Windows:

```powershell
git clone https://github.com/bloodyhill/oxid
cd oxid
.\oxid\package.ps1
```

That builds `topbar.exe` and `oxid-settings.exe` and writes `dist\oxid-<version>-windows-x64.zip`.

Where things are:

| Path | What |
| --- | --- |
| `plugins/topbar/src/mac.rs` | The dock: layout, painting, the desktop corner, full screen per app |
| `plugins/topbar/src/liquid.rs` | The glass: what is behind a window is copied once, rendered by rust-glass off screen, cached |
| `plugins/topbar/src/fly.rs` | Start, the Control Center, the calendar and the menus |
| `plugins/oxid-settings` | The settings app |
| `common/src/style.rs` | The style, its palette and its settings file |
| `vendor/rust-glass` | rust-glass 0.4.0 with two small changes (`oxid/rust-glass-0.4.0.patch`) |
| `oxid/` | Installer, uninstaller, packaging, the font, the mod |

The rest of the tree is WinRust as of 0.8.2, unchanged; its own readme is [README.winrust.md](README.winrust.md).

## Credits and licences

- [WinRust](https://github.com/Lemxy/WinRust) by Lemxy: the bar Oxid is built on. MIT or Apache-2.0.
- [rust-glass](https://github.com/MasterKPG/rust-glass) by MasterKPG: the Liquid Glass renderer and the settings
  app's interface. MIT or Apache-2.0.
- [Inter](https://rsms.me/inter/) by Rasmus Andersson: the typeface. SIL Open Font License 1.1.

Oxid's own changes are under the same terms as WinRust: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
choice. The licence texts of everything above ship in the release's `licenses` folder.
