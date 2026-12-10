//! Which network this computer reaches the internet through (plan step
//! C5.2), so the app can tell the connection when it changed (the
//! engine's `Lifecycle::NetworkChanged`).
//!
//! **How:** the OS's own routing table, asked with a UDP socket
//! "connected" to a documentation address (RFC 5737's `192.0.2.1`, RFC
//! 3849's `2001:db8::1`): connecting a UDP socket only picks the route and
//! the source address, and sends nothing. The source address is the one
//! of the interface the default route leaves through. Another one
//! (another Wi-Fi, a cable, a VPN, a new lease), or none (no route:
//! offline), or one again, is a new network ([`RouteWatch`]).
//!
//! **Why a probe, polled ([`PROBE_EVERY`]):** the OS's push notifications
//! for this have no safe Rust bindings in the crates the workspace has:
//! Network.framework's `nw_path_monitor` has none (`objc2-network` is a
//! reserved name), and `objc2-system-configuration` marks reachability
//! and dynamic-store callbacks `unsafe`, which the workspace forbids. The
//! probe is plain `std`, the same on Windows and Linux, and costs three
//! system calls a look.
//!
//! **What it misses:** a change that keeps the same source address (two
//! networks handing out the same private address). The heartbeat's
//! silence check still finds a dead connection then, as before.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6, UdpSocket};
use std::time::Duration;

/// How often the app looks at the route.
pub const PROBE_EVERY: Duration = Duration::from_secs(5);

/// RFC 5737's TEST-NET-1: routed as the internet is, never answered.
const V4_PROBE: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 9));

/// RFC 3849's documentation prefix, the same for IPv6.
const V6_PROBE: SocketAddr = SocketAddr::V6(SocketAddrV6::new(
    Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0, 1),
    9,
    0,
    0,
));

/// The source addresses the default routes leave from now (`None`: no
/// route of that family).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Route {
    pub v4: Option<IpAddr>,
    pub v6: Option<IpAddr>,
}

impl Route {
    /// The route now. Sends nothing; a few system calls.
    #[must_use]
    pub fn now() -> Self {
        Self {
            v4: source(V4_PROBE),
            v6: source(V6_PROBE),
        }
    }
}

/// The address a packet to `to` would leave from, if any route reaches it.
fn source(to: SocketAddr) -> Option<IpAddr> {
    let any: SocketAddr = match to {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let socket = UdpSocket::bind(any).ok()?;
    socket.connect(to).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// Tells a new network from the routes looked at, in order: the first is
/// where it starts, each different one after it is a change.
#[derive(Debug, Default)]
pub struct RouteWatch {
    last: Option<Route>,
}

impl RouteWatch {
    /// The route is `now`: true if it isn't the last one seen.
    pub fn changed(&mut self, now: Route) -> bool {
        let changed = self.last.is_some_and(|last| last != now);
        self.last = Some(now);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi(last: u8) -> Route {
        Route {
            v4: Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, last))),
            v6: None,
        }
    }

    #[test]
    fn the_first_look_is_where_it_starts_and_only_a_different_route_counts() {
        let mut watch = RouteWatch::default();
        assert!(!watch.changed(wifi(20)), "where it starts");
        assert!(!watch.changed(wifi(20)));
        assert!(watch.changed(wifi(31)), "another address");
        assert!(!watch.changed(wifi(31)));
        let with_v6 = Route {
            v6: Some(IpAddr::V6(Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 7))),
            ..wifi(31)
        };
        assert!(watch.changed(with_v6), "a new family");
    }

    #[test]
    fn losing_the_route_and_finding_one_are_changes() {
        let mut watch = RouteWatch::default();
        watch.changed(wifi(20));
        assert!(watch.changed(Route::default()), "offline");
        assert!(!watch.changed(Route::default()));
        assert!(watch.changed(wifi(20)), "back, even the same");
    }

    /// The probe reads this computer's route: whatever it is (none on a
    /// machine with no network), never an unspecified address, and each
    /// of its own family.
    #[test]
    fn the_route_now_is_a_real_address_or_none() {
        let route = Route::now();
        for ip in [route.v4, route.v6].into_iter().flatten() {
            assert!(!ip.is_unspecified(), "{ip}");
        }
        assert!(route.v4.is_none_or(|ip| ip.is_ipv4()));
        assert!(route.v6.is_none_or(|ip| ip.is_ipv6()));
    }
}
