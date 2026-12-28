use crate::core::module::{installed_version, write_sidecar, ModuleId, ModuleLocation};
use crate::core::release::{
    expected_sha256, is_newer, select_release, GithubRelease, ReleaseCandidate, RepoRef, UpdateInfo,
};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use winz_shared::{t, tf, HubSettings, WinZError, WinZResult};

const MAX_TEXT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_UNPACKED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_PACKAGE_ENTRIES: usize = 20_000;

pub trait HttpClient: Send + Sync {
    fn get_text(&self, url: &str) -> WinZResult<String>;
    fn download(
        &self,
        url: &str,
        target: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64),
    ) -> WinZResult<()>;
}

pub struct UreqClient;

impl UreqClient {
    fn get(url: &str, total: Duration) -> WinZResult<ureq::Body> {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(tls)
            .user_agent("z-hub")
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(30)))
            .timeout_global(Some(total))
            .build()
            .into();
        let response = agent
            .get(url)
            .call()
            .map_err(|err| WinZError::Network(describe(&err)))?;
        Ok(response.into_body())
    }
}

fn describe(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(404) => {
            t("GitHub không có bản phát hành công khai nào ở địa chỉ này").to_string()
        }
        ureq::Error::StatusCode(403 | 429) => {
            t("GitHub đang giới hạn lượt hỏi, anh thử lại sau nhé").to_string()
        }
        other => other.to_string(),
    }
}

impl HttpClient for UreqClient {
    fn get_text(&self, url: &str) -> WinZResult<String> {
        Self::get(url, Duration::from_secs(45))?
            .with_config()
            .limit(MAX_TEXT_BYTES)
            .read_to_string()
            .map_err(|err| WinZError::Network(describe(&err)))
    }

    fn download(
        &self,
        url: &str,
        target: &mut dyn Write,
        on_progress: &mut dyn FnMut(u64),
    ) -> WinZResult<()> {
        let mut reader = Self::get(url, Duration::from_secs(30 * 60))?
            .into_with_config()
            .limit(MAX_PACKAGE_BYTES)
            .reader();
        let mut buffer = vec![0_u8; 128 * 1024];
        let mut received = 0_u64;
        loop {
            let count = reader
                .read(&mut buffer)
                .map_err(|err| WinZError::Network(err.to_string()))?;
            if count == 0 {
                return Ok(());
            }
            target.write_all(&buffer[..count])?;
            received += count as u64;
            on_progress(received);
        }
    }
}

pub struct StagedUpdate {
    pub version: String,
    pub package_root: PathBuf,
    workspace: PathBuf,
}

impl StagedUpdate {
    pub fn create(location: &ModuleLocation, version: &str) -> WinZResult<Self> {
        let workspace = sibling(&location.dir, "staging")?;
        if workspace.exists() {
            fs::remove_dir_all(&workspace)?;
        }
        fs::create_dir_all(&workspace)?;
        Ok(Self {
            version: version.to_string(),
            package_root: workspace.join("package"),
            workspace,
        })
    }
}

impl Drop for StagedUpdate {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.workspace);
    }
}

pub struct UpdateService<C> {
    http: C,
}

impl<C: HttpClient> UpdateService<C> {
    pub fn new(http: C) -> Self {
        Self { http }
    }

    pub fn check(
        &self,
        settings: &HubSettings,
        id: ModuleId,
        current: Option<String>,
    ) -> WinZResult<UpdateInfo> {
        let candidate = self.latest(settings, id)?;
        Ok(match candidate {
            Some(candidate) => UpdateInfo {
                id,
                update_available: is_newer(&candidate.version, current.as_deref()),
                current_version: current,
                latest_version: Some(candidate.version.to_string()),
                asset_name: Some(candidate.asset.name),
                asset_size_bytes: candidate.asset.size,
                checksum_published: candidate.checksum.is_some(),
                published_at: candidate.published_at,
            },
            None => UpdateInfo {
                id,
                current_version: current,
                latest_version: None,
                update_available: false,
                asset_name: None,
                asset_size_bytes: 0,
                checksum_published: false,
                published_at: None,
            },
        })
    }

    pub fn stage(
        &self,
        settings: &HubSettings,
        id: ModuleId,
        location: &ModuleLocation,
        expected_version: &str,
        on_progress: &mut dyn FnMut(u64, u64),
    ) -> WinZResult<StagedUpdate> {
        let candidate = self
            .latest(settings, id)?
            .filter(|candidate| candidate.version.to_string() == expected_version)
            .ok_or_else(|| {
                WinZError::InvalidArgument(tf(
                    "bản {} không còn là bản mới nhất, hãy kiểm tra lại",
                    &[&expected_version],
                ))
            })?;
        let mut staged = StagedUpdate::create(location, expected_version)?;

        let archive = staged.workspace.join("package.zip");
        let total = candidate.asset.size;
        {
            let mut file = File::create(&archive)?;
            self.http.download(
                &candidate.asset.browser_download_url,
                &mut file,
                &mut |received| on_progress(received, total),
            )?;
            file.sync_all()?;
        }
        if let Some(checksum) = &candidate.checksum {
            let text = self.http.get_text(&checksum.browser_download_url)?;
            verify_sha256(&archive, &expected_sha256(&text, &candidate.asset.name)?)?;
        }

        extract(&archive, &staged.package_root)?;
        staged.package_root = find_package_root(&staged.package_root, id)?;
        write_sidecar(&staged.package_root, id, expected_version)?;
        Ok(staged)
    }

    fn latest(&self, settings: &HubSettings, id: ModuleId) -> WinZResult<Option<ReleaseCandidate>> {
        if !settings.updates_enabled {
            return Err(WinZError::InvalidArgument(
                t("kiểm tra bản mới đang tắt").to_string(),
            ));
        }
        let repo = RepoRef::parse(&settings.releases_repo)?;
        let raw = self.http.get_text(&repo.releases_api_url())?;
        let releases: Vec<GithubRelease> = serde_json::from_str(&raw)?;
        Ok(select_release(&releases, id, &repo))
    }
}

fn sibling(dir: &Path, role: &str) -> WinZResult<PathBuf> {
    let name = dir.file_name().ok_or_else(|| {
        WinZError::InvalidArgument(t("không thể đặt app ngay ở gốc ổ đĩa").to_string())
    })?;
    Ok(dir.with_file_name(format!(".{}.{role}", name.to_string_lossy())))
}

pub fn sha256_of(path: &Path) -> WinZResult<String> {
    let mut hasher = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn verify_sha256(path: &Path, expected: &str) -> WinZResult<()> {
    if sha256_of(path)? == expected {
        Ok(())
    } else {
        Err(WinZError::Integrity(
            t("file tải về không khớp mã SHA-256 đã công bố nên chưa cài gì cả").to_string(),
        ))
    }
}

fn extract(archive: &Path, target: &Path) -> WinZResult<()> {
    let bad = |err: zip::result::ZipError| {
        WinZError::Integrity(tf("gói tải về không phải file zip đọc được: {}", &[&err]))
    };
    let mut zip = zip::ZipArchive::new(File::open(archive)?).map_err(bad)?;
    if zip.len() > MAX_PACKAGE_ENTRIES {
        return Err(WinZError::Integrity(
            t("gói tải về có quá nhiều file").to_string(),
        ));
    }
    fs::create_dir_all(target)?;
    let mut remaining = MAX_UNPACKED_BYTES;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(bad)?;
        let relative = entry
            .enclosed_name()
            .filter(|_| !entry.is_symlink())
            .ok_or_else(|| {
                WinZError::Integrity(tf(
                    "gói tải về có đường dẫn không an toàn: {}",
                    &[&entry.name()],
                ))
            })?;
        let path = target.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let written = io::copy(
            &mut entry.by_ref().take(remaining + 1),
            &mut File::create(&path)?,
        )?;
        remaining = remaining
            .checked_sub(written)
            .ok_or_else(|| WinZError::Integrity(t("gói tải về lớn bất thường").to_string()))?;
    }
    Ok(())
}

fn find_package_root(unpacked: &Path, id: ModuleId) -> WinZResult<PathBuf> {
    let exe = id.exe_name();
    if unpacked.join(&exe).is_file() {
        return Ok(unpacked.to_path_buf());
    }
    let mut roots = fs::read_dir(unpacked)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join(&exe).is_file());
    match (roots.next(), roots.next()) {
        (Some(root), None) => Ok(root),
        _ => Err(WinZError::Integrity(tf("gói tải về không có {}", &[&exe]))),
    }
}

pub fn activate(staged: &StagedUpdate, location: &ModuleLocation) -> WinZResult<()> {
    let install = &location.dir;
    let previous = sibling(install, "previous")?;
    let discarded = staged.workspace.join("discarded");

    let had_previous = previous.exists();
    if had_previous {
        fs::rename(&previous, &discarded)?;
    }
    if install.exists() {
        if let Err(err) = fs::rename(install, &previous) {
            if had_previous {
                let _ = fs::rename(&discarded, &previous);
            }
            return Err(locked(install, &err));
        }
    } else if let Some(parent) = install.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Err(err) = fs::rename(&staged.package_root, install) {
        if previous.exists() {
            let _ = fs::rename(&previous, install);
        }
        if had_previous {
            let _ = fs::rename(&discarded, &previous);
        }
        return Err(err.into());
    }
    Ok(())
}

pub fn roll_back(id: ModuleId, location: &ModuleLocation) -> WinZResult<()> {
    let install = &location.dir;
    let previous = sibling(install, "previous")?;
    if !previous.join(id.exe_name()).is_file() {
        return Err(WinZError::InvalidArgument(
            t("không có bản trước để quay lại").to_string(),
        ));
    }
    let parked = sibling(install, "rollback")?;
    let had_install = install.exists();
    if had_install {
        fs::rename(install, &parked).map_err(|err| locked(install, &err))?;
    }
    if let Err(err) = fs::rename(&previous, install) {
        if had_install {
            let _ = fs::rename(&parked, install);
        }
        return Err(err.into());
    }
    if had_install {
        fs::rename(&parked, &previous)?;
    }
    Ok(())
}

pub fn previous_version(
    id: ModuleId,
    location: &ModuleLocation,
    file_version: impl Fn(&Path) -> Option<String>,
) -> Option<Option<String>> {
    let previous = sibling(&location.dir, "previous").ok()?;
    previous
        .join(id.exe_name())
        .is_file()
        .then(|| installed_version(&previous, id, file_version))
}

fn locked(dir: &Path, err: &io::Error) -> WinZError {
    WinZError::Platform(tf(
        "{} đang được dùng, hãy đóng các chương trình đang mở file ở đó ({})",
        &[&dir.display(), &err],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    const REPO: &str = "https://github.com/owner/repo";

    struct FakeHttp {
        calls: AtomicUsize,
        version: &'static str,
        package: Vec<u8>,
        checksum: Option<String>,
    }

    impl FakeHttp {
        fn new(version: &'static str, package: Vec<u8>, checksum: Option<String>) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                version,
                package,
                checksum,
            }
        }
    }

    impl HttpClient for FakeHttp {
        fn get_text(&self, url: &str) -> WinZResult<String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if url.ends_with(".sha256") {
                return Ok(self.checksum.clone().unwrap_or_default());
            }
            let base = format!("{REPO}/releases/download/v{}", self.version);
            let mut assets = vec![serde_json::json!({
                "name": "z-bar.zip",
                "size": self.package.len(),
                "browser_download_url": format!("{base}/z-bar.zip"),
            })];
            if self.checksum.is_some() {
                assets.push(serde_json::json!({
                    "name": "z-bar.zip.sha256",
                    "browser_download_url": format!("{base}/z-bar.zip.sha256"),
                }));
            }
            let releases = serde_json::json!([{
                "tag_name": format!("v{}", self.version),
                "assets": assets,
            }]);
            Ok(releases.to_string())
        }

        fn download(
            &self,
            _url: &str,
            target: &mut dyn Write,
            on_progress: &mut dyn FnMut(u64),
        ) -> WinZResult<()> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            target.write_all(&self.package)?;
            on_progress(self.package.len() as u64);
            Ok(())
        }
    }

    fn package(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(content.as_bytes()).expect("content");
        }
        zip.finish().expect("zip").into_inner()
    }

    fn sha256(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    fn enabled() -> HubSettings {
        HubSettings {
            updates_enabled: true,
            releases_repo: REPO.to_string(),
            ..HubSettings::default()
        }
    }

    fn location(root: &TempDir) -> ModuleLocation {
        ModuleLocation::resolve(ModuleId::ZBar, root.path())
    }

    fn install(
        service: &UpdateService<FakeHttp>,
        place: &ModuleLocation,
        version: &str,
    ) -> WinZResult<()> {
        let staged = service.stage(&enabled(), ModuleId::ZBar, place, version, &mut |_, _| {})?;
        activate(&staged, place)
    }

    #[test]
    fn sends_no_request_while_updates_are_off_or_unconfigured() {
        let service = UpdateService::new(FakeHttp::new("1.0.0", Vec::new(), None));
        let off = HubSettings {
            updates_enabled: false,
            ..enabled()
        };
        let no_repo = HubSettings {
            releases_repo: String::new(),
            ..enabled()
        };
        assert!(service.check(&off, ModuleId::ZBar, None).is_err());
        assert!(service.check(&no_repo, ModuleId::ZBar, None).is_err());
        assert_eq!(service.http.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn reports_available_update() {
        let service = UpdateService::new(FakeHttp::new("1.2.0", package(&[]), None));
        let info = service
            .check(&enabled(), ModuleId::ZBar, Some("1.1.0".to_string()))
            .expect("check");
        assert!(info.update_available);
        assert_eq!(info.latest_version.as_deref(), Some("1.2.0"));
        assert!(!info.checksum_published);

        let none = service
            .check(&enabled(), ModuleId::ZFile, None)
            .expect("check other module");
        assert!(!none.update_available);
        assert_eq!(none.latest_version, None);
    }

    #[test]
    fn installs_updates_and_rolls_back() {
        let root = TempDir::new().expect("root");
        let place = location(&root);
        let old = package(&[("z-bar.exe", "old")]);
        let new = package(&[
            ("z-bar-1.1/z-bar.exe", "new"),
            ("z-bar-1.1/data/a.txt", "a"),
        ]);
        let new_hash = sha256(&new);

        install(
            &UpdateService::new(FakeHttp::new("1.0.0", old, None)),
            &place,
            "1.0.0",
        )
        .expect("first install");
        install(
            &UpdateService::new(FakeHttp::new("1.1.0", new, Some(new_hash))),
            &place,
            "1.1.0",
        )
        .expect("update");

        assert_eq!(fs::read_to_string(&place.exe).expect("exe"), "new");
        assert!(place.dir.join("data").join("a.txt").is_file());
        assert_eq!(
            installed_version(&place.dir, ModuleId::ZBar, |_| None).as_deref(),
            Some("1.1.0")
        );
        assert_eq!(
            previous_version(ModuleId::ZBar, &place, |_| None),
            Some(Some("1.0.0".to_string()))
        );
        assert!(!sibling(&place.dir, "staging").expect("path").exists());

        roll_back(ModuleId::ZBar, &place).expect("rollback");
        assert_eq!(fs::read_to_string(&place.exe).expect("exe"), "old");
        assert_eq!(
            previous_version(ModuleId::ZBar, &place, |_| None),
            Some(Some("1.1.0".to_string()))
        );
    }

    #[test]
    fn checksum_mismatch_leaves_the_installation_untouched() {
        let root = TempDir::new().expect("root");
        let place = location(&root);
        fs::create_dir_all(&place.dir).expect("dir");
        fs::write(&place.exe, "current").expect("exe");

        let service = UpdateService::new(FakeHttp::new(
            "2.0.0",
            package(&[("z-bar.exe", "tampered")]),
            Some("0".repeat(64)),
        ));
        assert!(matches!(
            install(&service, &place, "2.0.0"),
            Err(WinZError::Integrity(_))
        ));
        assert_eq!(fs::read_to_string(&place.exe).expect("exe"), "current");
        assert!(!sibling(&place.dir, "staging").expect("path").exists());
        assert_eq!(previous_version(ModuleId::ZBar, &place, |_| None), None);
    }

    #[test]
    fn rejects_packages_that_escape_or_lack_the_exe() {
        let root = TempDir::new().expect("root");
        let place = location(&root);
        for files in [
            vec![("../escaped.txt", "x"), ("z-bar.exe", "x")],
            vec![("readme.txt", "x")],
        ] {
            let service = UpdateService::new(FakeHttp::new("1.0.0", package(&files), None));
            assert!(matches!(
                install(&service, &place, "1.0.0"),
                Err(WinZError::Integrity(_))
            ));
        }
        assert!(!place.dir.exists());
        assert!(!root.path().join("escaped.txt").exists());
    }

    #[test]
    fn refuses_a_version_the_user_did_not_see() {
        let root = TempDir::new().expect("root");
        let service =
            UpdateService::new(FakeHttp::new("1.1.0", package(&[("z-bar.exe", "x")]), None));
        assert!(install(&service, &location(&root), "1.0.0").is_err());
    }
}
