//! `[mail]`: outgoing mail (slice 13.4: the email digest). Endpoints and
//! the NAMES of secrets only; the SMTP login and the key that signs
//! unsubscribe links come from the secret sources like any other.
//!
//! ```toml
//! [mail]
//! smtp_host = "mail"            # empty or absent: no mail is sent
//! smtp_port = 1025
//! tls = "none"                  # "none" (private network only), "starttls" or "tls"
//! username_secret = "SMTP_USER" # optional, with password_secret
//! password_secret = "SMTP_PASSWORD"
//! from = "Kizuna <noreply@example.org>"
//! public_url = "https://kizuna.example.org"   # where unsubscribe links point
//! link_key_secret = "KIZUNA_MAIL_LINK_KEY"    # signs them; at least 32 bytes
//! ```

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::{Secret, SecretSource};

/// How the SMTP connection is protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SmtpTls {
    /// Plain: only on a private network (dev's Mailpit). Refused in prod.
    #[default]
    None,
    /// STARTTLS, required.
    StartTls,
    /// TLS from the first byte (port 465).
    Tls,
}

/// Outgoing mail, when configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub tls: SmtpTls,
    /// User name and password, when the relay wants a login.
    pub credentials: Option<(Secret, Secret)>,
    /// The `From` mailbox.
    pub from: String,
    /// The server's public address (`https://…`), for links in mail.
    pub public_url: String,
    /// Signs unsubscribe links (HMAC-SHA256).
    pub link_key: Secret,
}

/// `[mail]`; `smtp: None` sends nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MailConfig {
    pub smtp: Option<SmtpConfig>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct RawMail {
    smtp_host: String,
    smtp_port: Option<u16>,
    tls: SmtpTls,
    username_secret: Option<String>,
    password_secret: Option<String>,
    from: String,
    public_url: String,
    link_key_secret: Option<String>,
}

/// The shortest link key kept.
const LINK_KEY_MIN: usize = 32;

impl RawMail {
    pub(crate) fn resolve(self, secrets: &SecretSource) -> Result<MailConfig> {
        let host = self.smtp_host.trim().to_owned();
        if host.is_empty() {
            return Ok(MailConfig::default());
        }
        let port = self.smtp_port.unwrap_or(match self.tls {
            SmtpTls::None => 25,
            SmtpTls::StartTls => 587,
            SmtpTls::Tls => 465,
        });
        let from = self.from.trim().to_owned();
        if from.is_empty() || !from.contains('@') || from.contains(['\r', '\n']) {
            bail!("[mail] from must be a mailbox, e.g. \"Kizuna <noreply@example.org>\"");
        }
        let public_url = self.public_url.trim().trim_end_matches('/').to_owned();
        if !(public_url.starts_with("https://") || public_url.starts_with("http://")) {
            bail!(
                "[mail] public_url must be the server's address, e.g. https://kizuna.example.org"
            );
        }
        let credentials = match (self.username_secret, self.password_secret) {
            (Some(user), Some(password)) => Some((secrets.get(&user)?, secrets.get(&password)?)),
            (None, None) => None,
            _ => bail!("[mail] username_secret and password_secret go together"),
        };
        let Some(key_name) = self.link_key_secret else {
            bail!("[mail] link_key_secret is needed to sign unsubscribe links");
        };
        let link_key = secrets.get(&key_name)?;
        if link_key.expose().len() < LINK_KEY_MIN {
            bail!("[mail] {key_name} must be at least {LINK_KEY_MIN} bytes");
        }
        Ok(MailConfig {
            smtp: Some(SmtpConfig {
                host,
                port,
                tls: self.tls,
                credentials,
                from,
                public_url,
                link_key,
            }),
        })
    }
}

impl MailConfig {
    /// Prod guards: no plain SMTP, no plain-HTTP links.
    pub(crate) fn prod_problems(&self) -> Vec<String> {
        let Some(smtp) = &self.smtp else {
            return Vec::new();
        };
        let mut problems = Vec::new();
        if smtp.tls == SmtpTls::None {
            problems.push(
                "[mail] tls = \"none\": plain SMTP is for dev's private network only".to_owned(),
            );
        }
        if !smtp.public_url.starts_with("https://") {
            problems.push("[mail] public_url must be https:// in prod".to_owned());
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: &str) -> RawMail {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn mail_is_off_unless_a_host_is_set_and_needs_its_parts() {
        let secrets = SecretSource::from_pairs([
            ("TEST_MAIL_LINK_KEY", "k".repeat(32)),
            ("TEST_SMTP_USER", "u".to_owned()),
            ("TEST_SMTP_PASSWORD", "p".to_owned()),
        ]);
        assert_eq!(raw("").resolve(&secrets).unwrap(), MailConfig::default());
        let ok = "smtp_host = \"mail\"\nsmtp_port = 1025\nfrom = \"Kizuna <noreply@example.org>\"\n\
                  public_url = \"https://kizuna.example.org/\"\nlink_key_secret = \"TEST_MAIL_LINK_KEY\"";
        let c = raw(ok).resolve(&secrets).unwrap().smtp.unwrap();
        assert_eq!(
            (c.host.as_str(), c.port, c.tls),
            ("mail", 1025, SmtpTls::None)
        );
        assert_eq!(c.public_url, "https://kizuna.example.org");
        assert!(c.credentials.is_none());
        let tls = raw(&format!(
            "{}\ntls = \"starttls\"\nusername_secret = \"TEST_SMTP_USER\"\npassword_secret = \"TEST_SMTP_PASSWORD\"",
            ok.replace("smtp_port = 1025\n", "")
        ))
        .resolve(&secrets)
        .unwrap()
        .smtp
        .unwrap();
        assert_eq!((tls.port, tls.tls), (587, SmtpTls::StartTls));
        assert!(tls.credentials.is_some());
        for bad in [
            ok.replace("link_key_secret = \"TEST_MAIL_LINK_KEY\"", ""),
            ok.replace("noreply@example.org", "noreply"),
            ok.replace("https://kizuna.example.org/", "kizuna.example.org"),
            format!("{ok}\nusername_secret = \"TEST_SMTP_USER\""),
        ] {
            assert!(raw(&bad).resolve(&secrets).is_err(), "{bad}");
        }
        let short = SecretSource::from_pairs([("TEST_MAIL_LINK_KEY", "short")]);
        assert!(raw(ok).resolve(&short).is_err());
        let plain = raw(ok).resolve(&secrets).unwrap();
        assert_eq!(plain.prod_problems().len(), 1);
    }
}
