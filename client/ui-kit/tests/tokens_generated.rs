//! The generated tokens (`src/tokens/generated/`) must be exactly what the generator makes of
//! `docs/design/design-tokens.json`: change the design (and its JSON) first, then regenerate.
//!
//! ```sh
//! KIZUNA_UPDATE_TOKENS=1 cargo nextest run -p kizuna-ui-kit -E 'test(tokens)'
//! ```
//!
//! rewrites the files; without the variable the test fails on any drift and names the file.

mod codegen;

use std::path::{Path, PathBuf};

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn generated_tokens_match_the_design() {
    let root = workspace();
    let source = std::fs::read_to_string(root.join("docs/design/design-tokens.json"))
        .expect("docs/design/design-tokens.json");
    let json: serde_json::Value = serde_json::from_str(&source).expect("the token JSON parses");
    assert_eq!(json["version"], 2, "the generator reads tokens v2");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tokens/generated");
    let update = std::env::var_os("KIZUNA_UPDATE_TOKENS").is_some();
    let mut stale = Vec::new();
    let files = codegen::generate(&json);
    for (name, code) in &files {
        let code = codegen::rustfmt(code, &root);
        let path = dir.join(name);
        if update {
            std::fs::create_dir_all(&dir).expect("creating src/tokens/generated");
            std::fs::write(&path, &code).expect("writing a generated file");
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(code.as_str()) {
            stale.push(name.clone());
        }
    }
    let expected: Vec<&String> = files.iter().map(|(name, _)| name).collect();
    let extra: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|name| !expected.contains(&name))
                .collect()
        })
        .unwrap_or_default();
    assert!(
        extra.is_empty(),
        "files the generator no longer writes: {extra:?}"
    );
    assert!(
        stale.is_empty(),
        "src/tokens/generated/{stale:?} differ from docs/design/design-tokens.json; \
         regenerate with KIZUNA_UPDATE_TOKENS=1 (see this file's header)"
    );
}
