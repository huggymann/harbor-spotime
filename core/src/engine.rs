// SPDX-License-Identifier: GPL-3.0-only
//! Spotify Soloist, the playback engine: download from Spotify's own server, install into the
//! app's data directory, read its version and expiry. Spotify does not allow redistributing
//! the binary, so it is never part of our package: the user fetches it from Spotify through
//! the app (decision 0002).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::CoreError;

const BUILDS: &str = "https://soloist-builds.spotifycdn.com";
/// Builds stop working this many days after their build date (exit code 10).
pub const LIFETIME_DAYS: i64 = 90;

/// Spotify's name for this CPU, if it builds Soloist for it.
pub fn arch() -> Option<&'static str> {
    if cfg!(target_arch = "aarch64") {
        Some("arm64")
    } else if cfg!(target_arch = "arm") {
        Some("arm32")
    } else if cfg!(target_arch = "x86_64") {
        Some("x86_64")
    } else {
        None
    }
}

pub fn download_url() -> Option<String> {
    arch().map(|a| format!("{BUILDS}/soloist_release_{a}.tar.gz"))
}

/// Where things live, below the app's own (Sailjail-whitelisted) directories.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The executable.
    pub binary: PathBuf,
    /// Soloist's data directory: its stored login, API key, ws.port.
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn new(data_dir: &str, cache_dir: &str) -> Paths {
        let data_dir = Path::new(data_dir);
        Paths {
            binary: data_dir.join("engine").join("soloist"),
            data: data_dir.join("soloist"),
            cache: Path::new(cache_dir).join("soloist"),
        }
    }

    pub fn installed(&self) -> bool {
        self.binary.is_file()
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// "2.0.0.40"
    pub version: String,
    /// Days since 1970-01-01 of the build date.
    #[serde(skip)]
    pub build_day: i64,
}

impl Version {
    pub fn expires_in_days(&self, today: i64) -> i64 {
        self.build_day + LIFETIME_DAYS - today
    }
}

/// `soloist 2.0.0.40 build 1797616883 (20261218) (g9ed23c064a) (linux/aarch64)`
pub fn parse_version(text: &str) -> Option<Version> {
    let line = text.lines().find(|l| l.starts_with("soloist "))?;
    let version = line.split_whitespace().nth(1)?.to_owned();
    let date = line
        .split(['(', ')'])
        .find(|p| p.len() == 8 && p.bytes().all(|b| b.is_ascii_digit()))?;
    let year: i64 = date[0..4].parse().ok()?;
    let month: u32 = date[4..6].parse().ok()?;
    let day: u32 = date[6..8].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(Version {
        version,
        build_day: days_from_civil(year, month, day),
    })
}

/// Days since 1970-01-01 (proleptic Gregorian; Howard Hinnant's algorithm).
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn today() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0)
}

/// Runs `soloist --version`.
pub async fn read_version(binary: &Path) -> Result<Version, CoreError> {
    let out = tokio::process::Command::new(binary)
        .arg("--version")
        .output()
        .await
        .map_err(|e| CoreError::new("engineBroken", format!("cannot run the engine: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout);
    parse_version(&text).ok_or_else(|| {
        let err = String::from_utf8_lossy(&out.stderr);
        // e.g. "error while loading shared libraries: libatomic.so.1"
        let hint = err.lines().next().unwrap_or("").trim();
        CoreError::new(
            "engineBroken",
            format!("the engine did not report its version: {hint}"),
        )
    })
}

/// The `soloist` executable out of Spotify's tarball.
pub fn extract_binary(tar_gz: &[u8]) -> Result<Vec<u8>, CoreError> {
    let bad = || CoreError::new("badDownload", "the download is not a Soloist build");
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(tar_gz));
    for entry in archive.entries().map_err(|_| bad())? {
        let mut entry = entry.map_err(|_| bad())?;
        let path = entry.path().map_err(|_| bad())?.into_owned();
        if path.file_name().and_then(|n| n.to_str()) == Some("soloist")
            && entry.header().entry_type().is_file()
        {
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut data).map_err(|_| bad())?;
            if !data.starts_with(b"\x7fELF") {
                return Err(bad());
            }
            return Ok(data);
        }
    }
    Err(bad())
}

/// Downloads the current build and installs it; `progress(received, total)`.
/// What Spotify's CDN says about the current build, without downloading it (HEAD).
#[derive(Debug, Clone, PartialEq)]
pub struct Remote {
    /// ETag (or Last-Modified) of the archive: changes with every new build.
    pub tag: String,
    /// Days since 1970 of Last-Modified, if given.
    pub day: Option<i64>,
}

fn tag_of(headers: &reqwest::header::HeaderMap) -> Option<String> {
    headers
        .get("etag")
        .or_else(|| headers.get("last-modified"))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim_matches('"').to_owned())
}

/// "Fri, 18 Dec 2026 18:29:13 GMT" → days since 1970.
pub fn http_day(date: &str) -> Option<i64> {
    let parts: Vec<&str> = date.split_whitespace().collect();
    let (d, mon, y) = match parts.as_slice() {
        [_, d, mon, y, ..] => (d, mon, y),
        _ => return None,
    };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let m = months.iter().position(|x| x == mon)? as u32 + 1;
    Some(days_from_civil(y.parse().ok()?, m, d.parse().ok()?))
}

pub async fn remote(http: &reqwest::Client) -> Result<Remote, CoreError> {
    let url = download_url()
        .ok_or_else(|| CoreError::new("engineUnsupported", "no engine for this CPU"))?;
    let resp = http
        .head(&url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(CoreError::new(
            "http",
            format!("engine check answered {}", resp.status().as_u16()),
        ));
    }
    let headers = resp.headers();
    Ok(Remote {
        tag: tag_of(headers).unwrap_or_default(),
        day: headers
            .get("last-modified")
            .and_then(|v| v.to_str().ok())
            .and_then(http_day),
    })
}

/// The tag of the installed build (saved next to it).
pub fn installed_tag(paths: &Paths) -> Option<String> {
    std::fs::read_to_string(paths.binary.with_extension("tag"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

pub fn save_tag(paths: &Paths, tag: &str) {
    let _ = std::fs::write(paths.binary.with_extension("tag"), tag);
}

/// Whether the CDN has a build newer than the installed one.
pub fn is_newer(remote: &Remote, installed_tag: Option<&str>, installed_day: i64) -> bool {
    match installed_tag {
        Some(tag) => !remote.tag.is_empty() && remote.tag != tag,
        // Installed before tags were kept: compare dates (a day of slack for time zones).
        None => remote.day.map(|d| d > installed_day + 1).unwrap_or(false),
    }
}

pub async fn install(
    http: &reqwest::Client,
    paths: &Paths,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Version, CoreError> {
    let url = download_url()
        .ok_or_else(|| CoreError::new("engineUnsupported", "no engine for this CPU"))?;
    log::info!("engine: downloading");
    let mut resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(300))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(CoreError::new(
            "http",
            format!("engine download answered {}", resp.status().as_u16()),
        ));
    }
    let total = resp.content_length();
    let tag = tag_of(resp.headers());
    let mut body = Vec::with_capacity(total.unwrap_or(16 << 20) as usize);
    while let Some(chunk) = resp.chunk().await? {
        body.extend_from_slice(&chunk);
        progress(body.len() as u64, total);
    }
    let binary = tokio::task::spawn_blocking(move || extract_binary(&body))
        .await
        .map_err(|_| CoreError::new("internal", "unpacking stopped"))??;

    let dir = paths.binary.parent().expect("binary has a directory");
    let io = |e: std::io::Error| CoreError::new("io", format!("cannot install the engine: {e}"));
    tokio::fs::create_dir_all(dir).await.map_err(io)?;
    let fresh = paths.binary.with_extension("new");
    tokio::fs::write(&fresh, &binary).await.map_err(io)?;
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))
            .await
            .map_err(io)?;
    }
    let version = read_version(&fresh).await;
    match version {
        Ok(v) => {
            tokio::fs::rename(&fresh, &paths.binary).await.map_err(io)?;
            if let Some(t) = &tag {
                save_tag(paths, t);
            }
            log::info!("engine: installed {}", v.version);
            Ok(v)
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&fresh).await;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_check() {
        let day = http_day("Fri, 18 Dec 2026 18:29:13 GMT").unwrap();
        assert_eq!(day, days_from_civil(2026, 12, 18));
        let r = Remote {
            tag: "abc".into(),
            day: Some(day),
        };
        assert!(!is_newer(&r, Some("abc"), day));
        assert!(is_newer(&r, Some("old"), day));
        assert!(!is_newer(&r, None, day));
        assert!(is_newer(&r, None, day - 5));
        assert_eq!(http_day("nonsense"), None);
    }

    #[test]
    fn version_line() {
        let v = parse_version(
            "soloist 2.0.0.40 build 1797616883 (20261218) (g9ed23c064a) (linux/aarch64)\n",
        )
        .unwrap();
        assert_eq!(v.version, "2.0.0.40");
        assert_eq!(v.build_day, days_from_civil(2026, 12, 18));
        // The phone said "client expires in 88 days" on 2026-12-20.
        assert_eq!(v.expires_in_days(days_from_civil(2026, 12, 20)), 88);
        assert!(parse_version("soloist").is_none());
        assert!(parse_version("hello 1 (20261399)").is_none());
    }

    #[test]
    fn civil_days() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(
            days_from_civil(2024, 2, 29) + 1,
            days_from_civil(2024, 3, 1)
        );
    }

    fn tarball(name: &str, data: &[u8]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o555);
        header.set_cksum();
        builder.append_data(&mut header, name, data).unwrap();
        let tar = builder.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &tar).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn unpack() {
        let elf = b"\x7fELFrest";
        assert_eq!(extract_binary(&tarball("soloist", elf)).unwrap(), elf);
        assert_eq!(
            extract_binary(&tarball("CHANGELOG.md", b"x"))
                .unwrap_err()
                .kind,
            "badDownload"
        );
        assert_eq!(
            extract_binary(&tarball("soloist", b"#!/bin/sh"))
                .unwrap_err()
                .kind,
            "badDownload"
        );
        assert_eq!(extract_binary(b"junk").unwrap_err().kind, "badDownload");
    }

    #[test]
    fn urls() {
        if cfg!(target_arch = "x86_64") {
            assert_eq!(
                download_url().unwrap(),
                "https://soloist-builds.spotifycdn.com/soloist_release_x86_64.tar.gz"
            );
        }
        let p = Paths::new("/d", "/c");
        assert_eq!(p.binary, Path::new("/d/engine/soloist"));
        assert_eq!(p.data, Path::new("/d/soloist"));
        assert_eq!(p.cache, Path::new("/c/soloist"));
    }
}
