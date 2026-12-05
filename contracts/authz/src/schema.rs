//! The SpiceDB schema (`contracts/authz/schema.zed`, written by hand): the
//! permission model of docs/03-DATABASE-DESIGN.md §5.3. Every name in it
//! comes from [`Capability`], [`Rule`] and [`ChannelPermission`]; the tests
//! hold the two together.

use std::collections::BTreeSet;

/// The schema as written to SpiceDB.
pub const SCHEMA: &str = include_str!("../schema.zed");

/// A schema's names, `definition/relation` and `definition/permission`
/// (and each `definition`): what must match for kizuna's checks to work,
/// whatever the formatting or comments (SpiceDB gives the schema back in its
/// own format).
#[must_use]
pub fn shape(schema: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut current = "";
    for line in schema.lines() {
        let mut words = line.split_whitespace();
        let (Some(kind), Some(name)) = (words.next(), words.next()) else {
            continue;
        };
        let name = name.trim_end_matches([':', '{']);
        match kind {
            "definition" => {
                current = name;
                out.insert(name.to_owned());
            }
            "relation" | "permission" => {
                out.insert(format!("{current}/{kind} {name}"));
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{SCHEMA, shape};
    use crate::{Capability, ChannelPermission, Rule};

    fn has(line: &str) -> bool {
        SCHEMA.lines().any(|l| l.trim_start().starts_with(line))
    }

    #[test]
    fn every_name_is_in_the_schema() {
        for c in Capability::ALL {
            assert!(has(&format!("relation {}:", c.relation())), "{c} grants");
            assert!(has(&format!("permission {} =", c.name())), "{c}");
        }
        for r in Rule::ALL {
            assert!(has(&format!("relation {}:", r.name())), "{}", r.name());
        }
        for p in ChannelPermission::ALL {
            assert!(has(&format!("permission {} =", p.name())), "{p}");
        }
    }

    #[test]
    fn the_shape_ignores_formatting_and_comments() {
        let ours = shape(SCHEMA);
        assert!(ours.contains("channel/permission post"));
        assert!(ours.contains("workspace/relation ban_members_grant"));
        let theirs = "use expiration\n\ndefinition channel {\n\t// a comment\n\trelation viewer: user\n\tpermission view = viewer\n}";
        assert_eq!(
            shape(theirs).into_iter().collect::<Vec<_>>(),
            [
                "channel",
                "channel/permission view",
                "channel/relation viewer"
            ]
        );
    }
}
