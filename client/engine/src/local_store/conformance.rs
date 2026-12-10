//! What every [`LocalStore`] must do, as one check a host's tests run on
//! a new, empty store of theirs ([`MemoryStore`](super::MemoryStore)'s
//! tests, and the desktop's SQLCipher store on a real file). It returns
//! the first difference as text instead of panicking, so it ships in the
//! engine within its no-panic rule (ADR 038).

use std::fmt::Debug;

use super::{Batch, Entry, LocalStore, StoreError, Table};

const SNAPSHOTS: Table = Table::Snapshots;
const OUTBOX: Table = Table::Outbox;

/// Checks `store`, which must be new and empty, against the port's
/// contract: replacing, tables kept apart, byte order and prefixes,
/// deletes, batches in order, the format, large and empty values. Leaves
/// it empty.
///
/// # Errors
/// The first thing that differs, or failed.
pub fn check(store: &mut dyn LocalStore) -> Result<(), String> {
    starts_empty(store)?;
    puts_replace(store)?;
    tables_are_apart(store)?;
    keys_sort_as_bytes(store)?;
    prefixes_find_groups(store)?;
    deletes(store)?;
    batches_apply_in_order(store)?;
    formats(store)?;
    sizes(store)?;
    Ok(())
}

fn ok<T>(what: &str, result: Result<T, StoreError>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e}"))
}

fn same<T: PartialEq + Debug>(what: &str, got: T, want: T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

fn get(store: &dyn LocalStore, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, String> {
    ok("get", store.get(table, key))
}

fn keys(store: &dyn LocalStore, table: Table, prefix: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let entries = ok("scan", store.scan(table, prefix))?;
    Ok(entries.into_iter().map(|e| e.key).collect())
}

fn empty_all(store: &mut dyn LocalStore) -> Result<(), String> {
    let mut batch = Batch::new();
    for table in Table::ALL {
        batch.clear(table);
    }
    ok("clearing every table", store.apply(&batch))
}

fn starts_empty(store: &mut dyn LocalStore) -> Result<(), String> {
    same("a new store's format", ok("format", store.format())?, 0)?;
    for table in Table::ALL {
        same("a new store's table", keys(store, table, b"")?.len(), 0)?;
    }
    Ok(())
}

fn puts_replace(store: &mut dyn LocalStore) -> Result<(), String> {
    ok("put", store.put(SNAPSHOTS, b"k", b"one"))?;
    same(
        "after a put",
        get(store, SNAPSHOTS, b"k")?,
        Some(b"one".to_vec()),
    )?;
    ok("put again", store.put(SNAPSHOTS, b"k", b"two"))?;
    same(
        "after replacing",
        get(store, SNAPSHOTS, b"k")?,
        Some(b"two".to_vec()),
    )?;
    same("a key never put", get(store, SNAPSHOTS, b"other")?, None)?;
    ok("an empty value", store.put(SNAPSHOTS, b"empty", b""))?;
    same(
        "an empty value is kept, not absent",
        get(store, SNAPSHOTS, b"empty")?,
        Some(Vec::new()),
    )?;
    empty_all(store)
}

fn tables_are_apart(store: &mut dyn LocalStore) -> Result<(), String> {
    ok("put", store.put(SNAPSHOTS, b"same", b"snapshot"))?;
    ok("put", store.put(OUTBOX, b"same", b"outbox"))?;
    same(
        "one key in two tables",
        (
            get(store, SNAPSHOTS, b"same")?,
            get(store, OUTBOX, b"same")?,
        ),
        (Some(b"snapshot".to_vec()), Some(b"outbox".to_vec())),
    )?;
    let mut batch = Batch::new();
    batch.clear(OUTBOX);
    ok("clear", store.apply(&batch))?;
    same(
        "clearing one table",
        (
            get(store, SNAPSHOTS, b"same")?,
            get(store, OUTBOX, b"same")?,
        ),
        (Some(b"snapshot".to_vec()), None),
    )?;
    empty_all(store)
}

fn keys_sort_as_bytes(store: &mut dyn LocalStore) -> Result<(), String> {
    // Written out of order; a shorter key sorts before a longer one it
    // starts, and 0xFF last.
    let written: [&[u8]; 9] = [
        &[2],
        &[1, 0xFF],
        &[1],
        &[0xFF, 0xFF],
        &[0],
        &[1, 0],
        &[0xFF],
        &[1, 0xFF, 0],
        &[2, 0],
    ];
    let mut batch = Batch::new();
    for key in written {
        batch.put(SNAPSHOTS, key, [key, b"!".as_slice()].concat());
    }
    ok("put", store.apply(&batch))?;
    let sorted: [&[u8]; 9] = [
        &[0],
        &[1],
        &[1, 0],
        &[1, 0xFF],
        &[1, 0xFF, 0],
        &[2],
        &[2, 0],
        &[0xFF],
        &[0xFF, 0xFF],
    ];
    let entries = ok("scan", store.scan(SNAPSHOTS, b""))?;
    let want: Vec<Entry> = sorted
        .iter()
        .map(|&k| Entry {
            key: k.to_vec(),
            value: [k, b"!".as_slice()].concat(),
        })
        .collect();
    same("every entry, in key order", entries, want)?;
    // Big-endian numbers keep their order (the outbox's sequence).
    let mut batch = Batch::new();
    for n in [256_u64, 9, 1, 10] {
        batch.put(OUTBOX, n.to_be_bytes(), n.to_string());
    }
    ok("put", store.apply(&batch))?;
    let order: Vec<Vec<u8>> = [1_u64, 9, 10, 256]
        .iter()
        .map(|n| n.to_be_bytes().to_vec())
        .collect();
    same(
        "big-endian numbers in order",
        keys(store, OUTBOX, b"")?,
        order,
    )?;
    empty_all(store)
}

fn prefixes_find_groups(store: &mut dyn LocalStore) -> Result<(), String> {
    let written: [&[u8]; 7] = [
        &[0],
        &[1],
        &[1, 0],
        &[1, 0xFF],
        &[1, 0xFF, 0],
        &[2],
        &[0xFF],
    ];
    let mut batch = Batch::new();
    for key in written {
        batch.put(SNAPSHOTS, key, b"v");
    }
    batch.put(SNAPSHOTS, [0xFF_u8, 0xFF], b"v");
    ok("put", store.apply(&batch))?;
    let cases: [(&[u8], &[&[u8]]); 6] = [
        (&[1], &[&[1], &[1, 0], &[1, 0xFF], &[1, 0xFF, 0]]),
        (&[1, 0xFF], &[&[1, 0xFF], &[1, 0xFF, 0]]),
        (&[0xFF], &[&[0xFF], &[0xFF, 0xFF]]),
        (&[0xFF, 0xFF], &[&[0xFF, 0xFF]]),
        (&[3], &[]),
        (&[1, 0, 0], &[]),
    ];
    for (prefix, want) in cases {
        let want: Vec<Vec<u8>> = want.iter().map(|k| k.to_vec()).collect();
        same(
            &format!("keys starting {prefix:?}"),
            keys(store, SNAPSHOTS, prefix)?,
            want,
        )?;
    }
    empty_all(store)
}

fn deletes(store: &mut dyn LocalStore) -> Result<(), String> {
    ok("put", store.put(SNAPSHOTS, b"a", b"1"))?;
    ok("put", store.put(SNAPSHOTS, b"b", b"2"))?;
    ok("put", store.put(OUTBOX, b"a", b"3"))?;
    ok("delete", store.delete(SNAPSHOTS, b"a"))?;
    ok(
        "deleting what isn't kept",
        store.delete(SNAPSHOTS, b"never"),
    )?;
    same(
        "after a delete",
        (
            get(store, SNAPSHOTS, b"a")?,
            get(store, SNAPSHOTS, b"b")?,
            get(store, OUTBOX, b"a")?,
        ),
        (None, Some(b"2".to_vec()), Some(b"3".to_vec())),
    )?;
    empty_all(store)
}

fn batches_apply_in_order(store: &mut dyn LocalStore) -> Result<(), String> {
    ok("an empty batch", store.apply(&Batch::new()))?;
    same(
        "after an empty batch",
        keys(store, SNAPSHOTS, b"")?.len(),
        0,
    )?;
    ok("put", store.put(SNAPSHOTS, b"old", b"gone"))?;
    let mut batch = Batch::new();
    batch
        .clear(SNAPSHOTS)
        .put(SNAPSHOTS, *b"k", *b"first")
        .delete(SNAPSHOTS, *b"k")
        .put(SNAPSHOTS, *b"j", *b"first")
        .delete(SNAPSHOTS, *b"j")
        .put(SNAPSHOTS, *b"j", *b"second")
        .put(OUTBOX, *b"o", *b"queued")
        .set_format(3);
    ok("a batch", store.apply(&batch))?;
    same(
        "a batch, applied in order",
        (
            keys(store, SNAPSHOTS, b"")?,
            get(store, SNAPSHOTS, b"j")?,
            get(store, OUTBOX, b"o")?,
            ok("format", store.format())?,
        ),
        (
            vec![b"j".to_vec()],
            Some(b"second".to_vec()),
            Some(b"queued".to_vec()),
            3,
        ),
    )?;
    let mut batch = Batch::new();
    batch.set_format(0);
    ok("format back to 0", store.apply(&batch))?;
    empty_all(store)
}

fn formats(store: &mut dyn LocalStore) -> Result<(), String> {
    for version in [7, u32::MAX, 0] {
        let mut batch = Batch::new();
        batch.set_format(version);
        ok("set_format", store.apply(&batch))?;
        same("the format set", ok("format", store.format())?, version)?;
    }
    Ok(())
}

fn sizes(store: &mut dyn LocalStore) -> Result<(), String> {
    // A big snapshot (a channel's last pages) is kept whole.
    let big: Vec<u8> = (0..1_048_576_u32).map(|i| (i % 251) as u8).collect();
    ok("a 1 MiB value", store.put(SNAPSHOTS, b"big", &big))?;
    same(
        "a 1 MiB value, read back",
        get(store, SNAPSHOTS, b"big")? == Some(big),
        true,
    )?;
    empty_all(store)
}
