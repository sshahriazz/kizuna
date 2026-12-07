//! People's email addresses for mail kizuna sends (slice 13.4: the
//! digest), read from the identity server when needed: kizuna keeps none.

use std::collections::HashMap;

use uuid::Uuid;

use crate::store::{Store, db};
use crate::{Error, Identity};

impl Identity {
    /// The verified address of each of `people` that has one at the
    /// identity server. `Ok(None)`: no directory to ask (fake sign-in, or
    /// no service key), so no mail can go.
    ///
    /// # Errors
    /// `Unavailable`: the identity server or the database didn't answer.
    pub async fn emails(&self, people: &[Uuid]) -> Result<Option<HashMap<Uuid, String>>, Error> {
        let Some(directory) = self.0.directory.get() else {
            return Ok(None);
        };
        let subjects = self
            .0
            .store
            .subjects_of(&self.0.settings.issuer, people)
            .await?;
        let asked: Vec<String> = subjects.keys().cloned().collect();
        let found = directory.emails(&asked).await.map_err(Error::Unavailable)?;
        Ok(Some(
            found
                .into_iter()
                .filter_map(|(subject, address)| Some((*subjects.get(&subject)?, address)))
                .collect(),
        ))
    }
}

impl Store {
    /// The identity server's account (subject) of each of `people` at
    /// `issuer`, keyed by subject.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn subjects_of(
        &self,
        issuer: &str,
        people: &[Uuid],
    ) -> Result<HashMap<String, Uuid>, Error> {
        if people.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query!(
            "SELECT subject, principal_id FROM identity.external_identities
             WHERE issuer = $1 AND principal_id = ANY($2)",
            issuer,
            people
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
