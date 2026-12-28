use semver::Version;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use winz_shared::{t, WinZError, WinZResult};

pub const SIDECAR_FILE: &str = "module.json";
pub const SIDECAR_OWNER: &str = "z-hub";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleId {
    ZBar,
    ZFile,
}

impl ModuleId {
    pub const ALL: [ModuleId; 2] = [ModuleId::ZBar, ModuleId::ZFile];

    pub fn slug(self) -> &'static str {
        match self {
            ModuleId::ZBar => "z-bar",
            ModuleId::ZFile => "z-file",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ModuleId::ZBar => "Z Bar",
            ModuleId::ZFile => "Z File",
        }
    }

    pub fn exe_name(self) -> String {
        format!("{}.exe", self.slug())
    }

    pub fn built_in_manifest(self) -> &'static str {
        match self {
            ModuleId::ZBar => include_str!("../../../../shared-rust/apps/z-bar.json"),
            ModuleId::ZFile => include_str!("../../../../shared-rust/apps/z-file.json"),
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.slug() == slug)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HubModuleStatus {
    NotInstalled,
    Stopped,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeMode {
    Try,
    Shell,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubModuleInfo {
    pub id: ModuleId,
    pub name: String,
    pub install_dir: String,
    pub status: HubModuleStatus,
    pub version: Option<String>,
    pub runtime_mode: Option<RuntimeMode>,
    pub pids: Vec<u32>,
    pub rollback_version: Option<String>,
    pub rollback_available: bool,
    pub old_copy: Option<OldCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OldCopy {
    pub dir: String,
    pub version: Option<String>,
    pub conflict: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelocateChoice {
    Move,
    UseOld,
    UseNew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelocateStep {
    Stop,
    Copy,
    Verify,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelocateProgress {
    pub id: ModuleId,
    pub step: RelocateStep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleLocation {
    pub dir: PathBuf,
    pub exe: PathBuf,
}

impl ModuleLocation {
    pub fn resolve(id: ModuleId, apps_root: &Path) -> Self {
        Self::at(id, apps_root.join(id.label()))
    }

    pub fn in_old_place(id: ModuleId, old_root: &Path) -> Self {
        Self::at(id, old_root.join(id.slug()))
    }

    fn at(id: ModuleId, dir: PathBuf) -> Self {
        Self {
            exe: dir.join(id.exe_name()),
            dir,
        }
    }

    pub fn is_installed(&self) -> bool {
        self.exe.is_file()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModuleSidecar {
    pub name: String,
    pub version: String,
    pub managed_by: String,
}

pub fn read_sidecar(dir: &Path) -> Option<ModuleSidecar> {
    let raw = fs::read_to_string(dir.join(SIDECAR_FILE)).ok()?;
    serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()
}

pub fn write_sidecar(dir: &Path, id: ModuleId, version: &str) -> WinZResult<()> {
    let sidecar = ModuleSidecar {
        name: id.slug().to_string(),
        version: version.to_string(),
        managed_by: SIDECAR_OWNER.to_string(),
    };
    fs::write(
        dir.join(SIDECAR_FILE),
        serde_json::to_string_pretty(&sidecar)?,
    )?;
    Ok(())
}

pub fn installed_version(
    dir: &Path,
    id: ModuleId,
    file_version: impl Fn(&Path) -> Option<String>,
) -> Option<String> {
    let exe = dir.join(id.exe_name());
    if !exe.is_file() {
        return None;
    }
    read_sidecar(dir)
        .filter(|sidecar| sidecar.name.is_empty() || sidecar.name == id.slug())
        .and_then(|sidecar| parse_version(&sidecar.version))
        .or_else(|| file_version(&exe).and_then(|raw| parse_version(&raw)))
        .map(|version| version.to_string())
}

pub fn parse_version(raw: &str) -> Option<Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if let Ok(version) = Version::parse(trimmed) {
        return Some(version);
    }
    let mut parts = [0_u64; 3];
    let mut count = 0;
    for part in trimmed.split('.') {
        let number = part.parse().ok()?;
        if let Some(slot) = parts.get_mut(count) {
            *slot = number;
        }
        count += 1;
    }
    (1..=4)
        .contains(&count)
        .then(|| Version::new(parts[0], parts[1], parts[2]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<&'static str>,
}

pub fn launch_command(id: ModuleId, exe: &Path, shell_mode: bool) -> CommandSpec {
    let args = match id {
        ModuleId::ZBar if !shell_mode => vec!["--try"],
        _ => Vec::new(),
    };
    CommandSpec {
        program: exe.to_path_buf(),
        args,
    }
}

pub fn restore_command(exe: &Path) -> CommandSpec {
    CommandSpec {
        program: exe.to_path_buf(),
        args: vec!["--restore"],
    }
}

// `--try` follows `--quit` so a build that does not know `--quit` can never start in shell mode.
pub fn quit_command(exe: &Path) -> CommandSpec {
    CommandSpec {
        program: exe.to_path_buf(),
        args: vec!["--quit", "--try"],
    }
}

pub fn ensure_shell_mode_allowed(shell_mode: bool, hotkey_registered: bool) -> WinZResult<()> {
    if shell_mode && !hotkey_registered {
        return Err(WinZError::InvalidArgument(
            t("cần có phím khẩn cấp hoạt động trước khi thay Taskbar").to_string(),
        ));
    }
    Ok(())
}

pub fn runtime_mode(id: ModuleId, command_lines: &[Vec<OsString>]) -> Option<RuntimeMode> {
    if id != ModuleId::ZBar {
        return None;
    }
    let mut shell = false;
    for line in command_lines.iter().filter(|line| !line.is_empty()) {
        if line.iter().any(|arg| arg == "--try") {
            return Some(RuntimeMode::Try);
        }
        shell = true;
    }
    shell.then_some(RuntimeMode::Shell)
}

pub fn is_helper_process(id: ModuleId, args: &[OsString]) -> bool {
    id == ModuleId::ZBar
        && args.get(1).is_some_and(|first| {
            [
                "--guard",
                "--watch",
                "--strip",
                "--handover",
                "--restore",
                "--quit",
            ]
            .iter()
            .any(|helper| first == helper)
        })
}

pub fn same_path(left: &Path, right: &Path) -> bool {
    comparable(left) == comparable(right)
}

fn comparable(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = resolved.to_string_lossy().replace('/', "\\");
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn line(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn apps_live_in_a_folder_with_their_name() {
        let root = Path::new(r"C:\Tools\Z Hub\.data\.app");
        let place = ModuleLocation::resolve(ModuleId::ZFile, root);
        assert_eq!(place.exe, root.join("Z File").join("z-file.exe"));
        let old = ModuleLocation::in_old_place(ModuleId::ZBar, Path::new(r"C:\Data\modules"));
        assert_eq!(old.exe, Path::new(r"C:\Data\modules\z-bar\z-bar.exe"));
        assert_eq!(ModuleId::from_slug("z-bar"), Some(ModuleId::ZBar));
        assert_eq!(ModuleId::from_slug("z-hub"), None);
    }

    #[test]
    fn detects_version_from_sidecar_then_file_resource() {
        let dir = TempDir::new().expect("temp dir");
        let from_file = |_: &Path| Some("1.2.3.0".to_string());
        assert_eq!(
            installed_version(dir.path(), ModuleId::ZBar, from_file),
            None,
            "no exe means not installed"
        );

        fs::write(dir.path().join("z-bar.exe"), b"exe").expect("exe");
        assert_eq!(
            installed_version(dir.path(), ModuleId::ZBar, from_file).as_deref(),
            Some("1.2.3")
        );

        write_sidecar(dir.path(), ModuleId::ZBar, "2.0.0-beta.1").expect("sidecar");
        assert_eq!(
            installed_version(dir.path(), ModuleId::ZBar, from_file).as_deref(),
            Some("2.0.0-beta.1")
        );

        fs::write(dir.path().join(SIDECAR_FILE), "{ broken").expect("broken sidecar");
        assert_eq!(
            installed_version(dir.path(), ModuleId::ZBar, from_file).as_deref(),
            Some("1.2.3")
        );
    }

    #[test]
    fn ignores_sidecar_that_belongs_to_another_module() {
        let dir = TempDir::new().expect("temp dir");
        fs::write(dir.path().join("z-bar.exe"), b"exe").expect("exe");
        write_sidecar(dir.path(), ModuleId::ZFile, "9.0.0").expect("sidecar");
        assert_eq!(
            installed_version(dir.path(), ModuleId::ZBar, |_| None),
            None
        );
    }

    #[test]
    fn z_bar_always_launches_in_try_mode_unless_shell_mode_is_on() {
        let exe = Path::new(r"C:\m\z-bar.exe");
        assert_eq!(launch_command(ModuleId::ZBar, exe, false).args, ["--try"]);
        assert!(launch_command(ModuleId::ZBar, exe, true).args.is_empty());
        assert!(launch_command(ModuleId::ZFile, exe, true).args.is_empty());
    }

    #[test]
    fn restore_and_quit_target_the_module_exe() {
        let exe = Path::new(r"C:\m\z-bar.exe");
        let restore = restore_command(exe);
        assert_eq!(restore.program, exe);
        assert_eq!(restore.args, ["--restore"]);
        assert_eq!(quit_command(exe).args, ["--quit", "--try"]);
    }

    #[test]
    fn shell_mode_requires_registered_hotkey() {
        assert!(ensure_shell_mode_allowed(true, false).is_err());
        assert!(ensure_shell_mode_allowed(true, true).is_ok());
        assert!(ensure_shell_mode_allowed(false, false).is_ok());
    }

    #[test]
    fn derives_runtime_mode_from_command_lines() {
        let exe = "z-bar.exe";
        assert_eq!(
            runtime_mode(ModuleId::ZBar, &[line(&[exe, "--try"])]),
            Some(RuntimeMode::Try)
        );
        assert_eq!(
            runtime_mode(ModuleId::ZBar, &[line(&[exe])]),
            Some(RuntimeMode::Shell)
        );
        assert_eq!(runtime_mode(ModuleId::ZBar, &[Vec::new()]), None);
        assert_eq!(
            runtime_mode(ModuleId::ZFile, &[line(&["z-file.exe"])]),
            None
        );
        assert!(is_helper_process(
            ModuleId::ZBar,
            &line(&[exe, "--watch", "12"])
        ));
        assert!(!is_helper_process(ModuleId::ZBar, &line(&[exe, "--try"])));
    }

    #[test]
    fn compares_paths_without_case_but_never_by_name_alone() {
        let dir = TempDir::new().expect("temp dir");
        let other = TempDir::new().expect("other dir");
        let exe = dir.path().join("z-bar.exe");
        let twin = other.path().join("z-bar.exe");
        fs::write(&exe, b"exe").expect("exe");
        fs::write(&twin, b"exe").expect("twin");
        let upper = PathBuf::from(exe.to_string_lossy().to_uppercase());
        assert!(same_path(&exe, &upper));
        assert!(!same_path(&exe, &twin));
    }

    #[test]
    fn parses_common_version_spellings() {
        for (raw, expected) in [
            ("v1.2.3", "1.2.3"),
            ("1.2.3.4", "1.2.3"),
            ("1.2", "1.2.0"),
            ("1.3.5-beta.1", "1.3.5-beta.1"),
        ] {
            assert_eq!(
                parse_version(raw).map(|v| v.to_string()).as_deref(),
                Some(expected)
            );
        }
        for bad in ["", "latest", "1.2.3.4.5", "1..2"] {
            assert!(parse_version(bad).is_none(), "{bad}");
        }
    }
}
