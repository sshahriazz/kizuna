//! What a scenario runs in ([`World`]): the person it acts as, on one
//! connection, and the means to stand in for everyone else. On the mock
//! those are its test hooks; on a real server, other people signed in on
//! their own connections, and the server's own test doors (its relay, its
//! roles, its clock in the database).

use kizuna_client_core::backend::compliance::ExportFailure;
use kizuna_client_core::backend::media::{MediaFile, TransferFailure, UploadTicket};
use kizuna_client_core::backend::{
    AttachmentId, ChannelId, DataRequestId, MessageId, PersonId, WorkspaceId, WorkspaceKind,
};

use crate::{Conn, Failure};

/// Someone else on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: PersonId,
    /// What finds them by name (a search, a member filter): their name or
    /// @username, whole.
    pub find: String,
}

/// Someone else's workspace, which the person isn't in, and an invite
/// link to it that never ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theirs {
    pub workspace: WorkspaceId,
    pub name: String,
    pub owner: PersonId,
    /// The invite's code, canonical.
    pub code: String,
}

/// A personal invite to the person, from someone else to their
/// workspace (a team of one, its owner).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invited {
    pub workspace: WorkspaceId,
    pub name: String,
    pub by: PersonId,
}

/// Someone else's community listed on Discover (described, old enough,
/// public), which the person isn't in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub workspace: WorkspaceId,
    /// Unique on the server: searching for it finds it alone.
    pub name: String,
}

/// A known disagreement the mock keeps for now (the server is the spec):
/// scenarios check each side's answer, so closing one fails until it is
/// taken out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Profiles and presence of people who share no workspace with the
    /// person: the server leaves them out; the mock answers for every mock
    /// person (its sample screens show strangers' names). Closing it
    /// needs the sample data to name only co-members.
    StrangersShow,
}

/// A fresh world for one scenario: the person ([`World::me`]) is signed in
/// on one connection, a server admin, in no workspace yet.
pub trait World {
    /// "mock", "server".
    fn backend(&self) -> &'static str;

    /// The person's connection.
    fn me(&mut self) -> &mut Conn;

    /// The person's id.
    fn my_id(&self) -> PersonId;

    /// Whether this backend still has `gap`.
    fn has(&self, gap: Gap) -> bool;

    /// Someone on the server who shares no workspace with the person.
    ///
    /// # Errors
    /// They couldn't be made.
    fn stranger(&mut self) -> Result<Person, Failure>;

    /// The person signs in on another device too (one more session).
    ///
    /// # Errors
    /// They couldn't.
    fn sign_in_elsewhere(&mut self) -> Result<(), Failure>;

    /// Someone else's new workspace of `kind`, with an invite link to it.
    ///
    /// # Errors
    /// It couldn't be made.
    fn their_workspace(&mut self, kind: WorkspaceKind) -> Result<Theirs, Failure>;

    /// Someone new joins the person's `workspace` with its invite `code`
    /// (one the person made). Who.
    ///
    /// # Errors
    /// They couldn't join.
    fn joins(&mut self, workspace: WorkspaceId, code: &str) -> Result<Person, Failure>;

    /// `person`, a member of `workspace`, gets its Admin role (they may
    /// manage it).
    ///
    /// # Errors
    /// It couldn't be given.
    fn make_admin(&mut self, workspace: WorkspaceId, person: PersonId) -> Result<(), Failure>;

    /// Someone invites the person, by name, to their new team.
    ///
    /// # Errors
    /// They couldn't.
    fn invite_me(&mut self) -> Result<Invited, Failure>;

    /// Someone else's community, listed on Discover.
    ///
    /// # Errors
    /// It couldn't be made or listed.
    fn listed_community(&mut self) -> Result<Listed, Failure>;

    /// The owner of `theirs` has its word filter hold messages with any
    /// of `words` (the client can't set it yet).
    ///
    /// # Errors
    /// It couldn't be set.
    fn hold_words(&mut self, theirs: &Theirs, words: &[&str]) -> Result<(), Failure>;

    /// Whether messages can be searched: the test server runs without a
    /// search index, and refuses every search alike.
    fn searches(&self) -> bool;

    /// Someone new joins the person's `workspace` with its invite `code`
    /// (one the person made) and says "Over to you, @person." in `channel`
    /// of it, mentioning them (C23). Who.
    ///
    /// # Errors
    /// They couldn't join or say it.
    fn mentions_me(
        &mut self,
        workspace: WorkspaceId,
        code: &str,
        channel: ChannelId,
    ) -> Result<Person, Failure>;

    /// `bytes` sent to the upload endpoint with `ticket`, as the desktop's
    /// host streams a file (C24; the mock's test hook, or HTTP to the
    /// server): the file the server answers with.
    ///
    /// # Errors
    /// The endpoint's refusal.
    fn upload(&mut self, ticket: &UploadTicket, bytes: &[u8])
    -> Result<MediaFile, TransferFailure>;

    /// What download link `path` reads on the download endpoint.
    ///
    /// # Errors
    /// The endpoint's refusal.
    fn download(&mut self, path: &str) -> Result<Vec<u8>, TransferFailure>;

    /// The person sends `files` (theirs, uploaded) in `channel` with a
    /// message, as the app will once it attaches files: the message's id.
    ///
    /// # Errors
    /// It couldn't be sent.
    fn send_files(
        &mut self,
        channel: ChannelId,
        files: &[AttachmentId],
    ) -> Result<MessageId, Failure>;

    /// Export `request` (the person's, being prepared) is made ready, as
    /// the server's job makes it, and the person's sessions are told (C25;
    /// the mock's test hook, or the job run once on the server).
    ///
    /// # Errors
    /// It isn't one being prepared, or it couldn't be made.
    fn export_ready(&mut self, request: DataRequestId) -> Result<(), Failure>;

    /// What the export endpoint gives for `request` with the person's
    /// session, `size_bytes` long as the request says, as the desktop's
    /// host saves it (C25; the mock's test hook, or HTTP to the server).
    ///
    /// # Errors
    /// The endpoint's refusal, or a download that broke off.
    fn download_export(
        &mut self,
        request: DataRequestId,
        size_bytes: u64,
    ) -> Result<Vec<u8>, ExportFailure>;
}
