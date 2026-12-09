//! The component registry is complete (CLIENT-WORK V1.K, K8): every type in the kit's source
//! that draws is a registered component, and every registered component draws its preview in
//! each identity, theme and density.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div,
};
use kizuna_ui_kit::registry::{COMPONENTS, Entry};
use kizuna_ui_kit::theme::{self, Contrast, Mode, Preferences};
use kizuna_ui_kit::tokens::{Density, Identity, Variant};

/// Types that draw but are not components, each with its reason. Empty: every drawing type in
/// the kit is a component.
const NOT_COMPONENTS: &[(&str, &str)] = &[];

/// The types a source file implements `trait` for (`impl Trait for Name`, `impl<T> Trait for
/// Name<T>`), in its shipped code (a trailing `#[cfg(test)]` module is cut).
fn implementors(source: &str, trait_name: &str) -> Vec<String> {
    let shipped = source.split("\n#[cfg(test)]").next().unwrap_or_default();
    let needle = format!(" {trait_name} for ");
    shipped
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

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `(types that draw, types that are components)` across the kit's `src/`.
fn scan() -> (BTreeSet<String>, BTreeSet<String>) {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let (mut draws, mut components) = (BTreeSet::new(), BTreeSet::new());
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap_or_default();
        for drawing in ["RenderOnce", "Render"] {
            draws.extend(implementors(&source, drawing));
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
}

#[test]
fn every_component_that_draws_is_registered() {
    let (draws, components) = scan();
    assert!(!draws.is_empty(), "the scan found the kit's components");
    for name in &draws {
        let excused = NOT_COMPONENTS.iter().any(|(n, _)| n == name);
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
    for (name, why) in NOT_COMPONENTS {
        assert!(!why.is_empty(), "{name}: say why it isn't a component");
        assert!(draws.contains(*name), "{name}: a stale exception");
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
