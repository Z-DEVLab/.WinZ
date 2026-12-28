<div align="center">
  <img src="z-hub/src-tauri/icons/icon.png" width="112" alt="WinZ logo" />
  <h1>WinZ</h1>
  <p><strong>A glass-inspired Windows desktop toolkit.</strong></p>
  <p>Three apps for the taskbar, files, and a coordinated desktop experience.</p>
  <p>
    <a href="https://www.microsoft.com/windows/"><img src="https://img.shields.io/badge/Platform-Windows-0078D4?logo=windows&logoColor=white" alt="Windows" /></a>
    <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-Native-000000?logo=rust&logoColor=white" alt="Rust" /></a>
    <a href="https://v2.tauri.app/"><img src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white" alt="Tauri 2" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--only-4c1?logo=gnu&logoColor=white" alt="GPL-3.0-only" /></a>
  </p>
  <p><a href="#the-apps">Apps</a> · <a href="#getting-started">Getting started</a> · <a href="#architecture">Architecture</a> · <a href="#development">Development</a> · <a href="#license">License</a></p>
</div>

---

WinZ brings a shared visual language to everyday Windows workflows. **Z Bar** provides a configurable floating bar, **Z File** handles file browsing and operations, and **Z Hub** brings app management and appearance settings together.

Z Bar and Z File are native Rust applications rendered with Windows Composition and Direct2D. Z Hub uses Tauri 2, Vue 3, and TypeScript.

> **Project status:** WinZ is under active development. Build from source to explore the apps. A public release channel is not configured yet.

## The apps

### Z Bar

A floating glass bar with three movable pills for controls, apps, and system usage.

- Arrange pills along the screen edges or use a centered row.
- Access Start, quick controls, calendar and notifications, window previews, and Task Manager.
- Choose CPU, RAM, GPU, and network usage indicators.
- Configure bar size, screen edge, auto-hide, and pinned apps.

Use `--try` to preview Z Bar alongside the Windows taskbar. Shell mode includes an emergency hotkey and a guard process for restoring the taskbar.

### Z File

A native file manager with tabs and a consistent glass interface.

- Browse in list or grid view with a preview pane.
- Search filenames without requiring accented characters.
- Copy, move, and archive files with undo support.
- Pin folders, restore tabs, and work with the Recycle Bin.

### Z Hub

The control center for Z Bar and Z File.

- Detect, launch, and stop installed modules.
- Manage app settings from their manifests.
- Synchronize shared appearance settings or choose an app-specific appearance.
- Check for updates when a release repository is configured.

## Getting started

### Prerequisites

- Windows with the Visual Studio C++ Build Tools and Windows SDK.
- [Rust](https://rustup.rs/) with the stable toolchain, rustfmt, and Clippy.
- [Node.js](https://nodejs.org/) 22 and npm.
- Microsoft Edge WebView2 Runtime for Z Hub.

### Run from source

Clone the repository and install the JavaScript dependencies from the root.

```powershell
git clone https://github.com/Z-DEVLab/.WinZ.git
Set-Location .WinZ
npm ci
```

Start the app you want to work with.

```powershell
npm run dev:z-bar
npm run dev:z-file
npm run dev:z-hub
```

The Z Bar development command starts in preview mode. To restore the Windows taskbar if needed, use `z-bar.exe --restore` from the directory containing the executable.

### Build

```powershell
npm run build:z-bar
npm run build:z-file
npm run build:z-hub
```

The native release binaries are written to `target/release/`. Z Hub bundling is currently disabled in its Tauri configuration, so an installer is not produced by default.

## Architecture

| Directory | Purpose |
| --- | --- |
| [`z-bar/`](z-bar/) | Native bar, panels, window interaction, and shell integration |
| [`z-file/`](z-file/) | Native file manager, navigation, previews, and file operations |
| [`z-hub/`](z-hub/) | Tauri desktop control center and Vue interface |
| [`shared-rust/`](shared-rust/) | Configuration, validation, localization, and shared types |
| [`shared-glass/`](shared-glass/) | Native glass styling, controls, and visual utilities |
| [`shared-ui/`](shared-ui/) | Shared TypeScript types and CSS design tokens |

The Rust projects share one Cargo workspace. The JavaScript packages use npm workspaces. Shared settings live under `%APPDATA%\WinZ\` and support live updates across apps.

## Appearance and privacy

WinZ supports light and dark themes, glass styles, and shared appearance settings. Individual apps can use their own appearance when synchronization is disabled.

Weather and release checks are optional network features. Weather is disabled by default, and update checks require a configured release repository. Preview mode does not make network requests.

## Development

Run the full project checks from the repository root.

```powershell
npm run check
```

For focused native checks or frontend work:

```powershell
npm run check:z-bar
npm run check:z-file
npm run typecheck
npm run build:ui
npm run fmt:check
```

The [Windows CI workflow](.github/workflows/ci.yml) defines Rust checks, tests, and frontend validation for pushes to `main` and pull requests.

## License

WinZ is distributed under [GPL-3.0-only](LICENSE). Third-party components retain their respective licenses. See [Third-party notices](THIRD_PARTY_NOTICES.md) for attribution and details about the included Smooth and RustyFiles components.

WinZ is an independent project and is not affiliated with Microsoft. Windows is a trademark of Microsoft.
