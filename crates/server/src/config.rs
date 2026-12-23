use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sessiondb_types::Limits;
use std::{env, net::SocketAddr, path::Path};
use url::Url;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub listen: SocketAddr,
    pub public_url: Url,
    pub objects: Objects,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub telemetry: Telemetry,
    #[serde(default)]
    pub reflection: Option<ReflectionConfig>,
}

/// Optional server-level configuration for scheduled session reflection and living topical documents.
/// Supply any endpoint Bearer token via the fixed `SESSIONDB_REFLECTION_API_KEY` environment variable.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReflectionConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub base_url: Url,
    pub model: String,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default = "default_reflection_temperature")]
    pub temperature: f32,
    #[serde(default = "default_reflection_timeout")]
    pub timeout_seconds: u32,
    #[serde(default = "default_idle_minutes")]
    pub idle_minutes: u32,
    #[serde(default = "default_fast_interval_minutes")]
    pub fast_interval_minutes: u32,
    #[serde(default = "default_slow_interval_hours")]
    pub slow_interval_hours: u32,
    #[serde(default = "default_lookback_days")]
    pub lookback_days: u32,
}

fn default_true() -> bool {
    true
}
fn default_reflection_temperature() -> f32 {
    0.2
}
fn default_reflection_timeout() -> u32 {
    180
}
fn default_idle_minutes() -> u32 {
    20
}
fn default_fast_interval_minutes() -> u32 {
    60
}
fn default_slow_interval_hours() -> u32 {
    168
}
fn default_lookback_days() -> u32 {
    14
}

impl ReflectionConfig {
    pub fn validate(&self) -> Result<()> {
        validate_http_url(&self.base_url)?;
        if self.model.trim().is_empty()
            || self.model.len() > 512
            || self.model.chars().any(char::is_control)
        {
            bail!("reflection.model must be a non-empty string without control characters");
        }
        if let Some(ref effort) = self.reasoning_effort
            && (effort.len() > 64 || effort.chars().any(char::is_control))
        {
            bail!("reflection.reasoning_effort must be <= 64 characters without control chars");
        }
        if !(0.0..=2.0).contains(&self.temperature) {
            bail!("reflection.temperature must be within 0.0..=2.0");
        }
        if !(10..=600).contains(&self.timeout_seconds) {
            bail!("reflection.timeout_seconds must be within 10..=600");
        }
        if self.idle_minutes > 1440 {
            bail!("reflection.idle_minutes must be within 0..=1440");
        }
        if !(5..=1440).contains(&self.fast_interval_minutes) {
            bail!("reflection.fast_interval_minutes must be within 5..=1440");
        }
        if !(1..=720).contains(&self.slow_interval_hours) {
            bail!("reflection.slow_interval_hours must be within 1..=720");
        }
        if !(1..=365).contains(&self.lookback_days) {
            bail!("reflection.lookback_days must be within 1..=365");
        }
        Ok(())
    }

    pub fn base_url_str(&self) -> String {
        self.base_url.as_str().trim_end_matches('/').to_owned()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Objects {
    pub provider: String,
    pub endpoint: Option<Url>,
    pub bucket: String,
    #[serde(default = "region")]
    pub region: String,
    #[serde(default)]
    pub path_style: bool,
}
fn region() -> String {
    "us-east-1".into()
}
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Telemetry {
    pub log_format: String,
    pub metrics_listen: Option<SocketAddr>,
}
impl Default for Telemetry {
    fn default() -> Self {
        Self {
            log_format: "json".into(),
            metrics_listen: None,
        }
    }
}
impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let mut value: Self =
            toml::from_str(&std::fs::read_to_string(path).context("read server configuration")?)
                .context("parse server configuration")?;
        if let Ok(listen) = env::var("SESSIONDB_LISTEN") {
            value.listen = listen.parse().context("SESSIONDB_LISTEN")?;
        }
        if let Ok(url) = env::var("SESSIONDB_PUBLIC_URL") {
            value.public_url = url.parse().context("SESSIONDB_PUBLIC_URL")?;
        }
        if let Ok(endpoint) = env::var("SESSIONDB_S3_ENDPOINT") {
            value.objects.endpoint = Some(endpoint.parse().context("SESSIONDB_S3_ENDPOINT")?);
        }
        if let Some(ref mut refl) = value.reflection {
            if let Ok(base) = env::var("SESSIONDB_REFLECTION_BASE_URL") {
                refl.base_url = base.parse().context("SESSIONDB_REFLECTION_BASE_URL")?;
            }
            if let Ok(model) = env::var("SESSIONDB_REFLECTION_MODEL") {
                refl.model = model;
            }
        }
        value.validate()?;
        Ok(value)
    }

    pub fn enabled_reflection(&self) -> Option<&ReflectionConfig> {
        self.reflection.as_ref().filter(|r| r.enabled)
    }

    pub fn validate(&self) -> Result<()> {
        crate::auth::Authenticator::from_env()?;
        if self.objects.provider != "s3" {
            bail!("objects.provider must be s3");
        }
        if self.objects.bucket.is_empty() {
            bail!("objects.bucket is required");
        }
        validate_http_url(&self.public_url)?;
        if self.public_url.path() != "/" {
            bail!("public_url must contain only its scheme, host, and port");
        }
        if self.limits.max_file_bytes == 0 || self.limits.max_file_bytes > 256 * 1024 * 1024 {
            bail!("max_file_bytes must be within 1..268435456");
        }
        if let Some(ref reflection) = self.reflection {
            reflection.validate()?;
        }
        Ok(())
    }
    pub fn database_url(&self) -> Result<String> {
        env::var("SESSIONDB_DATABASE_URL").map_err(|_| {
            anyhow::anyhow!(
                "SESSIONDB_DATABASE_URL must be set to a valid UTF-8 PostgreSQL connection URL"
            )
        })
    }
}
pub fn validate_http_url(url: &Url) -> Result<()> {
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("URLs must not contain credentials, query strings, or fragments");
    }
    if !matches!(url.scheme(), "http" | "https") {
        bail!("URL scheme must be HTTP or HTTPS");
    }
    Ok(())
}
