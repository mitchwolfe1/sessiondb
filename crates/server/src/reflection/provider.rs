use crate::config::ReflectionConfig;
use anyhow::{Result, anyhow, bail, ensure};
use reqwest::{Client, header::HeaderValue};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, time::Duration};

const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

pub(crate) fn credential() -> Option<HeaderValue> {
    let secret = env::var("SESSIONDB_REFLECTION_API_KEY").ok()?;
    if secret.trim().is_empty() {
        return None;
    }
    let mut value: HeaderValue = format!("Bearer {secret}").parse().ok()?;
    value.set_sensitive(true);
    Some(value)
}

pub(crate) struct ReflectionClient(Client);

impl ReflectionClient {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self(
            Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .build()?,
        ))
    }

    /// Execute one OpenAI-compatible `/chat/completions` call with bounded retries on transient failures.
    pub(crate) async fn chat(
        &self,
        config: &ReflectionConfig,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature_override: Option<f32>,
    ) -> Result<String> {
        self.chat_with_mode(
            config,
            system,
            user,
            max_tokens,
            temperature_override,
            false,
        )
        .await
    }

    async fn chat_with_mode(
        &self,
        config: &ReflectionConfig,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature_override: Option<f32>,
        mut json_mode: bool,
    ) -> Result<String> {
        let endpoint = format!("{}/chat/completions", config.base_url_str());
        let timeout = Duration::from_secs(u64::from(config.timeout_seconds));

        for attempt in 0..3 {
            let mut payload = json!({
                "model": config.model,
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": user },
                ],
                "temperature": temperature_override.unwrap_or(config.temperature),
                "max_tokens": max_tokens,
                "stream": false,
            });
            if let Some(effort) = config
                .reasoning_effort
                .as_deref()
                .filter(|v| !v.trim().is_empty())
            {
                payload["reasoning_effort"] = json!(effort);
            }
            if json_mode {
                payload["response_format"] = json!({ "type": "json_object" });
            }

            let mut request = self.0.post(&endpoint).json(&payload);
            if let Some(auth) = credential() {
                request = request.header(reqwest::header::AUTHORIZATION, auth);
            }
            let sent = tokio::time::timeout(timeout, request.send()).await;
            let response = match sent {
                Ok(Ok(resp)) => resp,
                Ok(Err(err)) if attempt < 2 => {
                    tracing::warn!(error = %err.without_url(), attempt, "reflection transport error; retrying");
                    tokio::time::sleep(Duration::from_secs(2 * (attempt + 1))).await;
                    continue;
                }
                Ok(Err(err)) => return Err(anyhow!(err.without_url())),
                Err(_) if attempt < 2 => {
                    tracing::warn!(attempt, "reflection request timed out; retrying");
                    tokio::time::sleep(Duration::from_secs(2 * (attempt + 1))).await;
                    continue;
                }
                Err(_) => bail!("reflection request timed out"),
            };

            let status = response.status();
            if json_mode && matches!(status.as_u16(), 400 | 422) && attempt < 2 {
                tracing::warn!(%status, "reflection provider rejected response_format json_object; retrying without it");
                json_mode = false;
                continue;
            }
            if matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504) && attempt < 2 {
                tracing::warn!(%status, attempt, "reflection provider transient error; retrying");
                tokio::time::sleep(Duration::from_secs(2 * (attempt + 1))).await;
                continue;
            }
            ensure!(
                status.is_success(),
                "reflection provider returned HTTP {status}"
            );

            let mut bytes = Vec::new();
            let mut response = response;
            while let Some(chunk) = tokio::time::timeout(timeout, response.chunk())
                .await
                .map_err(|_| anyhow!("reflection response body timed out"))?
                .map_err(|e| anyhow!(e.without_url()))?
            {
                ensure!(
                    chunk.len() <= MAX_RESPONSE_BYTES.saturating_sub(bytes.len()),
                    "reflection response exceeded size limit"
                );
                bytes.extend_from_slice(&chunk);
            }

            let parsed: ChatResponse = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("invalid chat completions response: {e}"))?;
            let content = parsed
                .choices
                .into_iter()
                .next()
                .and_then(|c| c.message.content)
                .ok_or_else(|| anyhow!("reflection provider returned no message content"))?;
            return Ok(content);
        }
        unreachable!("bounded retry loop returns on final attempt")
    }

    /// Request a JSON object from the reflection provider, using `response_format: json_object`
    /// (with automatic fallback if unsupported) and retrying once on malformed JSON.
    pub(crate) async fn chat_json(
        &self,
        config: &ReflectionConfig,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature_override: Option<f32>,
    ) -> Result<Value> {
        let mut last_err = None;
        for attempt in 0..2 {
            let content = self
                .chat_with_mode(config, system, user, max_tokens, temperature_override, true)
                .await?;
            match super::extract_json_value(&content) {
                Ok(value) => return Ok(value),
                Err(err) => {
                    tracing::warn!(
                        %err,
                        attempt,
                        content_len = content.len(),
                        "reflection JSON decode failed; retrying"
                    );
                    last_err = Some(err);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow!("reflection JSON decode failed")))
    }
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, extract::State, http::StatusCode, routing::post};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use url::Url;

    #[tokio::test]
    async fn retries_transient_failure_and_passes_reasoning_effort() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let app = Router::new()
            .route(
                "/v1/chat/completions",
                post(
                    |State(c): State<Arc<AtomicUsize>>, Json(body): Json<Value>| async move {
                        let n = c.fetch_add(1, Ordering::SeqCst);
                        assert_eq!(body["model"], "test-model");
                        assert_eq!(body["reasoning_effort"], "none");
                        if n == 0 {
                            return Err(StatusCode::SERVICE_UNAVAILABLE);
                        }
                        Ok(Json(json!({
                            "choices": [{
                                "message": {
                                    "role": "assistant",
                                    "content": "{\"ok\": true}"
                                }
                            }]
                        })))
                    },
                ),
            )
            .with_state(counter);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let config = ReflectionConfig {
            enabled: true,
            base_url: Url::parse(&format!("http://{addr}/v1")).unwrap(),
            model: "test-model".into(),
            reasoning_effort: Some("none".into()),
            temperature: 0.2,
            timeout_seconds: 15,
            idle_minutes: 0,
            fast_interval_minutes: 60,
            slow_interval_hours: 168,
            lookback_days: 14,
        };
        let client = ReflectionClient::new().unwrap();
        let val = client
            .chat_json(&config, "sys", "usr", 256, None)
            .await
            .unwrap();
        assert_eq!(val["ok"], true);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        server.abort();
    }
}
