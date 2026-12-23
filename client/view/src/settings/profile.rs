//! Settings → Profile (the sample's `settings.profile`; catalog `identity.update_profile`,
//! 11.5's pictures): how others see you. Your picture, display name, username (fixed: it is
//! how people mention you and how you sign in), pronouns, title, time zone and your initials'
//! colour; Save keeps the changed fields at once ("Saved" until the next edit).
//!
//! - **Topics:** [`Topic::People`] (your profile), [`Topic::Uploads`] (a new picture on its
//!   way), [`Topic::Connection`] (who you are), [`Topic::Downloads`] (your picture's link).
//! - Each field is checked as the contract checks it, beside the field, before anything goes
//!   ([`check`]); Save sends only the fields changed ([`changes`]).

use kizuna_client_core::backend::media::PictureFor;
use kizuna_client_core::backend::profiles::{
    DISPLAY_NAME_MAX, NAME_EMPTY, NAME_TOO_LONG, PRONOUNS_MAX, PRONOUNS_TOO_LONG, TITLE_MAX,
    TITLE_TOO_LONG,
};
use kizuna_client_core::backend::{AttachmentId, PersonId, ProfilePatch};
use kizuna_client_engine::{Engine, Topic};
use kizuna_client_store::{UploadId, UploadState};

use crate::ViewModel;

/// A new picture on its way.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PictureUpload {
    /// Going: how far, in thousandths.
    Going { permille: u16 },
    /// Given up on: why, in the server's words; Retry begins it again.
    Failed { upload: UploadId, why: String },
    /// Uploaded, but your profile wouldn't take it: why, in the server's words; Try again puts
    /// it to use again (`MediaIntent::UsePictureAgain`).
    NotUsed { why: String },
}

/// Your profile as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ProfileModel {
    /// Who you are (`None` until known).
    pub me: Option<PersonId>,
    /// Your profile has come (until then the page shows its loading rows).
    pub known: bool,
    pub username: String,
    pub display_name: String,
    pub pronouns: String,
    pub title: String,
    /// The IANA name; empty: not set.
    pub timezone: String,
    /// Your uploaded picture, read like a file (else your initials show).
    pub avatar: Option<AttachmentId>,
    /// Its download link is known (or refused): the picture is read from now on, never
    /// waiting for a link.
    pub avatar_ready: bool,
    /// Your initials' colour, `0..`[`PICTURE_COLOURS`](kizuna_client_core::backend::profiles::PICTURE_COLOURS);
    /// `None`: the app's.
    pub picture_colour: Option<u32>,
    pub upload: Option<PictureUpload>,
    /// The picture this device's upload is putting on your profile now, if any.
    pub putting: Option<AttachmentId>,
}

impl ViewModel for ProfileModel {
    type Args = ();

    fn topics(_engine: &Engine, (): &Self::Args) -> Vec<Topic> {
        vec![
            Topic::People,
            Topic::Uploads,
            Topic::Connection,
            Topic::Downloads,
        ]
    }

    fn build(engine: &Engine, (): &Self::Args) -> Self {
        let me = engine.me();
        let upload = engine
            .uploads()
            .picture(PictureFor::Avatar)
            .map(|u| match &u.state {
                UploadState::Failed(why) => PictureUpload::Failed {
                    upload: u.id,
                    why: why.clone(),
                },
                UploadState::Sending { sent, .. } => PictureUpload::Going {
                    permille: permille(*sent, u.size_bytes),
                },
                UploadState::Ready(_) => PictureUpload::Going { permille: 1000 },
                _ => PictureUpload::Going { permille: 0 },
            })
            .or_else(|| {
                engine
                    .uploads()
                    .unused(PictureFor::Avatar)
                    .map(|u| PictureUpload::NotUsed { why: u.why.clone() })
            });
        let putting = engine.uploads().putting(PictureFor::Avatar);
        let Some(p) = me.and_then(|me| engine.people().get(me)) else {
            return Self {
                me,
                upload,
                putting,
                ..Self::default()
            };
        };
        Self {
            me,
            known: true,
            username: p.username.clone(),
            display_name: p.display_name.clone(),
            pronouns: p.pronouns.clone(),
            title: p.title.clone(),
            timezone: p.timezone.clone(),
            avatar: p.avatar,
            avatar_ready: p.avatar.is_some_and(|file| engine.downloads().known(file)),
            picture_colour: p.picture_colour,
            upload,
            putting,
        }
    }
}

/// `sent` of `total` in thousandths.
fn permille(sent: u64, total: u64) -> u16 {
    sent.min(total)
        .saturating_mul(1000)
        .checked_div(total)
        .map_or(0, |p| u16::try_from(p).unwrap_or(1000))
}

/// What the fields hold now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    pub display_name: String,
    pub pronouns: String,
    pub title: String,
    pub timezone: String,
    /// The initials' colour chosen (`None`: the app's).
    pub colour: Option<u32>,
}

/// What is wrong with each field, in the contract's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FieldErrors {
    pub display_name: Option<&'static str>,
    pub pronouns: Option<&'static str>,
    pub title: Option<&'static str>,
}

impl FieldErrors {
    /// Nothing is wrong.
    #[must_use]
    pub const fn none(&self) -> bool {
        self.display_name.is_none() && self.pronouns.is_none() && self.title.is_none()
    }
}

/// `text` trimmed is at most `max` characters, else `too_long`.
fn at_most(text: &str, max: usize, too_long: &'static str) -> Option<&'static str> {
    (text.trim().chars().count() > max).then_some(too_long)
}

/// Each field checked as the contract checks it (a name is needed; each has its length).
#[must_use]
pub fn check(draft: &Draft) -> FieldErrors {
    FieldErrors {
        display_name: if draft.display_name.trim().is_empty() {
            Some(NAME_EMPTY)
        } else {
            at_most(&draft.display_name, DISPLAY_NAME_MAX, NAME_TOO_LONG)
        },
        pronouns: at_most(&draft.pronouns, PRONOUNS_MAX, PRONOUNS_TOO_LONG),
        title: at_most(&draft.title, TITLE_MAX, TITLE_TOO_LONG),
    }
}

/// The change Save sends: the fields that differ from `now`, trimmed. `Ok(None)`: nothing
/// changed. A field that breaks its rule stops it ([`check`]'s words).
///
/// # Errors
/// What is wrong with the fields.
pub fn changes(now: &ProfileModel, draft: &Draft) -> Result<Option<ProfilePatch>, FieldErrors> {
    let errors = check(draft);
    if !errors.none() {
        return Err(errors);
    }
    let changed = |typed: &str, was: &str| {
        let typed = typed.trim();
        (typed != was).then(|| typed.to_owned())
    };
    let name = changed(&draft.display_name, &now.display_name);
    let pronouns = changed(&draft.pronouns, &now.pronouns);
    let title = changed(&draft.title, &now.title);
    let zone = changed(&draft.timezone, &now.timezone);
    let colour = (draft.colour != now.picture_colour).then_some(draft.colour);
    let same = name.is_none() && pronouns.is_none() && title.is_none() && zone.is_none();
    if same && colour.is_none() {
        return Ok(None);
    }
    let mut patch = ProfilePatch::about(name, pronouns, title, zone);
    match colour {
        Some(Some(c)) => patch.0.picture_colour = Some(c),
        Some(None) => patch.0.clear_picture_colour = true,
        None => {}
    }
    Ok(Some(patch))
}

/// The draft of what the profile says now.
#[must_use]
pub fn draft_of(model: &ProfileModel) -> Draft {
    Draft {
        display_name: model.display_name.clone(),
        pronouns: model.pronouns.clone(),
        title: model.title.clone(),
        timezone: model.timezone.clone(),
        colour: model.picture_colour,
    }
}

#[cfg(test)]
mod tests {
    use kizuna_client_core::backend::{Event, Profile, Push};
    use kizuna_client_core::mock::ME_ID;

    use super::*;
    use crate::Memo;
    use crate::tests::{engine, now};

    fn draft(name: &str, pronouns: &str, title: &str, zone: &str) -> Draft {
        Draft {
            display_name: name.into(),
            pronouns: pronouns.into(),
            title: title.into(),
            timezone: zone.into(),
            colour: None,
        }
    }

    #[test]
    fn your_profile_shows_once_it_comes() {
        let (mut engine, script) = engine();
        let mut memo = Memo::<ProfileModel>::new(&engine, ());
        let mut me = Profile::new(ME_ID, "ada", "Ada Okafor");
        me.pronouns = "she/her".into();
        me.timezone = "Africa/Lagos".into();
        script.say(Event::Pushed(Push::ProfileUpdated(me)));
        engine.poll(now());
        memo.refresh(&engine, &());
        let m = memo.model();
        assert!(m.known);
        assert_eq!(
            (
                m.username.as_str(),
                m.display_name.as_str(),
                m.pronouns.as_str()
            ),
            ("ada", "Ada Okafor", "she/her")
        );
        assert_eq!(m.timezone, "Africa/Lagos");
        assert!(m.avatar.is_none() && m.upload.is_none());
        assert_eq!(draft_of(m).timezone, "Africa/Lagos");
    }

    #[test]
    fn fields_are_checked_as_the_contract_checks_them() {
        let blank = check(&draft("  ", "", "", ""));
        assert_eq!(blank.display_name, Some(NAME_EMPTY));
        let long = check(&draft(
            &"a".repeat(DISPLAY_NAME_MAX + 1),
            &"b".repeat(PRONOUNS_MAX + 1),
            &"c".repeat(TITLE_MAX + 1),
            "",
        ));
        assert_eq!(
            (long.display_name, long.pronouns, long.title),
            (
                Some(NAME_TOO_LONG),
                Some(PRONOUNS_TOO_LONG),
                Some(TITLE_TOO_LONG)
            )
        );
        assert!(check(&draft("Ada", "", "", "")).none());
    }

    #[test]
    fn save_sends_only_what_changed() {
        let now = ProfileModel {
            known: true,
            display_name: "Ada Okafor".into(),
            pronouns: "she/her".into(),
            timezone: "Africa/Lagos".into(),
            ..ProfileModel::default()
        };
        assert_eq!(changes(&now, &draft_of(&now)), Ok(None), "nothing changed");
        assert_eq!(
            changes(&now, &draft(" Ada Okafor ", "she/her", "", "Africa/Lagos")),
            Ok(None),
            "spaces around aren't a change"
        );
        let patch = changes(&now, &draft("Ada O.", "she/her", "Engineer", ""))
            .unwrap()
            .unwrap();
        assert_eq!(patch.0.display_name.as_deref(), Some("Ada O."));
        assert_eq!(patch.0.pronouns, None);
        assert_eq!(patch.0.title.as_deref(), Some("Engineer"));
        assert_eq!(patch.0.timezone.as_deref(), Some(""), "cleared");
        assert_eq!(patch.check(), Ok(()));
        assert!(changes(&now, &draft("", "", "", "")).is_err());

        // The initials' colour: chosen, then back to the app's.
        let mut teal = draft_of(&now);
        teal.colour = Some(3);
        let patch = changes(&now, &teal).unwrap().unwrap();
        assert_eq!(
            (patch.0.picture_colour, patch.0.clear_picture_colour),
            (Some(3), false)
        );
        assert_eq!(patch.0.display_name, None);
        let coloured = ProfileModel {
            picture_colour: Some(3),
            ..now.clone()
        };
        let patch = changes(&coloured, &draft_of(&now)).unwrap().unwrap();
        assert_eq!(
            (patch.0.picture_colour, patch.0.clear_picture_colour),
            (None, true)
        );
        assert_eq!(patch.check(), Ok(()));
    }

    #[test]
    fn a_picture_on_its_way_says_how_far() {
        assert_eq!(permille(0, 0), 0);
        assert_eq!(permille(50, 200), 250);
        assert_eq!(permille(500, 200), 1000);
    }
}
