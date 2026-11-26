use crate::config;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sessiondb_types::Harness;
use std::{
    io::{self, BufRead},
    path::{Component, Path, PathBuf},
};

pub const PRIVATE_STORE: &str = ".sessiondb-private";

pub fn private_store(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == PRIVATE_STORE)
}

fn normalized(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => (),
            _ => result.push(part.as_os_str()),
        }
    }
    result
}

// Resolve existing symlinks even when the final workspace no longer exists.
fn resolved(path: &Path) -> PathBuf {
    for prefix in path.ancestors() {
        if let Ok(real) = prefix.canonicalize() {
            return normalized(&real.join(path.strip_prefix(prefix).expect("ancestor of path")));
        }
    }
    normalized(path)
}

pub fn command_directory(path: &Path) -> Result<PathBuf> {
    let absolute = std::env::current_dir()?.join(config::expand(path)?);
    Ok(
        if absolute.components().any(|c| c == Component::ParentDir) {
            resolved(&absolute)
        } else {
            normalized(&absolute)
        },
    )
}

pub fn configured_directory(path: &Path) -> Result<PathBuf> {
    let expanded = config::expand(path)?;
    if !expanded.is_absolute() {
        bail!(
            "sync.exclude_dirs requires an absolute or home-relative directory: {}",
            path.display()
        );
    }
    Ok(expanded)
}

/// Retain both names for a linked launch directory across later moves or removals.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum ExcludedDirectory {
    Path(PathBuf),
    Link { path: PathBuf, target: PathBuf },
}

impl ExcludedDirectory {
    pub fn new(path: PathBuf) -> Self {
        let target = resolved(&path);
        if target == path {
            Self::Path(path)
        } else {
            Self::Link { path, target }
        }
    }

    pub fn path(&self) -> &PathBuf {
        match self {
            Self::Path(p) | Self::Link { path: p, .. } => p,
        }
    }

    pub fn roots(&self) -> impl Iterator<Item = &PathBuf> {
        let target = match self {
            Self::Path(_) => None,
            Self::Link { target, .. } => Some(target),
        };
        std::iter::once(self.path()).chain(target)
    }
}

#[derive(Default)]
pub struct LaunchRules {
    directories: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eligibility {
    Share,
    Excluded,
    Unknown,
}

impl LaunchRules {
    pub fn new<'a>(paths: impl IntoIterator<Item = &'a PathBuf>) -> Result<Self> {
        let mut directories = Vec::new();
        for path in paths {
            let path = configured_directory(path)?;
            directories.extend([normalized(&path), resolved(&path)]);
        }
        directories.sort();
        directories.dedup();
        Ok(Self { directories })
    }

    pub fn active(&self) -> bool {
        !self.directories.is_empty()
    }

    pub fn classify(&self, harness: Harness, reader: impl BufRead) -> io::Result<Eligibility> {
        if !self.active() {
            return Ok(Eligibility::Share);
        }
        let Some(cwd) =
            sessiondb_adapters::launch_directory(harness, reader)?.filter(|p| p.is_absolute())
        else {
            return Ok(Eligibility::Unknown);
        };
        let matches = |cwd: &Path| self.directories.iter().any(|dir| cwd.starts_with(dir));
        Ok(if matches(&normalized(&cwd)) || matches(&resolved(&cwd)) {
            Eligibility::Excluded
        } else {
            Eligibility::Share
        })
    }
}

#[cfg(unix)]
pub fn launch(command: &[std::ffi::OsString]) -> Result<()> {
    use std::{
        env,
        os::unix::{fs::symlink, process::CommandExt},
        process::Command,
    };
    let (name, args) = command
        .split_first()
        .context("specify codex, claude or pi")?;
    let harness: Harness = name
        .to_str()
        .and_then(|s| s.parse().ok())
        .context("private supports codex, claude or pi")?;
    let home = directories::BaseDirs::new().context("home directory unavailable")?;
    let (variable, default, settings): (_, _, &[&str]) = match harness {
        Harness::Codex => (
            "CODEX_HOME",
            ".codex",
            &[
                "config.toml",
                "auth.json",
                "auth.lock",
                "auth.json.lock",
                ".credentials.json",
                "AGENTS.md",
                "skills",
                "rules",
                "hooks",
                "plugins",
            ],
        ),
        Harness::Claude => (
            "CLAUDE_CONFIG_DIR",
            ".claude",
            &[
                "settings.json",
                "settings.local.json",
                ".credentials.json",
                "CLAUDE.md",
                "skills",
                "agents",
                "commands",
                "hooks",
                "plugins",
            ],
        ),
        Harness::Pi => ("PI_CODING_AGENT_DIR", ".pi/agent", &[]),
    };
    let normal = env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| home.home_dir().join(default));
    let normal = std::path::absolute(normal)?;
    let store = if normal.file_name().is_some_and(|n| n == PRIVATE_STORE) {
        normal.clone()
    } else {
        normal.join(PRIVATE_STORE)
    };
    if harness == Harness::Codex
        && args
            .iter()
            .any(|a| a == "--remote" || a.as_encoded_bytes().starts_with(b"--remote="))
    {
        bail!("private sessions require a local Codex server");
    }
    // Refuse a redirected native store before starting the harness.
    if store.is_symlink() {
        bail!("private store must be a directory, not a symlink");
    }
    config::private_dir(&store)?;
    let store = store.canonicalize()?;
    for child in match harness {
        Harness::Codex => &["sessions", "archived_sessions"][..],
        Harness::Claude => &["projects"][..],
        Harness::Pi => &[][..],
    } {
        if store.join(child).is_symlink() {
            bail!("private transcript directory must not be a symlink");
        }
    }
    if normal != store {
        for &setting in settings {
            let source = normal.join(setting);
            if source.try_exists()? || matches!(setting, "auth.lock" | "auth.json.lock") {
                match symlink(&source, store.join(setting)) {
                    Ok(()) => (),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(e).context("link existing harness settings"),
                }
            }
        }
    }
    let mut child = Command::new(name);
    match harness {
        Harness::Codex => {
            let sqlite_home = toml::Value::String(
                store
                    .to_str()
                    .context("private Codex home must be UTF-8")?
                    .to_owned(),
            );
            child
                .env(variable, &store)
                .env("CODEX_SQLITE_HOME", &store)
                .arg("-c")
                .arg(format!("sqlite_home={sqlite_home}"));
        }
        Harness::Claude => {
            child.env(variable, &store);
            if env::var_os("CLAUDE_SECURESTORAGE_CONFIG_DIR").is_none() {
                child.env("CLAUDE_SECURESTORAGE_CONFIG_DIR", &normal);
            }
        }
        Harness::Pi => {
            check_pi_session_paths(args, &store)?;
            child
                .env("PI_CODING_AGENT_SESSION_DIR", &store)
                .arg("--session-dir")
                .arg(&store);
        }
    }
    let error = child.args(args).exec();
    Err(error).with_context(|| format!("start private {harness}"))
}

#[cfg(unix)]
fn check_pi_session_paths(args: &[std::ffi::OsString], store: &Path) -> Result<()> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let Some(option) = arg.to_str() else { continue };
        let (name, inline) = option
            .split_once('=')
            .map_or((option, None), |(name, value)| (name, Some(value)));
        if !matches!(name, "--session" | "--session-dir") {
            continue;
        }
        let value = inline
            .or_else(|| args.next()?.to_str())
            .context("expected a session ID or path")?;
        // Pi resolves IDs within the selected store and opens path arguments directly.
        if name == "--session" && !value.contains(['/', '\\']) && !value.ends_with(".jsonl") {
            continue;
        }
        let path = std::path::absolute(config::expand(Path::new(value))?)?;
        if !resolved(&path).starts_with(store) {
            bail!("{name} points outside the private Pi store");
        }
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn launch(_: &[std::ffi::OsString]) -> Result<()> {
    bail!("private harness launches require Linux or macOS")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, io::Cursor};

    fn classify(
        rules: &LaunchRules,
        harness: Harness,
        records: &[serde_json::Value],
    ) -> Eligibility {
        let text = records.iter().map(|r| format!("{r}\n")).collect::<String>();
        rules.classify(harness, Cursor::new(text)).unwrap()
    }

    #[test]
    fn launch_metadata_for_each_harness_uses_directory_boundaries() {
        let tmp = tempfile::tempdir().unwrap();
        let personal = tmp.path().join("personal");
        let client = tmp.path().join("client");
        let rules = LaunchRules::new(&[personal.clone(), client.clone()]).unwrap();
        for (cwd, expected) in [
            (personal.clone(), Eligibility::Excluded),
            (client.join("nested"), Eligibility::Excluded),
            (tmp.path().join("personal-work"), Eligibility::Share),
            (
                tmp.path().join("sibling/../personal/deleted"),
                Eligibility::Excluded,
            ),
        ] {
            let codex = json!({"type":"session_meta","payload":{"cwd":cwd}});
            let pi = json!({"type":"session","cwd":cwd});
            let meta = json!({"type":"file-history-snapshot","snapshot":{"cwd":personal}});
            let first = json!({"type":"user","cwd":cwd});
            let later = json!({"type":"assistant","cwd":personal});
            assert_eq!(
                classify(&rules, Harness::Codex, &[codex, later.clone()]),
                expected
            );
            assert_eq!(
                classify(&rules, Harness::Pi, &[pi, later.clone()]),
                expected
            );
            assert_eq!(
                classify(&rules, Harness::Claude, &[meta, first, later]),
                expected
            );
        }
        for harness in [Harness::Codex, Harness::Claude, Harness::Pi] {
            assert_eq!(
                classify(&rules, harness, &[json!({"type":"message"})]),
                Eligibility::Unknown
            );
            assert_eq!(
                classify(&LaunchRules::default(), harness, &[]),
                Eligibility::Share
            );
        }
        #[cfg(unix)]
        {
            fs::create_dir(&personal).unwrap();
            let alias = tmp.path().join("alias");
            std::os::unix::fs::symlink(&personal, &alias).unwrap();
            for (rule, cwd) in [
                (&alias, personal.join("gone")),
                (&personal, alias.join("gone")),
            ] {
                let rules = LaunchRules::new(std::slice::from_ref(rule)).unwrap();
                assert_eq!(
                    classify(&rules, Harness::Pi, &[json!({"type":"session","cwd":cwd})]),
                    Eligibility::Excluded
                );
            }
            let mut config = crate::config::FileConfig::default();
            config
                .sync
                .exclude_dirs
                .push(ExcludedDirectory::new(alias.clone()));
            let saved = toml::to_string(&config.sync).unwrap();
            let decoded: crate::config::SyncOptions = toml::from_str(&saved).unwrap();
            fs::remove_file(&alias).unwrap();
            let rules = LaunchRules::new(
                decoded
                    .exclude_dirs
                    .iter()
                    .flat_map(ExcludedDirectory::roots),
            )
            .unwrap();
            for cwd in [alias, personal] {
                assert_eq!(
                    classify(&rules, Harness::Pi, &[json!({"type":"session","cwd":cwd})]),
                    Eligibility::Excluded
                );
            }
        }
        assert!(LaunchRules::new(&[PathBuf::from("relative")]).is_err());
    }
}
