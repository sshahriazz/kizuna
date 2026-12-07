//! A ZIP archive written as it goes (slice 14.1: the data export), with
//! stored (uncompressed) entries: what the export holds is either JSON,
//! small, or files that are mostly compressed already, and storing keeps
//! one pass and no compressor in the server.
//!
//! [`Zip`] only makes the archive's own records; the caller writes them
//! and the entries' bytes, in order, wherever the archive goes:
//!
//! - [`Zip::whole`]: an entry whose bytes are all at hand (its CRC-32 and
//!   size go in its header).
//! - [`Zip::begin`], [`Zip::data`] for each piece, [`Zip::end`]: an entry
//!   streamed (general purpose bit 3: its CRC-32 and size follow it, in a
//!   data descriptor). An entry is at most 4 GiB less a byte.
//! - [`Zip::finish`]: the central directory and its end, with the ZIP64
//!   records once the archive passes 4 GiB or 65,535 entries.
//!
//! Names are UTF-8 (bit 11) and given by the caller as they are kept:
//! relative, `/` between parts. Every entry has the archive's one time
//! (DOS time, UTC) and `-rw-r--r--`.

const LOCAL: u32 = 0x0403_4b50;
const DESCRIPTOR: u32 = 0x0807_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const END64: u32 = 0x0606_4b50;
const LOCATOR64: u32 = 0x0706_4b50;
/// Bit 3 (sizes after the data) and bit 11 (UTF-8 names).
const STREAMED: u16 = 0x0008 | 0x0800;
const UTF8: u16 = 0x0800;
/// Version 2.0 (stored entries, data descriptors), and 4.5 (ZIP64).
const V20: u16 = 20;
const V45: u16 = 45;
/// Made by Unix (3), so the external attributes are a mode.
const MADE_BY_UNIX: u16 = 3 << 8;
/// `-rw-r--r--`, a regular file.
const MODE: u32 = 0o100_644 << 16;
const MAX32: u64 = 0xFFFF_FFFF;

/// An entry too large for this archive (4 GiB or more).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooLarge(pub String);

impl std::fmt::Display for TooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} is too large for the archive", self.0)
    }
}

impl std::error::Error for TooLarge {}

/// One entry, for the central directory.
#[derive(Debug)]
struct Entry {
    name: String,
    flags: u16,
    crc: u32,
    size: u64,
    offset: u64,
}

/// The streamed entry being written.
#[derive(Debug)]
struct Open {
    entry: Entry,
    hasher: crc32fast::Hasher,
}

/// An archive being made. See the module docs.
#[derive(Debug)]
pub struct Zip {
    /// Bytes of the archive so far (the caller's, as they write them).
    offset: u64,
    entries: Vec<Entry>,
    open: Option<Open>,
    dos_time: u16,
    dos_date: u16,
}

/// `unix_secs` as UTC (year, month, day, seconds into the day).
fn civil(unix_secs: i64) -> (i64, i64, i64, i64) {
    let days = unix_secs.div_euclid(86_400);
    let secs = unix_secs.rem_euclid(86_400);
    // Civil from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, secs)
}

/// Unix ms as RFC 3339 UTC to the millisecond (`2026-12-08T12:00:00.000Z`).
#[must_use]
pub fn rfc3339(ms: i64) -> String {
    let (year, month, day, secs) = civil(ms.div_euclid(1000));
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60,
        ms.rem_euclid(1000)
    )
}

/// `unix_secs` (UTC) as a DOS (time, date); 1980 at the earliest.
fn dos(unix_secs: i64) -> (u16, u16) {
    let (year, month, day, secs) = civil(unix_secs);
    if year < 1980 {
        return (0, (1 << 5) | 1);
    }
    let year = year.min(2107);
    let time = ((secs / 3600) << 11) | (((secs % 3600) / 60) << 5) | ((secs % 60) / 2);
    let date = ((year - 1980) << 9) | (month << 5) | day;
    (
        u16::try_from(time).unwrap_or(0),
        u16::try_from(date).unwrap_or(0),
    )
}

fn u16_of(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

fn u32_of(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Zip {
    /// A new archive, its entries all dated `unix_secs`.
    #[must_use]
    pub fn new(unix_secs: i64) -> Self {
        let (dos_time, dos_date) = dos(unix_secs);
        Self {
            offset: 0,
            entries: Vec::new(),
            open: None,
            dos_time,
            dos_date,
        }
    }

    /// The archive's bytes so far.
    #[cfg(test)]
    #[must_use]
    pub fn written(&self) -> u64 {
        self.offset
    }

    fn local(&self, name: &str, flags: u16, crc: u32, size: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(30 + name.len());
        out.extend_from_slice(&LOCAL.to_le_bytes());
        out.extend_from_slice(&V20.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // stored
        out.extend_from_slice(&self.dos_time.to_le_bytes());
        out.extend_from_slice(&self.dos_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&u16_of(name.len()).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // no extra field
        out.extend_from_slice(name.as_bytes());
        out
    }

    /// An entry `name` with all its bytes: header and data, to write.
    ///
    /// # Errors
    /// `data` is 4 GiB or more.
    ///
    /// # Panics
    /// A streamed entry is still open.
    pub fn whole(&mut self, name: &str, data: &[u8]) -> Result<Vec<u8>, TooLarge> {
        assert!(self.open.is_none(), "an entry is still open");
        let size = data.len() as u64;
        if size >= MAX32 {
            return Err(TooLarge(name.to_owned()));
        }
        let crc = crc32fast::hash(data);
        let mut out = self.local(name, UTF8, crc, u32_of(size));
        out.extend_from_slice(data);
        self.entries.push(Entry {
            name: name.to_owned(),
            flags: UTF8,
            crc,
            size,
            offset: self.offset,
        });
        self.offset += out.len() as u64;
        Ok(out)
    }

    /// Begins a streamed entry `name`: its header, to write. Then
    /// [`Zip::data`] for each piece written, and [`Zip::end`].
    ///
    /// # Panics
    /// An entry is already open.
    pub fn begin(&mut self, name: &str) -> Vec<u8> {
        assert!(self.open.is_none(), "an entry is still open");
        let out = self.local(name, STREAMED, 0, 0);
        self.open = Some(Open {
            entry: Entry {
                name: name.to_owned(),
                flags: STREAMED,
                crc: 0,
                size: 0,
                offset: self.offset,
            },
            hasher: crc32fast::Hasher::new(),
        });
        self.offset += out.len() as u64;
        out
    }

    /// The open entry's next bytes (the caller writes them).
    ///
    /// # Errors
    /// The entry reached 4 GiB.
    ///
    /// # Panics
    /// No entry is open.
    pub fn data(&mut self, bytes: &[u8]) -> Result<(), TooLarge> {
        let open = self.open.as_mut().expect("no entry is open");
        open.hasher.update(bytes);
        open.entry.size += bytes.len() as u64;
        self.offset += bytes.len() as u64;
        if open.entry.size >= MAX32 {
            return Err(TooLarge(open.entry.name.clone()));
        }
        Ok(())
    }

    /// Ends the open entry: its data descriptor, to write.
    ///
    /// # Panics
    /// No entry is open.
    pub fn end(&mut self) -> Vec<u8> {
        let Open { mut entry, hasher } = self.open.take().expect("no entry is open");
        entry.crc = hasher.finalize();
        let mut out = Vec::with_capacity(16);
        out.extend_from_slice(&DESCRIPTOR.to_le_bytes());
        out.extend_from_slice(&entry.crc.to_le_bytes());
        out.extend_from_slice(&u32_of(entry.size).to_le_bytes());
        out.extend_from_slice(&u32_of(entry.size).to_le_bytes());
        self.entries.push(entry);
        self.offset += out.len() as u64;
        out
    }

    /// The central directory and the end records: the archive's last
    /// bytes, to write.
    ///
    /// # Panics
    /// An entry is still open.
    #[must_use]
    pub fn finish(self) -> Vec<u8> {
        assert!(self.open.is_none(), "an entry is still open");
        let start = self.offset;
        let mut out = Vec::new();
        for e in &self.entries {
            let far = e.offset >= MAX32;
            let version = if far { V45 } else { V20 };
            out.extend_from_slice(&CENTRAL.to_le_bytes());
            out.extend_from_slice(&(MADE_BY_UNIX | version).to_le_bytes());
            out.extend_from_slice(&version.to_le_bytes());
            out.extend_from_slice(&e.flags.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&self.dos_time.to_le_bytes());
            out.extend_from_slice(&self.dos_date.to_le_bytes());
            out.extend_from_slice(&e.crc.to_le_bytes());
            out.extend_from_slice(&u32_of(e.size).to_le_bytes());
            out.extend_from_slice(&u32_of(e.size).to_le_bytes());
            out.extend_from_slice(&u16_of(e.name.len()).to_le_bytes());
            out.extend_from_slice(&(if far { 12u16 } else { 0 }).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // comment
            out.extend_from_slice(&0u16.to_le_bytes()); // disk
            out.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
            out.extend_from_slice(&MODE.to_le_bytes());
            out.extend_from_slice(&u32_of(if far { MAX32 } else { e.offset }).to_le_bytes());
            out.extend_from_slice(e.name.as_bytes());
            if far {
                // ZIP64 extended information: the offset only.
                out.extend_from_slice(&1u16.to_le_bytes());
                out.extend_from_slice(&8u16.to_le_bytes());
                out.extend_from_slice(&e.offset.to_le_bytes());
            }
        }
        let size = out.len() as u64;
        let count = self.entries.len() as u64;
        if start >= MAX32 || size >= MAX32 || count >= 0xFFFF {
            let end64 = start + size;
            out.extend_from_slice(&END64.to_le_bytes());
            out.extend_from_slice(&44u64.to_le_bytes());
            out.extend_from_slice(&(MADE_BY_UNIX | V45).to_le_bytes());
            out.extend_from_slice(&V45.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&start.to_le_bytes());
            out.extend_from_slice(&LOCATOR64.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&end64.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
        }
        let entries16 = u16::try_from(count).unwrap_or(0xFFFF);
        out.extend_from_slice(&END.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&entries16.to_le_bytes());
        out.extend_from_slice(&entries16.to_le_bytes());
        out.extend_from_slice(&u32_of(size.min(MAX32)).to_le_bytes());
        out.extend_from_slice(&u32_of(start.min(MAX32)).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

#[cfg(test)]
#[path = "zip_tests.rs"]
pub(crate) mod tests;
