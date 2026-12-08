//! A community's category and primary language (follow-up of 4.8; owner
//! decision 2026-12-08), set in `directory.update_workspace`: checked as
//! the contract says (one of the fixed categories; a BCP 47 tag, kept in
//! its canonical case), and only a community's owner changes them. Both
//! show on its Discover card and are Discover's filters
//! ([`super::discover`]).

use kizuna_contract_directory::{self as contract, category};
use kizuna_module_directory::Workspace;
use uuid::Uuid;

use super::{Error, MALFORMED};

/// What `asked` sets: the category as stored (`Some("")` clears it) and
/// the language tag (`Some("")` clears it); `None`: unchanged.
pub(super) fn listing_changes(
    asked: &contract::UpdateWorkspace,
) -> Result<(Option<&'static str>, Option<String>), Error> {
    let category = match asked.category.map(contract::Category::try_from) {
        None => None,
        Some(Ok(c)) => Some(c.as_db().unwrap_or("")),
        Some(Err(_)) => return Err(Error::Invalid(MALFORMED.into())),
    };
    let language = asked
        .language
        .as_deref()
        .map(category::language_tag)
        .transpose()
        .map_err(|why| Error::Invalid(why.into()))?;
    Ok((category, language))
}

/// Refuses a change to `view`'s category or language (what differs from
/// now) unless it is a community and `principal` its owner.
pub(super) fn check_listing(
    view: &Workspace,
    principal: Uuid,
    (category, language): (Option<&str>, Option<&str>),
) -> Result<(), Error> {
    let new_category = category.is_some_and(|c| c != view.category.as_db().unwrap_or(""));
    let new_language = language.is_some_and(|l| l != view.language);
    if !new_category && !new_language {
        return Ok(());
    }
    if view.kind != contract::Kind::Community {
        return Err(Error::Invalid(category::COMMUNITIES_ONLY.into()));
    }
    if view.owner_id != principal {
        return Err(Error::Forbidden(category::LISTING_OWNER_ONLY));
    }
    Ok(())
}

/// A stored category as the audit log shows it (its label; empty: none).
pub(super) fn category_label(stored: Option<&str>) -> &'static str {
    contract::Category::from_db(stored).label()
}
