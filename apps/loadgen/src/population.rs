//! The seeded population, as `seed` writes it and `run` reads it: who the
//! people are (with a session token each), which workspace each is in and
//! that workspace's channels.
//!
//! People are numbered; workspace `w` holds the people `first .. first +
//! members`. The file holds session tokens of throwaway test people, so it
//! is written readable by its owner only, and never belongs in the repo.

use std::path::Path;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The file format's version.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Population {
    pub version: u32,
    /// Random, per seed: the people's subjects and usernames carry it.
    pub tag: String,
    pub people: Vec<Person>,
    pub workspaces: Vec<Workspace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub principal: Uuid,
    /// The session token (`Hello.session_token`).
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: Uuid,
    /// #general first, then the template's other channels, then any extra.
    pub channels: Vec<Uuid>,
    /// The first person in it (its owner).
    pub first: usize,
    pub members: usize,
}

impl Population {
    /// Reads `path`.
    ///
    /// # Errors
    /// Missing, unreadable, another version, or inconsistent.
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| {
            format!(
                "reading {} (seed a population first: loadgen seed)",
                path.display()
            )
        })?;
        let population: Self =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        if population.version != VERSION {
            bail!(
                "{} is version {}, this loadgen reads {VERSION}: seed again",
                path.display(),
                population.version
            );
        }
        population.check()?;
        Ok(population)
    }

    /// Writes it to `path`, readable by its owner only.
    ///
    /// # Errors
    /// The file can't be written.
    pub fn write(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let json = serde_json::to_vec_pretty(self)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options
            .open(path)
            .with_context(|| format!("writing {}", path.display()))?;
        std::io::Write::write_all(&mut file, &json)
            .with_context(|| format!("writing {}", path.display()))
    }

    /// Every person in exactly one workspace, every workspace with a channel.
    fn check(&self) -> Result<()> {
        let mut next = 0;
        for w in &self.workspaces {
            if w.first != next || w.members == 0 || w.channels.is_empty() {
                bail!("the population file is inconsistent: seed again");
            }
            next += w.members;
        }
        if next != self.people.len() {
            bail!("the population file is inconsistent: seed again");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Population {
        let ws = |first, members| Workspace {
            id: Uuid::now_v7(),
            channels: vec![Uuid::now_v7(), Uuid::now_v7()],
            first,
            members,
        };
        Population {
            version: VERSION,
            tag: "abc123".into(),
            people: (0..5)
                .map(|i| Person {
                    principal: Uuid::now_v7(),
                    token: format!("t{i}"),
                })
                .collect(),
            workspaces: vec![ws(0, 3), ws(3, 2)],
        }
    }

    #[test]
    fn round_trips_readable_by_its_owner_only() {
        let dir = std::env::temp_dir().join(format!("loadgen-{}", Uuid::now_v7().simple()));
        let path = dir.join("population.json");
        let p = sample();
        p.write(&path).unwrap();
        assert_eq!(Population::read(&path).unwrap(), p);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_inconsistent_file_is_refused() {
        let mut p = sample();
        assert!(p.check().is_ok());
        p.workspaces[1].members = 3;
        assert!(p.check().is_err());
        let mut p = sample();
        p.workspaces[0].channels.clear();
        assert!(p.check().is_err());
    }
}
