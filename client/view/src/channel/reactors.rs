//! Who reacted (docs/04 §8.8.5 "Who reacted: the tooltip"): the sentence a reaction chip's
//! tooltip and accessible description say, from `messaging.fetch_reactions`' first page.
//!
//! - Until the answer arrives: "12 people reacted with :party-popper:".
//! - Then up to six names, you last: "Aiko, Mateo and you reacted with :party-popper:", or
//!   "Aiko, Mateo, Kenji, Mei, Sora, Ren and 6 others reacted with :party-popper:". The page
//!   gives ids in id order; anyone the people cache can't name (someone who has left, or not
//!   fetched yet) counts among the others.
//! - The tooltip names the emoji by its shortcode (":party-popper:"), the description by its
//!   CLDR name ("party popper"): the caller hands in either.

use kizuna_client_core::backend::PersonId;
use kizuna_client_store::People;

/// The most people named.
pub const NAMED_MAX: usize = 6;

/// "12 people reacted with :party-popper:" (`count` of them; one: "1 person").
#[must_use]
pub fn counted(count: u32, emoji: &str) -> String {
    let people = if count == 1 { "person" } else { "people" };
    format!("{count} {people} reacted with {emoji}")
}

/// The sentence for `count` people reacting with `emoji`, of whom the first page names
/// `reactors` (in id order); `me`: you, named last as "you".
#[must_use]
pub fn sentence(
    people: &People,
    me: Option<PersonId>,
    reactors: &[PersonId],
    count: u32,
    emoji: &str,
) -> String {
    let you = me.is_some_and(|me| reactors.contains(&me));
    let room = NAMED_MAX - usize::from(you);
    let mut names: Vec<String> = reactors
        .iter()
        .filter(|id| Some(**id) != me)
        .filter(|id| people.get(**id).is_some())
        .take(room)
        .map(|id| people.name(*id))
        .collect();
    if you {
        names.push("you".to_owned());
    }
    let named = u32::try_from(names.len()).unwrap_or(u32::MAX);
    let others = count.saturating_sub(named);
    if names.is_empty() {
        return counted(count, emoji);
    }
    let list = match (names.split_last(), others) {
        (Some((only, [])), 0) => only.clone(),
        (Some((last, rest)), 0) => format!("{} and {last}", rest.join(", ")),
        (_, 1) => format!("{} and 1 other", names.join(", ")),
        (_, n) => format!("{} and {n} others", names.join(", ")),
    };
    let list = capitalised(&list);
    format!("{list} reacted with {emoji}")
}

/// "you …" at the start of a sentence: "You …".
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{Profile, Push};

    use super::*;
    use crate::tests::id;

    fn people(names: &[(&str, &str)]) -> People {
        let mut people = People::default();
        for (who, name) in names {
            people.pushed(&Push::ProfileUpdated(Profile::new(id(who), *who, *name)));
        }
        people
    }

    #[test]
    fn until_the_answer_it_counts() {
        assert_eq!(
            counted(12, ":party-popper:"),
            "12 people reacted with :party-popper:"
        );
        assert_eq!(
            counted(1, "party popper"),
            "1 person reacted with party popper"
        );
    }

    #[test]
    fn it_names_up_to_six_you_last() {
        let all = [
            ("aiko", "Aiko"),
            ("mateo", "Mateo"),
            ("kenji", "Kenji"),
            ("mei", "Mei"),
            ("sora", "Sora"),
            ("ren", "Ren"),
            ("yui", "Yui"),
        ];
        let p = people(&all);
        let me = Some(id("ada"));
        let two = [id("aiko"), id("ada"), id("mateo")];
        assert_eq!(
            sentence(&p, me, &two, 3, ":party-popper:"),
            "Aiko, Mateo and you reacted with :party-popper:"
        );
        let many: Vec<PersonId> = all.iter().map(|(w, _)| id(w)).collect();
        assert_eq!(
            sentence(&p, me, &many, 12, ":party-popper:"),
            "Aiko, Mateo, Kenji, Mei, Sora, Ren and 6 others reacted with :party-popper:"
        );
        assert_eq!(
            sentence(&p, me, &[id("ada")], 1, "party popper"),
            "You reacted with party popper"
        );
        assert_eq!(
            sentence(&p, me, &[id("aiko")], 2, "party popper"),
            "Aiko and 1 other reacted with party popper"
        );
    }

    #[test]
    fn people_it_cant_name_are_others() {
        let p = people(&[("aiko", "Aiko")]);
        let page = [id("aiko"), id("gone")];
        assert_eq!(
            sentence(&p, None, &page, 2, ":eyes:"),
            "Aiko and 1 other reacted with :eyes:"
        );
        assert_eq!(
            sentence(&p, None, &[id("gone")], 1, ":eyes:"),
            "1 person reacted with :eyes:"
        );
    }
}
