//! The person's layout (slice 3.6; the catalog's `LayoutState`): pane
//! widths, what is collapsed and the personal sidebar sections (5.5),
//! synced to every device they use. Window position and size stay on the
//! device.
//!
//! As with the preferences, the contract's messages are kept whole
//! ([`LayoutState`], [`LayoutPatch`]): their fields and the rule a change
//! follows ([`LayoutState::apply`], the contract's `apply_layout`, the
//! same on the server) are the contract's.

use std::ops::Deref;

use kizuna_contract_identity::preferences as wire;
use kizuna_contract_identity::sections;
pub use kizuna_contract_identity::sections::SidebarSection;

use super::{CategoryId, ChannelId, Id, WorkspaceId};

pub use wire::{BAD_CATEGORY, BAD_WIDTH, PANEL_MAX, PANEL_MIN, SIDEBAR_MAX, SIDEBAR_MIN};

/// The person's layout (the catalog's `LayoutState`) as the server last
/// said it, or as this device just changed it. A field not set is the
/// app's default; `version` is bumped by the server on every change (0:
/// never changed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutState(pub wire::LayoutState);

// No floating-point field (integers, booleans, bytes and strings), so
// equality is reflexive.
impl Eq for LayoutState {}

impl Deref for LayoutState {
    type Target = wire::LayoutState;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl LayoutState {
    /// Applies `patch` by the contract's rules: `Ok(true)` if something
    /// changed (the server bumps the version; this doesn't).
    ///
    /// # Errors
    /// Why the patch breaks a rule (the server's words); nothing changed.
    pub fn apply(&mut self, patch: &LayoutPatch) -> Result<bool, &'static str> {
        wire::apply_layout(&mut self.0, &patch.0)
    }

    /// Changed by the server more recently than `other` (by version).
    #[must_use]
    pub fn newer_than(&self, other: &Self) -> bool {
        self.version > other.version
    }
}

/// A change to the layout (`identity.update_layout`): the fields set in
/// `set` change, categories are collapsed and expanded by id (so two
/// devices don't undo each other), and sections change one step at a time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutPatch(pub wire::UpdateLayout);

// As `LayoutState`: no floating-point field.
impl Eq for LayoutPatch {}

/// The panes' part of the layout, as the app's shell changes it: a field
/// `None` is left as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PanesPatch {
    /// Points, `SIDEBAR_MIN` to `SIDEBAR_MAX`.
    pub sidebar_width: Option<u32>,
    /// Points, `PANEL_MIN` to `PANEL_MAX`.
    pub right_panel_width: Option<u32>,
    pub sidebar_collapsed: Option<bool>,
    pub right_panel_open: Option<bool>,
}

impl LayoutPatch {
    /// A patch setting the panes' fields `panes` gives (the shell's
    /// splitters and toggles), and nothing else.
    #[must_use]
    pub fn panes(panes: PanesPatch) -> Self {
        Self(wire::UpdateLayout {
            set: Some(wire::LayoutState {
                sidebar_width: panes.sidebar_width,
                right_panel_width: panes.right_panel_width,
                sidebar_collapsed: panes.sidebar_collapsed,
                right_panel_open: panes.right_panel_open,
                ..wire::LayoutState::default()
            }),
            ..wire::UpdateLayout::default()
        })
    }

    /// A patch collapsing the categories `collapse` and expanding
    /// `expand` (by id, so two devices don't undo each other), and nothing
    /// else.
    #[must_use]
    pub fn categories(collapse: &[CategoryId], expand: &[CategoryId]) -> Self {
        Self(wire::UpdateLayout {
            collapse_categories: collapse.iter().map(|id| id.to_wire()).collect(),
            expand_categories: expand.iter().map(|id| id.to_wire()).collect(),
            ..wire::UpdateLayout::default()
        })
    }

    /// A patch making the personal section changes `edits`, in order
    /// (slice 5.5), and nothing else.
    #[must_use]
    pub fn sections(edits: &[SectionEdit]) -> Self {
        Self(wire::UpdateLayout {
            sections: edits.iter().map(SectionEdit::to_wire).collect(),
            ..wire::UpdateLayout::default()
        })
    }
}

/// What marks a personal sidebar section's id (slice 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionMark {}

/// A personal sidebar section's id, made by the app (a UUIDv7); a
/// workspace's Starred section's is the workspace's.
pub type SectionId = Id<SectionMark>;

/// One change to the person's sidebar sections (the contract's
/// `SectionChange`, slice 5.5), as the apps make it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionEdit {
    /// A new section `name` (checked by the contract) at the end of
    /// `workspace`'s.
    Add {
        id: SectionId,
        workspace: WorkspaceId,
        name: String,
    },
    Rename {
        id: SectionId,
        name: String,
    },
    /// The section goes; its channels go back to their usual places.
    Remove {
        id: SectionId,
    },
    /// `channel` into `workspace`'s Starred section (`on`), or out of it
    /// into no section.
    Star {
        workspace: WorkspaceId,
        channel: ChannelId,
        on: bool,
    },
    /// `channel` to the end of `section`, or out of every section
    /// (`None`).
    Place {
        workspace: WorkspaceId,
        channel: ChannelId,
        section: Option<SectionId>,
    },
}

impl SectionEdit {
    fn to_wire(&self) -> sections::SectionChange {
        let place = |workspace: &WorkspaceId, channel: &ChannelId, section, starred| {
            sections::Change::Place(sections::PlaceChannel {
                workspace_id: workspace.to_wire(),
                channel_id: channel.to_wire(),
                section_id: section,
                starred,
                // Past the end: last.
                position: u32::MAX,
            })
        };
        let change = match self {
            Self::Add {
                id,
                workspace,
                name,
            } => sections::Change::Add(sections::SidebarSection {
                id: id.to_wire(),
                workspace_id: workspace.to_wire(),
                name: name.clone(),
                starred: false,
                channel_ids: Vec::new(),
            }),
            Self::Rename { id, name } => sections::Change::Rename(sections::RenameSection {
                id: id.to_wire(),
                name: name.clone(),
            }),
            Self::Remove { id } => sections::Change::Remove(id.to_wire()),
            Self::Star {
                workspace,
                channel,
                on,
            } => place(workspace, channel, Vec::new(), *on),
            Self::Place {
                workspace,
                channel,
                section,
            } => place(
                workspace,
                channel,
                section.map(|s| s.to_wire()).unwrap_or_default(),
                false,
            ),
        };
        sections::SectionChange {
            change: Some(change),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_applies_by_the_contract_s_rules() {
        let mut layout = LayoutState::default();
        let mut wider = LayoutPatch::default();
        wider.0.set = Some(wire::LayoutState {
            sidebar_width: Some(SIDEBAR_MIN + 10),
            ..wire::LayoutState::default()
        });
        assert_eq!(layout.apply(&wider), Ok(true));
        assert_eq!(layout.sidebar_width, Some(SIDEBAR_MIN + 10));
        assert_eq!(layout.apply(&wider), Ok(false), "already so");
        let mut too_wide = LayoutPatch::default();
        too_wide.0.set = Some(wire::LayoutState {
            sidebar_width: Some(SIDEBAR_MAX + 1),
            ..wire::LayoutState::default()
        });
        assert_eq!(layout.apply(&too_wide), Err(BAD_WIDTH));
        assert_eq!(layout.sidebar_width, Some(SIDEBAR_MIN + 10), "unchanged");
        let mut newer = layout.clone();
        newer.0.version = 2;
        assert!(newer.newer_than(&layout) && !layout.newer_than(&newer));
    }

    #[test]
    fn a_panes_patch_sets_only_the_panes_given() {
        let mut layout = LayoutState::default();
        let patch = LayoutPatch::panes(PanesPatch {
            sidebar_width: Some(SIDEBAR_MIN + 20),
            right_panel_open: Some(true),
            ..PanesPatch::default()
        });
        assert_eq!(layout.apply(&patch), Ok(true));
        assert_eq!(layout.sidebar_width, Some(SIDEBAR_MIN + 20));
        assert_eq!(layout.right_panel_open, Some(true));
        assert_eq!(layout.right_panel_width, None, "left as it was");
        assert_eq!(layout.sidebar_collapsed, None, "left as it was");
        let wide = LayoutPatch::panes(PanesPatch {
            right_panel_width: Some(PANEL_MAX + 1),
            ..PanesPatch::default()
        });
        assert_eq!(layout.apply(&wide), Err(BAD_WIDTH), "the contract's ranges");
    }

    #[test]
    fn category_and_section_patches_apply_by_the_contract_s_rules() {
        let ws: WorkspaceId = Id::from_u128(1);
        let (general, design): (ChannelId, ChannelId) = (Id::from_u128(2), Id::from_u128(3));
        let talk: CategoryId = Id::from_u128(4);
        let mine: SectionId = Id::from_u128(5);
        let mut layout = LayoutState::default();
        let collapse = LayoutPatch::categories(&[talk], &[]);
        assert_eq!(layout.apply(&collapse), Ok(true));
        assert_eq!(layout.collapsed_category_ids, vec![talk.to_wire()]);
        let expand = LayoutPatch::categories(&[], &[talk]);
        assert_eq!(layout.apply(&expand), Ok(true));
        assert!(layout.collapsed_category_ids.is_empty());
        let edits = [
            SectionEdit::Star {
                workspace: ws,
                channel: general,
                on: true,
            },
            SectionEdit::Add {
                id: mine,
                workspace: ws,
                name: "Projects".into(),
            },
            SectionEdit::Place {
                workspace: ws,
                channel: design,
                section: Some(mine),
            },
        ];
        assert_eq!(layout.apply(&LayoutPatch::sections(&edits)), Ok(true));
        let shown: Vec<(&str, bool, usize)> = layout
            .sections
            .iter()
            .map(|s| (s.name.as_str(), s.starred, s.channel_ids.len()))
            .collect();
        assert_eq!(shown.len(), 2, "Starred, then Projects: {shown:?}");
        assert_eq!(
            layout.sections[0].id,
            ws.to_wire(),
            "Starred's id is the workspace's"
        );
        assert_eq!(layout.sections[1].channel_ids, vec![design.to_wire()]);
        let rename = [SectionEdit::Rename {
            id: mine,
            name: "Work".into(),
        }];
        assert_eq!(layout.apply(&LayoutPatch::sections(&rename)), Ok(true));
        assert_eq!(layout.sections[1].name, "Work");
        let out = [
            SectionEdit::Star {
                workspace: ws,
                channel: general,
                on: false,
            },
            SectionEdit::Remove { id: mine },
        ];
        assert_eq!(layout.apply(&LayoutPatch::sections(&out)), Ok(true));
        assert!(
            layout
                .sections
                .iter()
                .all(|s| s.channel_ids.is_empty() && s.id != mine.to_wire()),
            "unstarred and removed"
        );
    }
}
