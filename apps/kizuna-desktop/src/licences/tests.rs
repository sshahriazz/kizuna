use super::LicencesModel;

fn embedded() -> LicencesModel {
    match LicencesModel::embedded() {
        Ok(model) => model,
        Err(err) => panic!("{err}"),
    }
}

#[test]
fn the_embedded_notices_cover_this_binary() {
    let model = embedded();
    let notices = model.notices();
    assert_eq!(notices.binary, "kizuna-desktop");
    for krate in ["gpui-pre", "serde", "arboard"] {
        assert!(
            notices.crates.iter().any(|c| c.name == krate),
            "{krate} missing from licenses.json"
        );
    }
    assert!(
        model
            .summary()
            .starts_with(&format!("{} components · ", model.len()))
    );
    for font in [
        "Plus Jakarta Sans (font)",
        "Figtree (font)",
        "IBM Plex Sans (font)",
    ] {
        let Some(krate) = notices.crates.iter().find(|c| c.name == font) else {
            panic!("{font} missing from licenses.json");
        };
        let texts = notices.texts_of(krate);
        assert!(
            texts
                .first()
                .is_some_and(|t| t.text.contains("SIL Open Font License")),
            "{font}"
        );
    }
    let (heading, body) = model.detail();
    assert!(heading.contains(&notices.crates[0].name));
    assert!(!body.is_empty());
}

#[test]
fn the_selection_stays_inside_the_list() {
    let mut model = embedded();
    assert_eq!(model.selected(), 0);
    model.select(2);
    assert_eq!(model.selected(), 2);
    model.select(usize::MAX);
    assert_eq!(model.selected(), model.len() - 1);
}
