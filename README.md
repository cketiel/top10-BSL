<div align="center">

# top10-BSL

**Windows desktop widget with the BSL Top 10 of StarCraft: Brood War.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platform: Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6)

**English** · [Español](README.es.md)

<img src="assets/screenshot.png" width="320" alt="top10-BSL widget showing the BSL Top 10">

</div>

Desktop widget for **Windows** that shows the **Top 10 active players of the [BSL (Bombastic StarLeague)](https://bombasticstarleague.com/rankings) ranking**, always up to date. The BSL is the international league of **StarCraft: Brood War / StarCraft: Remastered**.

It is a light, native application written in **Rust** with the Windows API (Win32, Direct2D and DirectWrite): a single `.exe` of less than 1 MB, with no installer and no dependencies.

## A widget, not just another window

- **Lives on the desktop.** It stays on the wallpaper, like a gadget: open windows go over it, and desktop folders and icons are always visible on top of it. It takes no space on the taskbar.
- **Visible with Win+D.** When you press "Show desktop", the widget is still there.
- **Always up to date.** It downloads the ranking every 12 hours, so you have the current Top 10 without doing anything. You can also refresh it by hand.
- **Works offline.** Without an internet connection, it shows the last saved ranking and says so in the subtitle.

## What it shows

- **Columns:** rank, player (race icon, nickname and country flag), rating and rating change in their last match (▲ green / ▼ red).
- **Region filter:** World, Europe, North America and South America.
- **Race filter:** All, Protoss, Terran and Zerg. The Top 10 is recalculated with all the active players of the region.
- **Design inspired by the StarCraft: Remastered menus:** custom-shaped frame with smooth edges, metal bar with a hazard stripe, red lines, square typography, and buttons with highlight and tooltip on hover.

## Download

**[⬇ Download top10-BSL.exe](https://github.com/cketiel/top10-BSL/releases/latest/download/top10-BSL.exe)** (Windows 10/11, x64)

It is a single portable executable: no installation needed. Download it and open it. Previous versions and their notes are in [Releases](https://github.com/cketiel/top10-BSL/releases).

The executable is not signed, so Windows SmartScreen may warn you the first time: click "More info" → "Run anyway".

## Usage

- **Drag:** moves the widget; its position is remembered.
- **⟳ / ✕:** refresh or close.
- **"BSL" in the title:** opens the full ranking on bombasticstarleague.com.
- **GitHub icon:** opens this repository.
- **Right click:** refresh now, start with Windows and exit.
- **Single instance:** opening it twice does not duplicate the widget.

Data is stored in `%LOCALAPPDATA%\BslTop10\`.

## Building from source

Requires [Rust](https://rustup.rs/) on Windows 10/11. If the Windows SDK is installed, the icon is embedded in the `.exe`.

```powershell
cargo build --release
```

The executable is written to `target\release\bsl-top10.exe`.

## Credits

- Data: [bombasticstarleague.com](https://bombasticstarleague.com/rankings). The BSL logo is used as the application icon.
- Flags: [flagcdn.com](https://flagcdn.com).
- StarCraft is a trademark of Blizzard Entertainment. Unofficial project, not affiliated with Blizzard or the BSL.

## License

[MIT](LICENSE)
