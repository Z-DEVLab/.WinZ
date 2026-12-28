# rf-win (subset)

Source: [RustyFiles](https://github.com/gelenmedya/rustyfiles), `crates/rf-win`, MIT, © 2026 Özer Güzel (see `LICENSE`).

Taken: `drives`, `engine_guard`, `fastcopy`, `fastdelete`, `fileops`, `journal`, `protected`, `wide` as files, and single
functions of `shell`, `shellfolder`, `organize` and `fastrecycle`.

Changed for WinZ:

- `drives.rs`: the WinFsp check is gone; network paths are recognised by `is_network_path` alone. `Drive` can be compared.
- `fastcopy.rs`: temporary files end with `.zfpart`; the two Turkish messages are English.
- `shellfolder.rs`: places without a file-system path (phones) are recognised and refused.
- `drives.rs`, `fileops.rs`: functions that nothing here calls are gone.
