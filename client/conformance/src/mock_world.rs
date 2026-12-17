//! The scenarios' world on the mock ([`MockWorld`]): the mock person
//! ("ada", a server admin) on a fresh [`MockBackend`], on a simulated
//! clock. Everyone else is the mock's test hooks: others' workspaces and
//! invites are made up here (ids that never collide with the mock's own),
//! someone joining is the next mock person not in yet.

use std::cell::RefCell;
use std::rc::Rc;

use kizuna_client_core::backend::compliance::ExportFailure;
use kizuna_client_core::backend::media::{MediaError, MediaFile, TransferFailure, UploadTicket};
use kizuna_client_core::backend::{
    AttachmentId, Backend, ChannelId, Command, CommandId, DataRequestId, Event, Id, IdempotencyKey,
    Invite, Lifecycle, MOCK_EPOCH_MS, MessageId, MockBackend, Moment, PersonId, PersonalInvite,
    Simulation, Status, Workspace, WorkspaceAbout, WorkspaceId, WorkspaceKind, WorkspaceVisibility,
};
use kizuna_client_core::mock::{ME_ID, person_id, person_with_id};
use kizuna_contract_directory::invites::code_from;

use crate::world::{Gap, Invited, Listed, Person, Theirs, World};
use crate::{Conn, Failure};

/// Two days, in ms: others' workspaces were made this long before the
/// mock's first moment (old enough for Discover).
const TWO_DAYS_MS: i64 = 2 * 86_400_000;

/// Whose workspaces and invites the world makes up.
const OWNER: &str = "mei";
const OWNER_NAME: &str = "Mei Chen";
/// Who shares nothing with the mock person (the last mock person: no
/// workspace a scenario makes grows that far).
const STRANGER: &str = "lena";

/// Words for listed communities' names, one each.
const WORDS: [&str; 8] = [
    "alder", "birch", "cedar", "dogwood", "elm", "fir", "ginkgo", "hazel",
];

/// The scenarios' world on the mock.
pub struct MockWorld {
    mock: Rc<RefCell<MockBackend>>,
    me: Conn,
    /// Made-up things so far (ids, codes, names).
    made: u32,
}

impl MockWorld {
    /// A fresh mock, connected.
    ///
    /// # Errors
    /// It didn't connect.
    pub fn open() -> Result<Box<dyn World>, Failure> {
        // Sessions kept for a resume, as the server keeps them (O1).
        let mock = Rc::new(RefCell::new(MockBackend::new(Moment::ZERO).with_session()));
        let mut me = Conn::simulated("me", Box::new(Shared(mock.clone())));
        me.connect()?;
        Ok(Box::new(Self { mock, me, made: 0 }))
    }

    /// The next made-up number (from 1).
    fn next(&mut self) -> u32 {
        self.made += 1;
        self.made
    }
}

/// A made-up id, shaped as the mock's tests shape theirs (never one the
/// mock's generator draws).
fn foreign<T>(n: u32) -> Id<T> {
    let n = u128::from(n);
    Id::from_u128((n << 96) | 0x0000_7000_8000_0000_0000_0000 | (0xc32 << 32) | n)
}

/// A made-up invite code (canonical).
fn code(n: u32) -> String {
    code_from((u64::from(n) * 0x9e37_79b9_7f4a_7c15).to_le_bytes())
}

/// The mock person's mock: [`Backend`] through a shared handle, so the
/// world's hooks reach the same mock the connection talks to.
struct Shared(Rc<RefCell<MockBackend>>);

impl Backend for Shared {
    fn send(&mut self, command: Command, now: Moment) -> CommandId {
        self.0.borrow_mut().send(command, now)
    }

    fn resend(&mut self, id: CommandId, command: Command, now: Moment) {
        self.0.borrow_mut().resend(id, command, now);
    }

    fn key(&self, id: CommandId) -> Option<IdempotencyKey> {
        self.0.borrow().key(id)
    }

    fn poll(&mut self, now: Moment) -> Vec<Event> {
        self.0.borrow_mut().poll(now)
    }

    fn next_wake(&self) -> Option<Moment> {
        self.0.borrow().next_wake()
    }

    fn status(&self) -> Status {
        self.0.borrow().status()
    }

    fn simulate(&mut self, simulation: Simulation, now: Moment) -> bool {
        self.0.borrow_mut().simulate(simulation, now)
    }

    fn lifecycle(&mut self, change: Lifecycle, now: Moment) {
        self.0.borrow_mut().lifecycle(change, now);
    }
}

impl World for MockWorld {
    fn backend(&self) -> &'static str {
        "mock"
    }

    fn me(&mut self) -> &mut Conn {
        &mut self.me
    }

    fn my_id(&self) -> PersonId {
        ME_ID
    }

    fn has(&self, gap: Gap) -> bool {
        match gap {
            Gap::StrangersShow => true,
        }
    }

    fn stranger(&mut self) -> Result<Person, Failure> {
        let p = person_with_id(person_id(STRANGER))
            .ok_or_else(|| Failure::new("the mock has no stranger"))?;
        Ok(Person {
            id: person_id(p.id),
            find: p.username.to_owned(),
        })
    }

    fn sign_in_elsewhere(&mut self) -> Result<(), Failure> {
        // The mock person is signed in on several devices already
        // (`crate::mock::device_sessions`): one signs in again, in their
        // activity and heard here (C25).
        self.mock
            .borrow_mut()
            .sign_in_elsewhere()
            .map(|_| ())
            .ok_or_else(|| Failure::new("the mock person has no other device"))
    }

    fn their_workspace(&mut self, kind: WorkspaceKind) -> Result<Theirs, Failure> {
        let n = self.next();
        let owner = person_id(OWNER);
        let made_at = MOCK_EPOCH_MS - TWO_DAYS_MS;
        let theirs = Workspace {
            id: foreign(n),
            slug: format!("theirs-{n}"),
            name: format!("Theirs {n}"),
            kind,
            owner_id: owner,
            default_channel: None,
            member_count: 1,
            created_at_ms: made_at,
            joined_at_ms: made_at,
            visibility: WorkspaceVisibility::default_for(kind),
            about: WorkspaceAbout::default(),
        };
        let invite = Invite {
            code: code(n),
            workspace_id: theirs.id,
            created_by: owner,
            created_by_name: OWNER_NAME.into(),
            uses: 0,
            max_uses: None,
            expires_at_ms: None,
            created_at_ms: made_at,
            revoked: false,
        };
        let made = Theirs {
            workspace: theirs.id,
            name: theirs.name.clone(),
            owner,
            code: invite.code.clone(),
        };
        self.mock.borrow_mut().add_invite_to(theirs, invite);
        Ok(made)
    }

    fn joins(&mut self, workspace: WorkspaceId, code: &str) -> Result<Person, Failure> {
        let id =
            self.mock.borrow_mut().someone_joins(code).ok_or_else(|| {
                Failure::new(format!("nobody could join {workspace} with {code}"))
            })?;
        let p = person_with_id(id).ok_or_else(|| Failure::new("joined: not a mock person"))?;
        Ok(Person {
            id,
            find: p.username.to_owned(),
        })
    }

    fn make_admin(&mut self, workspace: WorkspaceId, person: PersonId) -> Result<(), Failure> {
        self.mock.borrow_mut().make_admin(workspace, person);
        Ok(())
    }

    fn invite_me(&mut self) -> Result<Invited, Failure> {
        let n = self.next();
        let by = person_id(OWNER);
        let name = format!("Invited {n}");
        let invite = PersonalInvite {
            code: code(n),
            workspace: foreign(n),
            workspace_name: name.clone(),
            kind: WorkspaceKind::Team,
            member_count: 1,
            icon_colour: None,
            invited_by: by,
            invited_by_name: OWNER_NAME.into(),
            created_at_ms: MOCK_EPOCH_MS,
            expires_at_ms: Some(
                MOCK_EPOCH_MS + i64::from(kizuna_contract_directory::PERSONAL_INVITE_S) * 1000,
            ),
        };
        let workspace = invite.workspace;
        self.mock.borrow_mut().invite_me(invite);
        Ok(Invited {
            workspace,
            name,
            by,
        })
    }

    fn listed_community(&mut self) -> Result<Listed, Failure> {
        let n = self.next();
        let word = WORDS
            .get(usize::try_from(n).unwrap_or(0) % WORDS.len())
            .copied()
            .unwrap_or("oak");
        let name = format!("Listed {word} {n}");
        let made_at = MOCK_EPOCH_MS - TWO_DAYS_MS;
        let community = Workspace {
            id: foreign(n),
            slug: format!("listed-{n}"),
            name: name.clone(),
            kind: WorkspaceKind::Community,
            owner_id: person_id(OWNER),
            default_channel: None,
            member_count: 1,
            created_at_ms: made_at,
            joined_at_ms: made_at,
            visibility: WorkspaceVisibility::Public,
            about: WorkspaceAbout {
                description: format!("A place for {word}."),
                ..WorkspaceAbout::default()
            },
        };
        let workspace = community.id;
        self.mock.borrow_mut().list_community(community);
        Ok(Listed { workspace, name })
    }

    fn hold_words(&mut self, _theirs: &Theirs, words: &[&str]) -> Result<(), Failure> {
        // The mock holds them in every workspace it screens.
        self.mock.borrow_mut().hold_words(words);
        Ok(())
    }

    fn searches(&self) -> bool {
        true
    }

    fn mentions_me(
        &mut self,
        workspace: WorkspaceId,
        code: &str,
        channel: ChannelId,
    ) -> Result<Person, Failure> {
        let id = self
            .mock
            .borrow_mut()
            .someone_mentions_me(code, channel)
            .ok_or_else(|| {
                Failure::new(format!(
                    "nobody could mention the person in {channel} of {workspace}"
                ))
            })?;
        let p = person_with_id(id).ok_or_else(|| Failure::new("mentioned: not a mock person"))?;
        Ok(Person {
            id,
            find: p.username.to_owned(),
        })
    }

    fn upload(
        &mut self,
        ticket: &UploadTicket,
        bytes: &[u8],
    ) -> Result<MediaFile, TransferFailure> {
        self.mock
            .borrow_mut()
            .upload(ticket.file, &ticket.token, bytes)
            .map_err(refused)
    }

    fn download(&mut self, path: &str) -> Result<Vec<u8>, TransferFailure> {
        self.mock.borrow().download(path).map_err(refused)
    }

    fn send_files(
        &mut self,
        channel: ChannelId,
        files: &[AttachmentId],
    ) -> Result<MessageId, Failure> {
        self.mock
            .borrow_mut()
            .send_files(channel, files)
            .ok_or_else(|| Failure::new(format!("{files:?} couldn't go in {channel}")))
    }

    fn export_ready(&mut self, request: DataRequestId) -> Result<(), Failure> {
        self.mock
            .borrow_mut()
            .export_ready(request)
            .map(|_| ())
            .ok_or_else(|| Failure::new(format!("{request} isn't an export being prepared")))
    }

    fn download_export(
        &mut self,
        request: DataRequestId,
        _size_bytes: u64,
    ) -> Result<Vec<u8>, ExportFailure> {
        self.mock.borrow_mut().download_export(request)
    }
}

/// The mock's refusal, as the host reads the endpoint's (it never says
/// "busy").
fn refused(e: MediaError) -> TransferFailure {
    TransferFailure {
        code: Some(e.code),
        message: e.message,
        retry_after: None,
    }
}
