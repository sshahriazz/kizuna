//! The identity server's security events, for the audit log (slice 3.5):
//! read through the account directory and named by the person they're
//! about at kizuna. What they mean is the app's to say.

use std::collections::HashMap;

use uuid::Uuid;

use crate::store::{Store, db};
use crate::{Error, EventQuery, Identity, IdpEvent};

impl Identity {
    /// The identity server this module signs people in with.
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.0.settings.issuer
    }

    /// The identity server's events for `query`, with the person each is
    /// about (`None`: someone who never signed in to kizuna). `Ok(None)`:
    /// no directory to read (fake sign-in, or no service key).
    ///
    /// # Errors
    /// `Unavailable`: the identity server or the database didn't answer.
    pub async fn security_events(
        &self,
        query: EventQuery<'_>,
    ) -> Result<Option<Vec<(IdpEvent, Option<Uuid>)>>, Error> {
        let Some(directory) = self.0.directory.get() else {
            return Ok(None);
        };
        let events = directory
            .security_events(query)
            .await
            .map_err(Error::Unavailable)?;
        let mut subjects: Vec<String> = events.iter().map(|e| e.subject.clone()).collect();
        subjects.sort();
        subjects.dedup();
        let people = self
            .0
            .store
            .principals_of(&self.0.settings.issuer, &subjects)
            .await?;
        Ok(Some(
            events
                .into_iter()
                .map(|e| {
                    let who = people.get(&e.subject).copied();
                    (e, who)
                })
                .collect(),
        ))
    }
}

impl Store {
    /// The people behind `subjects` of `issuer`.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn principals_of(
        &self,
        issuer: &str,
        subjects: &[String],
    ) -> Result<HashMap<String, Uuid>, Error> {
        if subjects.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            "SELECT subject, principal_id FROM identity.external_identities
             WHERE issuer = $1 AND subject = ANY($2)",
            issuer,
            subjects
        )
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| (r.subject, r.principal_id))
            .collect())
    }
}
