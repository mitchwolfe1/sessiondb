use crate::config;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sessiondb_types::Harness;
use sqlx::{Connection, Row, sqlite::SqliteConnectOptions};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader},
    path::{Component, Path, PathBuf},
    time::Duration,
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

    #[cfg(test)]
    pub fn classify(&self, harness: Harness, reader: impl BufRead) -> io::Result<Eligibility> {
        self.classify_for_path(harness, "", reader, &HashMap::new())
    }

    pub fn classify_for_path(
        &self,
        harness: Harness,
        relative: &str,
        reader: impl BufRead,
        antigravity_workspaces: &HashMap<String, Vec<PathBuf>>,
    ) -> io::Result<Eligibility> {
        if !self.active() {
            return Ok(Eligibility::Share);
        }
        if let Some(cwd) =
            sessiondb_adapters::launch_directory(harness, reader)?.filter(|p| p.is_absolute())
        {
            return Ok(self.classify_directories(std::slice::from_ref(&cwd)));
        }
        if harness == Harness::Antigravity
            && let Some(id) = sessiondb_adapters::antigravity_conversation_id(relative)
            && let Some(workspaces) = antigravity_workspaces.get(id)
        {
            return Ok(self.classify_directories(workspaces));
        }
        Ok(Eligibility::Unknown)
    }

    pub fn classify_directories(&self, directories: &[PathBuf]) -> Eligibility {
        if !self.active() {
            return Eligibility::Share;
        }
        if directories.is_empty() {
            return Eligibility::Unknown;
        }
        let matches = |cwd: &Path| self.directories.iter().any(|dir| cwd.starts_with(dir));
        let mut all_absolute = true;
        for cwd in directories {
            if !cwd.is_absolute() {
                all_absolute = false;
                continue;
            }
            if matches(&normalized(cwd)) || matches(&resolved(cwd)) {
                return Eligibility::Excluded;
            }
        }
        if all_absolute {
            Eligibility::Share
        } else {
            Eligibility::Unknown
        }
    }
}

/// Load Antigravity conversation workspace directories from sibling local store
/// metadata (`conversation_summaries.db`, `history.jsonl`, and subagent descriptors).
/// Missing or unreadable metadata simply leaves those conversations unresolved, so
/// active directory exclusions fail closed until workspace metadata is available.
pub async fn load_antigravity_workspaces(brain_root: &Path) -> HashMap<String, Vec<PathBuf>> {
    let mut map: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let app_dir = brain_root.parent();
    if let Some(db_path) = app_dir
        .map(|dir| dir.join("conversation_summaries.db"))
        .filter(|path| path.is_file())
    {
        let options = SqliteConnectOptions::new()
            .filename(&db_path)
            .read_only(true)
            .busy_timeout(Duration::from_secs(2));
        if let Ok(mut conn) = sqlx::SqliteConnection::connect_with(&options).await {
            if let Ok(rows) = sqlx::query(
                "SELECT conversation_id, workspace_uris FROM conversation_summaries WHERE workspace_uris <> ''",
            )
            .fetch_all(&mut conn)
            .await
            {
                for row in rows {
                    let Ok(id) = row.try_get::<String, _>("conversation_id") else {
                        continue;
                    };
                    let Ok(raw_uris) = row.try_get::<String, _>("workspace_uris") else {
                        continue;
                    };
                    if let Ok(uris) = serde_json::from_str::<Vec<String>>(&raw_uris) {
                        for uri in uris {
                            if let Some(path) = parse_workspace_path(&uri) {
                                push_unique(map.entry(id.clone()).or_default(), path);
                            }
                        }
                    }
                }
            }
            let _ = conn.close().await;
        }
    }
    let brain = brain_root.to_path_buf();
    let history = app_dir.map(|dir| dir.join("history.jsonl"));
    let extra = tokio::task::spawn_blocking(move || {
        let mut extra: HashMap<String, Vec<PathBuf>> = HashMap::new();
        if let Some(history_path) = history.filter(|path| path.is_file())
            && let Ok(file) = std::fs::File::open(history_path)
        {
            for line in BufReader::new(file).lines().map_while(Result::ok) {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                if let (Some(id), Some(ws)) = (
                    value.get("conversationId").and_then(|v| v.as_str()),
                    value.get("workspace").and_then(|v| v.as_str()),
                ) && let Some(path) = parse_workspace_path(ws)
                {
                    push_unique(extra.entry(id.to_owned()).or_default(), path);
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(&brain) {
            for entry in entries.flatten() {
                let subagents = entry.path().join(".system_generated").join("subagents");
                let Ok(files) = std::fs::read_dir(subagents) else {
                    continue;
                };
                for descriptor in files.flatten() {
                    let path = descriptor.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("json") {
                        continue;
                    }
                    let Ok(bytes) = std::fs::read(&path) else {
                        continue;
                    };
                    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                        continue;
                    };
                    let Some(id) = value.get("conversationId").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let Some(uris) = value.get("workspaceUris").and_then(|v| v.as_array()) else {
                        continue;
                    };
                    for uri in uris.iter().filter_map(|v| v.as_str()) {
                        if let Some(ws) = parse_workspace_path(uri) {
                            push_unique(extra.entry(id.to_owned()).or_default(), ws);
                        }
                    }
                }
            }
        }
        extra
    })
    .await
    .unwrap_or_default();
    for (id, paths) in extra {
        let entry = map.entry(id).or_default();
        for path in paths {
            push_unique(entry, path);
        }
    }
    map
}

fn parse_workspace_path(raw: &str) -> Option<PathBuf> {
    if raw.starts_with("file://") {
        url::Url::parse(raw).ok()?.to_file_path().ok()
    } else if !raw.is_empty() {
        Some(PathBuf::from(raw))
    } else {
        None
    }
}

fn push_unique(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !paths.contains(&path) {
        paths.push(path);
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
    if matches!(name.to_str(), Some("agy" | "antigravity")) {
        bail!(
            "private sessions are not supported for Antigravity yet because agy does not expose an isolated transcript store without redirecting HOME; use `sessiondb sync exclude <dir>` instead"
        );
    }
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
        Harness::Antigravity => unreachable!("rejected above"),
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
        Harness::Antigravity => unreachable!("rejected above"),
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
        Harness::Antigravity => unreachable!("rejected above"),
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
            let agy = json!({"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","workspace":cwd});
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
            assert_eq!(classify(&rules, Harness::Antigravity, &[agy]), expected);
        }
        for harness in [
            Harness::Codex,
            Harness::Claude,
            Harness::Pi,
            Harness::Antigravity,
        ] {
            assert_eq!(
                classify(&rules, harness, &[json!({"type":"message"})]),
                Eligibility::Unknown
            );
            assert_eq!(
                classify(&LaunchRules::default(), harness, &[]),
                Eligibility::Share
            );
        }
        let workspaces = HashMap::from([
            (
                "public-id".to_owned(),
                vec![tmp.path().join("personal-work")],
            ),
            (
                "mixed-id".to_owned(),
                vec![tmp.path().join("personal-work"), personal.join("secret")],
            ),
        ]);
        assert_eq!(
            rules
                .classify_for_path(
                    Harness::Antigravity,
                    "public-id/.system_generated/logs/transcript_full.jsonl",
                    Cursor::new("{\"type\":\"USER_INPUT\"}\n"),
                    &workspaces,
                )
                .unwrap(),
            Eligibility::Share
        );
        assert_eq!(
            rules
                .classify_for_path(
                    Harness::Antigravity,
                    "mixed-id/.system_generated/logs/transcript_full.jsonl",
                    Cursor::new("{\"type\":\"USER_INPUT\"}\n"),
                    &workspaces,
                )
                .unwrap(),
            Eligibility::Excluded
        );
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
