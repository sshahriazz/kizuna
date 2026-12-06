//! Who listens where: the channels a run uses (the first few of each
//! workspace with someone connected), their subscribers, and the server's
//! address. Shared by `run` and `soak`.

use anyhow::{Result, bail};
use uuid::Uuid;

use crate::population::Population;
use crate::session::Target;

/// The channels in play and who listens to each.
pub struct Layout {
    /// Channel number → id.
    pub channels: Vec<Uuid>,
    /// Channel number → the sessions subscribed.
    pub subscribers: Vec<Vec<usize>>,
    /// Session → (channel number, id).
    pub per_session: Vec<Vec<(usize, Uuid)>>,
    pub workspaces: usize,
}

pub fn layout(p: &Population, connections: usize, per_workspace: usize) -> Layout {
    let mut l = Layout {
        channels: Vec::new(),
        subscribers: Vec::new(),
        per_session: vec![Vec::new(); connections],
        workspaces: 0,
    };
    for w in &p.workspaces {
        let members: Vec<usize> = (w.first..w.first + w.members)
            .filter(|&i| i < connections)
            .collect();
        if members.is_empty() {
            continue;
        }
        l.workspaces += 1;
        let take = w
            .channels
            .len()
            .min(per_workspace)
            .min(kizuna_contract_messaging::SUBSCRIBE_MAX);
        for &id in &w.channels[..take] {
            let n = l.channels.len();
            l.channels.push(id);
            l.subscribers.push(members.clone());
            for &s in &members {
                l.per_session[s].push((n, id));
            }
        }
    }
    l
}

/// The `ws://` URL and `host:port` of a plain-HTTP server.
pub fn target(server: &str) -> Result<Target> {
    let Some(rest) = server.trim_end_matches('/').strip_prefix("http://") else {
        bail!(
            "--server must be http://host:port (a local server, no TLS: ADR 037 measures plain WebSocket)"
        );
    };
    Ok(Target {
        url: format!("ws://{rest}{}", kizuna_contract_envelope::WS_PATH),
        addr: rest.to_owned(),
    })
}

/// The busiest session's send rate.
#[allow(clippy::cast_precision_loss)] // small counts
pub fn busiest_sender(l: &Layout, rate: f64) -> f64 {
    let per_channel = rate / l.channels.len().max(1) as f64;
    let mut each = vec![0.0; l.per_session.len()];
    for subs in &l.subscribers {
        for &s in subs {
            each[s] += per_channel / subs.len() as f64;
        }
    }
    each.into_iter().fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::population::{Person, VERSION, Workspace};

    fn population(sizes: &[usize], channels: usize) -> Population {
        let mut first = 0;
        let workspaces = sizes
            .iter()
            .map(|&members| {
                let w = Workspace {
                    id: Uuid::now_v7(),
                    channels: (0..channels).map(|_| Uuid::now_v7()).collect(),
                    first,
                    members,
                };
                first += members;
                w
            })
            .collect();
        Population {
            version: VERSION,
            tag: "t".into(),
            people: (0..first)
                .map(|_| Person {
                    principal: Uuid::now_v7(),
                    token: String::new(),
                })
                .collect(),
            workspaces,
        }
    }

    #[test]
    fn sessions_hear_their_workspace_channels_only() {
        let p = population(&[3, 3, 3], 2);
        let l = layout(&p, 5, 1);
        assert_eq!(l.workspaces, 2, "the third workspace has nobody connected");
        assert_eq!(
            l.channels,
            [p.workspaces[0].channels[0], p.workspaces[1].channels[0]]
        );
        assert_eq!(l.subscribers, [vec![0, 1, 2], vec![3, 4]]);
        assert_eq!(l.per_session[4], [(1, p.workspaces[1].channels[0])]);
        let l = layout(&p, 9, 5);
        assert_eq!(l.channels.len(), 6);
        assert_eq!(l.per_session[0].len(), 2);
    }

    #[test]
    fn the_busiest_sender_bounds_the_rate() {
        let p = population(&[2], 1);
        let l = layout(&p, 2, 1);
        assert!((busiest_sender(&l, 4.0) - 2.0).abs() < 1e-9);
        let p = population(&[50; 100], 2);
        let l = layout(&p, 5_000, 2);
        assert!((busiest_sender(&l, 200.0) - 0.04).abs() < 1e-9);
    }

    #[test]
    fn only_plain_http_servers() {
        let t = target("http://127.0.0.1:7400/").unwrap();
        assert_eq!(t.url, "ws://127.0.0.1:7400/ws");
        assert_eq!(t.addr, "127.0.0.1:7400");
        assert!(target("https://kizuna-dev.bitbound.app").is_err());
    }
}
