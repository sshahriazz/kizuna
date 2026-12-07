use super::*;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Each entry's (name, bytes) as the central directory says, read back
/// through its local header (and checked against its CRC-32).
pub(crate) fn read(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let end = archive.len() - 22;
    assert_eq!(u32_at(archive, end), END);
    let count = usize::from(u16_at(archive, end + 10));
    let mut at = u32_at(archive, end + 16) as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        assert_eq!(u32_at(archive, at), CENTRAL);
        let crc = u32_at(archive, at + 16);
        let size = u32_at(archive, at + 24) as usize;
        let name_len = usize::from(u16_at(archive, at + 28));
        let extra_len = usize::from(u16_at(archive, at + 30));
        let local = u32_at(archive, at + 42) as usize;
        let name = String::from_utf8(archive[at + 46..at + 46 + name_len].to_vec()).unwrap();
        assert_eq!(u32_at(archive, local), LOCAL);
        let local_name = usize::from(u16_at(archive, local + 26));
        let local_extra = usize::from(u16_at(archive, local + 28));
        let data_at = local + 30 + local_name + local_extra;
        let data = archive[data_at..data_at + size].to_vec();
        assert_eq!(crc32fast::hash(&data), crc, "{name}");
        if u16_at(archive, local + 6) & 0x0008 != 0 {
            let d = data_at + size;
            assert_eq!(u32_at(archive, d), DESCRIPTOR);
            assert_eq!(u32_at(archive, d + 4), crc);
            assert_eq!(u32_at(archive, d + 8) as usize, size);
        }
        out.push((name, data));
        at += 46 + name_len + extra_len;
    }
    out
}

fn sample() -> Vec<u8> {
    let mut zip = Zip::new(1_765_195_200); // 2025-12-08 12:00 UTC
    let mut archive = Vec::new();
    archive.extend(zip.whole("manifest.json", b"{\"files\":[]}").unwrap());
    archive.extend(zip.begin("files/ünïcode name.txt"));
    for piece in [&b"hello "[..], b"world"] {
        zip.data(piece).unwrap();
        archive.extend_from_slice(piece);
    }
    archive.extend(zip.end());
    archive.extend(zip.whole("empty.json", b"").unwrap());
    archive.extend(zip.begin("files/empty"));
    archive.extend(zip.end());
    assert_eq!(zip.written(), archive.len() as u64);
    archive.extend(zip.finish());
    archive
}

#[test]
fn entries_whole_and_streamed_read_back() {
    let archive = sample();
    let entries = read(&archive);
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "manifest.json",
            "files/ünïcode name.txt",
            "empty.json",
            "files/empty"
        ]
    );
    assert_eq!(entries[1].1, b"hello world");
    assert!(entries[2].1.is_empty() && entries[3].1.is_empty());
}

/// A real unzip agrees, where there is one.
#[test]
fn unzip_tests_it_clean() {
    let Ok(out) = std::process::Command::new("unzip").arg("-v").output() else {
        eprintln!("no unzip here: skipped");
        return;
    };
    if !out.status.success() {
        return;
    }
    let path = std::env::temp_dir().join(format!("kizuna-zip-{}.zip", uuid::Uuid::now_v7()));
    std::fs::write(&path, sample()).unwrap();
    let tested = std::process::Command::new("unzip")
        .arg("-tq")
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(
        tested.status.success(),
        "{}",
        String::from_utf8_lossy(&tested.stdout)
    );
}

#[test]
fn times_read_as_rfc3339() {
    assert_eq!(rfc3339(1_765_195_200_123), "2025-12-08T12:00:00.123Z");
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(rfc3339(951_782_400_000), "2000-02-29T00:00:00.000Z");
}

#[test]
fn the_date_is_the_archives_in_dos_form() {
    // 2025-12-08 12:00:00 UTC.
    let (time, date) = dos(1_765_195_200);
    assert_eq!(time, 12 << 11);
    assert_eq!(date, (45 << 9) | (12 << 5) | 8);
    // Before 1980: the earliest DOS date.
    assert_eq!(dos(0), (0, (1 << 5) | 1));
}

/// Past 4 GiB the central directory carries the offset in a ZIP64 field
/// and the archive ends with the ZIP64 records.
#[test]
fn past_four_gib_it_turns_zip64() {
    let mut zip = Zip::new(1_765_195_200);
    zip.offset = 5_000_000_000;
    let _ = zip.whole("late.json", b"{}").unwrap();
    let tail = zip.finish();
    // The entry's offset field is 0xFFFFFFFF, its extra field the real one.
    assert_eq!(u32_at(&tail, 0), CENTRAL);
    assert_eq!(u32_at(&tail, 42), u32::MAX);
    assert_eq!(u16_at(&tail, 30), 12);
    let name_end = 46 + "late.json".len();
    assert_eq!(u16_at(&tail, name_end), 1);
    let offset = u64::from_le_bytes(tail[name_end + 4..name_end + 12].try_into().unwrap());
    assert_eq!(offset, 5_000_000_000);
    let cd_len = name_end + 12;
    assert_eq!(u32_at(&tail, cd_len), END64);
    assert_eq!(u32_at(&tail, cd_len + 56), LOCATOR64);
    let end = cd_len + 56 + 20;
    assert_eq!(u32_at(&tail, end), END);
    assert_eq!(u32_at(&tail, end + 16), u32::MAX);
    assert_eq!(tail.len(), end + 22);
}

#[test]
fn an_entry_of_four_gib_is_refused() {
    let mut zip = Zip::new(0);
    let _ = zip.begin("big");
    zip.data(b"so far").unwrap();
    // As if 4 GiB less a byte had gone by.
    zip.open.as_mut().unwrap().entry.size = MAX32 - 1;
    assert!(zip.data(b"x").is_err());
}
