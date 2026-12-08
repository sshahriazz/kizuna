//! Mail over SMTP with lettre (MIT): one connection per mail (a digest run
//! sends a few; no pool), 30 s at most, TLS by rustls with the Mozilla
//! roots when configured. Plain only on dev's private network (the config
//! refuses it in prod).

use std::time::Duration;

use anyhow::Context as _;
use kizuna_config::{SmtpConfig, SmtpTls};
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport as _, Tokio1Executor};

use super::{Mailer, Outgoing, SendFuture};

/// How long one mail may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The configured relay.
pub struct Smtp {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl Smtp {
    /// # Errors
    /// The `from` mailbox doesn't parse, or TLS can't be set up.
    pub fn new(config: &SmtpConfig) -> anyhow::Result<Self> {
        let from: Mailbox = config.from.parse().context("[mail] from isn't a mailbox")?;
        let tls = match config.tls {
            SmtpTls::None => Tls::None,
            SmtpTls::StartTls => Tls::Required(
                TlsParameters::new(config.host.clone()).context("[mail] TLS parameters")?,
            ),
            SmtpTls::Tls => Tls::Wrapper(
                TlsParameters::new(config.host.clone()).context("[mail] TLS parameters")?,
            ),
        };
        let mut builder =
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(config.host.clone())
                .port(config.port)
                .tls(tls)
                .timeout(Some(TIMEOUT));
        if let Some((user, password)) = &config.credentials {
            builder = builder.credentials(Credentials::new(
                user.expose().to_owned(),
                password.expose().to_owned(),
            ));
        }
        Ok(Self {
            transport: builder.build(),
            from,
        })
    }
}

/// `mail` from `from` as a message: plain text, with the unsubscribe
/// headers when it has a link, and its fixed `Message-ID` when it has one.
///
/// # Errors
/// The address doesn't parse, or the message can't be built.
pub fn message(from: &Mailbox, mail: &Outgoing) -> Result<Message, String> {
    let to: Mailbox = mail
        .to
        .parse()
        .map_err(|_| "the address doesn't parse".to_owned())?;
    let mut builder = Message::builder()
        .from(from.clone())
        .to(to)
        .subject(mail.subject.clone())
        .date_now()
        .header(ContentType::TEXT_PLAIN);
    if let Some(id) = &mail.message_id {
        builder = builder.message_id(Some(format!("<{id}@{}>", from.email.domain())));
    }
    if let Some(link) = &mail.unsubscribe {
        builder = builder
            .raw_header(HeaderValue::new(
                HeaderName::new_from_ascii_str("List-Unsubscribe"),
                format!("<{link}>"),
            ))
            .raw_header(HeaderValue::new(
                HeaderName::new_from_ascii_str("List-Unsubscribe-Post"),
                "List-Unsubscribe=One-Click".to_owned(),
            ));
    }
    builder
        .body(mail.text.clone())
        .map_err(|e| format!("building the mail: {e}"))
}

impl Mailer for Smtp {
    fn send<'a>(&'a self, mail: &'a Outgoing) -> SendFuture<'a> {
        Box::pin(async move {
            let message = message(&self.from, mail)?;
            // The relay's own words may quote the address: only the kind
            // and code are kept for the log.
            self.transport.send(message).await.map(|_| ()).map_err(|e| {
                let kind = if e.is_timeout() {
                    "timed out"
                } else if e.is_tls() {
                    "TLS failed"
                } else if e.is_permanent() {
                    "refused"
                } else if e.is_transient() {
                    "deferred"
                } else {
                    "failed"
                };
                match e.status() {
                    Some(code) => format!("SMTP {kind} ({code})"),
                    None => format!("SMTP {kind}"),
                }
            })
        })
    }
}

#[cfg(test)]
#[path = "smtp_tests.rs"]
mod tests;
