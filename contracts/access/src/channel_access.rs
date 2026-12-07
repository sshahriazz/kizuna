//! A channel's access editor and mutes (slice 10.2): the payloads of
//! `proto/kizuna/access/v1/channel_access.proto` added to 5.2's (the op
//! table is there) and the rules the apps and the server both check.

pub use super::generated::{
    ChannelAccessEntry, ChannelAccessList, ChannelMute, FetchChannelAccess, MuteFor, MuteMember,
    UnmuteMember,
};

/// `Command.type`: [`FetchChannelAccess`] → [`ChannelAccessList`].
pub const FETCH_CHANNEL_ACCESS: &str = "access.fetch_channel_access";
/// `Command.type`: [`MuteMember`] → [`ChannelMute`].
pub const MUTE_MEMBER: &str = "access.mute_member";
/// `Command.type`: [`UnmuteMember`] → [`ChannelMute`].
pub const UNMUTE_MEMBER: &str = "access.unmute_member";
/// `Event.type`: [`ChannelMute`].
pub const MEMBER_MUTED: &str = "access.member_muted";
/// `Event.type`: [`ChannelMute`] (`until_ms` 0).
pub const MEMBER_UNMUTED: &str = "access.member_unmuted";

/// [`ChannelAccessList`] as the reply's `Any`.
pub const CHANNEL_ACCESS_LIST_TYPE: &str = "type.googleapis.com/kizuna.access.v1.ChannelAccessList";
/// [`ChannelMute`] as the reply's `Any`.
pub const CHANNEL_MUTE_TYPE: &str = "type.googleapis.com/kizuna.access.v1.ChannelMute";

/// The longest reason, in characters.
pub const REASON_MAX: usize = 512;

/// Reading a channel's list without manage or mute there.
pub const NO_SEE_ACCESS: &str = "Only the channel's managers and moderators can see who is in it.";
/// Muting without mute in the channel.
pub const NO_MUTE: &str = "You can't mute people in this channel.";
/// Muting the owner, yourself, or someone at or above you.
pub const MUTE_ABOVE: &str = "You can only mute people below you.";
/// No duration, or one not offered.
pub const BAD_DURATION: &str = "Mute for an hour, a day or a week.";
/// Past [`REASON_MAX`].
pub const REASON_TOO_LONG: &str = "Keep the reason to 512 characters or fewer.";

/// How long [`MuteFor`] lasts, in milliseconds.
///
/// # Errors
/// [`BAD_DURATION`] for unspecified.
pub fn mute_ms(duration: MuteFor) -> Result<i64, &'static str> {
    const HOUR: i64 = 3_600_000;
    match duration {
        MuteFor::Hour => Ok(HOUR),
        MuteFor::Day => Ok(24 * HOUR),
        MuteFor::Week => Ok(7 * 24 * HOUR),
        MuteFor::Unspecified => Err(BAD_DURATION),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mute_is_an_hour_a_day_or_a_week() {
        assert_eq!(mute_ms(MuteFor::Hour), Ok(3_600_000));
        assert_eq!(mute_ms(MuteFor::Week), Ok(604_800_000));
        assert_eq!(mute_ms(MuteFor::Unspecified), Err(BAD_DURATION));
    }
}
