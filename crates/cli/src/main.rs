mod config;
mod followup;
mod privacy;
mod service;
mod state;
mod sync;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod update;

use anyhow::{Context as _, Result, bail};
use clap::{Args, Parser, Subcommand};
use config::{ConfiguredSource, FileConfig};
use serde::Serialize;
use serde_json::json;
use sessiondb_client::Client;
use sessiondb_types::*;
use state::LocalState;
use std::{
    collections::HashMap,
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};
use tokio::io::AsyncReadExt;
use uuid::Uuid;

#[derive(Parser)]
#[command(
    name = "sessiondb",
    version,
    about = "Sync and browse coding-agent sessions"
)]
struct Cli {
    #[arg(long, global = true, env = "SESSIONDB_URL")]
    server: Option<String>,
    #[arg(long,global=true,env="SESSIONDB_CONFIG",default_value_os_t=config::default_config_path())]
    config: PathBuf,
    #[arg(long,global=true,env="SESSIONDB_STATE_DIR",default_value_os_t=config::default_state_path())]
    state_dir: PathBuf,
    #[arg(long,global=true,default_value_t=30,value_parser=clap::value_parser!(u64).range(1..))]
    timeout: u64,
    #[arg(long, global = true)]
    json: bool,
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    quiet: bool,
    #[arg(short,long,global=true,action=clap::ArgAction::Count)]
    verbose: u8,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Verify access and save the server URL and API key.
    Connect {
        #[arg(value_name = "SERVER_URL")]
        url: String,
        /// Read a replacement key from standard input.
        #[arg(long)]
        key_stdin: bool,
        /// Attribute this client's selected stores on this server to a team member.
        #[arg(long)]
        member: Option<MemberHandle>,
    },
    Sources {
        #[command(subcommand)]
        command: SourceCommand,
    },
    Sessions {
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// Launch a local harness with a private transcript store.
    Private {
        /// codex, claude, or pi, followed by its arguments.
        #[arg(value_name = "COMMAND", required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<std::ffi::OsString>,
    },
    /// Find exchanges across accepted history.
    Search(SearchArgs),
    /// Configure an embedding profile for semantic and hybrid search.
    Embeddings {
        #[command(subcommand)]
        command: EmbeddingCommand,
    },
    /// Browse and manage living topical documents.
    Docs {
        #[command(subcommand)]
        command: DocCommand,
    },
    /// Inspect reflection status and runs, or trigger a manual reflection pass.
    Reflection {
        #[command(subcommand)]
        command: ReflectionCommand,
    },
    Messages {
        #[command(subcommand)]
        command: MessageCommand,
    },
    /// Sync native sessions and manage the background watcher.
    Sync {
        /// Reconcile configured sources until interrupted.
        #[arg(long)]
        watch: bool,
        #[command(subcommand)]
        command: Option<SyncCommand>,
    },
    /// Serve the local browser viewer for sessions and messages.
    #[command(visible_alias = "ui")]
    Viewer {
        /// Loopback port for the local viewer (overrides config).
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..))]
        port: Option<u16>,
    },
    Status,
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    Version,
}
#[derive(Subcommand)]
enum SourceCommand {
    List {
        #[command(flatten)]
        page: PageArgs,
    },
    Show {
        id: Uuid,
    },
    /// Label all sessions from this source. To correct a label, name its previous value.
    SetMember {
        id: Uuid,
        member: MemberHandle,
        #[arg(long)]
        from: Option<MemberHandle>,
    },
    Add {
        #[arg(long)]
        detect: bool,
        #[arg(long)]
        harness: Option<Harness>,
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long)]
        device_label: Option<String>,
    },
}
#[derive(Subcommand)]
enum SessionCommand {
    List {
        #[command(flatten)]
        page: PageArgs,
        #[command(flatten)]
        provenance: ProvenanceArgs,
        #[arg(long)]
        harness: Option<Harness>,
        #[arg(long)]
        unassigned: bool,
        #[arg(long)]
        project: Option<Uuid>,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        after: Option<chrono::DateTime<chrono::Utc>>,
        #[arg(long)]
        before: Option<chrono::DateTime<chrono::Utc>>,
    },
    Show {
        id: Uuid,
    },
    /// Show the distilled reflection summary for a session, if available.
    Summary {
        id: Uuid,
    },
    Messages {
        id: Uuid,
        #[command(flatten)]
        page: PageArgs,
        #[arg(long)]
        leaf: Option<Uuid>,
        #[arg(long)]
        full: bool,
    },
    Export {
        id: Uuid,
        #[arg(long, default_value = "native")]
        format: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        force: bool,
    },
}
#[derive(Subcommand)]
enum MessageCommand {
    /// Show a message, optionally with context on its recorded branch.
    Show {
        id: Uuid,
        /// Show up to N messages on each side of the selected message.
        #[arg(short = 'C', long, value_name = "N", value_parser = clap::value_parser!(u32).range(0..=50))]
        context: Option<u32>,
        /// Show up to N earlier messages. Overrides -C on this side.
        #[arg(short = 'B', long, alias = "before-context", value_name = "N", value_parser = clap::value_parser!(u32).range(0..=50))]
        before: Option<u32>,
        /// Show up to N later messages. Overrides -C on this side.
        #[arg(short = 'A', long, alias = "after-context", value_name = "N", value_parser = clap::value_parser!(u32).range(0..=50))]
        after: Option<u32>,
        /// Select a continuation with a child or descendant message ID.
        #[arg(long)]
        leaf: Option<Uuid>,
    },
    Content {
        id: Uuid,
    },
}
#[derive(Subcommand)]
enum EmbeddingCommand {
    List {
        #[command(flatten)]
        page: PageArgs,
    },
    Show {
        id: Uuid,
    },
    /// Create an immutable profile from its JSON description.
    Create {
        file: PathBuf,
    },
    Enable {
        id: Uuid,
    },
    Disable {
        id: Uuid,
    },
}
#[derive(Subcommand)]
enum DocCommand {
    /// List topical documents (optionally filtered by full-text query or kind).
    List {
        #[command(flatten)]
        page: PageArgs,
        /// Full-text search across document titles, scopes, and bodies.
        #[arg(long, alias = "query")]
        q: Option<String>,
        /// Filter by kind (domain, cross_cutting, manual).
        #[arg(long)]
        kind: Option<DocumentKind>,
    },
    /// Show a topical document with wiki links and backlinks.
    Show { slug: String },
    /// Create a new topical document from a Markdown file (or stdin with -).
    Create {
        #[arg(long)]
        slug: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        scope: String,
        #[arg(long, default_value = "manual")]
        kind: DocumentKind,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Update an existing topical document.
    Update {
        slug: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        kind: Option<DocumentKind>,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        expected_version: Option<u32>,
    },
    /// Delete a topical document and its revision history.
    Delete { slug: String },
    /// List revisions of a topical document, or show a specific version.
    Revisions {
        slug: String,
        #[arg(long)]
        version: Option<u32>,
        #[command(flatten)]
        page: PageArgs,
    },
}
#[derive(Subcommand)]
enum ReflectionCommand {
    /// Show the server's active [reflection] configuration and summary/document counts.
    Status,
    /// List recent reflection runs.
    Runs {
        #[command(flatten)]
        page: PageArgs,
    },
    /// Trigger an immediate bootstrap, fast, or slow reflection run.
    Run {
        #[arg(long, default_value = "fast")]
        mode: ReflectionMode,
        #[arg(long)]
        days: Option<u32>,
        /// Optional upper bound (days ago) to slice historical backfill windows.
        #[arg(long)]
        until_days: Option<u32>,
        #[arg(long)]
        idle_minutes: Option<u32>,
        /// Wait for the run to finish before returning.
        #[arg(long)]
        wait: bool,
    },
}

#[derive(clap::Args)]
struct SearchArgs {
    /// Ranked keywords. Use AND, OR, quotes or -word for boolean matching.
    query: String,
    #[command(flatten)]
    provenance: ProvenanceArgs,
    #[arg(long, default_value = "keyword")]
    mode: SearchMode,
    #[arg(long, default_value = "relevance")]
    sort: SearchSort,
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=50))]
    limit: u32,
    #[arg(long)]
    cursor: Option<String>,
    /// Include the first hit's original exchange with two messages of context on its branch.
    #[arg(long)]
    open_first: bool,
    /// Include the conversation that invoked this search.
    #[arg(long)]
    include_current: bool,
    /// Search a recorded origin such as native_user, model, tool or harness.
    #[arg(long)]
    origin: Vec<Origin>,
    #[arg(long, conflicts_with = "unassigned")]
    project: Vec<Uuid>,
    #[arg(long)]
    unassigned: bool,
    #[arg(long)]
    harness: Vec<Harness>,
    #[arg(long)]
    role: Vec<Role>,
    #[arg(long)]
    tag: Vec<String>,
    #[arg(long)]
    after: Option<chrono::DateTime<chrono::Utc>>,
    #[arg(long)]
    before: Option<chrono::DateTime<chrono::Utc>>,
    #[arg(long)]
    include_tools: bool,
    #[arg(long)]
    tool_name: Option<String>,
}

fn current_search_context(config: &FileConfig, server: &str) -> Option<SearchContext> {
    let mut candidates = [
        (Harness::Codex, "CODEX_THREAD_ID"),
        (Harness::Pi, "PI_SESSION_ID"),
        (Harness::Claude, "CLAUDE_CODE_SESSION_ID"),
        (Harness::Antigravity, "ANTIGRAVITY_CONVERSATION_ID"),
    ]
    .into_iter()
    .filter_map(|(harness, key)| {
        let id = std::env::var(key).ok()?;
        (!id.trim().is_empty()).then_some((harness, id))
    });
    let (harness, id) = candidates.next()?;
    // Nested harnesses can inherit a parent's ID. Guessing could hide another thread.
    if candidates.next().is_some() {
        return None;
    }
    Some(SearchContext {
        current_harness: harness,
        current_native_session_id: id,
        current_member: config.members.get(server).cloned(),
        current_device_label: config.device_label.clone(),
    })
}

#[derive(Serialize)]
struct SearchOutput {
    #[serde(flatten)]
    page: SearchResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_context: Option<MessageContext>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_followup: Option<followup::Followup>,
}

#[derive(Args)]
struct ProvenanceArgs {
    /// Limit results to a collecting member.
    #[arg(long, conflicts_with_all = ["mine", "local"])]
    member: Option<MemberHandle>,
    /// Limit results to an exact source device label.
    #[arg(long, conflicts_with = "local")]
    device: Option<String>,
    /// Limit results to this client's member on the selected server, across devices.
    #[arg(long, conflicts_with = "local")]
    mine: bool,
    /// Limit results to this client's member and device together.
    #[arg(long)]
    local: bool,
}

impl ProvenanceArgs {
    fn resolve(
        &self,
        config: &FileConfig,
        server: &str,
    ) -> Result<(Option<MemberHandle>, Option<String>)> {
        let member = if self.mine || self.local {
            Some(config.members.get(server).with_context(|| format!(
                "set your member on this server with sessiondb connect {server} --member HANDLE"
            ))?.clone())
        } else {
            self.member.clone()
        };
        let device = if self.local {
            Some(config.device_label.clone().context("no device label configured; register a source or supply an explicit --device label with --mine")?)
        } else {
            self.device.clone()
        };
        Ok((member, device))
    }
}

#[derive(Subcommand)]
enum SyncCommand {
    /// Exclude launch directories and their descendants. Omit directories to list the rules.
    Exclude {
        #[arg(value_name = "DIR")]
        directories: Vec<PathBuf>,
    },
    /// Remove launch-directory exclusions. Matching history becomes eligible for backfill.
    Include {
        #[arg(value_name = "DIR", required = true)]
        directories: Vec<PathBuf>,
    },
    /// Show the background service, last watch pass, and local sync counts.
    Status,
    /// Install and start a watcher for this server at user login.
    Install,
    /// Start the installed watcher.
    Start,
    /// Stop the watcher for this login session.
    Stop,
    /// Stop the watcher and remove its login service.
    Uninstall,
    /// Read the watcher's recent service logs.
    Logs {
        #[arg(short, long)]
        follow: bool,
    },
    /// List remembered native-file rejections for this server.
    Rejected,
    /// Make the watcher retry unchanged rejected files on its next pass.
    Retry,
}
#[derive(Subcommand)]
enum ConfigCommand {
    Show,
}
#[derive(Args)]
struct PageArgs {
    #[arg(long,default_value_t=50,value_parser=clap::value_parser!(u32).range(1..=200))]
    limit: u32,
    #[arg(long)]
    cursor: Option<String>,
}
impl PageArgs {
    fn options(&self) -> ListOptions {
        ListOptions {
            limit: Some(self.limit),
            cursor: self.cursor.clone(),
            harness: None,
        }
    }
}

fn server<'a>(args: &'a Cli, config: &'a FileConfig) -> Result<&'a str> {
    args.server
        .as_deref()
        .or(config.server.as_deref())
        .context("select a server with sessiondb connect <SERVER_URL> or --server")
}
fn client_for(args: &Cli, config: &FileConfig) -> Result<Client> {
    let url = config::normalize_server(server(args, config)?)?;
    if args.verbose > 0 {
        eprintln!("Using {url}");
    }
    Ok(Client::new(
        &url,
        config.request_key(&url)?,
        Duration::from_secs(args.timeout),
    )?)
}

async fn load_config(args: &Cli) -> Result<FileConfig> {
    config::load(&args.config, &args.state_dir, args.server.as_deref()).await
}

#[derive(Debug)]
struct StdoutError(io::Error);

impl std::fmt::Display for StdoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("write stdout")
    }
}

impl std::error::Error for StdoutError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

fn emit(
    args: &Cli,
    value: &impl Serialize,
    human: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> Result<()> {
    let mut out = io::stdout().lock();
    let result = if args.json {
        writeln!(out, "{}", serde_json::to_string(value)?)
    } else {
        human(&mut out)
    };
    result.and_then(|()| out.flush()).map_err(StdoutError)?;
    Ok(())
}

async fn sync_status(state: &LocalState) -> Result<serde_json::Value> {
    let mut value = state.status().await?;
    value["service"] = serde_json::to_value(
        service::Service::current(&state.directory)?
            .map(|svc| svc.status())
            .transpose()?,
    )?;
    Ok(value)
}

async fn sync_command(args: &Cli, cmd: &SyncCommand) -> Result<()> {
    match cmd {
        SyncCommand::Exclude { directories } | SyncCommand::Include { directories } => {
            let _writer = (!directories.is_empty())
                .then(|| config::write_lock(&args.config))
                .transpose()?;
            let mut config = load_config(args).await?;
            if !directories.is_empty() {
                let mut rules = std::collections::BTreeMap::new();
                for rule in config.sync.exclude_dirs.drain(..) {
                    let key =
                        privacy::command_directory(&privacy::configured_directory(rule.path())?)?;
                    rules.insert(key, rule);
                }
                for dir in directories {
                    let path = privacy::command_directory(dir)?;
                    if matches!(cmd, SyncCommand::Include { .. }) {
                        rules.remove(&path);
                    } else {
                        rules
                            .entry(path.clone())
                            .or_insert_with(|| privacy::ExcludedDirectory::new(path));
                    }
                }
                config.sync.exclude_dirs = rules.into_values().collect();
                config::save(&args.config, &config)?;
            }
            let paths: Vec<_> = config
                .sync
                .exclude_dirs
                .iter()
                .map(privacy::ExcludedDirectory::path)
                .collect();
            return emit(args, &json!({"exclude_dirs":paths}), |out| {
                if paths.is_empty() {
                    writeln!(out, "No excluded launch directories")?;
                }
                for path in &paths {
                    writeln!(out, "{}", clean(&path.display().to_string()))?;
                }
                Ok(())
            });
        }
        SyncCommand::Status => {
            let state = LocalState::open(&args.state_dir).await?;
            let value = sync_status(&state).await?;
            return emit(args, &value, |out| {
                writeln!(
                    out,
                    "Background sync  {}",
                    value["service"]["state"].as_str().unwrap_or("unsupported")
                )?;
                writeln!(
                    out,
                    "Accepted files   {}\nPending uploads  {}\nKnown rejections {}",
                    value["accepted_files"], value["pending_files"], value["rejected_files"]
                )?;
                if let Some(at) = value["last_watch_pass"]["finished_at"].as_str() {
                    writeln!(out, "Last watch pass  {at}")?;
                    if let Some(url) = value["last_watch_pass"]["server"].as_str() {
                        writeln!(out, "Watch target     {url}")?;
                    }
                    if let Some(error) = value["last_watch_pass"]["error"].as_str() {
                        writeln!(out, "Last pass error  {error}")?;
                    }
                }
                writeln!(
                    out,
                    "State file       {}",
                    value["state_path"].as_str().unwrap_or_default()
                )
            });
        }
        SyncCommand::Retry | SyncCommand::Rejected => {
            let config = load_config(args).await?;
            let state = LocalState::open(&args.state_dir).await?;
            let server = config::normalize_server(server(args, &config)?)?;
            if matches!(cmd, SyncCommand::Retry) {
                let count = state.retry_rejections(&server).await?;
                return emit(args, &json!({"server":server,"cleared":count}), |out| {
                    writeln!(
                        out,
                        "{count} remembered rejection(s) cleared for the next pass"
                    )
                });
            }
            let entries = state.list_rejections(&server).await?;
            return emit(args, &json!({"server":server,"files":entries}), |out| {
                for entry in &entries {
                    writeln!(
                        out,
                        "{}  {}  {}",
                        entry.source_id,
                        clean(&entry.path),
                        clean(&entry.reason)
                    )?;
                }
                writeln!(out, "{} remembered rejection(s)", entries.len())
            });
        }
        _ => {}
    }
    config::private_dir(&args.state_dir)?;
    let directory = args.state_dir.canonicalize()?;
    let svc = service::Service::current(&directory)?
        .context("background sync services require Linux or macOS")?;
    if let SyncCommand::Logs { follow } = cmd {
        if args.json {
            bail!(
                "sync logs streams service log text; use sync status --json for structured status"
            );
        }
        return svc.logs(*follow);
    }
    let _lock = svc.lock()?;
    match cmd {
        SyncCommand::Install => {
            let config = load_config(args).await?;
            let url = config::normalize_server(server(args, &config)?)?;
            let roots: Vec<_> = config.sources.iter().filter(|s| s.server == url).collect();
            if roots.is_empty() {
                bail!("no sources enabled for this server; use sessiondb sources add");
            }
            let mut cwd = None;
            for source in roots {
                if config::expand(&source.root)?.is_relative() {
                    cwd = Some(std::env::current_dir()?);
                    break;
                }
            }
            let command = vec![
                std::env::current_exe()?
                    .into_os_string()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("executable path must be UTF-8"))?,
                format!(
                    "--config={}",
                    std::path::absolute(&args.config)?
                        .to_str()
                        .context("config path must be UTF-8")?
                ),
                format!(
                    "--state-dir={}",
                    directory.to_str().context("state path must be UTF-8")?
                ),
                format!("--server={url}"),
                format!("--timeout={}", args.timeout),
                "sync".into(),
                "--watch".into(),
            ];
            svc.install(&command, cwd.as_deref())?;
        }
        SyncCommand::Start => svc.start()?,
        SyncCommand::Stop => svc.stop()?,
        SyncCommand::Uninstall => svc.uninstall()?,
        _ => unreachable!(),
    }
    let status = svc.status()?;
    emit(args, &status, |out| {
        writeln!(out, "Background sync  {} ({})", status.state, status.name)
    })
}

async fn sync_shutdown() -> Result<Interrupted> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {
            result=tokio::signal::ctrl_c()=>{result?;Ok(Interrupted(130))}
            _=term.recv()=>Ok(Interrupted(143)),
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await?;
        Ok(Interrupted(130))
    }
}
fn clean(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}
async fn read_text_input(path: &PathBuf) -> Result<String> {
    if path.as_os_str() == "-" {
        let mut buf = String::new();
        tokio::io::stdin().read_to_string(&mut buf).await?;
        Ok(buf)
    } else {
        Ok(tokio::fs::read_to_string(path).await?)
    }
}
fn show_message(
    out: &mut dyn Write,
    m: &Message,
    viewer: &config::ViewerOptions,
) -> io::Result<()> {
    writeln!(out, "{} [{}]", m.role, m.id)?;
    for block in &m.content {
        match block {
            ContentBlock::Full(
                FullContentBlock::Text { text } | FullContentBlock::Reasoning { text, .. },
            ) => writeln!(out, "{}", clean(text)),
            ContentBlock::Reference(reference)
                if m.truncated && m.content_url.as_ref() == Some(&reference.content_url) =>
            {
                writeln!(
                    out,
                    "[{} block {} in full content]",
                    clean(&reference.original_type),
                    reference.block_index
                )
            }
            other => writeln!(out, "{}", serde_json::to_string(other).unwrap_or_default()),
        }?;
    }
    if m.truncated {
        write!(
            out,
            "[Content shortened; use sessiondb messages content {}]",
            m.id
        )?;
        let display_url = viewer.message_url(m.id, None);
        if let Some(url) = display_url.as_deref().or(m.content_url.as_deref()) {
            write!(out, " {}", clean(url))?;
        }
        writeln!(out)?;
    }
    writeln!(out)
}

fn show_context(
    out: &mut dyn Write,
    context: &MessageContext,
    viewer: &config::ViewerOptions,
) -> io::Result<()> {
    for message in &context.data {
        if message.id == context.anchor_id {
            write!(out, "> ")?;
        }
        show_message(out, message, viewer)?;
    }
    for child in &context.branch_choices {
        writeln!(out, "Continue with --leaf {child}")?;
    }
    Ok(())
}

// Older login services already pin a URL. Accept their exact generated invocation
// until the next sync install replaces the definition.
fn service_upgrade_args(mut args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    if let [_, config, state, old_name, url, timeout, command, watch] = args.as_slice()
        && config.as_encoded_bytes().starts_with(b"--config=")
        && state.as_encoded_bytes().starts_with(b"--state-dir=")
        && old_name.as_encoded_bytes().starts_with(b"--context=")
        && url.as_encoded_bytes().starts_with(b"--server=")
        && timeout.as_encoded_bytes().starts_with(b"--timeout=")
        && command == "sync"
        && watch == "--watch"
    {
        args.remove(3);
    }
    args
}

fn authentication_failure(error: &sessiondb_client::Error) -> bool {
    match error {
        sessiondb_client::Error::Authentication(_) => true,
        sessiondb_client::Error::Problem(problem) => matches!(problem.status, 401 | 403),
        sessiondb_client::Error::Http(status) => matches!(status.as_u16(), 401 | 403),
        _ => false,
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Cli::parse_from(service_upgrade_args(std::env::args_os().collect()));
    match run(&args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error)
            if error
                .downcast_ref::<StdoutError>()
                .is_some_and(|e| e.0.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(error) => {
            let code = if let Some(signal) = error.downcast_ref::<Interrupted>() {
                signal.0
            } else {
                match error.downcast_ref::<sessiondb_client::Error>() {
                    Some(error) if authentication_failure(error) => 3,
                    Some(sessiondb_client::Error::Problem(p)) if p.status == 404 => 4,
                    _ => 1,
                }
            };
            eprintln!("sessiondb: {error:#}");
            ExitCode::from(code)
        }
    }
}
async fn run(args: &Cli) -> Result<()> {
    if let Command::Sync {
        watch,
        command: Some(cmd),
    } = &args.command
    {
        if *watch {
            bail!("use --watch for foreground sync or choose a sync subcommand");
        }
        return sync_command(args, cmd).await;
    }
    match &args.command {
        Command::Private { command } => return privacy::launch(command),
        Command::Version => emit(args, &json!({"version":env!("CARGO_PKG_VERSION")}), |out| {
            writeln!(out, "sessiondb {}", env!("CARGO_PKG_VERSION"))
        })?,
        Command::Config {
            command: ConfigCommand::Show,
        } => {
            let config = load_config(args).await?;
            let selected = args
                .server
                .as_deref()
                .or(config.server.as_deref())
                .map(config::normalize_server)
                .transpose()?;
            let has_key = selected.as_deref().is_some_and(|url| {
                std::env::var_os("SESSIONDB_API_KEY").is_some() || config.saved_key(url).is_some()
            });
            let mut value = json!({"config_path":args.config,"state_path":args.state_dir,"server":selected,
                "member":selected.as_ref().and_then(|url| config.members.get(url)), "device_label": config.device_label,
                "api_key":has_key.then_some("[redacted]"),"sources":config.sources,"sync":config.sync,
                "viewer":{"enabled":config.viewer.enabled,"port":config.viewer.port,"url":config.viewer.base_url()}});
            value["sync"]["auto_update"] = config.sync.auto_update.into();
            value["sync"]["auto_detect"] = config.sync.auto_detect.into();
            value["sync"]["exclude_dirs"] = json!(&config.sync.exclude_dirs);
            emit(args, &value, |out| {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                )
            })?;
        }
        Command::Connect {
            url,
            key_stdin,
            member,
        } => connect(args, url, *key_stdin, member.as_ref()).await?,
        Command::Sources { command } => {
            let _writer = if matches!(command, SourceCommand::Add { .. }) {
                Some(config::write_lock(&args.config)?)
            } else {
                None
            };
            let mut config = load_config(args).await?;
            source_command(args, &mut config, command).await?;
        }
        Command::Sync { watch, .. } => {
            let mut config = load_config(args).await?;
            let state = LocalState::open(&args.state_dir).await?;
            let _lock = sync::lock(&state.directory)?;
            if config.device_label.is_none() {
                let _writer = config::write_lock(&args.config)?;
                config = load_config(args).await?;
                config::device(&mut config);
                config::save(&args.config, &config)?;
            }
            if *watch {
                state.upgrade_watch_state().await?;
            }
            let target = config::normalize_server(server(args, &config)?)?;
            let timeout = Duration::from_secs(args.timeout);
            let mut key = config.request_key(&target)?;
            let mut client = Client::new(&target, key.clone(), timeout)?;
            if args.verbose > 0 {
                eprintln!("Using {target}");
            }
            let (mut viewer_client, _viewer_stop) = if *watch && config.viewer.enabled {
                match sessiondb_viewer::BoundViewer::bind(config.viewer.port, client.clone()).await
                {
                    Ok(bound) => {
                        let handle = bound.client_handle();
                        let url = bound.url();
                        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
                        let quiet = args.quiet;
                        tokio::spawn(async move {
                            if let Err(error) = bound
                                .serve(async move {
                                    let _ = stop_rx.await;
                                })
                                .await
                                && !quiet
                            {
                                eprintln!("Local viewer stopped: {error:#}");
                            }
                        });
                        if !args.quiet {
                            eprintln!("Local viewer listening at {url}");
                        }
                        (Some(handle), Some(stop_tx))
                    }
                    Err(error) => {
                        if !args.quiet {
                            eprintln!(
                                "Local viewer unavailable on 127.0.0.1:{}: {error:#}",
                                config.viewer.port
                            );
                        }
                        (None, None)
                    }
                }
            } else {
                (None, None)
            };
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            let mut updater = None;
            let mut watched_files = HashMap::new();
            let shutdown = sync_shutdown();
            tokio::pin!(shutdown);
            if !config.project_rules.is_empty() && !args.quiet {
                eprintln!(
                    "Project matching is not implemented; collected sessions will be unassigned."
                );
            }
            loop {
                let mut output_failed = false;
                let pass = async {
                    if *watch {
                        config = load_config(args).await?;
                        let updated_key = config.request_key(&target)?;
                        if updated_key != key {
                            client = Client::new(&target, updated_key.clone(), timeout)?;
                            key = updated_key;
                            if let Some(handle) = &mut viewer_client {
                                *handle.write().await = client.clone();
                            }
                        }
                    }
                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                    if config.sync.auto_update
                        && let Err(error) =
                            update::Updater::before_sync(&mut updater, &target, args.quiet).await
                        && !args.quiet
                    {
                        eprintln!("Client update failed; continuing sync: {error:#}");
                    }
                    let discovered = sync::discover_new_sources(
                        client.server(),
                        &config.sources,
                        config.sync.auto_detect,
                    );
                    if !discovered.is_empty() {
                        let _writer = config::write_lock(&args.config)?;
                        let mut latest = load_config(args).await?;
                        let mut added = Vec::new();
                        for source in discovered {
                            if !latest.sources.contains(&source) {
                                added.push((source.harness, source.root.clone()));
                                latest.sources.push(source);
                            }
                        }
                        if !added.is_empty() {
                            config::save(&args.config, &latest)?;
                            config = latest;
                            if !args.quiet {
                                for (harness, root) in added {
                                    eprintln!(
                                        "Discovered {} {}",
                                        harness,
                                        clean(&root.display().to_string())
                                    );
                                }
                            }
                        }
                    }
                    let sources: Vec<_> = config
                        .sources
                        .iter()
                        .filter(|s| s.server == client.server())
                        .collect();
                    if sources.is_empty() {
                        bail!("no sources enabled for this server; use sessiondb sources add");
                    }
                    let mut results = Vec::new();
                    let mut first_error = None;
                    let info = client.info().await?;
                    let device = config
                        .device_label
                        .as_deref()
                        .context("no device label configured")?;
                    let member = config.members.get(client.server());
                    for source in &sources {
                        let result = async {
                            let registered =
                                sync::ensure_source(&client, &state, device, member, source)
                                    .await?;
                            sync::source(
                                &client,
                                &state,
                                &registered,
                                &config.sync,
                                args.quiet,
                                watch.then(|| watched_files.entry(registered.id).or_default()),
                                &info,
                            )
                            .await
                        }
                        .await;
                        match result {
                            Ok(value) => results.push(value),
                            Err(error) => {
                                if !args.quiet {
                                    eprintln!("Source {}: {error:#}", source.root.display());
                                }
                                if first_error.is_none() {
                                    first_error = Some(error);
                                }
                            }
                        }
                    }
                    let output = emit(args, &json!({"sources":results}), |out| {
                        for report in results.iter().filter(|report| {
                            !watch
                                || report.accepted_files > 0
                                || !report.rejections.is_empty()
                                || !report.retryable_errors.is_empty()
                        }) {
                            writeln!(
                                out,
                                "{}: {} file(s) accepted",
                                report.source_id, report.accepted_files
                            )?;
                            if report.excluded_files
                                + report.unknown_launch_directory_files
                                + report.withheld_pending_files
                                > 0
                            {
                                writeln!(
                                    out,
                                    "  {} excluded, {} awaiting a launch directory, {} queued snapshot(s) withheld",
                                    report.excluded_files,
                                    report.unknown_launch_directory_files,
                                    report.withheld_pending_files
                                )?;
                            }
                        }
                        Ok(())
                    });
                    output_failed = output.is_err();
                    // Keep the actual sync failure if the reader also closed the summary pipe.
                    if let Some(error) = first_error {
                        return Err(error);
                    }
                    let rejected: usize = results.iter().map(|r| r.rejections.len()).sum();
                    let pending: usize = results.iter().map(|r| r.retryable_errors.len()).sum();
                    if pending > 0 {
                        bail!(
                            "{pending} file(s) pending after server errors, {rejected} file(s) rejected"
                        );
                    }
                    if rejected > 0 {
                        bail!("{rejected} file(s) rejected");
                    }
                    output
                };
                let result = tokio::select! { result=pass=>result,signal=&mut shutdown=>return Err(signal?.into()) };
                if !watch || output_failed {
                    result?;
                    break;
                }
                state
                    .watch_finished(
                        client.server(),
                        result.as_ref().err().map(|e| format!("{e:#}")),
                    )
                    .await?;
                if let Err(error) = result {
                    if error
                        .downcast_ref::<sessiondb_client::Error>()
                        .is_some_and(authentication_failure)
                    {
                        return Err(error);
                    }
                    if !args.quiet {
                        eprintln!("Sync will retry: {error:#}");
                    }
                }
                tokio::select! { _=tokio::time::sleep(Duration::from_secs(config.sync.reconcile_interval_seconds.max(1)))=>{},signal=&mut shutdown=>return Err(signal?.into()) }
            }
        }
        Command::Viewer { port } => {
            let config = load_config(args).await?;
            let client = client_for(args, &config)?;
            let listen_port = port.unwrap_or(config.viewer.port);
            let server_url = client.server().to_owned();
            let bound = sessiondb_viewer::BoundViewer::bind(listen_port, client).await?;
            let viewer_url = bound.url();
            emit(
                args,
                &json!({"url": viewer_url, "server": server_url}),
                |out| {
                    writeln!(
                        out,
                        "SessionDB viewer listening at {viewer_url} ({server_url})"
                    )
                },
            )?;
            let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
            let serve = bound.serve(async move {
                let _ = stop_rx.await;
            });
            tokio::pin!(serve);
            let shutdown = sync_shutdown();
            tokio::pin!(shutdown);
            tokio::select! {
                result = &mut serve => result?,
                signal = &mut shutdown => {
                    let _ = signal?;
                    let _ = stop_tx.send(());
                    let _ = serve.await;
                }
            }
        }
        Command::Sessions { command } => {
            let config = load_config(args).await?;
            let client = client_for(args, &config)?;
            match command {
                SessionCommand::List {
                    page,
                    provenance,
                    harness,
                    unassigned,
                    project,
                    tag,
                    after,
                    before,
                } => {
                    let (member, device_label) = provenance.resolve(&config, client.server())?;
                    let filter = SessionFilter {
                        member,
                        device_label,
                        limit: Some(page.limit),
                        cursor: page.cursor.clone(),
                        project_id: *project,
                        unassigned: Some(*unassigned),
                        harness: *harness,
                        tag: tag.clone(),
                        after: *after,
                        before: *before,
                        ..Default::default()
                    };
                    let value = client.sessions(&filter).await?;
                    emit(args, &value, |out| {
                        for s in &value.data {
                            writeln!(
                                out,
                                "{}\t{}\t{}\t{}\t{}",
                                s.id,
                                s.harness,
                                s.member.as_deref().unwrap_or("unattributed"),
                                clean(s.device_label.as_deref().unwrap_or("unknown device")),
                                clean(&s.title).replace('\n', " ")
                            )?;
                        }
                        Ok(())
                    })?;
                }
                SessionCommand::Show { id } => {
                    let value = client.session(*id).await?;
                    emit(args, &value, |out| {
                        writeln!(
                            out,
                            "{}\nID: {}\nHarness: {}\nMember: {}\nDevice: {}\nDirectory: {}\nMessages: {}",
                            clean(&value.title),
                            value.id,
                            value.harness,
                            value.member.as_deref().unwrap_or("unattributed"),
                            clean(value.device_label.as_deref().unwrap_or("unknown")),
                            clean(value.recorded_cwd.as_deref().unwrap_or("unknown")),
                            value.message_count
                        )
                    })?;
                }
                SessionCommand::Summary { id } => {
                    let value = client.session_summary(*id).await?;
                    emit(args, &value, |out| {
                        writeln!(out, "{} ({})", clean(&value.title), value.session_id)?;
                        if let Some(v) = &value.venture {
                            writeln!(out, "Venture: {}", clean(v))?;
                        }
                        if let Some(t) = &value.specific_topic {
                            writeln!(out, "Topic: {}", clean(t))?;
                        }
                        writeln!(out, "\n{}", clean(&value.summary))?;
                        if !value.cross_cutting_surfaces.is_empty() {
                            writeln!(out, "\nCross-cutting surfaces:")?;
                            for c in &value.cross_cutting_surfaces {
                                writeln!(out, "  - {}: {}", clean(&c.surface), clean(&c.note))?;
                            }
                        }
                        if !value.durable_items.is_empty() {
                            writeln!(out, "\nDurable items:")?;
                            for item in &value.durable_items {
                                writeln!(out, "  - [{}] {}", clean(&item.kind), clean(&item.text))?;
                            }
                        }
                        Ok(())
                    })?;
                }
                SessionCommand::Messages {
                    id,
                    page,
                    leaf,
                    full,
                } => {
                    let mut value = client
                        .messages(
                            *id,
                            &MessageFilter {
                                limit: Some(page.limit),
                                cursor: page.cursor.clone(),
                                leaf_id: *leaf,
                            },
                        )
                        .await?;
                    if *full {
                        for m in &mut value.data {
                            let content = client.content(m.id).await?;
                            m.content = content
                                .content
                                .into_iter()
                                .map(ContentBlock::Full)
                                .collect();
                            m.truncated = false;
                            m.content_url = None;
                        }
                    }
                    emit(args, &value, |out| {
                        for m in &value.data {
                            show_message(out, m, &config.viewer)?;
                        }
                        Ok(())
                    })?;
                }
                SessionCommand::Export {
                    id,
                    format,
                    output,
                    force,
                } => {
                    if format != "native" {
                        bail!("this build supports --format native");
                    }
                    if output.as_os_str() == "-" {
                        let mut stdout = tokio::io::stdout();
                        client
                            .export_to(*id, &mut stdout)
                            .await
                            .map_err(|error| match error {
                                sessiondb_client::Error::Io(e) => {
                                    anyhow::Error::new(StdoutError(e))
                                }
                                other => other.into(),
                            })?;
                    } else {
                        let parent = output
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .unwrap_or_else(|| std::path::Path::new("."));
                        let temporary = tempfile::NamedTempFile::new_in(parent)
                            .context("create export output")?;
                        let mut file = tokio::fs::File::from_std(temporary.reopen()?);
                        client.export_to(*id, &mut file).await?;
                        file.sync_all().await?;
                        drop(file);
                        if *force {
                            temporary.persist(output).map_err(|e| e.error)?;
                        } else {
                            temporary
                                .persist_noclobber(output)
                                .map_err(|e| e.error)
                                .context("output already exists; use --force to replace it")?;
                        }
                        if !args.quiet {
                            eprintln!("Saved {}", output.display());
                        }
                    }
                }
            }
        }
        Command::Embeddings { command } => {
            let client = client_for(args, &load_config(args).await?)?;
            let profile = match command {
                EmbeddingCommand::List { page } => {
                    let list = client
                        .embedding_profiles(&ProfileListOptions {
                            limit: Some(page.limit),
                            cursor: page.cursor.clone(),
                        })
                        .await?;
                    return emit(args, &list, |out| {
                        for p in &list.data {
                            writeln!(
                                out,
                                "{}  {}  {}",
                                p.id,
                                if p.enabled { "enabled" } else { "disabled" },
                                clean(&p.name)
                            )?;
                        }
                        Ok(())
                    });
                }
                EmbeddingCommand::Create { file } => {
                    let input = serde_json::from_slice(&tokio::fs::read(file).await?)?;
                    client.create_embedding_profile(&input).await?
                }
                EmbeddingCommand::Show { id } => client.embedding_profile(*id).await?,
                EmbeddingCommand::Enable { id } | EmbeddingCommand::Disable { id } => {
                    client
                        .update_embedding_profile(
                            *id,
                            &EmbeddingProfilePatch {
                                enabled: matches!(command, EmbeddingCommand::Enable { .. }),
                            },
                        )
                        .await?
                }
            };
            emit(args, &profile, |out| {
                writeln!(
                    out,
                    "{}  {}  {}  {} dimensions",
                    profile.id,
                    if profile.enabled {
                        "enabled"
                    } else {
                        "disabled"
                    },
                    clean(&profile.model),
                    profile.dimensions
                )?;
                if let Some(progress) = &profile.progress {
                    writeln!(
                        out,
                        "{} ready, {} pending, {} retrying",
                        progress.ready_inputs, progress.pending_inputs, progress.retrying_inputs
                    )?;
                }
                Ok(())
            })?;
        }
        Command::Docs { command } => {
            let config = load_config(args).await?;
            let client = client_for(args, &config)?;
            match command {
                DocCommand::List { page, q, kind } => {
                    let list = client
                        .docs(&DocumentListOptions {
                            limit: Some(page.limit),
                            cursor: page.cursor.clone(),
                            q: q.clone(),
                            kind: *kind,
                        })
                        .await?;
                    emit(args, &list, |out| {
                        if list.data.is_empty() {
                            writeln!(out, "No topical documents found.")?;
                            return Ok(());
                        }
                        for d in &list.data {
                            writeln!(
                                out,
                                "{}\t[{}]\tv{}\t{} sessions\t{}\t{}",
                                d.slug,
                                d.kind,
                                d.version,
                                d.session_count,
                                d.updated_at.format("%Y-%m-%d"),
                                clean(&d.title)
                            )?;
                            if !d.scope.is_empty() {
                                writeln!(out, "  {}", clean(&d.scope))?;
                            }
                        }
                        Ok(())
                    })?;
                }
                DocCommand::Show { slug } => {
                    let mut doc = client.doc(slug).await?;
                    if let Some(base) = config.viewer.base_url() {
                        doc.body_md = doc
                            .body_md
                            .replace("(/messages/", &format!("({base}/messages/"));
                    }
                    emit(args, &doc, |out| {
                        writeln!(out, "{}", doc.body_md.trim_end())?;
                        if !doc.links_to.is_empty() {
                            writeln!(
                                out,
                                "\nLinks to: {}",
                                doc.links_to
                                    .iter()
                                    .map(|r| r.slug.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )?;
                        }
                        if !doc.referenced_by.is_empty() {
                            writeln!(
                                out,
                                "Referenced by: {}",
                                doc.referenced_by
                                    .iter()
                                    .map(|r| r.slug.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )?;
                        }
                        if let Some(base) = config.viewer.base_url() {
                            writeln!(out, "Viewer: {base}/docs/{}", doc.slug)?;
                        }
                        Ok(())
                    })?;
                }
                DocCommand::Create {
                    slug,
                    title,
                    scope,
                    kind,
                    file,
                    note,
                } => {
                    let body_md = read_text_input(file).await?;
                    let doc = client
                        .create_doc(&DocumentCreate {
                            slug: slug.clone(),
                            title: title.clone(),
                            scope: scope.clone(),
                            kind: *kind,
                            body_md,
                            change_note: note.clone(),
                            source_session_ids: Vec::new(),
                        })
                        .await?;
                    emit(args, &doc, |out| {
                        writeln!(out, "Created {} (v{})", doc.slug, doc.version)
                    })?;
                }
                DocCommand::Update {
                    slug,
                    title,
                    scope,
                    kind,
                    file,
                    note,
                    expected_version,
                } => {
                    let body_md = match file {
                        Some(path) => Some(read_text_input(path).await?),
                        None => None,
                    };
                    let doc = client
                        .update_doc(
                            slug,
                            &DocumentUpdate {
                                title: title.clone(),
                                scope: scope.clone(),
                                kind: *kind,
                                body_md,
                                change_note: note.clone(),
                                expected_version: *expected_version,
                                source_session_ids: None,
                            },
                        )
                        .await?;
                    emit(args, &doc, |out| {
                        writeln!(out, "Updated {} (v{})", doc.slug, doc.version)
                    })?;
                }
                DocCommand::Delete { slug } => {
                    client.delete_doc(slug).await?;
                    emit(args, &json!({"deleted": slug}), |out| {
                        writeln!(out, "Deleted {slug}")
                    })?;
                }
                DocCommand::Revisions {
                    slug,
                    version,
                    page,
                } => {
                    if let Some(v) = version {
                        let rev = client.doc_revision(slug, *v).await?;
                        emit(args, &rev, |out| {
                            writeln!(
                                out,
                                "{} v{} ({}, {})\n{}\n\n{}",
                                slug,
                                rev.version,
                                rev.trigger_kind,
                                rev.created_at.format("%Y-%m-%d %H:%M UTC"),
                                clean(&rev.change_note),
                                rev.body_md.trim_end()
                            )
                        })?;
                    } else {
                        let list = client
                            .doc_revisions(
                                slug,
                                &ListOptions {
                                    limit: Some(page.limit),
                                    cursor: page.cursor.clone(),
                                    harness: None,
                                },
                            )
                            .await?;
                        emit(args, &list, |out| {
                            for r in &list.data {
                                writeln!(
                                    out,
                                    "v{}\t{}\t{}\t{}",
                                    r.version,
                                    r.trigger_kind,
                                    r.created_at.format("%Y-%m-%d %H:%M UTC"),
                                    clean(&r.change_note)
                                )?;
                            }
                            Ok(())
                        })?;
                    }
                }
            }
        }
        Command::Reflection { command } => {
            let client = client_for(args, &load_config(args).await?)?;
            match command {
                ReflectionCommand::Status => {
                    let st = client.reflection_status().await?;
                    emit(args, &st, |out| {
                        writeln!(
                            out,
                            "Reflection: {}{}",
                            if st.enabled { "enabled" } else { "disabled" },
                            if st.running { " (running)" } else { "" }
                        )?;
                        if let Some(model) = &st.model {
                            writeln!(
                                out,
                                "Model: {} @ {}",
                                clean(model),
                                clean(st.base_url.as_deref().unwrap_or("unconfigured"))
                            )?;
                        }
                        if let (Some(fast), Some(slow), Some(idle), Some(days)) = (
                            st.fast_interval_minutes,
                            st.slow_interval_hours,
                            st.idle_minutes,
                            st.lookback_days,
                        ) {
                            writeln!(
                                out,
                                "Schedule: fast={}m, slow={}h, idle={}m, lookback={}d",
                                fast, slow, idle, days
                            )?;
                        }
                        writeln!(
                            out,
                            "Archive: {} summarized sessions, {} topical documents",
                            st.summarized_sessions, st.document_count
                        )?;
                        Ok(())
                    })?;
                }
                ReflectionCommand::Runs { page } => {
                    let list = client
                        .reflection_runs(&ListOptions {
                            limit: Some(page.limit),
                            cursor: page.cursor.clone(),
                            harness: None,
                        })
                        .await?;
                    emit(args, &list, |out| {
                        for r in &list.data {
                            writeln!(
                                out,
                                "{}\t{}\t{}\t{}\tsessions={}\tcreated={}\tupdated={}",
                                r.id,
                                r.mode,
                                r.status,
                                r.started_at.format("%Y-%m-%d %H:%M UTC"),
                                r.sessions_processed,
                                r.documents_created,
                                r.documents_updated
                            )?;
                            if let Some(s) = &r.summary {
                                writeln!(out, "  {}", clean(s))?;
                            }
                            if let Some(e) = &r.error {
                                writeln!(out, "  error: {}", clean(e))?;
                            }
                        }
                        Ok(())
                    })?;
                }
                ReflectionCommand::Run {
                    mode,
                    days,
                    until_days,
                    idle_minutes,
                    wait,
                } => {
                    let mut run = client
                        .trigger_reflection_run(&ReflectionRunRequest {
                            mode: *mode,
                            lookback_days: *days,
                            until_days: *until_days,
                            idle_minutes: *idle_minutes,
                            // Always launch detached on the server and poll for completion when
                            // `--wait` is requested so long runs never hit HTTP client timeouts.
                            wait: false,
                        })
                        .await?;
                    if *wait {
                        while run.status == sessiondb_types::ReflectionRunStatus::Running {
                            tokio::time::sleep(Duration::from_secs(2)).await;
                            let page = client
                                .reflection_runs(&ListOptions {
                                    limit: Some(20),
                                    ..ListOptions::default()
                                })
                                .await?;
                            if let Some(updated) = page.data.into_iter().find(|r| r.id == run.id) {
                                run = updated;
                            } else {
                                break;
                            }
                        }
                    }
                    emit(args, &run, |out| {
                        writeln!(
                            out,
                            "{}  {}  {}  (sessions={}, created={}, updated={})",
                            run.id,
                            run.mode,
                            run.status,
                            run.sessions_processed,
                            run.documents_created,
                            run.documents_updated
                        )?;
                        if let Some(s) = &run.summary {
                            writeln!(out, "{}", clean(s))?;
                        }
                        if let Some(e) = &run.error {
                            writeln!(out, "error: {}", clean(e))?;
                        }
                        Ok(())
                    })?;
                }
            }
        }
        Command::Search(search) => {
            let config = load_config(args).await?;
            let client = client_for(args, &config)?;
            let (member, device_label) = search.provenance.resolve(&config, client.server())?;
            let current = if search.include_current {
                None
            } else {
                current_search_context(&config, client.server())
            };
            let result = client
                .search_from(
                    &SearchRequest {
                        query: search.query.clone(),
                        mode: search.mode,
                        sort: search.sort,
                        limit: Some(search.limit),
                        cursor: search.cursor.clone(),
                        filters: SearchFilters {
                            member,
                            device_label,
                            project_ids: search.project.clone(),
                            unassigned: search.unassigned,
                            harnesses: search.harness.clone(),
                            roles: search.role.clone(),
                            origins: search.origin.clone(),
                            tags: search.tag.clone(),
                            after: search.after,
                            before: search.before,
                            include_tools: search.include_tools,
                            tool_name: search.tool_name.clone(),
                        },
                    },
                    current.as_ref(),
                )
                .await?;
            let mut result = SearchOutput {
                page: result,
                first_context: None,
                first_followup: None,
            };
            if search.open_first
                && let Some(hit) = result.page.data.first()
            {
                let context = client
                    .read_around(
                        hit.message_id,
                        &AroundOptions {
                            before: Some(2),
                            after: Some(2),
                            leaf_id: (hit.leaf_id != hit.message_id).then_some(hit.leaf_id),
                        },
                    )
                    .await?;
                result.first_followup = Some(followup::for_hit(&client, hit, &context).await);
                result.first_context = Some(context);
            }
            if config.viewer.enabled {
                for hit in &mut result.page.data {
                    if let Some(url) = config.viewer.message_url(hit.message_id, Some(hit.leaf_id))
                    {
                        hit.url = url;
                    }
                }
                if let Some(followup::Followup::LaterUserReply {
                    message_id, url, ..
                }) = &mut result.first_followup
                    && let Some(viewer_url) = config.viewer.message_url(*message_id, None)
                {
                    *url = viewer_url;
                }
            }
            emit(args, &result, |out| {
                for (index, hit) in result.page.data.iter().enumerate() {
                    writeln!(
                        out,
                        "{}  [{}]  {}  {} @ {}",
                        clean(&hit.title),
                        hit.session_id,
                        hit.harness,
                        hit.member.as_deref().unwrap_or("unattributed"),
                        clean(hit.device_label.as_deref().unwrap_or("unknown device"))
                    )?;
                    write!(out, "{}", hit.role)?;
                    if let Some(name) = &hit.tool_name {
                        write!(out, "  {}", clean(name))?;
                    }
                    if let Some(at) = hit.timestamp {
                        write!(out, "  {}", at.to_rfc3339())?;
                    }
                    writeln!(out, "  {}\n{}", hit.url, clean(&hit.excerpt))?;
                    if index == 0
                        && let Some(context) = &result.first_context
                    {
                        writeln!(out, "Original exchange")?;
                        show_context(out, context, &config.viewer)?;
                        match &result.first_followup {
                            Some(followup::Followup::LaterUserReply {
                                message_id,
                                url,
                                excerpt,
                                truncated,
                            }) => {
                                writeln!(out, "Later user reply  {}", clean(url))?;
                                if !context.data.iter().any(|m| m.id == *message_id) {
                                    writeln!(out, "{}", clean(excerpt))?;
                                    if *truncated {
                                        writeln!(
                                            out,
                                            "[Continue with sessiondb messages content {message_id}]"
                                        )?;
                                    }
                                }
                            }
                            Some(followup::Followup::Unknown) => writeln!(out, "Outcome unknown")?,
                            Some(followup::Followup::Unavailable) => {
                                writeln!(out, "Later user reply unavailable")?
                            }
                            None => {}
                        }
                    } else {
                        writeln!(out, "{}", hit.show_command)?;
                    }
                    writeln!(out)?;
                }
                if let Some(cursor) = &result.page.next_cursor {
                    writeln!(out, "More results: --cursor {cursor}")?;
                }
                Ok(())
            })?;
        }
        Command::Messages { command } => {
            let config = load_config(args).await?;
            let client = client_for(args, &config)?;
            match command {
                MessageCommand::Show {
                    id,
                    context,
                    before,
                    after,
                    leaf,
                } => {
                    // With only -A or -B, the opposite side has zero context.
                    let width = context.or((before.is_some() || after.is_some()).then_some(0));
                    if width.is_none() && leaf.is_none() {
                        let message = client.message(*id).await?;
                        return emit(args, &message, |out| {
                            show_message(out, &message, &config.viewer)
                        });
                    }
                    let context = client
                        .read_around(
                            *id,
                            &AroundOptions {
                                before: before.or(width),
                                after: after.or(width),
                                leaf_id: *leaf,
                            },
                        )
                        .await?;
                    emit(args, &context, |out| {
                        show_context(out, &context, &config.viewer)
                    })?;
                }
                MessageCommand::Content { id } => {
                    let value = client.content(*id).await?;
                    emit(args, &value, |out| {
                        for b in &value.content {
                            writeln!(
                                out,
                                "{}",
                                serde_json::to_string_pretty(b).unwrap_or_default()
                            )?;
                        }
                        Ok(())
                    })?;
                }
            }
        }
        Command::Status => {
            let config = load_config(args).await?;
            let client = client_for(args, &config)?;
            let value = json!({
                "server": client.server(),
                "info": client.info().await?,
                "sync": sync_status(&LocalState::open(&args.state_dir).await?).await?,
                "viewer": {
                    "enabled": config.viewer.enabled,
                    "port": config.viewer.port,
                    "url": config.viewer.base_url(),
                }
            });
            emit(args, &value, |out| {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                )
            })?;
        }
    }
    Ok(())
}
fn prompt_key(origin: &str) -> Result<String> {
    if !std::io::stdin().is_terminal() {
        return Err(sessiondb_client::Error::Authentication(format!(
            "run sessiondb connect {origin} in a terminal, supply --key-stdin, or set SESSIONDB_API_KEY"
        )).into());
    }
    rpassword::prompt_password(format!("API key for {origin}: "))
        .context("read API key from terminal")
}

async fn stdin_key(origin: &str) -> Result<String> {
    if std::io::stdin().is_terminal() {
        return prompt_key(origin);
    }
    const MAX: u64 = 64 * 1024;
    let mut input = String::new();
    tokio::io::stdin()
        .take(MAX + 1)
        .read_to_string(&mut input)
        .await
        .context("read API key from stdin")?;
    if input.len() as u64 > MAX {
        bail!("API key input exceeds 64 KiB");
    }
    Ok(input.trim_end_matches(['\r', '\n']).to_owned())
}

async fn verify_key(
    origin: &str,
    key: &str,
    timeout: Duration,
) -> sessiondb_client::Result<ServerInfo> {
    Client::new(origin, key.to_owned(), timeout)?.info().await
}

async fn connect(
    args: &Cli,
    url: &str,
    key_stdin: bool,
    member: Option<&MemberHandle>,
) -> Result<()> {
    let origin = config::normalize_server(url)?;
    let config = load_config(args).await?;
    let explicit = if key_stdin {
        Some(stdin_key(&origin).await?)
    } else {
        config::environment_key()?
    };
    let (mut key, from_disk) = match (explicit, config.saved_key(&origin)) {
        (Some(key), _) => (key, false),
        (None, Some(key)) => (key.to_owned(), true),
        (None, None) => (prompt_key(&origin)?, false),
    };
    let timeout = Duration::from_secs(args.timeout);
    let info = match verify_key(&origin, &key, timeout).await {
        Ok(info) => info,
        Err(error) if from_disk && authentication_failure(&error) => {
            if !std::io::stdin().is_terminal() {
                return Err(anyhow::Error::new(error).context(
                    "saved API key rejected; reconnect in a terminal or supply a replacement key",
                ));
            }
            eprintln!("Saved API key rejected.");
            key = prompt_key(&origin)?;
            verify_key(&origin, &key, timeout).await?
        }
        Err(error) => return Err(error.into()),
    };
    if member.is_some() && !info.capabilities.iter().any(|s| s == "setSourceMember") {
        bail!("this server needs the team history upgrade before configuring a member");
    }
    let _lock = config::write_lock(&args.config)?;
    let mut latest = load_config(args).await?;
    if let Some(member) = member {
        latest.members.insert(origin.clone(), member.clone());
    }
    latest.remember(origin.clone(), key);
    config::save(&args.config, &latest)?;
    emit(args, &json!({"server":origin}), |out| {
        writeln!(out, "Connected to {origin}")
    })
}

async fn source_command(
    args: &Cli,
    config: &mut FileConfig,
    command: &SourceCommand,
) -> Result<()> {
    let client = client_for(args, config)?;
    match command {
        SourceCommand::List { page } => {
            let value = client.sources(&page.options()).await?;
            emit(args, &value, |out| {
                for s in &value.data {
                    writeln!(
                        out,
                        "{}\t{}\t{}\t{}\t{}",
                        s.id,
                        s.harness,
                        s.member.as_deref().unwrap_or("unattributed"),
                        clean(&s.device_label),
                        clean(&s.root)
                    )?;
                }
                Ok(())
            })?;
        }
        SourceCommand::Show { id } | SourceCommand::SetMember { id, .. } => {
            let value = if let SourceCommand::SetMember { member, from, .. } = command {
                client
                    .set_source_member(
                        *id,
                        &SourceMemberUpdate {
                            member: member.clone(),
                            expected_member: from.clone(),
                        },
                    )
                    .await?
            } else {
                client.source(*id).await?
            };
            emit(args, &value, |out| {
                writeln!(
                    out,
                    "{}\n{}\n{}\nMember: {}\nDevice: {}",
                    value.id,
                    value.harness,
                    clean(&value.root),
                    value.member.as_deref().unwrap_or("unattributed"),
                    clean(&value.device_label)
                )
            })?;
        }
        SourceCommand::Add {
            detect,
            harness,
            root,
            device_label,
        } => {
            let roots = if *detect {
                if harness.is_some() || root.is_some() {
                    bail!("use --detect or --harness with --root");
                }
                sync::detect()
            } else {
                vec![(
                    harness.context("supply --harness with --root, or --detect")?,
                    root.as_ref().context("supply --root")?.clone(),
                )]
            };
            if roots.is_empty() {
                bail!("no native session stores were found; supply --harness and --root");
            }
            if let Some(label) = device_label {
                config.device_label = Some(label.clone());
            }
            let device = config::device(config);
            let state = LocalState::open(&args.state_dir).await?;
            let mut registered = Vec::new();
            for (harness, root) in roots {
                let root = config::expand(&root)?.canonicalize()?;
                let configured = ConfiguredSource {
                    server: client.server().to_owned(),
                    harness,
                    root,
                };
                let source = sync::ensure_source(
                    &client,
                    &state,
                    &device,
                    config.members.get(client.server()),
                    &configured,
                )
                .await?;
                if !config.sources.contains(&configured) {
                    config.sources.push(configured);
                }
                registered.push(source);
            }
            if *detect {
                config.sync.auto_detect = true;
            }
            config::save(&args.config, config)?;
            emit(args, &registered, |out| {
                for s in &registered {
                    writeln!(out, "Enabled {} {} ({})", s.harness, clean(&s.root), s.id)?;
                }
                Ok(())
            })?;
        }
    }
    Ok(())
}
#[derive(Debug)]
struct Interrupted(u8);
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("interrupted; pending synchronization is saved")
    }
}
impl std::error::Error for Interrupted {}

#[cfg(test)]
mod connection_cli_tests {
    use super::*;
    use std::ffi::OsString;
    #[test]
    fn an_old_installed_watcher_can_restart_with_its_pinned_url() {
        let old = [
            "sessiondb",
            "--config=/fixture/client.toml",
            "--state-dir=/fixture/state",
            "--context=former-name",
            "--server=http://original.example/",
            "--timeout=45",
            "sync",
            "--watch",
        ];
        let args = Cli::try_parse_from(service_upgrade_args(
            old.iter().map(OsString::from).collect(),
        ))
        .unwrap();
        assert_eq!(args.server.as_deref(), Some("http://original.example/"));
        assert_eq!(args.timeout, 45);
        assert!(matches!(
            args.command,
            Command::Sync {
                watch: true,
                command: None
            }
        ));
        assert!(Cli::try_parse_from(["sessiondb", "context", "use", "old"]).is_err());
        let named = ["sessiondb", "--context=old", "sessions", "list"];
        assert!(
            Cli::try_parse_from(service_upgrade_args(
                named.iter().map(OsString::from).collect()
            ))
            .is_err()
        );
        assert!(
            Cli::try_parse_from(["sessiondb", "connect", "http://host", "--name", "old"]).is_err()
        );
        let viewer = Cli::try_parse_from(["sessiondb", "viewer", "--port", "7777"]).unwrap();
        assert!(matches!(
            viewer.command,
            Command::Viewer { port: Some(7777) }
        ));
        let alias = Cli::try_parse_from(["sessiondb", "ui"]).unwrap();
        assert!(matches!(alias.command, Command::Viewer { port: None }));
        assert!(Cli::try_parse_from(["sessiondb", "viewer", "--port", "0"]).is_err());

        let docs_list = Cli::try_parse_from([
            "sessiondb",
            "docs",
            "list",
            "--q",
            "queues",
            "--kind",
            "domain",
        ])
        .unwrap();
        assert!(matches!(
            docs_list.command,
            Command::Docs {
                command: DocCommand::List {
                    q: Some(_),
                    kind: Some(DocumentKind::Domain),
                    ..
                }
            }
        ));
        let docs_show =
            Cli::try_parse_from(["sessiondb", "docs", "show", "review-queues"]).unwrap();
        assert!(matches!(
            docs_show.command,
            Command::Docs {
                command: DocCommand::Show { .. }
            }
        ));
        let refl_run = Cli::try_parse_from([
            "sessiondb",
            "reflection",
            "run",
            "--mode",
            "bootstrap",
            "--days",
            "14",
            "--wait",
        ])
        .unwrap();
        assert!(matches!(
            refl_run.command,
            Command::Reflection {
                command: ReflectionCommand::Run {
                    mode: ReflectionMode::Bootstrap,
                    days: Some(14),
                    wait: true,
                    ..
                }
            }
        ));
    }
}
