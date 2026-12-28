//! Names in the shell's namespace (`::{CLSID}\...`: a phone, This PC's devices). This subset only recognizes them.

use windows::Win32::UI::Shell::IShellItem;

pub(crate) fn is_namespace_name(s: &str) -> bool {
    s.trim_start().starts_with("::")
}

pub(crate) fn bind(parsing: &str) -> anyhow::Result<IShellItem> {
    anyhow::bail!("not a place on a disk: {parsing}")
}
