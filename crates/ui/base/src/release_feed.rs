#![cfg_attr(
    not(any(windows, target_os = "linux", target_os = "macos")),
    allow(dead_code)
)]

use std::cmp::Ordering;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::Duration;

use futures_util::AsyncReadExt as _;
use gpui_kit::{App, Task};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::release_signature;
use crate::updater::UpdatePaths;

pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(15);
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const DEFAULT_RELEASES_REPO: &str = "hoanglong2311/rusty-teams";

pub fn releases_repo() -> &'static str {
    option_env!("TEAMS_RELEASE_REPO")
        .filter(|repo| !repo.is_empty())
        .unwrap_or(DEFAULT_RELEASES_REPO)
}

fn releases_url() -> String {
    format!(
        "https://api.github.com/repos/{}/releases?per_page=10",
        releases_repo()
    )
}

/// The release asset this platform installs, and the magic bytes it must start with.
#[cfg(test)]
fn asset_suffix_for(os: &str, arch: &str) -> &'static str {
    match (os, arch) {
        ("windows", "aarch64") => "-windows-arm64.exe",
        ("windows", _) => "-windows-amd64.exe",
        ("linux", _) => "-linux-amd64",
        ("macos", "aarch64") => "-macos-arm64.zip",
        ("macos", _) => "-macos-x86_64.zip",
        _ => "-unsupported",
    }
}

#[cfg(all(windows, target_arch = "aarch64"))]
const ASSET_SUFFIX: &str = "-windows-arm64.exe";
#[cfg(all(windows, not(target_arch = "aarch64")))]
const ASSET_SUFFIX: &str = "-windows-amd64.exe";
#[cfg(windows)]
const EXECUTABLE_MAGIC: &[u8] = b"MZ";
#[cfg(target_os = "linux")]
const ASSET_SUFFIX: &str = "-linux-amd64";
#[cfg(target_os = "linux")]
const EXECUTABLE_MAGIC: &[u8] = b"\x7fELF";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const ASSET_SUFFIX: &str = "-macos-arm64.zip";
#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
const ASSET_SUFFIX: &str = "-macos-x86_64.zip";
#[cfg(target_os = "macos")]
const EXECUTABLE_MAGIC: &[u8] = b"PK\x03\x04";
/// Other targets still compile. The suffix matches no release asset,
/// so the feed stays idle.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
const ASSET_SUFFIX: &str = "-unsupported";
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
const EXECUTABLE_MAGIC: &[u8] = b"\0unsupported";
const PARTIAL_SUFFIX: &str = ".partial";
const DOWNLOAD_CHUNK: usize = 64 * 1024;
const SHA256_PREFIX: &str = "sha256:";

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReleaseVersion {
    core: [u64; 3],
    pre_release: Vec<String>,
}

fn parse_version(tag: &str) -> Option<ReleaseVersion> {
    let text = tag.trim().strip_prefix('v')?;
    let (core_text, pre_text) = match text.split_once('-') {
        Some((core_text, pre_text)) => (core_text, Some(pre_text)),
        None => (text, None),
    };
    let mut parts = core_text.split('.').map(|part| part.parse::<u64>().ok());
    let core = [parts.next()??, parts.next()??, parts.next()??];
    if parts.next().is_some() {
        return None;
    }
    let pre_release = pre_text
        .map(|pre_text| pre_text.split('.').map(str::to_owned).collect())
        .unwrap_or_default();
    Some(ReleaseVersion { core, pre_release })
}

fn compare_identifiers(left: &str, right: &str) -> Ordering {
    match (left.parse::<u64>(), right.parse::<u64>()) {
        (Ok(left), Ok(right)) => left.cmp(&right),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => left.cmp(right),
    }
}

impl Ord for ReleaseVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            match (self.pre_release.is_empty(), other.pre_release.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self
                    .pre_release
                    .iter()
                    .zip(&other.pre_release)
                    .map(|(left, right)| compare_identifiers(left, right))
                    .find(|ordering| ordering.is_ne())
                    .unwrap_or_else(|| self.pre_release.len().cmp(&other.pre_release.len())),
            }
        })
    }
}

impl PartialOrd for ReleaseVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Whether release `tag` is newer than `running_tag`.
pub fn is_newer(tag: &str, running_tag: &str) -> bool {
    matches!(
        (parse_version(tag), parse_version(running_tag)),
        (Some(tag), Some(running)) if tag > running
    )
}

/// The GitHub page for one tag. Installs that must not replace themselves open this.
pub fn release_page_url(tag: &str) -> String {
    format!("https://github.com/{}/releases/tag/{tag}", releases_repo())
}

/// A newer tag, even when this platform has no installable asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaggedRelease {
    pub tag: String,
}

/// The newest release newer than `running_tag`, ignoring whether an asset exists.
pub fn newest_release<'a>(running_tag: &str, releases: &'a [Release]) -> Option<&'a Release> {
    let running = parse_version(running_tag)?;
    let follows_pre_releases = !running.pre_release.is_empty();
    releases
        .iter()
        .filter(|release| !release.draft && (follows_pre_releases || !release.prerelease))
        .filter_map(|release| {
            let version = parse_version(&release.tag_name).filter(|version| *version > running)?;
            Some((version, release))
        })
        .max_by(|left, right| left.0.cmp(&right.0))
        .map(|(_, release)| release)
}

/// Pre-releases are offered only to a build that runs a pre-release itself.
pub fn newest_update<'a>(
    running_tag: &str,
    releases: &'a [Release],
) -> Option<(&'a Release, &'a ReleaseAsset)> {
    let running = parse_version(running_tag)?;
    let follows_pre_releases = !running.pre_release.is_empty();
    releases
        .iter()
        .filter(|release| !release.draft && (follows_pre_releases || !release.prerelease))
        .filter_map(|release| {
            let version = parse_version(&release.tag_name).filter(|version| *version > running)?;
            let asset = release
                .assets
                .iter()
                .find(|asset| asset.name.ends_with(ASSET_SUFFIX))?;
            Some((version, release, asset))
        })
        .max_by(|left, right| left.0.cmp(&right.0))
        .map(|(_, release, asset)| (release, asset))
}

pub fn verify_download(asset: &ReleaseAsset, bytes: &[u8]) -> Result<(), String> {
    if asset.size > 0 && bytes.len() as u64 != asset.size {
        return Err(format!("size {} instead of {}", bytes.len(), asset.size));
    }
    if !bytes.starts_with(EXECUTABLE_MAGIC) {
        return Err("not an executable for this platform".to_owned());
    }
    let Some(expected) = asset
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix(SHA256_PREFIX))
    else {
        return Err("release asset has no sha256 digest".to_owned());
    };
    let actual: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("sha256 mismatch".to_owned());
    }
    Ok(())
}

fn partial_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(PARTIAL_SUFFIX);
    path.with_file_name(name)
}

fn already_staged(paths: &UpdatePaths, tag: &str) -> bool {
    already_staged_with_verifier(paths, tag, release_signature::verify_file)
}

fn already_staged_with_verifier(
    paths: &UpdatePaths,
    tag: &str,
    verify: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> bool {
    paths.update_exe.exists()
        && fs::read_to_string(&paths.version_file).is_ok_and(|staged| staged.trim() == tag)
        && verify(&paths.update_exe).is_ok()
}

fn signature_asset(release: &Release, asset: &ReleaseAsset, suffix: &str) -> Option<String> {
    let name = format!("{}{suffix}", asset.name);
    release
        .assets
        .iter()
        .find(|candidate| candidate.name == name)
        .map(|candidate| candidate.browser_download_url.clone())
}

async fn download_verified(
    client: &HttpClient,
    update: &AvailableUpdate,
    progress: Option<&AtomicU64>,
) -> Result<(Vec<u8>, Option<String>), String> {
    if !release_signature::required() {
        return Err("this build has no release verification key; use the release page".to_owned());
    }
    let bytes = get(client, &update.asset.browser_download_url, progress).await?;
    verify_download(&update.asset, &bytes)?;
    let url = update
        .signature_url
        .as_deref()
        .ok_or_else(|| "release has no signature".to_owned())?;
    let signature = String::from_utf8(get(client, url, None).await?)
        .map_err(|_| "release signature is not text".to_owned())?;
    release_signature::verify(&bytes, &signature)?;
    let url = update
        .tag_signature_url
        .as_deref()
        .ok_or_else(|| "release has no version signature".to_owned())?;
    let tag_signature = String::from_utf8(get(client, url, None).await?)
        .map_err(|_| "release version signature is not text".to_owned())?;
    release_signature::verify_tag(&update.tag, &bytes, &tag_signature)?;
    Ok((bytes, Some(signature)))
}

fn stage(
    paths: &UpdatePaths,
    tag: &str,
    bytes: &[u8],
    signature: Option<&str>,
) -> Result<(), String> {
    let directory = paths
        .update_exe
        .parent()
        .ok_or_else(|| "no update directory".to_owned())?;
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let _ = fs::remove_file(&paths.version_file);
    let partial = partial_path(&paths.update_exe);
    fs::write(&partial, bytes).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&partial, fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
    }
    let signature_file = release_signature::signature_path(&paths.update_exe);
    let _ = fs::remove_file(&signature_file);
    fs::rename(&partial, &paths.update_exe).map_err(|error| error.to_string())?;
    if let Some(signature) = signature {
        fs::write(&signature_file, signature).map_err(|error| error.to_string())?;
    }
    fs::write(&paths.version_file, tag).map_err(|error| error.to_string())
}

/// A newer release this platform can install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub tag: String,
    pub asset: ReleaseAsset,
    pub signature_url: Option<String>,
    pub tag_signature_url: Option<String>,
}

type HttpClient = std::sync::Arc<dyn gpui_kit::http_client::HttpClient>;

/// GETs `url`. `progress` counts the body bytes as they arrive.
async fn get(
    client: &HttpClient,
    url: &str,
    progress: Option<&AtomicU64>,
) -> Result<Vec<u8>, String> {
    let mut response = client
        .get(url, ().into(), true)
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("status {}", response.status()));
    }
    let mut body = Vec::new();
    let mut chunk = vec![0; DOWNLOAD_CHUNK];
    loop {
        let read = response
            .body_mut()
            .read(&mut chunk)
            .await
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(body);
        }
        body.extend_from_slice(&chunk[..read]);
        if let Some(progress) = progress {
            progress.store(body.len() as u64, AtomicOrdering::Relaxed);
        }
    }
}

fn is_rate_limited_error(err: &str) -> bool {
    err.contains("403") || err.contains("429")
}

fn tag_from_location(location: &str) -> Option<String> {
    let (_, tag) = location.rsplit_once("/releases/tag/")?;
    let tag = tag.split(['?', '#', '/']).next()?.trim();
    (!tag.is_empty()).then(|| tag.to_owned())
}

fn release_from_sha256sums(repo: &str, tag: &str, sums: &str) -> Release {
    let mut assets = Vec::new();
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        let name = name.trim_start_matches('*');
        if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            assets.push(ReleaseAsset {
                name: name.to_owned(),
                browser_download_url: format!(
                    "https://github.com/{repo}/releases/download/{tag}/{name}"
                ),
                size: 0,
                digest: Some(format!("{SHA256_PREFIX}{hash}")),
            });
        }
    }
    Release {
        tag_name: tag.to_owned(),
        draft: false,
        prerelease: false,
        assets,
    }
}

async fn fetch_latest_fallback(client: &HttpClient) -> Result<Vec<Release>, String> {
    let repo = releases_repo();
    let latest_url = format!("https://github.com/{repo}/releases/latest");
    let response = client
        .get(&latest_url, ().into(), false)
        .await
        .map_err(|error| error.to_string())?;
    let location = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| format!("latest redirect missing location (status {})", response.status()))?;
    let tag = tag_from_location(location)
        .ok_or_else(|| format!("unexpected latest redirect location: {location}"))?;
    let sums_url = format!("https://github.com/{repo}/releases/download/{tag}/SHA256SUMS");
    let sums = match get(client, &sums_url, None).await {
        Ok(bytes) => String::from_utf8(bytes).unwrap_or_default(),
        Err(_) => String::new(),
    };
    Ok(vec![release_from_sha256sums(repo, &tag, &sums)])
}

/// Fetches releases from GitHub API, falling back to non-API web redirect + SHA256SUMS
/// when the shared IP hits GitHub's 60 req/hr unauthenticated rate limit (403/429).
async fn fetch_releases(client: &HttpClient) -> Result<Vec<Release>, String> {
    match get(client, &releases_url(), None).await {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
        Err(api_err) if is_rate_limited_error(&api_err) => fetch_latest_fallback(client)
            .await
            .map_err(|_| api_err),
        Err(api_err) => Err(api_err),
    }
}

/// Looks for a newer tag, without requiring an asset and without downloading.
pub fn find_release(
    running_tag: &'static str,
    cx: &App,
) -> Task<Result<Option<TaggedRelease>, String>> {
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let releases = fetch_releases(&client).await?;
        Ok(
            newest_release(running_tag, &releases).map(|release| TaggedRelease {
                tag: release.tag_name.clone(),
            }),
        )
    })
}

/// Looks for a release newer than `running_tag`, without downloading it.
pub fn find_update(
    running_tag: &'static str,
    cx: &App,
) -> Task<Result<Option<AvailableUpdate>, String>> {
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let releases = fetch_releases(&client).await?;
        Ok(
            newest_update(running_tag, &releases).map(|(release, asset)| AvailableUpdate {
                tag: release.tag_name.clone(),
                asset: asset.clone(),
                signature_url: signature_asset(release, asset, release_signature::SIGNATURE_SUFFIX),
                tag_signature_url: signature_asset(
                    release,
                    asset,
                    release_signature::TAG_SIGNATURE_SUFFIX,
                ),
            }),
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate { latest_tag: Option<String> },
    Available(AvailableUpdate),
}

pub fn check_update_from_releases(
    running_tag: Option<&str>,
    pkg_version: &str,
    releases: &[Release],
) -> UpdateCheckResult {
    let parsed_running = running_tag.and_then(parse_version);
    let include_prereleases = parsed_running
        .as_ref()
        .is_none_or(|running| !running.pre_release.is_empty());

    let latest = releases
        .iter()
        .filter(|release| !release.draft && (include_prereleases || !release.prerelease))
        .filter_map(|release| {
            let version = parse_version(&release.tag_name)?;
            let asset = release
                .assets
                .iter()
                .find(|asset| asset.name.ends_with(ASSET_SUFFIX))?;
            Some((version, release, asset))
        })
        .max_by(|left, right| left.0.cmp(&right.0));

    let Some((latest_version, latest_release, latest_asset)) = latest else {
        return UpdateCheckResult::UpToDate { latest_tag: None };
    };

    let is_available = match parsed_running {
        Some(running) => latest_version > running,
        None => {
            let pkg_tag = format!("v{}", pkg_version.trim());
            match parse_version(&pkg_tag) {
                Some(pkg) => latest_version.core >= pkg.core,
                None => true,
            }
        }
    };

    if is_available {
        UpdateCheckResult::Available(AvailableUpdate {
            tag: latest_release.tag_name.clone(),
            asset: latest_asset.clone(),
            signature_url: signature_asset(
                latest_release,
                latest_asset,
                release_signature::SIGNATURE_SUFFIX,
            ),
            tag_signature_url: signature_asset(
                latest_release,
                latest_asset,
                release_signature::TAG_SIGNATURE_SUFFIX,
            ),
        })
    } else {
        UpdateCheckResult::UpToDate {
            latest_tag: Some(latest_release.tag_name.clone()),
        }
    }
}

pub fn check_app_update(
    running_tag: Option<&'static str>,
    pkg_version: &'static str,
    cx: &App,
) -> Task<Result<UpdateCheckResult, String>> {
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let releases = fetch_releases(&client).await?;
        Ok(check_update_from_releases(
            running_tag,
            pkg_version,
            &releases,
        ))
    })
}

pub fn download_asset_bytes(
    update: AvailableUpdate,
    progress: std::sync::Arc<AtomicU64>,
    cx: &App,
) -> Task<Result<Vec<u8>, String>> {
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let bytes = get(&client, &update.asset.browser_download_url, Some(&progress)).await?;
        verify_download(&update.asset, &bytes)?;
        if release_signature::required() {
            let url = update
                .signature_url
                .as_deref()
                .ok_or_else(|| "release has no signature".to_owned())?;
            let signature = String::from_utf8(get(&client, url, None).await?)
                .map_err(|_| "release signature is not text".to_owned())?;
            release_signature::verify(&bytes, &signature)?;
        }
        Ok(bytes)
    })
}

/// Downloads and verifies `update` into the update folder, counting bytes in `progress`.
pub fn download_update(
    update: AvailableUpdate,
    paths: UpdatePaths,
    progress: std::sync::Arc<AtomicU64>,
    cx: &App,
) -> Task<Result<(), String>> {
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        if already_staged(&paths, &update.tag) {
            progress.store(update.asset.size, AtomicOrdering::Relaxed);
            return Ok(());
        }
        let (bytes, signature) = download_verified(&client, &update, Some(&progress)).await?;
        stage(&paths, &update.tag, &bytes, signature.as_deref())
    })
}

/// Downloads a newer GitHub release into the update folder; the regular update poll installs it.
pub fn fetch_update(
    running_tag: &'static str,
    paths: UpdatePaths,
    cx: &App,
) -> Task<Result<Option<String>, String>> {
    let find = find_update(running_tag, cx);
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let Some(update) = find.await? else {
            return Ok(None);
        };
        if already_staged(&paths, &update.tag) {
            return Ok(None);
        }
        let (bytes, signature) = download_verified(&client, &update, None).await?;
        stage(&paths, &update.tag, &bytes, signature.as_deref())?;
        Ok(Some(update.tag))
    })
}

#[cfg(test)]
mod tests {

    use super::*;

    /// Published asset name drops the leading `v` (`rusty-teams-0.5.0-windows-amd64.exe`).
    fn asset_name(tag: &str) -> String {
        let version = tag.strip_prefix('v').unwrap_or(tag);
        format!("rusty-teams-{version}{ASSET_SUFFIX}")
    }

    fn release(tag: &str, prerelease: bool) -> Release {
        Release {
            tag_name: tag.to_owned(),
            draft: false,
            prerelease,
            assets: vec![ReleaseAsset {
                name: asset_name(tag),
                browser_download_url: format!("https://example.test/{tag}.exe"),
                size: EXECUTABLE_MAGIC.len() as u64,
                digest: None,
            }],
        }
    }

    #[test]
    fn windows_arm_and_amd64_look_for_different_exes() {
        assert_eq!(asset_suffix_for("windows", "aarch64"), "-windows-arm64.exe");
        assert_eq!(asset_suffix_for("windows", "x86_64"), "-windows-amd64.exe");
        assert!(
            !"rusty-teams-0.5.0-windows-amd64.exe"
                .ends_with(asset_suffix_for("windows", "aarch64"))
        );
        assert!(
            "rusty-teams-0.5.0-windows-arm64.exe".ends_with(asset_suffix_for("windows", "aarch64"))
        );
    }

    #[test]
    fn the_installed_suffix_matches_this_target() {
        let os = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "other"
        };
        let arch = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x86_64"
        };
        assert_eq!(ASSET_SUFFIX, asset_suffix_for(os, arch));
    }

    #[test]
    fn versions_order_like_semver() {
        let version = |tag| parse_version(tag).unwrap();
        assert!(version("v0.1.0") > version("v0.1.0-rc.2"));
        assert!(version("v0.1.0-rc.10") > version("v0.1.0-rc.2"));
        assert!(version("v0.2.0") > version("v0.1.9"));
        assert!(version("v1.0.0-rc.1") > version("v0.9.0"));
        assert_eq!(parse_version("0.1.0"), None);
        assert_eq!(parse_version("v0.1"), None);
    }

    #[test]
    fn a_stable_build_takes_the_newest_stable_release_only() {
        let releases = [
            release("v0.3.0-rc.1", true),
            release("v0.2.0", false),
            release("v0.1.0", false),
        ];
        let (found, asset) = newest_update("v0.1.0", &releases).unwrap();
        assert_eq!(found.tag_name, "v0.2.0");
        assert!(asset.name.ends_with(ASSET_SUFFIX));
        assert!(newest_update("v0.2.0", &releases).is_none());
        let (found, _) = newest_update("v0.2.0-rc.1", &releases).unwrap();
        assert_eq!(found.tag_name, "v0.3.0-rc.1");
    }

    #[test]
    fn a_release_without_a_windows_exe_or_a_dev_build_gets_nothing() {
        let mut bare = release("v0.2.0", false);
        bare.assets.clear();
        assert!(newest_update("v0.1.0", &[bare.clone()]).is_none());
        assert_eq!(
            newest_release("v0.1.0", &[bare]).map(|release| release.tag_name.as_str()),
            Some("v0.2.0")
        );
        assert!(newest_update("0356d1d-20261107T101752Z", &[release("v0.2.0", false)]).is_none());
    }

    #[test]
    fn the_release_page_is_the_tag_url() {
        assert_eq!(
            release_page_url("v0.5.0"),
            format!("https://github.com/{}/releases/tag/v0.5.0", releases_repo())
        );
    }

    #[test]
    fn macos_assets_use_architecture_zip_suffix() {
        assert_eq!(asset_suffix_for("macos", "aarch64"), "-macos-arm64.zip");
        assert_eq!(asset_suffix_for("macos", "x86_64"), "-macos-x86_64.zip");
    }

    #[test]
    fn check_update_from_releases_handles_rc_and_untagged_builds() {
        let releases = [
            release("v0.10.1-rc", false),
            release("v0.10.0", false),
        ];
        assert_eq!(
            check_update_from_releases(Some("v0.10.1-rc"), "0.10.1", &releases),
            UpdateCheckResult::UpToDate {
                latest_tag: Some("v0.10.1-rc".to_owned()),
            }
        );

        let newer_rc = [
            release("v0.10.1-rc.2", true),
            release("v0.10.1-rc", false),
        ];
        assert!(matches!(
            check_update_from_releases(Some("v0.10.1-rc"), "0.10.1", &newer_rc),
            UpdateCheckResult::Available(update) if update.tag == "v0.10.1-rc.2"
        ));

        let next_minor = [
            release("v0.10.2-rc", false),
            release("v0.10.1-rc", false),
        ];
        assert!(matches!(
            check_update_from_releases(Some("v0.10.1-rc"), "0.10.1", &next_minor),
            UpdateCheckResult::Available(update) if update.tag == "v0.10.2-rc"
        ));

        assert!(matches!(
            check_update_from_releases(None, "0.10.1", &releases),
            UpdateCheckResult::Available(update) if update.tag == "v0.10.1-rc"
        ));
    }

    #[test]
    fn a_download_must_match_size_header_and_digest() {
        let bytes = EXECUTABLE_MAGIC;
        let digest: String = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut asset = release("v0.2.0", false).assets.remove(0);
        assert!(verify_download(&asset, bytes).is_err());
        asset.digest = Some(format!("{SHA256_PREFIX}{digest}"));
        assert!(verify_download(&asset, bytes).is_ok());
        assert!(verify_download(&asset, b"XY").is_err());
        assert!(verify_download(&asset, &[EXECUTABLE_MAGIC, b"!"].concat()).is_err());
    }

    #[test]
    fn newer_compares_release_versions() {
        assert!(is_newer("v0.5.0", "v0.4.0"));
        assert!(is_newer("v0.5.0", "v0.5.0-rc.1"));
        assert!(!is_newer("v0.4.0", "v0.4.0"));
        assert!(!is_newer("v0.3.9", "v0.4.0"));
        assert!(!is_newer("garbage", "v0.4.0"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_takes_the_plain_binary_not_the_tarball() {
        let mut release = release("v0.5.0", false);
        let binary = release.assets.remove(0);
        let tarball = ReleaseAsset {
            name: "rusty-teams-0.5.0-linux-amd64.tar.gz".to_owned(),
            ..binary.clone()
        };
        release.assets = vec![tarball.clone()];
        assert!(newest_update("v0.4.0", std::slice::from_ref(&release)).is_none());
        release.assets = vec![tarball, binary];
        let (_, asset) = newest_update("v0.4.0", std::slice::from_ref(&release)).unwrap();
        assert_eq!(asset.name, "rusty-teams-0.5.0-linux-amd64");
    }

    #[test]
    fn a_signed_staged_update_is_ready_only_for_its_tag_and_unchanged_bytes() {
        use base64::Engine as _;
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let document = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(document.as_ref()).unwrap();
        let key: [u8; 32] = pair.public_key().as_ref().try_into().unwrap();
        let signature =
            base64::engine::general_purpose::STANDARD.encode(pair.sign(EXECUTABLE_MAGIC).as_ref());
        let directory = tempfile::tempdir().unwrap();
        let paths = UpdatePaths::beside(&directory.path().join("teams"));
        stage(&paths, "v0.2.0", EXECUTABLE_MAGIC, Some(&signature)).unwrap();
        let verify =
            |file: &std::path::Path| release_signature::verify_file_with_keys(file, &[key]);
        assert!(already_staged_with_verifier(&paths, "v0.2.0", verify));
        assert!(!already_staged_with_verifier(&paths, "v0.3.0", verify));
        fs::write(&paths.update_exe, b"tampered").unwrap();
        assert!(!already_staged_with_verifier(&paths, "v0.2.0", verify));
    }

    #[gpui_kit::test]
    async fn a_keyless_build_refuses_to_download(cx: &mut gpui_kit::TestAppContext) {
        assert!(!release_signature::required());
        let update = AvailableUpdate {
            tag: "v0.2.0".to_owned(),
            asset: release("v0.2.0", false).assets.remove(0),
            signature_url: None,
            tag_signature_url: None,
        };
        let client = cx.update(|cx| cx.http_client());
        let error = download_verified(&client, &update, None).await.unwrap_err();
        assert!(error.contains("no release verification key"));
    }

    #[test]
    fn staging_writes_the_exe_before_the_version() {
        let directory = tempfile::tempdir().unwrap();
        let paths = UpdatePaths::beside(&directory.path().join("teams"));
        assert!(!already_staged(&paths, "v0.2.0"));
        stage(&paths, "v0.2.0", EXECUTABLE_MAGIC, None).unwrap();
        assert_eq!(fs::read(&paths.update_exe).unwrap(), EXECUTABLE_MAGIC);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&paths.update_exe)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111);
        }
        assert!(!release_signature::required());
        assert!(already_staged(&paths, "v0.2.0"));
        assert!(!already_staged_with_verifier(&paths, "v0.2.0", |file| {
            release_signature::verify_file_with_keys(file, &[[1; 32]])
        }));
        assert!(!already_staged(&paths, "v0.3.0"));
        assert!(!partial_path(&paths.update_exe).exists());
    }

    #[test]
    fn fallback_parses_latest_redirect_tag_and_sha256sums() {
        assert!(is_rate_limited_error("status 403 Forbidden"));
        assert!(is_rate_limited_error("status 429 Too Many Requests"));
        assert!(!is_rate_limited_error("status 404 Not Found"));
        assert_eq!(
            tag_from_location("https://github.com/hoanglong2311/rusty-teams/releases/tag/v0.11.12"),
            Some("v0.11.12".to_owned())
        );
        assert_eq!(
            tag_from_location("https://github.com/org/repo/releases/tag/v1.2.3?ref=x"),
            Some("v1.2.3".to_owned())
        );
        assert_eq!(tag_from_location("https://github.com/org/repo/releases"), None);

        let sha = "09ebe8d9072f3b9fbb4ce2c484d505309fac0e367239992bfb00ecef788210c5";
        let sums = format!("{sha}  rusty-teams-0.11.12-macos-arm64.zip\nnot-a-hash file.txt\n");
        let parsed = release_from_sha256sums("hoanglong2311/rusty-teams", "v0.11.12", &sums);
        assert_eq!(parsed.tag_name, "v0.11.12");
        assert_eq!(parsed.assets.len(), 1);
        assert_eq!(parsed.assets[0].name, "rusty-teams-0.11.12-macos-arm64.zip");
        assert_eq!(
            parsed.assets[0].digest.as_deref(),
            Some("sha256:09ebe8d9072f3b9fbb4ce2c484d505309fac0e367239992bfb00ecef788210c5")
        );
        assert_eq!(
            parsed.assets[0].browser_download_url,
            "https://github.com/hoanglong2311/rusty-teams/releases/download/v0.11.12/rusty-teams-0.11.12-macos-arm64.zip"
        );
    }
}
