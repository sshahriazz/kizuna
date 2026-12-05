//! Between [`Tuple`]s and SpiceDB's API, and the preshared-key header every
//! call carries.

use tonic::metadata::AsciiMetadataValue;
use tonic::service::Interceptor;
use tonic::service::interceptor::InterceptedService;
use tonic::transport::Channel;

use crate::spicedb::{
    self, ObjectReference, Relationship, RelationshipUpdate, SubjectReference,
    relationship_update::Operation,
};
use crate::tuple::Tuple;

/// Adds `authorization: Bearer <preshared key>` to every call.
#[derive(Clone)]
pub struct Bearer(AsciiMetadataValue);

impl Bearer {
    /// # Errors
    /// If the key isn't printable ASCII.
    pub fn new(preshared_key: &str) -> Result<Self, String> {
        format!("Bearer {preshared_key}")
            .parse()
            .map(Self)
            .map_err(|_| "the SpiceDB preshared key must be printable ASCII".to_owned())
    }
}

impl std::fmt::Debug for Bearer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bearer(…)")
    }
}

impl Interceptor for Bearer {
    fn call(
        &mut self,
        mut request: tonic::Request<()>,
    ) -> Result<tonic::Request<()>, tonic::Status> {
        request
            .metadata_mut()
            .insert("authorization", self.0.clone());
        Ok(request)
    }
}

/// A connection with the key on every call.
pub type Authed = InterceptedService<Channel, Bearer>;
pub type PermissionsClient = spicedb::permissions_service_client::PermissionsServiceClient<Authed>;
pub type SchemaClient = spicedb::schema_service_client::SchemaServiceClient<Authed>;
pub type WatchClient = spicedb::watch_service_client::WatchServiceClient<Authed>;

/// The three clients kizuna uses, over one connection.
#[derive(Debug, Clone)]
pub struct Clients {
    pub permissions: PermissionsClient,
    pub schema: SchemaClient,
    pub watch: WatchClient,
}

impl Clients {
    #[must_use]
    pub fn new(channel: Channel, bearer: Bearer) -> Self {
        Self {
            permissions: spicedb::permissions_service_client::PermissionsServiceClient::<Channel>::with_interceptor(
                channel.clone(),
                bearer.clone(),
            ),
            schema: spicedb::schema_service_client::SchemaServiceClient::<Channel>::with_interceptor(
                channel.clone(),
                bearer.clone(),
            ),
            watch: spicedb::watch_service_client::WatchServiceClient::<Channel>::with_interceptor(
                channel, bearer,
            ),
        }
    }
}

/// An object reference.
#[must_use]
pub fn object(kind: &str, id: &str) -> ObjectReference {
    ObjectReference {
        object_type: kind.to_owned(),
        object_id: id.to_owned(),
    }
}

/// A subject reference (`relation` empty for the object itself).
#[must_use]
pub fn subject(kind: &str, id: &str, relation: &str) -> SubjectReference {
    SubjectReference {
        object: Some(object(kind, id)),
        optional_relation: relation.to_owned(),
    }
}

impl Tuple {
    /// As SpiceDB's `Relationship`.
    #[must_use]
    pub fn to_relationship(&self) -> Relationship {
        Relationship {
            resource: Some(object(self.resource_type, &self.resource_id)),
            relation: self.relation.clone(),
            subject: Some(subject(
                self.subject_type,
                &self.subject_id,
                self.subject_relation.unwrap_or_default(),
            )),
            optional_caveat: None,
            optional_expires_at: self.expires_at_ms.map(|ms| prost_types::Timestamp {
                seconds: ms.div_euclid(1000),
                nanos: i32::try_from(ms.rem_euclid(1000) * 1_000_000).unwrap_or(0),
            }),
        }
    }

    /// Back from SpiceDB's `Relationship` (`None` for one kizuna doesn't
    /// write).
    #[must_use]
    pub fn from_relationship(r: &Relationship) -> Option<Self> {
        let resource = r.resource.as_ref()?;
        let subject = r.subject.as_ref()?;
        let object = subject.object.as_ref()?;
        let expires = r
            .optional_expires_at
            .as_ref()
            .map(|t| t.seconds * 1000 + i64::from(t.nanos) / 1_000_000);
        Self::from_parts(
            (&resource.object_type, &resource.object_id),
            &r.relation,
            (
                &object.object_type,
                &object.object_id,
                &subject.optional_relation,
            ),
            expires,
        )
    }

    /// Writes it (`TOUCH`: idempotent; also moves when it ends).
    #[must_use]
    pub fn touch(&self) -> RelationshipUpdate {
        RelationshipUpdate {
            operation: Operation::Touch as i32,
            relationship: Some(self.to_relationship()),
        }
    }

    /// Removes it (`DELETE`: idempotent), whenever it would have ended.
    #[must_use]
    pub fn delete(&self) -> RelationshipUpdate {
        let mut relationship = self.to_relationship();
        relationship.optional_expires_at = None;
        RelationshipUpdate {
            operation: Operation::Delete as i32,
            relationship: Some(relationship),
        }
    }
}

/// Fully consistent reads (tests, reconcile).
#[must_use]
pub fn fully_consistent() -> spicedb::Consistency {
    spicedb::Consistency {
        requirement: Some(spicedb::consistency::Requirement::FullyConsistent(true)),
    }
}

/// Reads at least as fresh as `token` (after a write the reader knows of).
#[must_use]
pub fn at_least_as_fresh(token: &str) -> spicedb::Consistency {
    spicedb::Consistency {
        requirement: Some(spicedb::consistency::Requirement::AtLeastAsFresh(
            spicedb::ZedToken {
                token: token.to_owned(),
            },
        )),
    }
}

#[cfg(test)]
mod tests {
    use crate::tuple::{self, Subject};
    use crate::{Capability, Rule, tuple::Tuple};

    #[test]
    fn relationships_come_back_as_they_went() {
        for t in [
            tuple::grant("w", Capability::BanMembers, &Subject::Role("r".into()))
                .until(Some(1_765_000_000_123)),
            tuple::access("c", Rule::Poster, &Subject::User("u".into())),
            tuple::base_role("r", "w"),
            tuple::muted("c", "u", 1_765_000_000_999),
        ] {
            assert_eq!(Tuple::from_relationship(&t.to_relationship()), Some(t));
        }
    }
}
