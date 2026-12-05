//! The guard in front of everything that writes to a database: `loadgen`
//! only ever seeds a local (or CI) Postgres. A URL whose host isn't this
//! machine is refused unless the operator says, in so many words, that it
//! is a test database (`--i-know-this-is-a-test-database`).

use anyhow::{Result, bail};

/// Hosts that are this machine.
const LOCAL_HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "::1", "[::1]"];

/// The host of a `postgres://` URL, or `None` for a Unix socket (no host,
/// or a `host=/path` parameter).
fn host(url: &str) -> Result<Option<String>> {
    let Some(rest) = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
    else {
        bail!("not a postgres:// URL");
    };
    let (authority, query) = match rest.split_once('/') {
        Some((a, path)) => (a, path.split_once('?').map_or("", |(_, q)| q)),
        None => match rest.split_once('?') {
            Some((a, q)) => (a, q),
            None => (rest, ""),
        },
    };
    // A `host=` parameter wins over the authority (libpq's rule).
    if let Some(param) = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("host="))
        .filter(|h| !h.is_empty())
    {
        return Ok((!param.starts_with('/') && !param.starts_with("%2F")).then(|| param.to_owned()));
    }
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if host_port.is_empty() {
        return Ok(None);
    }
    let host = if host_port.starts_with('[') {
        host_port
            .split_once(']')
            .map_or(host_port, |(h, _)| h)
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    Ok(Some(host.to_ascii_lowercase()))
}

/// Whether `url` names a database on this machine.
///
/// # Errors
/// Not a `postgres://` URL.
pub fn is_local(url: &str) -> Result<bool> {
    Ok(host(url)?.is_none_or(|h| LOCAL_HOSTS.contains(&h.as_str())))
}

/// Refuses `url` unless it is local or `acknowledged`.
///
/// # Errors
/// A remote database without the acknowledgement, or not a URL.
pub fn check(url: &str, acknowledged: bool) -> Result<()> {
    if is_local(url)? || acknowledged {
        return Ok(());
    }
    bail!(
        "refusing to write to a database that isn't on this machine; loadgen seeds test data \
         only. If this really is a throwaway test database, pass --i-know-this-is-a-test-database"
    )
}

/// The database name of `url` (its path), checked to be a plain
/// identifier: it ends up in `CREATE DATABASE`.
///
/// # Errors
/// No name, or one that isn't `[a-z0-9_]+`.
pub fn database_name(url: &str) -> Result<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let name = rest
        .split_once('/')
        .map(|(_, path)| path.split('?').next().unwrap_or_default())
        .unwrap_or_default();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        bail!("the database URL must name a database of a-z, 0-9 and _ (got {name:?})");
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_machine_is_local() {
        for local in [
            "postgres://localhost:5432/postgres",
            "postgres://postgres@localhost:5432/kizuna_loadgen",
            "postgresql://u:p@127.0.0.1/x",
            "postgres://[::1]:5432/x",
            "postgres:///x",
            "postgres:///x?host=/tmp",
            "postgres://LOCALHOST/x",
        ] {
            assert!(is_local(local).unwrap(), "{local}");
        }
        for remote in [
            "postgres://kizuna_app@db-dev.bitbound.app:443/kizuna_dev?sslmode=verify-full",
            "postgres://10.0.0.5/x",
            "postgres://localhost.evil.example/x",
            "postgres:///x?host=db.example",
            "postgres://u@localhost/x?host=db.example",
        ] {
            assert!(!is_local(remote).unwrap(), "{remote}");
        }
        assert!(is_local("mysql://localhost/x").is_err());
    }

    #[test]
    fn remote_databases_need_the_acknowledgement() {
        let remote = "postgres://db.example/kizuna";
        assert!(check(remote, false).is_err());
        assert!(check(remote, true).is_ok());
        assert!(check("postgres://localhost/kizuna", false).is_ok());
    }

    #[test]
    fn database_names_are_plain_identifiers() {
        assert_eq!(
            database_name("postgres://localhost:5432/kizuna_loadgen?sslmode=disable").unwrap(),
            "kizuna_loadgen"
        );
        for bad in [
            "postgres://localhost:5432",
            "postgres://localhost/",
            "postgres://localhost/x;drop",
            "postgres://localhost/Upper",
        ] {
            assert!(database_name(bad).is_err(), "{bad}");
        }
    }
}
