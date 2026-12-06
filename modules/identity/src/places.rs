//! Where a session is (slice 3.7): a coarse place ("Lagos, Nigeria") from
//! an IP-location database, behind the `PlaceFinder` port (the app's DB-IP
//! reader; owner decision 2026-12-06). Looked up at sign-in and when a
//! session connects from somewhere its place doesn't match; the address
//! itself is never kept on the session. A private or unknown address has
//! no place ("Unknown place" in the apps).

use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::store::db;
use crate::{Error, Identity};

/// The `PlaceFinder` port.
pub trait PlaceFinder: Send + Sync + 'static {
    /// `ip`'s place, coarse; `None`: unknown (or private).
    fn place(&self, ip: IpAddr) -> Option<String>;
}

/// Whether `ip` is one no database knows (this machine, a private network).
#[must_use]
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64 // 100.64/10 (CGNAT)
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // unique local
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link local
                || v6.to_ipv4_mapped().is_some_and(|v4| is_private(IpAddr::V4(v4)))
        }
    }
}

/// A finder that knows places by hand (tests).
#[derive(Default)]
pub struct FakePlaces(Mutex<Vec<(IpAddr, String)>>);

impl FakePlaces {
    pub fn set(&self, ip: IpAddr, place: &str) {
        if let Ok(mut known) = self.0.lock() {
            known.retain(|(i, _)| *i != ip);
            known.push((ip, place.to_owned()));
        }
    }
}

impl PlaceFinder for FakePlaces {
    fn place(&self, ip: IpAddr) -> Option<String> {
        let known = self.0.lock().ok()?;
        known.iter().find(|(i, _)| *i == ip).map(|(_, p)| p.clone())
    }
}

impl Identity {
    /// Finds places with `finder` from now on (once, at start).
    pub fn find_places_with(&self, finder: Arc<dyn PlaceFinder>) {
        if self.0.places.set(finder).is_err() {
            tracing::warn!("identity: a place finder was already set");
        }
    }

    /// `ip`'s place, when places are found at all: `None` without a
    /// finder, `Some(None)` for an unknown or private address.
    #[must_use]
    pub fn place_of(&self, ip: IpAddr) -> Option<Option<String>> {
        let finder = self.0.places.get()?;
        Some(if is_private(ip) {
            None
        } else {
            finder.place(ip)
        })
    }

    /// `session` connected from `ip`: its place follows (written only when
    /// it changed). Nothing without a finder.
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn seen_at(&self, session: Uuid, ip: IpAddr) -> Result<bool, Error> {
        let Some(place) = self.place_of(ip) else {
            return Ok(false);
        };
        let moved = sqlx::query!(
            "UPDATE identity.sessions SET place = $2
             WHERE id = $1 AND revoked_at IS NULL AND place IS DISTINCT FROM $2",
            session,
            place
        )
        .execute(self.0.store.pool())
        .await
        .map_err(db)?;
        Ok(moved.rows_affected() == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_have_no_place() {
        for private in [
            "10.1.2.3",
            "192.168.0.1",
            "172.16.5.5",
            "127.0.0.1",
            "100.64.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(is_private(private.parse().unwrap()), "{private}");
        }
        for public in ["8.8.8.8", "102.89.1.1", "2001:4860::8888", "100.128.0.1"] {
            assert!(!is_private(public.parse().unwrap()), "{public}");
        }
    }
}
