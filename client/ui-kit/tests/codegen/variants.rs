//! Structure variants (docs/04 §9.0): one small enum per variant, and each identity's choices.
//! Screens match on the choice; they never ask which identity is active.

use serde_json::Value;

use super::text::{doc, float, header, pascal, snake};
use super::{arr, keys, named, num, str_of};

pub fn variants_file(json: &Value) -> String {
    let shared = &json["shared"]["variants"];
    let mut out = header();
    for variant in arr(&shared["variants"]) {
        let name = str_of(&variant["name"]);
        out.push_str(&doc(&format!(
            "`{name}`: a structure variant ({} motion module: `{}`; docs/04 {}).",
            if variant["module"] == "motion" {
                "the"
            } else {
                "its"
            },
            str_of(&variant["module"]),
            str_of(&variant["where"])
        )));
        out.push_str(&format!(
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub enum {} {{\n",
            pascal(name)
        ));
        for choice in keys(&variant["choices"]) {
            out.push_str(&doc(str_of(&variant["choices"][choice.as_str()])));
            out.push_str(&format!("{},\n", pascal(choice)));
        }
        out.push_str("}\n\n");
    }
    out.push_str(&doc("Each identity's choice of every structure variant."));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub struct Variants {\n");
    for variant in arr(&shared["variants"]) {
        let name = str_of(&variant["name"]);
        out.push_str(&format!("pub {}: {},\n", snake(name), pascal(name)));
    }
    out.push_str("}\n\n");
    let step = &shared["step"];
    out.push_str(&doc(
        "The `step` loops (typing dots that step): one lit at a time.",
    ));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq)]\npub struct StepLoop {\n");
    out.push_str(
        "/// The lit dot's opacity.\npub lit: f32,\n/// The others' opacity.\npub rest: f32,\n",
    );
    out.push_str("/// Steps per period.\npub steps: u32,\n}\n\n");
    out.push_str(&format!(
        "/// The step loop, the same in every identity.\npub const STEP: StepLoop = StepLoop {{ lit: {}, rest: {}, steps: {} }};\n",
        float(&step["lit"]),
        float(&step["rest"]),
        num(&step["steps"]) as u32
    ));
    out
}

/// `Variants { … }` for one identity.
pub fn value(json: &Value, id: &str) -> String {
    let own = &json["identities"][id]["variants"]["tokens"];
    let fields: Vec<String> = arr(&json["shared"]["variants"]["variants"])
        .iter()
        .map(|variant| {
            let name = str_of(&variant["name"]);
            let choice = str_of(&named(own, name)["choice"]);
            assert!(
                variant["choices"].get(choice).is_some(),
                "{id}: {name} has no choice {choice}"
            );
            format!("{}: {}::{}", snake(name), pascal(name), pascal(choice))
        })
        .collect();
    format!("Variants {{ {} }}", fields.join(", "))
}
