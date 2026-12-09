//! Roles (rule 6 in the crate docs): what something is, never how it
//! looks. The kit maps each to the identity's colours and icons; a model
//! names no colour, size, icon or duration.

/// What a banner, badge, notice or divider says about a state.
///
/// The kit's `Tone` (`client/ui-kit/src/theme/tone.rs`), one to one, so the
/// binding maps it with a plain `match`; this crate can't name the kit's
/// (the kit is GPUI). A tone added there is added here in the same change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Nothing to note.
    #[default]
    Neutral,
    /// Ours, chosen, new.
    Accent,
    /// Working, done, allowed.
    Success,
    /// Needs attention soon.
    Warning,
    /// Broken, stopped, denied.
    Danger,
    /// Worth knowing.
    Info,
}

impl Tone {
    /// Every tone, in the kit's order.
    pub const ALL: [Self; 6] = [
        Self::Neutral,
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Info,
    ];
}

/// What an icon stands for. The kit picks the icon (and its weight, size
/// and colour) for each; an identity may draw them differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    /// A text channel everyone in the workspace can see.
    TextChannel,
    /// A text channel with an access list (private).
    PrivateChannel,
    /// An announcement channel (only some may post).
    AnnouncementChannel,
    /// A forum channel (posts with their own threads).
    ForumChannel,
}
