# Third-party notices

WinZ is distributed under GPL-3.0-only (see `LICENSE`). Third-party code included or adapted in this repository keeps its original license and copyright notice, listed below.

## Smooth

- Source: https://github.com/fursonek/smooth
- License: `MIT OR Apache-2.0` for the three crates used here, `smooth-shapes`, `smooth-motion` and `smooth-compose` (version 0.5.0, commit 54532c4). Both license texts are kept in each folder.
- Copyright: Smooth contributors.
- Use in WinZ: drawing, glass and springs of Z Bar and Z File, in `z-bar/vendor/`. The GPL-3.0-only parts of Smooth (`smooth-core`, `smooth-platform`, `smooth-shell`) are not part of this repository; the rest of `z-bar/`, `z-file/` and `shared-glass/` is written for WinZ.
- Changed by WinZ: own `Cargo.toml` files; `play` and `Glass::rest` removed; the colors of the glass come from a `Skin`; `Painter` can also draw SVG paths, icons and trails (`vector.rs`).

## RustyFiles

- Source: https://github.com/gelenmedya/rustyfiles
- License: MIT
- Copyright (c) 2026 Özer Güzel (gelenmedya)
- Use in WinZ: copying, moving, deleting, the Recycle Bin and drive information of Z File, in `z-file/vendor/rf-win/`. The license text is kept there, and its `README.md` says which files were taken. The rest of `z-file/` is written for WinZ.
