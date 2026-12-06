//! Session places (slice 3.7): the DB-IP Lite city database (CC BY 4.0;
//! owner decision 2026-12-06), behind the identity module's
//! `PlaceFinder` port.
//!
//! - The `.mmdb` file named by `[geoip] database` is read whole into
//!   memory (about 130 MB; the workspace forbids `unsafe`, so no memory
//!   map) and read again when the file changes, checked hourly.
//! - With `[geoip] download = true` the server fetches this month's file
//!   from DB-IP (`download.db-ip.com`, a fixed address; nothing a person
//!   sends decides what is fetched) when it is missing or a month old:
//!   streamed to disk, unpacked, opened to check it, then put in place.
//! - A place is "City, Country" in English; just the country when the
//!   city isn't known.

use std::io::{Read as _, Write as _};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kizuna_kernel::{LongLived, Pace};
use kizuna_module_identity::PlaceFinder;
use maxminddb::{Reader, geoip2};

/// How often the file is looked at (and, downloading, its age).
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
/// A file older than this is fetched again (DB-IP publishes monthly).
const REFRESH_AFTER: Duration = Duration::from_secs(32 * 24 * 60 * 60);
/// Where DB-IP publishes the month's file (`{month}`: `YYYY-MM`).
const DOWNLOAD_URL: &str = "https://download.db-ip.com/free/dbip-city-lite-{month}.mmdb.gz";
/// The most a download may be, packed and unpacked.
const MAX_PACKED: u64 = 200 * 1024 * 1024;
const MAX_UNPACKED: u64 = 600 * 1024 * 1024;

/// `city`'s place, coarse.
#[must_use]
pub fn place_of(city: &geoip2::City<'_>) -> Option<String> {
    let country = city.country.names.english.filter(|c| !c.is_empty())?;
    Some(match city.city.names.english.filter(|c| !c.is_empty()) {
        Some(name) => format!("{name}, {country}"),
        None => country.to_owned(),
    })
}

struct Loaded {
    reader: Arc<Reader<Vec<u8>>>,
    modified: Option<SystemTime>,
}

/// The database, read again when its file changes.
pub struct GeoIp {
    path: PathBuf,
    loaded: RwLock<Option<Loaded>>,
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl GeoIp {
    #[must_use]
    pub fn new(path: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            path,
            loaded: RwLock::new(None),
        })
    }

    fn current(&self) -> Option<Arc<Reader<Vec<u8>>>> {
        self.loaded
            .read()
            .ok()?
            .as_ref()
            .map(|l| Arc::clone(&l.reader))
    }

    fn put(&self, reader: Reader<Vec<u8>>, modified: Option<SystemTime>) {
        if let Ok(mut slot) = self.loaded.write() {
            *slot = Some(Loaded {
                reader: Arc::new(reader),
                modified,
            });
        }
    }

    /// Reads the file if it changed since it was last read. `Ok(true)`:
    /// read now; `Ok(false)`: nothing new (or no file yet).
    ///
    /// # Errors
    /// The file is there but isn't a database.
    pub async fn refresh(self: &Arc<Self>) -> Result<bool, String> {
        let Some(now) = modified(&self.path) else {
            return Ok(false);
        };
        let seen = self
            .loaded
            .read()
            .ok()
            .and_then(|l| l.as_ref().and_then(|l| l.modified));
        if seen == Some(now) {
            return Ok(false);
        }
        // Dropped first: two copies at once would double the memory.
        if let Ok(mut slot) = self.loaded.write() {
            *slot = None;
        }
        let path = self.path.clone();
        let reader = tokio::task::spawn_blocking(move || Reader::open_readfile(path))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.put(reader, Some(now));
        Ok(true)
    }
}

impl PlaceFinder for GeoIp {
    fn place(&self, ip: IpAddr) -> Option<String> {
        let reader = self.current()?;
        let found = reader.lookup(ip).ok()?;
        let city: geoip2::City<'_> = found.decode().ok()??;
        place_of(&city)
    }
}

/// `at`'s month and the one before, as DB-IP names them (`YYYY-MM`).
fn months(at: SystemTime) -> [String; 2] {
    let days = at
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (py, pm) = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    [format!("{year:04}-{month:02}"), format!("{py:04}-{pm:02}")]
}

/// Keeps the database read, and fetched when asked to.
pub struct GeoIpLoop {
    pub geo: Arc<GeoIp>,
    pub download: bool,
    pub http: reqwest::Client,
}

impl GeoIpLoop {
    fn due(&self) -> bool {
        modified(&self.geo.path).is_none_or(|m| {
            SystemTime::now()
                .duration_since(m)
                .is_ok_and(|age| age > REFRESH_AFTER)
        })
    }

    /// This month's file (else last month's: early in a month it may not
    /// be out yet), put in place.
    async fn fetch(&self) -> Result<String, String> {
        let mut last = String::new();
        for month in months(SystemTime::now()) {
            let url = DOWNLOAD_URL.replace("{month}", &month);
            match self.fetch_one(&url).await {
                Ok(()) => return Ok(month),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    async fn fetch_one(&self, url: &str) -> Result<(), String> {
        let path = self.geo.path.clone();
        let packed = path.with_extension("mmdb.gz.part");
        let mut answer = self
            .http
            .get(url)
            .timeout(Duration::from_secs(600))
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        if !answer.status().is_success() {
            return Err(format!("{url}: HTTP {}", answer.status()));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::File::create(&packed).map_err(|e| e.to_string())?;
        let mut written = 0u64;
        while let Some(chunk) = answer.chunk().await.map_err(|e| format!("{url}: {e}"))? {
            written += chunk.len() as u64;
            if written > MAX_PACKED {
                return Err(format!("{url}: larger than expected"));
            }
            file.write_all(&chunk).map_err(|e| e.to_string())?;
        }
        drop(file);
        tokio::task::spawn_blocking(move || unpack(&packed, &path))
            .await
            .map_err(|e| e.to_string())?
    }
}

/// Unpacks `packed` next to `path`, checks it opens, then puts it in place.
fn unpack(packed: &Path, path: &Path) -> Result<(), String> {
    let unpacked = path.with_extension("mmdb.part");
    {
        let gz = std::fs::File::open(packed).map_err(|e| e.to_string())?;
        let mut out = std::fs::File::create(&unpacked).map_err(|e| e.to_string())?;
        let mut limited = flate2::read::GzDecoder::new(gz).take(MAX_UNPACKED + 1);
        let n = std::io::copy(&mut limited, &mut out).map_err(|e| e.to_string())?;
        if n > MAX_UNPACKED {
            return Err("the database unpacks larger than expected".into());
        }
    }
    let _ = std::fs::remove_file(packed);
    // Checked by opening it; then dropped, so the live reader reads it.
    drop(Reader::open_readfile(&unpacked).map_err(|e| format!("not a database: {e}"))?);
    std::fs::rename(&unpacked, path).map_err(|e| e.to_string())
}

impl LongLived for GeoIpLoop {
    async fn step(&mut self) -> Pace {
        if self.download && self.due() {
            match self.fetch().await {
                Ok(month) => tracing::info!(month, "place database downloaded"),
                Err(err) => tracing::warn!(error = %err, "place database not downloaded"),
            }
        }
        match self.geo.refresh().await {
            Ok(true) => tracing::info!(path = %self.geo.path.display(), "place database read"),
            Ok(false) => {}
            Err(err) => tracing::warn!(error = %err, "place database not read; places unknown"),
        }
        Pace::After(CHECK_EVERY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_are_this_one_and_the_one_before() {
        let at = |secs: u64| UNIX_EPOCH + Duration::from_secs(secs);
        assert_eq!(months(at(1_796_119_200)), ["2026-12", "2026-11"]);
        assert_eq!(months(at(1_767_225_600)), ["2026-01", "2025-12"]);
        assert_eq!(months(at(951_782_400)), ["2000-02", "2000-01"]);
    }

    #[test]
    fn a_place_is_the_city_and_country_or_just_the_country() {
        let mut city = geoip2::City::default();
        assert_eq!(place_of(&city), None);
        city.country.names.english = Some("Nigeria");
        assert_eq!(place_of(&city).as_deref(), Some("Nigeria"));
        city.city.names.english = Some("Lagos");
        assert_eq!(place_of(&city).as_deref(), Some("Lagos, Nigeria"));
    }

    #[tokio::test]
    async fn without_a_file_nothing_is_known_and_a_bad_file_is_refused() {
        let dir = std::env::temp_dir().join(format!("kizuna-geoip-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let geo = GeoIp::new(dir.join("db.mmdb"));
        assert_eq!(geo.refresh().await, Ok(false));
        assert_eq!(geo.place("8.8.8.8".parse().unwrap()), None);
        std::fs::write(dir.join("db.mmdb"), b"not a database").unwrap();
        assert!(geo.refresh().await.is_err());
        assert_eq!(geo.place("8.8.8.8".parse().unwrap()), None);
        let packed = dir.join("db.mmdb.gz.part");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(b"still not a database").unwrap();
        std::fs::write(&packed, gz.finish().unwrap()).unwrap();
        assert!(unpack(&packed, &dir.join("db.mmdb")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
