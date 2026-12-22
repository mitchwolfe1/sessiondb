use crate::{
    config::{ConfiguredSource, FileStamp, SyncOptions, expand, private_dir},
    privacy::{self, Eligibility, LaunchRules},
    state::{LocalState, Pending},
};
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::Serialize;
use sessiondb_client::Client;
use sessiondb_types::{
    FileUpload, Harness, ListOptions, MemberHandle, ServerInfo, Source, SourceCreate, SourceFile,
    SourceMemberUpdate,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::OpenOptions,
    io::{BufReader, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub async fn ensure_source(
    client: &Client,
    state: &LocalState,
    device: &str,
    member: Option<&MemberHandle>,
    configured: &ConfiguredSource,
) -> Result<Source> {
    let root = expand(&configured.root)?;
    if privacy::private_store(&root)
        || root
            .canonicalize()
            .is_ok_and(|p| privacy::private_store(&p))
    {
        bail!("private harness stores cannot be registered for sync");
    }
    let configured_root = root.to_str().context("native store root must be UTF-8")?;
    if let Some(id) = state
        .registration(
            client.server(),
            device,
            configured.harness.as_str(),
            configured_root,
        )
        .await?
    {
        match client.source(id).await {
            Ok(source) => return attribute_source(client, source, member).await,
            Err(sessiondb_client::Error::Problem(p)) if p.status == 404 => {}
            Err(e) => return Err(e.into()),
        }
    }
    let root = root
        .canonicalize()
        .context("native store root does not exist")?;
    if !root.is_dir() {
        bail!("native store root must be a directory");
    }
    let root = root.to_str().context("native store root must be UTF-8")?;
    let mut options = ListOptions::default();
    let source =
        loop {
            let page = client.sources(&options).await?;
            if let Some(source) = page.data.into_iter().find(|s| {
                s.harness == configured.harness && s.device_label == device && s.root == root
            }) {
                break source;
            }
            if page.next_cursor.is_some() {
                options.cursor = page.next_cursor;
            } else {
                match client
                    .create_source(&SourceCreate {
                        harness: configured.harness,
                        member: member.cloned(),
                        device_label: device.into(),
                        root: root.into(),
                    })
                    .await
                {
                    Ok(source) => break source,
                    // A concurrent registration won. Re-read its actual member.
                    Err(sessiondb_client::Error::Problem(p)) if p.code == "source_exists" => {
                        options.cursor = None
                    }
                    Err(error) => return Err(error.into()),
                }
            }
        };
    let source = attribute_source(client, source, member).await?;
    state.register(client.server(), device, &source).await?;
    Ok(source)
}

async fn attribute_source(
    client: &Client,
    source: Source,
    member: Option<&MemberHandle>,
) -> Result<Source> {
    let Some(member) = member else {
        return Ok(source);
    };
    match source.member.as_deref() {
        Some(current) if current == member.as_str() => Ok(source),
        Some(current) => bail!(
            "source {} is attributed to {current}, but this client is configured for {}. Check the device label and registered store before syncing",
            source.id,
            member.as_str()
        ),
        None => Ok(client
            .set_source_member(
                source.id,
                &SourceMemberUpdate {
                    member: member.clone(),
                    expected_member: None,
                },
            )
            .await?),
    }
}
pub fn lock(directory: &Path) -> Result<std::fs::File> {
    private_dir(directory)?;
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(directory.join("sync.lock"))?;
    file.try_lock()
        .context("another sync process is using this state directory")?;
    Ok(file)
}
async fn remote_files(client: &Client, source: Uuid) -> Result<HashMap<String, SourceFile>> {
    let mut options = ListOptions {
        limit: Some(200),
        ..Default::default()
    };
    let mut result = HashMap::new();
    loop {
        let page = client.source_files(source, &options).await?;
        for file in page.data {
            result.insert(file.path.clone(), file);
        }
        if page.next_cursor.is_none() {
            return Ok(result);
        }
        options.cursor = page.next_cursor;
    }
}

#[derive(Default, Serialize)]
pub struct SourceReport {
    pub source_id: Uuid,
    pub accepted_files: usize,
    pub deferred_tail_files: usize,
    pub deferred_changing_files: usize,
    pub cached_rejections: usize,
    pub excluded_files: usize,
    pub unknown_launch_directory_files: usize,
    pub withheld_pending_files: usize,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rejections: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub retryable_errors: BTreeMap<String, String>,
}

pub async fn source(
    client: &Client,
    state: &LocalState,
    source: &Source,
    options: &SyncOptions,
    quiet: bool,
    mut watch: Option<&mut WatchFiles>,
    info: &ServerInfo,
) -> Result<SourceReport> {
    let mut report = SourceReport {
        source_id: source.id,
        ..Default::default()
    };
    let rules = Arc::new(LaunchRules::new(
        options
            .exclude_dirs
            .iter()
            .flat_map(privacy::ExcludedDirectory::roots),
    )?);
    let root = PathBuf::from(&source.root);
    let antigravity_workspaces = Arc::new(
        if source.harness == Harness::Antigravity && rules.active() {
            privacy::load_antigravity_workspaces(&root).await
        } else {
            HashMap::new()
        },
    );
    let pending = state.pending(source.id).await?;
    let (eligible, mut withheld) = classify_pending(
        pending,
        source.harness,
        rules.clone(),
        antigravity_workspaces.clone(),
    )
    .await?;
    report.withheld_pending_files = withheld.len();
    // Resolve eligible saved snapshots before later local bytes can replace them.
    resume(
        client,
        state,
        eligible,
        options,
        quiet,
        &mut report,
        &info.server_version,
    )
    .await?;
    let current_catalog = watch.as_ref().and_then(|w| w.catalog.as_ref()).filter(|c| {
        report.accepted_files == 0
            && c.synced_at == source.last_synced_at
            && c.fetched.elapsed() < Duration::from_secs(15 * 60)
    });
    let remote = if let Some(catalog) = current_catalog {
        Arc::clone(&catalog.files)
    } else {
        let files = Arc::new(remote_files(client, source.id).await?);
        if let Some(w) = watch.as_deref_mut() {
            w.catalog = Some(Catalog {
                files: Arc::clone(&files),
                synced_at: source.last_synced_at,
                fetched: Instant::now(),
            });
        }
        files
    };
    let source_id = source.id;
    let pending_root = state.directory.join("pending");
    let attempted_failures = report
        .rejections
        .keys()
        .chain(report.retryable_errors.keys())
        .cloned()
        .collect();
    let index = ScanIndex {
        harness: source.harness,
        rules,
        antigravity_workspaces,
        remote,
        attempted_failures,
        max_bytes: info.limits.max_file_bytes,
        rejected: state.rejection_hashes(client.server(), source_id).await?,
        version: info.server_version.clone(),
        previous: watch.as_deref_mut().map(|w| std::mem::take(&mut w.local)),
    };
    let scan =
        tokio::task::spawn_blocking(move || scan(&root, source_id, &pending_root, index)).await??;
    report.excluded_files = scan.excluded;
    report.unknown_launch_directory_files = scan.unknown;
    report.deferred_tail_files = scan.deferred;
    report.deferred_changing_files = scan.changing;
    report.cached_rejections = scan.cached_rejections;
    if let (Some(watch), Some(current)) = (watch, scan.watched) {
        watch.local = current;
    }
    state
        .forget_rejections(client.server(), source_id, scan.forgotten)
        .await?;
    if let Some(staging) = scan.staging {
        // From this point SQLite may commit references even if the caller is interrupted.
        let _ = staging.keep();
        // A public rewrite can supersede a withheld snapshot at the same path.
        // Otherwise keep the exact saved bytes, even if the native file moved.
        let replaced: Vec<_> = scan
            .files
            .iter()
            .filter_map(|next| withheld.remove(&next.metadata.path))
            .collect();
        state.save_pending(&scan.files, &replaced).await?;
        for old in replaced {
            remove_snapshot(state, &old.snapshot)?;
        }
        resume(
            client,
            state,
            scan.files,
            options,
            quiet,
            &mut report,
            &info.server_version,
        )
        .await?;
    }
    Ok(report)
}
async fn classify_pending(
    pending: Vec<Pending>,
    harness: Harness,
    rules: Arc<LaunchRules>,
    antigravity_workspaces: Arc<HashMap<String, Vec<PathBuf>>>,
) -> Result<(Vec<Pending>, HashMap<String, Pending>)> {
    if pending.is_empty() {
        return Ok((pending, HashMap::new()));
    }
    tokio::task::spawn_blocking(move || {
        let mut eligible = Vec::new();
        let mut withheld = HashMap::new();
        for file in pending {
            let share = if privacy::private_store(Path::new(&file.metadata.path)) {
                false
            } else if rules.active() {
                let snapshot =
                    std::fs::File::open(&file.snapshot).context("pending snapshot is missing")?;
                rules.classify_for_path(
                    harness,
                    &file.metadata.path,
                    BufReader::new(snapshot),
                    &antigravity_workspaces,
                )? == Eligibility::Share
            } else {
                true
            };
            if share {
                eligible.push(file);
            } else {
                withheld.insert(file.metadata.path.clone(), file);
            }
        }
        Ok((eligible, withheld))
    })
    .await?
}

struct Scan {
    files: Vec<Pending>,
    staging: Option<tempfile::TempDir>,
    deferred: usize,
    changing: usize,
    cached_rejections: usize,
    excluded: usize,
    unknown: usize,
    forgotten: Vec<String>,
    watched: Option<HashMap<String, SeenFile>>,
}
#[derive(Default)]
pub struct WatchFiles {
    local: HashMap<String, SeenFile>,
    catalog: Option<Catalog>,
}
struct Catalog {
    synced_at: Option<chrono::DateTime<chrono::Utc>>,
    fetched: Instant,
    files: Arc<HashMap<String, SourceFile>>,
}

struct SeenFile {
    stamp: FileStamp,
    length: u64,
    digest: String,
}
struct ScanIndex {
    harness: Harness,
    rules: Arc<LaunchRules>,
    antigravity_workspaces: Arc<HashMap<String, Vec<PathBuf>>>,
    remote: Arc<HashMap<String, SourceFile>>,
    attempted_failures: HashSet<String>,
    rejected: HashMap<String, (String, String)>,
    max_bytes: u64,
    version: String,
    previous: Option<HashMap<String, SeenFile>>,
}
fn scan(root: &Path, source: Uuid, pending_root: &Path, mut index: ScanIndex) -> Result<Scan> {
    if !root.is_dir() {
        bail!("native store {} is unavailable", root.display());
    }
    let mut staging: Option<tempfile::TempDir> = None;
    let mut paths = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.file_name() != privacy::PRIVATE_STORE)
    {
        let entry = match entry {
            Err(e)
                if index.previous.is_some()
                    && e.io_error()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                continue;
            }
            entry => entry.context("scan native session store")?,
        };
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|e| e == "jsonl") {
            paths.push(entry.into_path());
        }
    }
    paths.sort();
    let mut files = Vec::new();
    let mut deferred = 0;
    let mut changing = 0;
    let mut excluded = 0;
    let mut unknown = 0;
    let mut cached_rejections = 0;
    let mut watched = index.previous.as_ref().map(|_| HashMap::new());
    for path in paths {
        let relative = path
            .strip_prefix(root)?
            .to_str()
            .context("session path must be UTF-8")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        if index.harness == Harness::Antigravity
            && sessiondb_adapters::antigravity_conversation_id(&relative).is_none()
        {
            continue;
        }
        if index.attempted_failures.contains(&relative) {
            index.rejected.remove(&relative);
            continue;
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW);
        }
        let mut file = match options.open(&path) {
            Err(e) if watched.is_some() && e.kind() == std::io::ErrorKind::NotFound => continue,
            opened => opened.with_context(|| format!("read {}", path.display()))?,
        };
        let stamp = FileStamp::read(&file.metadata()?)?;
        let remote = index.remote.get(&relative);
        let accepted = |f: &SeenFile| {
            remote.is_some_and(|r| r.sha256 == f.digest && r.byte_length == f.length)
        };
        let remembered = index
            .rejected
            .get(&relative)
            .filter(|(_, v)| watched.is_some() && v == &index.version);
        let rejected = |f: &SeenFile| remembered.is_some_and(|(hash, _)| hash == &f.digest);
        let cached = index
            .previous
            .as_mut()
            .and_then(|cache| cache.remove(&relative))
            .filter(|f| {
                cfg!(unix)
                    && stamp.length <= index.max_bytes
                    && f.stamp == stamp
                    && (f.length == 0 || accepted(f) || rejected(f))
            });
        let mut bytes = Vec::new();
        let seen = if let Some(cached) = cached {
            cached
        } else {
            if index.rules.active() {
                let reader = BufReader::new((&file).take(stamp.length.min(index.max_bytes)));
                match index.rules.classify_for_path(
                    index.harness,
                    &relative,
                    reader,
                    &index.antigravity_workspaces,
                )? {
                    Eligibility::Share => file.rewind()?,
                    Eligibility::Excluded => {
                        excluded += 1;
                        continue;
                    }
                    Eligibility::Unknown => {
                        unknown += 1;
                        continue;
                    }
                }
            }
            if stamp.length > index.max_bytes {
                bail!("{} exceeds the server's file limit", path.display());
            }
            (&file).take(stamp.length).read_to_end(&mut bytes)?;
            if bytes.len() as u64 != stamp.length || FileStamp::read(&file.metadata()?)? != stamp {
                if watched.is_some() {
                    changing += 1;
                    index.rejected.remove(&relative);
                    continue;
                }
                bail!(
                    "{} changed during capture; retry synchronization",
                    path.display()
                );
            }
            let length = sessiondb_adapters::complete_prefix(&bytes).len();
            bytes.truncate(length);
            SeenFile {
                stamp,
                length: length as u64,
                digest: hex::encode(Sha256::digest(&bytes)),
            }
        };
        if seen.length != seen.stamp.length {
            deferred += 1;
        }
        let skip = seen.length == 0 || accepted(&seen);
        let cached_rejection = !skip && rejected(&seen);
        let sha256 = seen.digest.clone();
        if let Some(cache) = &mut watched {
            cache.insert(relative.clone(), seen);
        }
        if cached_rejection {
            index.rejected.remove(&relative);
            cached_rejections += 1;
        }
        if skip || cached_rejection {
            continue;
        }
        let directory = match &staging {
            Some(dir) => dir,
            None => {
                private_dir(pending_root)?;
                staging.insert(tempfile::tempdir_in(pending_root)?)
            }
        };
        let snapshot_path = directory.path().join(files.len().to_string());
        let mut snapshot = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&snapshot_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            snapshot.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        snapshot.write_all(&bytes)?;
        snapshot.sync_all()?;
        files.push(Pending {
            source_id: source,
            metadata: FileUpload {
                path: relative.clone(),
                byte_length: bytes.len() as u64,
                sha256,
                expected_version: remote.map(|f| f.version.clone()),
                project_ids: vec![],
            },
            snapshot: snapshot_path,
        });
    }
    // Make the snapshot names durable before SQLite starts referring to them.
    if let Some(dir) = &staging {
        std::fs::File::open(dir.path())?.sync_all()?;
        std::fs::File::open(pending_root)?.sync_all()?;
    }
    Ok(Scan {
        files,
        staging,
        deferred,
        changing,
        cached_rejections,
        excluded,
        unknown,
        forgotten: index.rejected.into_keys().collect(),
        watched,
    })
}

enum UploadOutcome {
    Accepted,
    Rejected(String, String),
    Pending(String, String),
}

async fn resume(
    client: &Client,
    state: &LocalState,
    pending: Vec<Pending>,
    options: &SyncOptions,
    quiet: bool,
    report: &mut SourceReport,
    server_version: &str,
) -> Result<()> {
    let mut uploads = futures_util::stream::iter(pending)
        .map(|pending| async move {
            let file = tokio::fs::File::open(&pending.snapshot)
                .await
                .context("pending snapshot is missing")?;
            options.check_upload_rules().await?;
            let receipt = match client
                .upload_file(pending.source_id, &pending.metadata, file)
                .await
            {
                Ok(receipt) => receipt,
                Err(sessiondb_client::Error::Problem(problem))
                    if problem.status == 400 && problem.code == "unsupported_native_record" =>
                {
                    let reason = sessiondb_client::Error::Problem(problem).to_string();
                    state
                        .reject(&pending, client.server(), server_version, &reason)
                        .await?;
                    remove_snapshot(state, &pending.snapshot)?;
                    eprintln!(
                        "Rejected {} for source {}: {reason}",
                        pending.metadata.path, pending.source_id
                    );
                    return Ok(UploadOutcome::Rejected(pending.metadata.path, reason));
                }
                Err(sessiondb_client::Error::Problem(problem))
                    if problem.status == 500 && problem.code == "internal_error" =>
                {
                    let reason = sessiondb_client::Error::Problem(problem).to_string();
                    eprintln!(
                        "Pending {} for source {}: {reason}",
                        pending.metadata.path, pending.source_id
                    );
                    return Ok(UploadOutcome::Pending(pending.metadata.path, reason));
                }
                Err(error) => {
                    return Err(error).with_context(|| format!("upload {}", pending.metadata.path));
                }
            };
            state.accept(client.server(), &pending, &receipt).await?;
            remove_snapshot(state, &pending.snapshot)?;
            if !quiet {
                eprintln!(
                    "Accepted {} for source {}",
                    pending.metadata.path, pending.source_id
                );
            }
            Ok::<_, anyhow::Error>(UploadOutcome::Accepted)
        })
        .buffer_unordered(options.upload_concurrency.clamp(1, 16));
    while let Some(result) = uploads.next().await {
        match result? {
            UploadOutcome::Rejected(path, reason) => {
                report.rejections.insert(path, reason);
            }
            UploadOutcome::Pending(path, reason) => {
                report.retryable_errors.insert(path, reason);
            }
            UploadOutcome::Accepted => report.accepted_files += 1,
        }
    }
    Ok(())
}
fn remove_snapshot(state: &LocalState, snapshot: &Path) -> Result<()> {
    let directory = snapshot.parent().context("snapshot has no parent")?;
    if directory.parent() != Some(state.directory.join("pending").as_path()) {
        bail!("pending snapshot path is outside the state directory");
    }
    match std::fs::remove_file(snapshot) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    match std::fs::remove_dir(directory) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}
fn standard_candidates() -> Vec<(Harness, PathBuf)> {
    let Some(base) = directories::BaseDirs::new() else {
        return vec![];
    };
    let codex = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| base.home_dir().join(".codex"));
    let claude = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| base.home_dir().join(".claude"));
    let mut candidates = vec![
        (Harness::Codex, codex.join("sessions")),
        (Harness::Codex, codex.join("archived_sessions")),
        (Harness::Claude, claude.join("projects")),
        (
            Harness::Pi,
            std::env::var_os("PI_CODING_AGENT_SESSION_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    std::env::var_os("PI_CODING_AGENT_DIR")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| base.home_dir().join(".pi/agent"))
                        .join("sessions")
                }),
        ),
    ];
    if let Some(dir) = std::env::var_os("ANTIGRAVITY_APP_DATA_DIR").filter(|v| !v.is_empty()) {
        candidates.push((Harness::Antigravity, PathBuf::from(dir).join("brain")));
    }
    candidates.push((
        Harness::Antigravity,
        base.home_dir().join(".gemini/antigravity-cli/brain"),
    ));
    candidates.push((
        Harness::Antigravity,
        base.home_dir().join(".gemini/antigravity/brain"),
    ));
    candidates
}

pub fn detect() -> Vec<(Harness, PathBuf)> {
    let mut seen = HashSet::new();
    standard_candidates()
        .into_iter()
        .filter(|(harness, p)| {
            p.is_dir()
                && !privacy::private_store(p)
                && seen.insert((*harness, p.canonicalize().unwrap_or_else(|_| p.clone())))
        })
        .collect()
}

fn normalized_root(path: &Path) -> PathBuf {
    let expanded = expand(path).unwrap_or_else(|_| path.to_owned());
    expanded.canonicalize().unwrap_or(expanded)
}

/// Discover newly created native stores on this workstation for `server`.
///
/// When `auto_detect` is enabled (set by `sessiondb sources add --detect`), any newly
/// appearing standard harness store is added. Even when `auto_detect` is disabled,
/// sibling standard stores for a harness already configured via one of its standard
/// locations (such as Antigravity App alongside Antigravity CLI, or Codex archived
/// sessions alongside Codex sessions) are discovered automatically without touching
/// custom/non-standard roots.
pub fn discover_new_sources(
    server: &str,
    existing: &[ConfiguredSource],
    auto_detect: bool,
) -> Vec<ConfiguredSource> {
    discover_new_sources_from(
        server,
        existing,
        auto_detect,
        standard_candidates(),
        detect(),
    )
}

fn discover_new_sources_from(
    server: &str,
    existing: &[ConfiguredSource],
    auto_detect: bool,
    standard: Vec<(Harness, PathBuf)>,
    detected: Vec<(Harness, PathBuf)>,
) -> Vec<ConfiguredSource> {
    let mut configured = HashSet::new();
    for source in existing.iter().filter(|s| s.server == server) {
        configured.insert((source.harness, normalized_root(&source.root)));
    }
    let standard_set: HashSet<(Harness, PathBuf)> = standard
        .into_iter()
        .map(|(h, p)| (h, normalized_root(&p)))
        .collect();
    let enabled_standard_harnesses: HashSet<Harness> = configured
        .iter()
        .filter(|entry| standard_set.contains(*entry))
        .map(|(h, _)| *h)
        .collect();

    let mut added = Vec::new();
    for (harness, root) in detected {
        let canonical = normalized_root(&root);
        if configured.contains(&(harness, canonical.clone())) {
            continue;
        }
        if !auto_detect && !enabled_standard_harnesses.contains(&harness) {
            continue;
        }
        configured.insert((harness, canonical.clone()));
        added.push(ConfiguredSource {
            server: server.to_owned(),
            harness,
            root: canonical,
        });
    }
    added
}

#[cfg(test)]
mod watch_tests {
    use super::*;
    #[test]
    fn a_cached_digest_does_not_hide_replacement_or_remote_restore() {
        let root = tempfile::tempdir().unwrap();
        let staging = tempfile::tempdir().unwrap();
        let name = "active.jsonl";
        let path = root.path().join(name);
        let bytes = b"one\n";
        std::fs::write(&path, bytes).unwrap();
        let modified = path.metadata().unwrap().modified().unwrap();
        let source = Uuid::new_v4();
        let remote = SourceFile {
            id: Uuid::new_v4(),
            source_id: source,
            path: name.into(),
            generation_id: Uuid::new_v4(),
            byte_length: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(bytes)),
            version: "accepted".into(),
        };
        let index = |files, previous| ScanIndex {
            harness: Harness::Codex,
            rules: Arc::default(),
            antigravity_workspaces: Arc::default(),
            remote: Arc::new(files),
            attempted_failures: HashSet::new(),
            rejected: HashMap::new(),
            max_bytes: 1024,
            version: "1".into(),
            previous,
        };
        let accepted = HashMap::from([(name.into(), remote)]);
        let first = scan(
            root.path(),
            source,
            staging.path(),
            index(accepted.clone(), Some(HashMap::new())),
        )
        .unwrap();
        let idle = scan(
            root.path(),
            source,
            staging.path(),
            index(accepted.clone(), first.watched),
        )
        .unwrap();
        assert!(idle.files.is_empty() && idle.staging.is_none());
        let restored = scan(
            root.path(),
            source,
            staging.path(),
            index(HashMap::new(), idle.watched),
        )
        .unwrap();
        assert_eq!(std::fs::read(&restored.files[0].snapshot).unwrap(), bytes);
        assert_eq!(restored.files[0].metadata.expected_version, None);

        let replacement = root.path().join("replacement");
        std::fs::write(&replacement, b"two\n").unwrap();
        OpenOptions::new()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        std::fs::rename(replacement, &path).unwrap();
        let changed = scan(
            root.path(),
            source,
            staging.path(),
            index(accepted, restored.watched),
        )
        .unwrap();
        assert_eq!(std::fs::read(&changed.files[0].snapshot).unwrap(), b"two\n");
        assert_eq!(
            changed.files[0].metadata.expected_version.as_deref(),
            Some("accepted")
        );
    }

    #[test]
    fn unchanged_rejections_are_skipped_only_for_the_recorded_version_in_watch_mode() {
        let root = tempfile::tempdir().unwrap();
        let snapshots = tempfile::tempdir().unwrap();
        let path = "native.jsonl";
        let bytes = b"{\"type\":\"unsupported\"}\n";
        std::fs::write(root.path().join(path), bytes).unwrap();
        let hash = hex::encode(Sha256::digest(bytes));
        let index = |version: &str, watch: bool| ScanIndex {
            harness: Harness::Codex,
            rules: Arc::default(),
            antigravity_workspaces: Arc::default(),
            remote: Arc::new(HashMap::new()),
            attempted_failures: HashSet::new(),
            max_bytes: 1024,
            rejected: HashMap::from([(path.into(), (hash.clone(), "1".into()))]),
            version: version.into(),
            previous: watch.then(HashMap::new),
        };
        let source = Uuid::new_v4();
        let first = scan(
            root.path(),
            source,
            &snapshots.path().join("first"),
            index("1", true),
        )
        .unwrap();
        assert_eq!(first.cached_rejections, 1);
        assert!(first.files.is_empty() && first.forgotten.is_empty());
        let mut upgrade = index("2", true);
        upgrade.previous = first.watched;
        let retry = scan(
            root.path(),
            source,
            &snapshots.path().join("upgrade"),
            upgrade,
        )
        .unwrap();
        assert_eq!(retry.files.len(), 1);
        assert_eq!(std::fs::read(&retry.files[0].snapshot).unwrap(), bytes);
        assert_eq!(retry.forgotten, [path]);
        let normal = scan(
            root.path(),
            source,
            &snapshots.path().join("explicit"),
            index("1", false),
        )
        .unwrap();
        assert_eq!(normal.files.len(), 1);
        std::fs::remove_file(root.path().join(path)).unwrap();
        let removed = scan(
            root.path(),
            source,
            &snapshots.path().join("removed"),
            index("1", true),
        )
        .unwrap();
        assert_eq!(removed.forgotten, [path]);
    }

    #[test]
    fn antigravity_scan_collects_only_full_transcripts_and_uses_workspace_map() {
        let root = tempfile::tempdir().unwrap();
        let staging = tempfile::tempdir().unwrap();
        let logs = root.path().join("conv-public/.system_generated/logs");
        let chunks = logs.join("chunks/transcript_full");
        let scratch = root.path().join("conv-public/scratch");
        let hidden_logs = root.path().join("conv-private/.system_generated/logs");
        for dir in [&logs, &chunks, &scratch, &hidden_logs] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let line = b"{\"step_index\":0,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"status\":\"DONE\",\"content\":\"Hi\"}\n";
        std::fs::write(logs.join("transcript_full.jsonl"), line).unwrap();
        std::fs::write(logs.join("transcript.jsonl"), line).unwrap();
        std::fs::write(chunks.join("00000000.jsonl"), line).unwrap();
        std::fs::write(scratch.join("notes.jsonl"), line).unwrap();
        std::fs::write(hidden_logs.join("transcript_full.jsonl"), line).unwrap();
        let rules = Arc::new(LaunchRules::new(&[PathBuf::from("/personal")]).unwrap());
        let workspaces = Arc::new(HashMap::from([
            ("conv-public".to_owned(), vec![PathBuf::from("/work")]),
            (
                "conv-private".to_owned(),
                vec![PathBuf::from("/personal/app")],
            ),
        ]));
        let result = scan(
            root.path(),
            Uuid::new_v4(),
            staging.path(),
            ScanIndex {
                harness: Harness::Antigravity,
                rules,
                antigravity_workspaces: workspaces,
                remote: Arc::new(HashMap::new()),
                attempted_failures: HashSet::new(),
                rejected: HashMap::new(),
                max_bytes: 1024,
                version: "1".into(),
                previous: None,
            },
        )
        .unwrap();
        assert_eq!(result.excluded, 1);
        assert_eq!(result.unknown, 0);
        assert_eq!(result.files.len(), 1);
        assert_eq!(
            result.files[0].metadata.path,
            "conv-public/.system_generated/logs/transcript_full.jsonl"
        );
    }

    #[test]
    fn discovers_sibling_standard_stores_and_auto_detect_harnesses_without_touching_custom_roots() {
        let dir = tempfile::tempdir().unwrap();
        let agy_cli = dir.path().join("antigravity-cli/brain");
        let agy_app = dir.path().join("antigravity/brain");
        let codex = dir.path().join("codex/sessions");
        let claude = dir.path().join("claude/projects");
        let custom = dir.path().join("custom/brain");
        for path in [&agy_cli, &agy_app, &codex, &claude, &custom] {
            std::fs::create_dir_all(path).unwrap();
        }
        let standard = vec![
            (Harness::Antigravity, agy_cli.clone()),
            (Harness::Antigravity, agy_app.clone()),
            (Harness::Codex, codex.clone()),
            (Harness::Claude, claude.clone()),
        ];
        let detected = standard.clone();
        let server = "http://athena:6767/";

        // 1. Custom non-standard root with auto_detect=false discovers nothing.
        let custom_existing = vec![ConfiguredSource {
            server: server.into(),
            harness: Harness::Antigravity,
            root: custom.clone(),
        }];
        let none = discover_new_sources_from(
            server,
            &custom_existing,
            false,
            standard.clone(),
            detected.clone(),
        );
        assert!(none.is_empty());

        // 2. Standard Antigravity CLI root with auto_detect=false discovers sibling Antigravity App root only.
        let cli_existing = vec![ConfiguredSource {
            server: server.into(),
            harness: Harness::Antigravity,
            root: agy_cli.clone(),
        }];
        let sibling = discover_new_sources_from(
            server,
            &cli_existing,
            false,
            standard.clone(),
            detected.clone(),
        );
        assert_eq!(sibling.len(), 1);
        assert_eq!(sibling[0].harness, Harness::Antigravity);
        assert_eq!(sibling[0].root, agy_app.canonicalize().unwrap());

        // 3. With auto_detect=true, all newly detected standard stores are added without duplicates.
        let all = discover_new_sources_from(server, &cli_existing, true, standard, detected);
        assert_eq!(all.len(), 3);
        assert!(all.iter().any(
            |s| s.harness == Harness::Antigravity && s.root == agy_app.canonicalize().unwrap()
        ));
        assert!(
            all.iter()
                .any(|s| s.harness == Harness::Codex && s.root == codex.canonicalize().unwrap())
        );
        assert!(
            all.iter()
                .any(|s| s.harness == Harness::Claude && s.root == claude.canonicalize().unwrap())
        );
    }
}
