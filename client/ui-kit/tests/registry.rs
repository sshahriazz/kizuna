//! The component registry is complete (CLIENT-WORK V1.K, K8): every type in the kit's source
//! that draws is a registered component, and every registered component draws its preview in
//! each identity, theme and density.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div,
};
use kizuna_ui_kit::registry::{COMPONENTS, Entry};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity, Variant};

/// Types that draw but are not components: each with the file it is in (under the kit's `src/`)
/// and why. A type of the same name drawing in another file isn't excused.
const NOT_COMPONENTS: &[(&str, &str, &str)] = &[
    (
        "Part",
        "emoji/picker/parts.rs",
        "the emoji picker's header, grid and footer, each its own view so a part that didn't \
         change isn't drawn again; the Emoji picker's preview draws all three",
    ),
    ("NameLine", "message/name_line.rs", MESSAGE_PART),
    ("MessageMarks", "message/name_line.rs", MESSAGE_PART),
    ("MessageBody", "message/body.rs", MESSAGE_PART),
    ("CodeBlock", "message/code.rs", MESSAGE_PART),
    ("ReplyQuote", "message/parts.rs", MESSAGE_PART),
    ("Tombstone", "message/parts.rs", MESSAGE_PART),
    ("SendNoteLine", "message/parts.rs", MESSAGE_PART),
    ("ThreadLine", "message/parts.rs", MESSAGE_PART),
    ("LinkCard", "message/parts.rs", MESSAGE_PART),
    ("ReactionsBar", "message/reactions.rs", MESSAGE_PART),
    ("SystemLine", "message/system.rs", MESSAGE_PART),
    ("ContextBar", "composer/context_bar.rs", COMPOSER_PART),
    ("UploadTile", "composer/tile.rs", COMPOSER_PART),
    ("ComposerTools", "composer/tools.rs", COMPOSER_PART),
    ("ComposerStatus", "composer/status.rs", COMPOSER_PART),
    ("ReadOnlyStrip", "composer/read_only.rs", COMPOSER_PART),
    (
        "DragPreview",
        "list_item/reorder.rs",
        "the name that follows the pointer while a row is reordered, only ever drawn by GPUI \
         during a drag; the Reorder preview shows it",
    ),
];

/// Why the composer's parts are not components of their own.
const COMPOSER_PART: &str = "a part of the composer (or, for the read-only strip, what stands in its \
     place), only ever drawn there; the Composer's preview draws every part in each state";

/// Why a message row's parts are not components of their own.
const MESSAGE_PART: &str = "a part of a message row, only ever drawn in one; the Message row's preview draws \
     every part in each row kind";

/// The types a source file implements `trait` for (`impl Trait for Name`, `impl<T> Trait for
/// Name<T>`), in its shipped code ([`shipped`]).
fn implementors(source: &str, trait_name: &str) -> Vec<String> {
    let needle = format!(" {trait_name} for ");
    shipped(source)
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("impl"))
        .filter_map(|line| {
            let (_, rest) = line.split_once(&needle)?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .collect()
}

/// `source` without its `#[cfg(test)]` items: a line that starts with the attribute, and the
/// item after it up to its first `;` outside braces (`mod tests;`) or the brace that closes it
/// (a module, a function, an impl). Strings, characters and comments are passed over, so a
/// brace in them doesn't count.
fn shipped(source: &str) -> String {
    const MARK: &str = "#[cfg(test)]";
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    loop {
        let at = rest.match_indices(MARK).map(|(i, _)| i).find(|&i| {
            let line = rest[..i].rfind('\n').map_or(0, |n| n + 1);
            rest[line..i].trim().is_empty()
        });
        let Some(at) = at else { break };
        out.push_str(&rest[..at]);
        let item = &rest[at + MARK.len()..];
        rest = &item[item_end(item)..];
    }
    out.push_str(rest);
    out
}

/// Where the item at the start of `item` ends (see [`shipped`]).
fn item_end(item: &str) -> usize {
    let bytes = item.as_bytes();
    let (mut depth, mut i) = (0usize, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i = item[i..].find('\n').map_or(bytes.len(), |n| i + n);
            }
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            // A character ('{', '\''), not a lifetime ('a).
            b'\'' if bytes.get(i + 2) == Some(&b'\'') => i += 2,
            b'\'' if bytes.get(i + 1) == Some(&b'\\') => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\'' {
                    i += 1;
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            b';' if depth == 0 => return i + 1,
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !is_test_module(&path) {
            out.push(path);
        }
    }
}

/// A test module in its own file (`#[cfg(test)] mod tests;` beside it): its test hosts draw,
/// but they never ship.
fn is_test_module(path: &Path) -> bool {
    path.file_stem().is_some_and(|stem| stem == "tests")
}

/// `(types that draw, each with the files it draws in, relative to the kit's src/; types that
/// are components)` across the kit's `src/`.
fn scan() -> (BTreeMap<String, BTreeSet<String>>, BTreeSet<String>) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let (mut draws, mut components) =
        (BTreeMap::<String, BTreeSet<String>>::new(), BTreeSet::new());
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap_or_default();
        let at = file
            .strip_prefix(&src)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        for drawing in ["RenderOnce", "Render"] {
            for name in implementors(&source, drawing) {
                draws.entry(name).or_default().insert(at.clone());
            }
        }
        components.extend(implementors(&source, "Component"));
    }
    (draws, components)
}

#[test]
fn the_scanner_finds_implementations_in_shipped_code_only() {
    let source = "\
        impl RenderOnce for Button {}\n\
        impl<T: Clone> Render for Picker<T> {}\n\
        impl Component for Button {}\n\
        impl Rendering for Other {}\n\
        #[cfg(test)]\n\
        mod tests { impl RenderOnce for Fixture {} }\n";
    assert_eq!(implementors(source, "RenderOnce"), ["Button"]);
    assert_eq!(implementors(source, "Render"), ["Picker"]);
    assert_eq!(implementors(source, "Component"), ["Button"]);
    // A test module declared at the top skips only itself, and so does each test item between
    // shipped ones, whatever braces its strings, characters and comments hold.
    let source = "\
        //! Says `#[cfg(test)]` in its docs.\n\
        #[cfg(test)]\n\
        mod tests;\n\
        impl RenderOnce for Button {}\n\
        impl Foo {\n\
            #[cfg(test)]\n\
            fn probe(&self) -> &'static str { let _ = '}'; \"}\" } // }\n\
        }\n\
        #[cfg(test)] impl Render for Fixture {}\n\
        impl Render for Picker {}\n\
        #[cfg(test)]\n\
        mod more { impl RenderOnce for Fixture { fn f<'a>(_: &'a str) {} } }\n\
        impl Component for Button {}\n";
    assert_eq!(implementors(source, "RenderOnce"), ["Button"]);
    assert_eq!(implementors(source, "Render"), ["Picker"]);
    assert_eq!(implementors(source, "Component"), ["Button"]);
}

#[test]
fn the_test_modules_the_scan_skips_never_ship() {
    let mut all = Vec::new();
    collect_all(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
    let skipped: Vec<_> = all.iter().filter(|p| is_test_module(p)).collect();
    assert!(
        !skipped.is_empty(),
        "the kit has test modules in their own files"
    );
    for path in skipped {
        // Declared by `mod.rs` beside it, or by `<dir>.rs` beside its directory.
        let dir = path.parent().expect("in a directory");
        let parent = [dir.join("mod.rs"), dir.with_extension("rs")]
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| panic!("{}: no parent module", path.display()));
        let source = std::fs::read_to_string(&parent).unwrap_or_default();
        assert!(
            source.contains("#[cfg(test)]\nmod tests;"),
            "{} declares `mod tests;` without #[cfg(test)]",
            parent.display()
        );
    }
}

fn collect_all(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_all(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn every_component_that_draws_is_registered() {
    let (draws, components) = scan();
    assert!(!draws.is_empty(), "the scan found the kit's components");
    for (name, files) in &draws {
        let excused = NOT_COMPONENTS
            .iter()
            .any(|(n, file, _)| n == name && files.iter().all(|f| f == file));
        assert!(
            excused || components.contains(name),
            "{name} draws but is not a component: implement registry::Component for it and add \
             `Entry::of::<{name}>()` to registry::COMPONENTS"
        );
    }
    let registered: BTreeSet<String> = COMPONENTS
        .iter()
        .map(|entry| entry.type_name().to_owned())
        .collect();
    for name in &components {
        assert!(
            registered.contains(name),
            "{name} implements Component but has no entry: add `Entry::of::<{name}>()` to \
             registry::COMPONENTS"
        );
    }
    assert_eq!(
        registered.len(),
        COMPONENTS.len(),
        "each component is registered once"
    );
    for (name, file, why) in NOT_COMPONENTS {
        assert!(!why.is_empty(), "{name}: say why it isn't a component");
        assert!(
            draws.get(*name).is_some_and(|files| files.contains(*file)),
            "{name} in {file}: a stale exception"
        );
    }
}

/// Draws one entry's preview, recording each render.
struct Preview {
    entry: &'static Entry,
    renders: Rc<Cell<usize>>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        div().size_full().child(self.entry.preview(window, cx))
    }
}

#[gpui::test]
fn every_preview_draws_in_every_identity_theme_and_density(cx: &mut TestAppContext) {
    cx.update(|cx| kizuna_ui_kit::init(Preferences::default(), cx));
    for entry in COMPONENTS {
        let renders = Rc::new(Cell::new(0));
        let counted = renders.clone();
        let (_, vcx) = cx.add_window_view(move |_, _| Preview {
            entry,
            renders: counted,
        });
        vcx.run_until_parked();
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                for density in Density::ALL {
                    let before = renders.get();
                    let preferences = Preferences {
                        identity: Some(identity),
                        mode: if variant.is_dark() {
                            Mode::Dark
                        } else {
                            Mode::Light
                        },
                        contrast: if variant.is_high_contrast() {
                            Contrast::High
                        } else {
                            Contrast::Standard
                        },
                        density,
                    };
                    vcx.update(|_, cx| theme::set_preferences(preferences, cx));
                    vcx.run_until_parked();
                    let shown = vcx.update(|_, cx| {
                        use kizuna_ui_kit::ActiveTheme as _;
                        (cx.theme().variant(), cx.theme().density())
                    });
                    assert_eq!(shown, (variant, density));
                    assert!(
                        renders.get() > before || (identity, variant, density) == first(),
                        "{}: drawn in {identity:?} {variant:?} {density:?}",
                        entry.name
                    );
                }
            }
        }
    }
}

/// The combination the window opened in already (nothing changes, so nothing redraws).
fn first() -> (Identity, Variant, Density) {
    (Identity::Matsuri, Variant::Light, Density::Comfortable)
}
