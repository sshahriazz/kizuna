//! The `Icon` enum's list (docs/04 §8.4), through the kit's `icon_set!` macro.

use serde_json::Value;

use super::text::{doc, header, pascal, string};
use super::{arr, str_of};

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
    out.push_str("}\n");
    out
}
