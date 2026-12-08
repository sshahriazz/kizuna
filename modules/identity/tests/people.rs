//! People search (slice 4.7) against a real PostgreSQL: the start of a
//! confirmed @username or of the display name, ignoring case; an exact
//! @username first; active people only, never the asker; at most `limit`.

mod common;

use common::TestDb;

fn names(found: &[kizuna_contract_identity::profiles::Profile]) -> Vec<&str> {
    found.iter().map(|p| p.display_name.as_str()).collect()
}

#[tokio::test]
async fn people_are_found_by_username_or_name() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let mut people = Vec::new();
    for (who, name, username) in [
        ("ada", "Ada Lovelace", Some("ada")),
        ("mei", "Mei Chen", Some("mei")),
        ("meg", "Megan Ryan", Some("megastar")),
        ("mo", "mo", None),
        ("gone", "Meiko Gone", Some("meiko")),
    ] {
        let p = db.person(&id, who).await;
        sqlx::query("UPDATE identity.profiles SET display_name = $2 WHERE principal_id = $1")
            .bind(p)
            .bind(name)
            .execute(&db.pool)
            .await
            .unwrap();
        if let Some(u) = username {
            store.confirm_username(p, u).await.unwrap();
        }
        people.push(p);
    }
    let (ada, mei, gone) = (people[0], people[1], people[4]);
    sqlx::query("UPDATE identity.principals SET status = 'suspended' WHERE id = $1")
        .bind(gone)
        .execute(&db.pool)
        .await
        .unwrap();

    // By name, ignoring case; the exact @username first.
    let found = store.search_people("ME", 10, ada).await.unwrap();
    assert_eq!(names(&found), ["Megan Ryan", "Mei Chen"]);
    let found = store.search_people("mei", 10, ada).await.unwrap();
    assert_eq!(names(&found), ["Mei Chen"], "not the suspended one");
    let found = store.search_people("megas", 10, ada).await.unwrap();
    assert_eq!(names(&found), ["Megan Ryan"], "by @username");
    // An unconfirmed username isn't searched, the name is.
    assert_eq!(
        names(&store.search_people("mo", 10, ada).await.unwrap()),
        ["mo"]
    );
    // Never the asker; the limit holds; LIKE's wildcards are plain text.
    assert!(
        store
            .search_people("ada", 10, ada)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(store.search_people("me", 1, ada).await.unwrap().len(), 1);
    assert!(store.search_people("m%", 10, ada).await.unwrap().is_empty());
    assert!(store.search_people("me", 0, ada).await.unwrap().is_empty());
    let found = store.search_people("ada", 10, mei).await.unwrap();
    assert_eq!(
        found[0].principal_id,
        ada.as_bytes().to_vec(),
        "someone else finds her"
    );
    assert_eq!(found[0].username, "ada");
    db.drop().await;
}

/// Among a set (a workspace's members, someone's DM partners), the quick
/// switcher's matching: the name or @username starts with the query, then
/// a word of the name does, then either has it anywhere, then, for three
/// letters or more, has its letters in order; best first.
#[tokio::test]
async fn people_among_a_set_match_inside_and_by_letters_in_order() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let id = db.identity();
    let store = id.store();
    let mut people = Vec::new();
    for (who, name, username) in [
        ("jane", "Jane Smith", Some("jsmith")),
        ("smithers", "Smithers", None),
        ("bo", "Blacksmith Bo", None),
        ("ada", "Ada Lovelace", Some("ada")),
    ] {
        let p = db.person(&id, who).await;
        sqlx::query("UPDATE identity.profiles SET display_name = $2 WHERE principal_id = $1")
            .bind(p)
            .bind(name)
            .execute(&db.pool)
            .await
            .unwrap();
        if let Some(u) = username {
            store.confirm_username(p, u).await.unwrap();
        }
        people.push(p);
    }
    let found = |query: &'static str| {
        let (store, people) = (store.clone(), people.clone());
        async move {
            let found = store.find_among(&people, query, 0, 10).await.unwrap();
            assert_eq!(found.total as usize, found.profiles.len());
            found
                .profiles
                .into_iter()
                .map(|p| p.display_name)
                .collect::<Vec<_>>()
        }
    };
    // The start, then a word, then anywhere.
    assert_eq!(
        found("smi").await,
        ["Smithers", "Jane Smith", "Blacksmith Bo"]
    );
    // Letters in order, for three or more; spaces aside.
    assert_eq!(found("jnsmth").await, ["Jane Smith"]);
    assert_eq!(found("j smth").await, ["Jane Smith"]);
    assert_eq!(found("lvlc").await, ["Ada Lovelace"]);
    assert!(found("hsm").await.is_empty(), "out of order");
    assert!(
        found("jn").await.is_empty(),
        "two letters: no letters in order"
    );
    // A confirmed @username counts as the name does.
    assert_eq!(found("jsm").await, ["Jane Smith"]);
    // No query: everyone, by name.
    assert_eq!(found("").await.len(), 4);
    db.drop().await;
}
