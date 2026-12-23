//! What the search overlay's From and In pickers offer, and what the filter
//! chips show (docs/04 §9.9 "Search overlay").
//!
//! - **From:** anyone, you, then people: those known here, and those the
//!   server finds for the field's words ([`PickerArgs::found`]).
//! - **In:** any channel, then the channels you are in (every workspace's),
//!   and your conversations. `in:` names a channel by its name alone, so
//!   channels of one name in several workspaces are one option.
//!
//! Only what the search can say is offered: someone without a username, or
//! a group whose name has spaces, has no word for it.

use std::sync::Arc;

use kizuna_client_core::backend::conversation::search_rank;
use kizuna_client_core::backend::{ChannelKind, PersonFound, WorkspaceId};
use kizuna_client_engine::{Engine, Topic};

use super::date_filter::DateRange;
use super::filters::{self, Filter};
use super::switcher::Lead;
use super::words;
use crate::ViewModel;
use crate::channel::{Calendar, Minute};

/// The most a picker shows: typing finds the rest.
pub const PICK_MAX: usize = 50;

/// A picker's option.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PickOption {
    /// The word it puts in the field ("from:@mei"); empty: takes the
    /// filter out ("Anyone").
    pub said: String,
    pub label: String,
    /// "@mei", the workspaces' names (may be empty).
    pub detail: String,
    /// What leads it (`None`: a line of words alone).
    pub lead: Option<Lead>,
    /// The field says it already.
    pub chosen: bool,
}

/// What a picker is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerArgs {
    /// [`Filter::From`] or [`Filter::In`].
    pub filter: Filter,
    /// The search field's words.
    pub text: String,
    /// The picker's own field.
    pub query: String,
    /// The open workspace: its channels come first among equals.
    pub workspace: Option<WorkspaceId>,
    /// Who the server found.
    pub found: Vec<PersonFound>,
    /// Its answer is on its way (the empty line waits for it).
    pub waiting: bool,
}

/// A picker's options, best first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PickerModel {
    pub options: Vec<PickOption>,
    /// Said when nothing matches and nothing is on its way.
    pub empty: Option<&'static str>,
}

impl ViewModel for PickerModel {
    type Args = PickerArgs;

    fn topics(engine: &Engine, args: &PickerArgs) -> Vec<Topic> {
        let mut topics = vec![Topic::People];
        if args.filter == Filter::In {
            topics.extend([Topic::Workspaces, Topic::Dms]);
            let listed = engine.workspaces().list().iter();
            topics.extend(listed.map(|w| Topic::Channels(w.id)));
        }
        topics
    }

    fn build(engine: &Engine, args: &PickerArgs) -> Self {
        let query = args.query.trim().trim_start_matches(['@', '#']);
        let mut ranked = match args.filter {
            Filter::From => people(engine, args, query),
            _ => places(engine, args, query),
        };
        ranked.sort_by_key(|(order, o)| (*order, o.label.to_lowercase()));
        let mut options = Vec::new();
        if query.is_empty() {
            let any = args.filter.unset().unwrap_or_default();
            options.push(PickOption {
                said: String::new(),
                label: any.to_owned(),
                detail: String::new(),
                lead: None,
                chosen: !filters::is_on(&args.text, args.filter),
            });
        }
        options.extend(ranked.into_iter().map(|(_, o)| o).take(PICK_MAX));
        let empty = (options.is_empty() && !args.waiting).then_some(match args.filter {
            Filter::From => words::NO_PERSON,
            _ => words::NO_PLACE,
        });
        Self { options, empty }
    }
}

/// An option and where it ranks (lower first): how well it matches, then
/// what comes first among equals.
type Ranked = ((u8, u8), PickOption);

/// How well `name` (or `also`) matches; everything does with nothing typed.
fn rank(name: &str, also: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        Some(0)
    } else {
        search_rank(name, also, query)
    }
}

/// Whether the search can say `name` after a colon.
fn sayable(name: &str) -> bool {
    !name.is_empty() && !name.contains(|c: char| c.is_whitespace() || c == '"')
}

/// `text` says `word` (whatever its case).
fn says(text: &str, filter: Filter, word: &str) -> bool {
    let bare = |w: &str| w.to_lowercase().replace(":@", ":").replace(":#", ":");
    // `in:mei` is the channel, `in:@mei` the conversation.
    let person = |w: &str| w.to_lowercase().starts_with("in:@");
    filters::said(text, filter)
        .into_iter()
        .any(|w| bare(w) == bare(word) && person(w) == person(word))
}

fn people(engine: &Engine, args: &PickerArgs, query: &str) -> Vec<Ranked> {
    let mut out: Vec<Ranked> = Vec::new();
    let option = |said: String, label: String, detail: String, lead| PickOption {
        chosen: says(&args.text, Filter::From, &said),
        said,
        label,
        detail,
        lead: Some(lead),
    };
    let me = engine.people().me();
    if let Some(me) = me
        && let Some(rank) = [words::ME, &me.name()]
            .into_iter()
            .filter_map(|name| rank(name, &me.username, query))
            .min()
    {
        let lead = Lead::Face {
            person: me.id,
            name: me.name(),
        };
        let mut you = option("from:me".to_owned(), words::ME.to_owned(), me.name(), lead);
        let mine = format!("from:@{}", me.username);
        you.chosen |= sayable(&me.username) && says(&args.text, Filter::From, &mine);
        out.push(((rank, 0), you));
    }
    let found = args.found.iter().map(|f| &f.profile);
    let mut seen = Vec::new();
    for p in engine.people().known().chain(found) {
        if me.is_some_and(|me| me.id == p.id) || seen.contains(&p.id) || !sayable(&p.username) {
            continue;
        }
        let Some(rank) = rank(&p.name(), &p.username, query) else {
            continue;
        };
        seen.push(p.id);
        let lead = Lead::Face {
            person: p.id,
            name: p.name(),
        };
        let at = format!("@{}", p.username);
        out.push(((rank, 1), option(format!("from:{at}"), p.name(), at, lead)));
    }
    out
}

fn places(engine: &Engine, args: &PickerArgs, query: &str) -> Vec<Ranked> {
    let mut out: Vec<Ranked> = Vec::new();
    for w in engine.workspaces().list() {
        let Some(list) = engine.channels().get(w.id) else {
            continue;
        };
        let here = args.workspace == Some(w.id);
        for c in list
            .channels
            .iter()
            .filter(|c| c.joined && sayable(&c.name))
        {
            let Some(rank) = rank(&c.name, &c.topic, query) else {
                continue;
            };
            let said = format!("in:#{}", c.name);
            // The same name elsewhere: the word finds both, so it is one.
            if let Some((order, same)) = out
                .iter_mut()
                .find(|(_, o)| o.said.eq_ignore_ascii_case(&said))
            {
                same.detail = format!("{}, {}", same.detail, w.name);
                order.0 = order.0.min(rank);
                order.1 = order.1.min(u8::from(!here));
                continue;
            }
            let option = PickOption {
                chosen: says(&args.text, Filter::In, &said),
                said,
                label: c.name.clone(),
                detail: w.name.clone(),
                lead: Some(Lead::Channel {
                    forum: c.kind == ChannelKind::Forum,
                    private: c.is_private,
                }),
            };
            out.push(((rank, u8::from(!here)), option));
        }
    }
    for dm in engine.dms().list() {
        let title = crate::dms::title(engine, dm);
        let first = dm.participants.first().copied();
        let person = first.filter(|_| !dm.group);
        let username = person
            .and_then(|p| engine.people().get(p))
            .map(|p| p.username.clone())
            .unwrap_or_default();
        let name = if dm.group { &dm.name } else { &username };
        if !sayable(name) {
            continue;
        }
        let Some(rank) = rank(&title, &username, query) else {
            continue;
        };
        let (said, detail, lead) = match person {
            Some(person) => (
                format!("in:@{username}"),
                format!("@{username}"),
                Lead::Face {
                    person,
                    name: title.clone(),
                },
            ),
            None => (
                format!("in:#{name}"),
                crate::dms::people_count(dm.participants.len().saturating_add(1)),
                Lead::Group {
                    person: first,
                    name: title.clone(),
                },
            ),
        };
        let option = PickOption {
            chosen: says(&args.text, Filter::In, &said),
            said,
            label: title,
            detail,
            lead: Some(lead),
        };
        out.push(((rank, 2), option));
    }
    out
}

/// What a filter chip shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChipState {
    pub filter: Filter,
    pub on: bool,
    /// What a picker is set to ("Mei Chen", "#design", "Today").
    pub value: Option<String>,
}

/// What the chips are drawn for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChipsArgs {
    /// The search field's words.
    pub text: String,
    pub now: Minute,
    pub calendar: Arc<Calendar>,
}

/// The chips, in [`Filter::CHIPS`]' order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChipsModel {
    pub chips: Vec<ChipState>,
}

impl ViewModel for ChipsModel {
    type Args = ChipsArgs;

    fn topics(_: &Engine, _: &ChipsArgs) -> Vec<Topic> {
        vec![Topic::People]
    }

    fn build(engine: &Engine, args: &ChipsArgs) -> Self {
        let chips = Filter::CHIPS
            .into_iter()
            .map(|filter| ChipState {
                filter,
                on: filters::is_on(&args.text, filter),
                value: match filter {
                    Filter::From | Filter::In => named(engine, &args.text, filter),
                    Filter::Date => {
                        let range = DateRange::of(&args.text, args.now, &args.calendar);
                        (range != DateRange::Any).then(|| range.label(args.now, &args.calendar))
                    }
                    _ => None,
                },
            })
            .collect();
        Self { chips }
    }
}

/// Whom, or which channel, `filter`'s words name: a person by their name if
/// they are known here; "2 people" for more than one.
fn named(engine: &Engine, text: &str, filter: Filter) -> Option<String> {
    let values = filters::values(text, filter);
    let [value] = values.as_slice() else {
        return (!values.is_empty()).then(|| words::several(filter, values.len()));
    };
    let bare = value.trim_start_matches(['@', '#']);
    let of_person = filter == Filter::From || value.starts_with('@');
    if !of_person {
        return Some(format!("#{bare}"));
    }
    if filter == Filter::From && bare.eq_ignore_ascii_case("me") {
        return Some(words::ME.to_owned());
    }
    let people = engine.people();
    let known = people
        .known()
        .chain(people.me())
        .find(|p| p.username.eq_ignore_ascii_case(bare));
    Some(known.map_or_else(|| format!("@{bare}"), |p| p.name()))
}
