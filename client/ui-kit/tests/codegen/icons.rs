//! The `Icon` enum's list (docs/04 §8.4), through the kit's `icon_set!` macro.

use serde_json::Value;

use super::text::{doc, float, header, pascal, snake, string};
use super::{arr, keys, str_of};

pub fn icons_file(json: &Value) -> String {
    let icons = &json["shared"]["icons"];
    let marks: Vec<&str> = arr(&icons["marks"]).iter().map(str_of).collect();
    let active: Vec<&str> = arr(&icons["active"]["icons"]).iter().map(str_of).collect();
    let mut out = header();
    out.push_str("crate::icon::icon_set! {\n");
    for icon in arr(&icons["mapping"])
        .iter()
        .filter(|i| i["bundled"] == true)
    {
        let name = str_of(&icon["name"]);
        let phosphor = str_of(&icon["phosphor"]);
        out.push_str(&doc(&format!(
            "Phosphor `{phosphor}` ({}).",
            str_of(&icon["fit"])
        )));
        out.push_str(&format!(
            "{} = {}, {}, mark: {}, active: {};\n",
            pascal(name),
            string(name),
            string(phosphor),
            marks.contains(&name),
            active.contains(&name)
        ));
    }
    out.push_str("}\n\n");
    pivots(&mut out, &icons["pivots"]);
    out
}

/// Where the icons that turn turn about (§8.6), as fractions of the icon's box.
fn pivots(out: &mut String, pivots: &Value) {
    out.push_str(&doc(
        "Where an icon that turns turns about (docs/04 §8.6), as fractions of its box (x, y).",
    ));
    out.push_str("#[derive(Debug, Clone, Copy, PartialEq)]\npub struct IconPivots {\n");
    let mut values = Vec::new();
    for name in keys(pivots) {
        let item = &pivots[name.as_str()];
        let pivot = arr(&item["pivot"]);
        assert_eq!(pivot.len(), 2, "pivot {name}: x and y");
        out.push_str(&doc(&format!("`{name}`: {}.", str_of(&item["note"]))));
        out.push_str(&format!("pub {}: [f32; 2],\n", snake(name)));
        values.push(format!(
            "{}: [{}, {}]",
            snake(name),
            float(&pivot[0]),
            float(&pivot[1])
        ));
    }
    out.push_str("}\n\n/// The pivots, the same in every identity.\n");
    out.push_str(&format!(
        "pub const ICON_PIVOTS: IconPivots = IconPivots {{ {} }};\n",
        values.join(", ")
    ));
}
