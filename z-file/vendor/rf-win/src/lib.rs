//! The file engine of RustyFiles (MIT, © 2026 Özer Güzel), reduced to what Z File uses: the parallel copy with its journal, the
//! parallel delete, the shell's operations with progress, and the drives. Kept close to the original so that fixes from there can
//! be taken over. What was changed is listed in `README.md`.

pub mod drives;
pub mod engine_guard;
pub mod fastcopy;
pub mod fastdelete;
pub mod fastrecycle;
pub mod fileops;
pub mod journal;
pub mod organize;
pub mod protected;
pub mod shell;
mod shellfolder;
pub mod wide;
