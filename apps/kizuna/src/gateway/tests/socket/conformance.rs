//! The conformance harness (C32) against this server: the client's
//! scenarios (`client/conformance`), each on a fresh person, through the
//! desktop's own live connection (`LiveBackend`) to a node with a real
//! database, a real SpiceDB and the fake identity provider. The same
//! scenarios run against the mock in that crate's tests; where the two
//! disagree, this server is the spec and the mock is fixed.
//!
//! Skips without `KIZUNA_TEST_DATABASE_URL` (or without a `spicedb`
//! binary), as the other socket tests do; with `KIZUNA_REQUIRE_CONFORMANCE`
//! set (CI) it fails instead.
//!
//! The scenarios block (they wait on this computer's clock), so this is a
//! plain test with a runtime of its own: the node runs on its workers
//! while the scenarios run here, and each command first runs the relay
//! (what was done is what SpiceDB is asked next, as the other socket tests
//! do by hand).

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use kizuna_client_conformance::{
    Conn, Failure, Gap, Invited, Listed, Person, Theirs, World, ensure, run_all, want,
};
use kizuna_client_core::backend::compliance::ExportFailure;
use kizuna_client_core::backend::media::{MediaFile, TransferFailure, UploadTicket};
use kizuna_client_core::backend::{
    AttachmentId, ChannelId, DataRequestId, DirectoryCommand, DirectoryReply, Id, MessageId,
    PersonId, WorkspaceChange, WorkspaceId, WorkspaceKind,
};
use kizuna_client_host_native::{LiveBackend, compliance, media};
use kizuna_contract_access::moderation;
use kizuna_contract_compliance::{DATA_REQUEST_UPDATED, Message as _};
use kizuna_contract_envelope::WS_PATH;
use kizuna_contract_messaging as messaging;

use super::DbNode;

/// The app version the connections claim (the test node's minimum).
const CLIENT_VERSION: &str = "0.1.0";

/// Numbers the people and workspaces a run makes: names unique on the
/// server (a search, a Discover query finds one alone).
static MADE: AtomicU32 = AtomicU32::new(1);

/// Words for listed communities' names.
const WORDS: [&str; 8] = [
    "alder", "birch", "cedar", "dogwood", "elm", "fir", "ginkgo", "hazel",
];

fn number() -> u32 {
    MADE.fetch_add(1, Ordering::Relaxed)
}

/// The node and the runtime it runs on.
struct Server {
    rt: tokio::runtime::Runtime,
    node: DbNode,
    /// `http://127.0.0.1:<port>`, as the app is given a server.
    base: String,
}

/// Someone signed in on the node.
struct Signed {
    id: PersonId,
    name: String,
    /// What they signed in with (the fake identity provider's ID token).
    id_token: String,
    /// Their session's token, for a connection.
    session: String,
}

impl Server {
    /// Someone new signs in, as `word` and a number; a server admin or not.
    fn sign_in(&self, word: &str, admin: bool) -> Result<Signed, Failure> {
        let name = format!("{word}{:02}", number());
        let roles = if admin { ":kizuna_admin" } else { "" };
        let id_token = format!("fake:{}:{name}{roles}", uuid::Uuid::now_v7().simple());
        let session = self
            .rt
            .block_on(self.node.sign_in_with(&id_token, &format!("{name}'s Mac")));
        let id = PersonId::parse(&session.principal.id)
            .map_err(|e| Failure::new(format!("{name}'s id: {e}")))?;
        Ok(Signed {
            id,
            name,
            id_token,
            session: session.token,
        })
    }

    /// Runs the relay until SpiceDB has every committed change.
    fn settle(&self) {
        self.rt.block_on(self.node.relay_all());
    }
}

/// `who` on a live connection of their own, up.
fn connect(server: &Rc<Server>, label: &str, who: &Signed) -> Result<Conn, Failure> {
    let backend = LiveBackend::start_with(&server.base, CLIENT_VERSION, Some(who.session.clone()))
        .map_err(Failure::new)?;
    let settle = Rc::clone(server);
    let mut conn = Conn::real(label, Box::new(backend)).with_settle(move || settle.settle());
    conn.connect()?;
    Ok(conn)
}

/// An id the client knows as the server's UUID.
fn uuid_of<T>(id: Id<T>) -> uuid::Uuid {
    uuid::Uuid::from_bytes(*id.as_bytes())
}

/// A scenario's world on the node: a new person (a server admin), and
/// someone else (also one) when the scenario needs their workspace or
/// invite.
struct LiveWorld {
    server: Rc<Server>,
    me: Conn,
    who: Signed,
    them: Option<(Conn, PersonId)>,
}

impl LiveWorld {
    fn open(server: &Rc<Server>) -> Result<Self, Failure> {
        let who = server.sign_in("ada", true)?;
        let me = connect(server, &format!("me ({})", who.name), &who)?;
        Ok(Self {
            server: Rc::clone(server),
            me,
            who,
            them: None,
        })
    }

    /// Someone else, signed in on their own connection (made the first
    /// time), and who they are.
    fn them(&mut self) -> Result<(&mut Conn, PersonId), Failure> {
        if self.them.is_none() {
            let them = self.server.sign_in("mei", true)?;
            let conn = connect(&self.server, &format!("them ({})", them.name), &them)?;
            self.them = Some((conn, them.id));
        }
        match &mut self.them {
            Some((conn, id)) => Ok((conn, *id)),
            None => Err(Failure::new("nobody else signed in")),
        }
    }

    /// A new workspace of theirs.
    fn theirs(
        &mut self,
        name: &str,
        kind: WorkspaceKind,
    ) -> Result<(kizuna_client_core::backend::Workspace, PersonId), Failure> {
        let (them, owner) = self.them()?;
        let made = them.directory(DirectoryCommand::CreateWorkspace {
            name: name.to_owned(),
            kind,
        })?;
        Ok((want!(made, DirectoryReply::WorkspaceCreated(w) => w), owner))
    }
}

impl World for LiveWorld {
    fn backend(&self) -> &'static str {
        "server"
    }

    fn me(&mut self) -> &mut Conn {
        &mut self.me
    }

    fn my_id(&self) -> PersonId {
        self.who.id
    }

    fn has(&self, gap: Gap) -> bool {
        match gap {
            Gap::StrangersShow => false,
        }
    }

    fn stranger(&mut self) -> Result<Person, Failure> {
        let them = self.server.sign_in("lena", false)?;
        Ok(Person {
            id: them.id,
            find: them.name,
        })
    }

    fn sign_in_elsewhere(&mut self) -> Result<(), Failure> {
        self.server.rt.block_on(
            self.server
                .node
                .sign_in_with(&self.who.id_token, "Second device"),
        );
        Ok(())
    }

    fn their_workspace(&mut self, kind: WorkspaceKind) -> Result<Theirs, Failure> {
        let (made, owner) = self.theirs(&format!("Theirs {}", number()), kind)?;
        let (them, _) = self.them()?;
        let invite = them.directory(DirectoryCommand::CreateInvite {
            workspace: made.id,
            expires_in_s: 0,
            max_uses: 0,
        })?;
        let invite = want!(invite, DirectoryReply::Invite(i) => i);
        Ok(Theirs {
            workspace: made.id,
            name: made.name,
            owner,
            code: invite.code,
        })
    }

    fn joins(&mut self, workspace: WorkspaceId, code: &str) -> Result<Person, Failure> {
        let joiner = self.server.sign_in("kai", false)?;
        let mut conn = connect(&self.server, &joiner.name, &joiner)?;
        let joined = conn.directory(DirectoryCommand::AcceptInvite {
            code: code.to_owned(),
        })?;
        let joined = want!(joined, DirectoryReply::Joined(w) => w);
        ensure!(
            joined.id == workspace,
            "{} joined {} with {code}, not {workspace}",
            joiner.name,
            joined.id
        );
        Ok(Person {
            id: joiner.id,
            find: joiner.name,
        })
    }

    fn make_admin(&mut self, workspace: WorkspaceId, person: PersonId) -> Result<(), Failure> {
        let (access, _, _) = self
            .server
            .node
            .authz
            .as_ref()
            .ok_or_else(|| Failure::new("a node without SpiceDB"))?;
        let (ws, who) = (uuid_of(workspace), uuid_of(person));
        self.server.rt.block_on(async {
            let roles = access
                .store()
                .roles(ws)
                .await
                .map_err(|e| Failure::new(format!("{workspace}'s roles: {e:?}")))?;
            let admin = roles
                .iter()
                .find(|r| r.name == "Admin")
                .ok_or_else(|| Failure::new(format!("{workspace} has no Admin role")))?;
            access
                .store()
                .assign_role(ws, who, admin.id, None, None)
                .await
                .map_err(|e| Failure::new(format!("Admin for {person}: {e:?}")))
        })?;
        self.server.settle();
        Ok(())
    }

    fn invite_me(&mut self) -> Result<Invited, Failure> {
        let me = self.who.id;
        let (made, by) = self.theirs(&format!("Invited {}", number()), WorkspaceKind::Team)?;
        let (them, _) = self.them()?;
        let sent = them.directory(DirectoryCommand::InviteMembers {
            workspace: made.id,
            people: vec![me],
        })?;
        let sent = want!(sent, DirectoryReply::InvitesSent(s) => s);
        ensure!(sent.invited == vec![me], "the person not invited: {sent:?}");
        Ok(Invited {
            workspace: made.id,
            name: made.name,
            by,
        })
    }

    fn listed_community(&mut self) -> Result<Listed, Failure> {
        let n = number();
        let word = WORDS
            .get(usize::try_from(n).unwrap_or(0) % WORDS.len())
            .copied()
            .unwrap_or("oak");
        let (made, _) = self.theirs(
            &format!("Listed {word}{n:02} club"),
            WorkspaceKind::Community,
        )?;
        let mut change = WorkspaceChange::of(made.id);
        change.description = Some(format!("A place for {word}."));
        let (them, _) = self.them()?;
        let described = them.directory(DirectoryCommand::UpdateWorkspace(change))?;
        want!(described, DirectoryReply::WorkspaceUpdated(_) => ());
        // Old enough for Discover (a day, by default), as the server's
        // own Discover tests make one.
        self.server
            .rt
            .block_on(
                sqlx::query(
                    "UPDATE directory.workspaces SET created_at = now() - interval '2 days' \
                     WHERE id = $1",
                )
                .bind(uuid_of(made.id))
                .execute(&self.server.node.pool),
            )
            .map_err(|e| Failure::new(format!("backdating {}: {e}", made.name)))?;
        Ok(Listed {
            workspace: made.id,
            name: made.name,
        })
    }

    fn hold_words(&mut self, theirs: &Theirs, words: &[&str]) -> Result<(), Failure> {
        // What their Moderation settings would send (`access.update_automod`).
        let asked = moderation::UpdateAutomod {
            workspace_id: uuid_of(theirs.workspace).as_bytes().to_vec(),
            word_filter_enabled: Some(true),
            set_words: true,
            words: words.iter().map(|w| (*w).to_owned()).collect(),
            ..moderation::UpdateAutomod::default()
        };
        self.server
            .rt
            .block_on(
                self.server
                    .node
                    .workspaces
                    .update_automod(uuid_of(theirs.owner), &asked),
            )
            .map_err(|e| Failure::new(format!("holding {words:?} in {}: {e:?}", theirs.name)))?;
        Ok(())
    }

    fn searches(&self) -> bool {
        // The test node has no search index (OpenSearch): it refuses.
        false
    }

    fn mentions_me(
        &mut self,
        workspace: WorkspaceId,
        code: &str,
        channel: ChannelId,
    ) -> Result<Person, Failure> {
        use kizuna_client_core::backend::{MessagingCommand, MessagingReply, SendOptions};
        let joiner = self.server.sign_in("kai", false)?;
        let mut conn = connect(&self.server, &joiner.name, &joiner)?;
        let joined = conn.directory(DirectoryCommand::AcceptInvite {
            code: code.to_owned(),
        })?;
        let joined = want!(joined, DirectoryReply::Joined(w) => w);
        ensure!(
            joined.id == workspace,
            "{} joined {} with {code}, not {workspace}",
            joiner.name,
            joined.id
        );
        // As the app sends it (C22): the person's mention token.
        let text = format!(
            "Over to you, {}.",
            kizuna_contract_messaging::mentions::user_token(self.who.id.as_bytes())
        );
        let sent = conn.messaging(MessagingCommand::SendMessage {
            channel,
            text,
            options: SendOptions::default(),
        })?;
        want!(sent, MessagingReply::MessageSent { .. } => ());
        Ok(Person {
            id: joiner.id,
            find: joiner.name,
        })
    }

    fn upload(
        &mut self,
        ticket: &UploadTicket,
        bytes: &[u8],
    ) -> Result<MediaFile, TransferFailure> {
        // As the app's host streams a file: from a reader, never stopped.
        let size = bytes.len() as u64;
        let stop = AtomicBool::new(false);
        media::upload(&self.server.base, ticket, bytes, size, &stop, |_| {})
    }

    fn download(&mut self, path: &str) -> Result<Vec<u8>, TransferFailure> {
        let mut read = Vec::new();
        let stop = AtomicBool::new(false);
        media::download(&self.server.base, path, &mut read, 1 << 20, &stop)?;
        Ok(read)
    }

    fn send_files(
        &mut self,
        channel: ChannelId,
        files: &[AttachmentId],
    ) -> Result<MessageId, Failure> {
        // What the app will send once it attaches files (F-C24): a
        // message with its files.
        let asked = messaging::SendMessage {
            channel_id: uuid_of(channel).as_bytes().to_vec(),
            body: Some(messaging::Body {
                text: "Files.".into(),
                rich: None,
            }),
            attachment_ids: files.iter().map(|f| f.to_wire()).collect(),
            ..messaging::SendMessage::default()
        };
        let posted = self
            .server
            .rt
            .block_on(
                self.server
                    .node
                    .workspaces
                    .send_message(uuid_of(self.who.id), &asked),
            )
            .map_err(|e| Failure::new(format!("sending {files:?} in {channel}: {e:?}")))?;
        self.server.settle();
        MessageId::from_wire(&posted.message.id).map_err(|e| Failure::new(format!("{e:?}")))
    }

    fn export_ready(&mut self, request: DataRequestId) -> Result<(), Failure> {
        // The export's job, run once (the test node runs no jobs), and
        // what it then tells the person's sessions (`work.rs`).
        let node = &self.server.node;
        let made = self
            .server
            .rt
            .block_on(node.workspaces.make_export(uuid_of(request), true))
            .map_err(|e| Failure::new(format!("making export {request}: {e:?}")))?;
        let (person, ready) =
            made.ok_or_else(|| Failure::new(format!("{request} isn't being prepared")))?;
        let push = crate::gateway::registry::Push::new(DATA_REQUEST_UPDATED, ready.encode_to_vec());
        node.gateway
            .sessions()
            .push_to(person, uuid::Uuid::nil(), &push);
        Ok(())
    }

    fn download_export(
        &mut self,
        request: DataRequestId,
        size_bytes: u64,
    ) -> Result<Vec<u8>, ExportFailure> {
        // As the app's host saves it (C25), into memory here.
        let (mut read, stop) = (Vec::new(), AtomicBool::new(false));
        let (base, token) = (&self.server.base, &self.who.session);
        compliance::download_export(base, token, request, &mut read, size_bytes, &stop)?;
        Ok(read)
    }
}

/// `ws://host:port/ws` as the server address the app is given.
fn base_url(ws: &str) -> String {
    let http = ws.replacen("ws://", "http://", 1);
    match http.strip_suffix(WS_PATH) {
        Some(base) => base.to_owned(),
        None => http,
    }
}

#[test]
fn the_server_answers_every_scenario() {
    let required = std::env::var_os("KIZUNA_REQUIRE_CONFORMANCE").is_some();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let Some(node) = rt.block_on(DbNode::start_for_messages()) else {
        assert!(
            !required,
            "KIZUNA_REQUIRE_CONFORMANCE is set, but there's no database \
             (KIZUNA_TEST_DATABASE_URL) or no spicedb binary"
        );
        return;
    };
    let base = base_url(&node.url);
    let server = Rc::new(Server { rt, node, base });
    let report = {
        let server = Rc::clone(&server);
        let mut open = move || LiveWorld::open(&server).map(|w| Box::new(w) as Box<dyn World>);
        run_all("server", &mut open)
    };
    let Ok(Server { rt, node, .. }) = Rc::try_unwrap(server) else {
        panic!("a world outlived the run");
    };
    rt.block_on(node.stop());
    report.assert_passed();
}
