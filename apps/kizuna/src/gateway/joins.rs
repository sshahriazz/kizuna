//! Joining from Discover (slice 4.8) is limited per account and per
//! address, across all of their sessions on this node (workspace kinds
//! §6: open joining is how a spammer would get in everywhere at once). A
//! session's own command class still applies first.
//!
//! TODO(cluster): per node, as the IP connection limits are.

use std::net::IpAddr;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use governor::clock::{Clock as _, DefaultClock};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use uuid::Uuid;

/// Joins an account may make an hour, and at once.
pub const ACCOUNT_PER_HOUR: u32 = 10;
pub const ACCOUNT_BURST: u32 = 5;
/// Joins from one address an hour (several people may share it), and at
/// once.
pub const ADDRESS_PER_HOUR: u32 = 30;
pub const ADDRESS_BURST: u32 = 10;

fn per_hour(n: u32, burst: u32) -> Quota {
    let n = NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN);
    let burst = NonZeroU32::new(burst).unwrap_or(NonZeroU32::MIN);
    Quota::per_hour(n).allow_burst(burst)
}

/// The join buckets, keyed by account and by address.
pub struct JoinLimits {
    accounts: DefaultKeyedRateLimiter<Uuid>,
    addresses: DefaultKeyedRateLimiter<IpAddr>,
    checks: AtomicU64,
}

impl Default for JoinLimits {
    fn default() -> Self {
        Self {
            accounts: RateLimiter::keyed(per_hour(ACCOUNT_PER_HOUR, ACCOUNT_BURST)),
            addresses: RateLimiter::keyed(per_hour(ADDRESS_PER_HOUR, ADDRESS_BURST)),
            checks: AtomicU64::new(0),
        }
    }
}

impl JoinLimits {
    /// Takes one join for `principal` from `ip`.
    ///
    /// # Errors
    /// How long until they may join again.
    pub fn take(&self, principal: Uuid, ip: IpAddr) -> Result<(), Duration> {
        // Forget idle keys now and then, so the tables stay small.
        if self.checks.fetch_add(1, Ordering::Relaxed) % 1024 == 1023 {
            self.accounts.retain_recent();
            self.addresses.retain_recent();
        }
        let now = DefaultClock::default().now();
        self.addresses
            .check_key(&ip)
            .map_err(|not_until| not_until.wait_time_from(now))?;
        self.accounts
            .check_key(&principal)
            .map_err(|not_until| not_until.wait_time_from(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_are_limited_per_account_and_per_address() {
        let limits = JoinLimits::default();
        let (ada, bo) = (Uuid::now_v7(), Uuid::now_v7());
        let (home, cafe): (IpAddr, IpAddr) =
            ("192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap());
        for _ in 0..ACCOUNT_BURST {
            assert!(limits.take(ada, home).is_ok());
        }
        assert!(limits.take(ada, cafe).is_err(), "the account is spent");
        assert!(limits.take(bo, home).is_ok(), "another account is not");
        let limits = JoinLimits::default();
        for _ in 0..ADDRESS_BURST {
            assert!(limits.take(Uuid::now_v7(), home).is_ok());
        }
        assert!(
            limits.take(Uuid::now_v7(), home).is_err(),
            "the address is spent"
        );
    }
}
