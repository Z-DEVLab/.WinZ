use crate::core::module::{parse_version, ModuleId};
use semver::Version;
use serde::{Deserialize, Serialize};
use winz_shared::{t, tf, WinZError, WinZResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub id: ModuleId,
    pub current_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub asset_name: Option<String>,
    pub asset_size_bytes: u64,
    pub checksum_published: bool,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub id: ModuleId,
    pub received_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRef {
    owner: String,
    name: String,
}

impl RepoRef {
    pub fn parse(raw: &str) -> WinZResult<Self> {
        let invalid = || {
            WinZError::InvalidArgument(
                t("kho phát hành phải có dạng https://github.com/owner/repo").to_string(),
            )
        };
        let path = raw
            .trim()
            .strip_prefix("https://github.com/")
            .ok_or_else(invalid)?
            .trim_end_matches('/');
        let (owner, name) = path.split_once('/').ok_or_else(invalid)?;
        let valid = |part: &str| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        if !valid(owner) || !valid(name) {
            return Err(invalid());
        }
        Ok(Self {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }

    pub fn releases_api_url(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/{}/releases?per_page=30",
            self.owner, self.name
        )
    }

    fn owns_asset(&self, url: &str) -> bool {
        let prefix = format!(
            "https://github.com/{}/{}/releases/download/",
            self.owner, self.name
        );
        url.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(&prefix))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    #[serde(default)]
    pub size: u64,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseCandidate {
    pub version: Version,
    pub asset: GithubAsset,
    pub checksum: Option<GithubAsset>,
    pub published_at: Option<String>,
}

pub fn select_release(
    releases: &[GithubRelease],
    id: ModuleId,
    repo: &RepoRef,
) -> Option<ReleaseCandidate> {
    releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = version_from_tag(&release.tag_name, id)?;
            let asset = release
                .assets
                .iter()
                .filter(|asset| is_package(&asset.name, id))
                .find(|asset| repo.owns_asset(&asset.browser_download_url))?
                .clone();
            let checksum = release
                .assets
                .iter()
                .filter(|candidate| is_checksum(&candidate.name, &asset.name))
                .find(|candidate| repo.owns_asset(&candidate.browser_download_url))
                .cloned();
            Some(ReleaseCandidate {
                version,
                asset,
                checksum,
                published_at: release.published_at.clone(),
            })
        })
        .max_by(|left, right| left.version.cmp(&right.version))
}

pub fn is_newer(latest: &Version, current: Option<&str>) -> bool {
    match current.and_then(parse_version) {
        Some(current) => *latest > current,
        None => true,
    }
}

fn version_from_tag(tag: &str, id: ModuleId) -> Option<Version> {
    let rest = tag
        .strip_prefix(id.slug())
        .map_or(tag, |rest| rest.trim_start_matches(['-', '_', '/', '@']));
    parse_version(rest)
}

fn is_package(name: &str, id: ModuleId) -> bool {
    let name = name.to_ascii_lowercase();
    let Some(rest) = name.strip_prefix(id.slug()) else {
        return false;
    };
    rest.starts_with(['.', '-', '_'])
        && rest.ends_with(".zip")
        && !["arm64", "aarch64", "linux", "macos", "darwin", "i686"]
            .iter()
            .any(|other| rest.contains(other))
}

fn is_checksum(name: &str, asset_name: &str) -> bool {
    name.eq_ignore_ascii_case(&format!("{asset_name}.sha256"))
        || ["sha256sums", "sha256sums.txt", "checksums.txt"]
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
}

pub fn expected_sha256(checksum_file: &str, asset_name: &str) -> WinZResult<String> {
    let lines: Vec<&str> = checksum_file
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let named = lines.iter().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        file.eq_ignore_ascii_case(asset_name).then_some(hash)
    });
    let bare = || match lines.as_slice() {
        [only] if !only.contains(char::is_whitespace) => Some(*only),
        _ => None,
    };
    named
        .or_else(bare)
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| {
            WinZError::Integrity(tf(
                "file mã kiểm tra đã công bố không có SHA-256 của {}",
                &[&asset_name],
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "https://github.com/owner/repo";

    fn asset(name: &str) -> GithubAsset {
        GithubAsset {
            name: name.to_string(),
            size: 10,
            browser_download_url: format!("{REPO}/releases/download/tag/{name}"),
        }
    }

    fn release(tag: &str, assets: &[&str]) -> GithubRelease {
        GithubRelease {
            tag_name: tag.to_string(),
            draft: false,
            prerelease: false,
            published_at: None,
            assets: assets.iter().map(|name| asset(name)).collect(),
        }
    }

    #[test]
    fn accepts_only_plain_github_repositories() {
        let repo = RepoRef::parse("https://github.com/owner/repo/").expect("valid");
        assert_eq!(
            repo.releases_api_url(),
            "https://api.github.com/repos/owner/repo/releases?per_page=30"
        );
        for bad in [
            "",
            "http://github.com/owner/repo",
            "https://example.com/owner/repo",
            "https://github.com/owner",
            "https://github.com/owner/repo/tree/main",
            "https://github.com/owner/../x",
            "https://github.com/owner/repo?x=1",
        ] {
            assert!(RepoRef::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn selects_highest_stable_release_for_the_module() {
        let repo = RepoRef::parse(REPO).expect("repo");
        let mut beta = release("v9.0.0", &["z-bar-windows-x64.zip"]);
        beta.prerelease = true;
        let releases = [
            release("z-file-v3.0.0", &["z-file-windows-x64.zip"]),
            release("z-bar-v1.9.0", &["z-bar.zip"]),
            release(
                "v1.10.0",
                &["z-bar-arm64.zip", "z-bar-windows-x64.zip", "SHA256SUMS"],
            ),
            beta,
        ];
        let found = select_release(&releases, ModuleId::ZBar, &repo).expect("candidate");
        assert_eq!(found.version, Version::new(1, 10, 0));
        assert_eq!(found.asset.name, "z-bar-windows-x64.zip");
        assert_eq!(found.checksum.expect("checksum").name, "SHA256SUMS");
    }

    #[test]
    fn ignores_assets_hosted_outside_the_repository() {
        let repo = RepoRef::parse(REPO).expect("repo");
        let mut foreign = release("v1.0.0", &["z-bar.zip"]);
        foreign.assets[0].browser_download_url = "https://evil.example/z-bar.zip".to_string();
        assert!(select_release(&[foreign], ModuleId::ZBar, &repo).is_none());
    }

    #[test]
    fn compares_versions_semantically() {
        let latest = Version::new(1, 10, 0);
        assert!(is_newer(&latest, Some("1.9.9")));
        assert!(is_newer(&latest, Some("1.10.0-beta.2")));
        assert!(is_newer(&latest, None));
        assert!(!is_newer(&latest, Some("1.10.0")));
        assert!(!is_newer(&latest, Some("2.0.0")));
    }

    #[test]
    fn reads_checksums_in_both_published_formats() {
        let hash = "AB".repeat(32);
        let list = format!("{}  other.zip\n{hash} *z-bar.zip\n", "0".repeat(64));
        assert_eq!(
            expected_sha256(&list, "z-bar.zip").expect("listed"),
            hash.to_lowercase()
        );
        assert_eq!(
            expected_sha256(&hash, "z-bar.zip").expect("bare"),
            hash.to_lowercase()
        );
        assert!(expected_sha256(&list, "z-file.zip").is_err());
        assert!(expected_sha256("not-a-hash  z-bar.zip", "z-bar.zip").is_err());
    }
}
