use super::*;

#[test]
fn the_memory_store_keeps_the_port_s_contract() {
    let mut store = MemoryStore::new();
    assert_eq!(conformance::check(&mut store), Ok(()));
    // And again on the same store: the check leaves it empty.
    assert_eq!(conformance::check(&mut store), Ok(()));
}

#[test]
fn a_store_that_breaks_the_contract_is_caught() {
    /// Forgets the order of the keys: what a host with the wrong SQL
    /// would do.
    #[derive(Default)]
    struct Unordered(MemoryStore);

    impl LocalStore for Unordered {
        fn format(&self) -> Result<u32, StoreError> {
            self.0.format()
        }
        fn get(&self, table: Table, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
            self.0.get(table, key)
        }
        fn scan(&self, table: Table, prefix: &[u8]) -> Result<Vec<Entry>, StoreError> {
            let mut entries = self.0.scan(table, prefix)?;
            entries.reverse();
            Ok(entries)
        }
        fn apply(&mut self, batch: &Batch) -> Result<(), StoreError> {
            self.0.apply(batch)
        }
        fn wipe(self: Box<Self>) -> Result<(), StoreError> {
            Ok(())
        }
    }

    let found = conformance::check(&mut Unordered::default()).unwrap_err();
    assert!(found.starts_with("every entry, in key order"), "{found}");
}

#[test]
fn a_clone_is_the_store_after_a_restart() {
    let mut store = MemoryStore::new();
    let mut batch = Batch::new();
    batch
        .put(Table::Outbox, 1_u64.to_be_bytes(), *b"queued")
        .set_format(2);
    store.apply(&batch).unwrap();
    let mut again = store.clone();
    assert_eq!(again.format(), Ok(2));
    assert_eq!(
        again.get(Table::Outbox, &1_u64.to_be_bytes()),
        Ok(Some(b"queued".to_vec()))
    );
    again.delete(Table::Outbox, &1_u64.to_be_bytes()).unwrap();
    assert!(
        store
            .get(Table::Outbox, &1_u64.to_be_bytes())
            .unwrap()
            .is_some(),
        "a copy, not shared"
    );
    let boxed: Box<dyn LocalStore> = Box::new(again);
    boxed.wipe().unwrap();
}

#[test]
fn values_never_show_in_debug_output() {
    let mut batch = Batch::new();
    batch.put(Table::Outbox, *b"key", *b"a private message");
    let mut store = MemoryStore::new();
    store.apply(&batch).unwrap();
    let entries = store.scan(Table::Outbox, b"").unwrap();
    for shown in [
        format!("{batch:?}"),
        format!("{entries:?}"),
        format!("{store:?}"),
    ] {
        assert!(!shown.contains("private"), "{shown}");
        assert!(
            !shown.contains(&format!("{:?}", b"a private message")),
            "{shown}"
        );
    }
    assert!(format!("{batch:?}").contains("<17 bytes>"));
}

#[test]
fn errors_say_what_failed() {
    assert_eq!(
        StoreError::Unavailable("the disk is full".into()).to_string(),
        "the local store is unavailable: the disk is full"
    );
    assert_eq!(
        StoreError::Damaged("page 3".into()).to_string(),
        "the local store is damaged: page 3"
    );
}
