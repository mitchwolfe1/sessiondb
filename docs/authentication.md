# Authentication

Set a nonempty `SESSIONDB_API_KEY` in the server environment. Clients send it as `Authorization: Bearer <key>`. The server uses a constant-time comparison and returns HTTP 401 for a missing or incorrect key. Each key holder has full access to the instance. [Access control](access-control.md)

## Request boundary

All `/v1` routes require the key. `/healthz`, `/readyz` and static `/openapi.yaml` are public. Use HTTPS across untrusted networks. Plain HTTP sends the key and transcripts in cleartext and is suitable for loopback or a protected network such as Tailscale. [Transport decision](decisions/0016-http-private-networks.md)

## CLI and SDK

`sessiondb connect SERVER_URL` prompts for the key, verifies it against `/v1/info` and saves it for that exact origin in the private client config. The watcher reads the same file. Scripts can override the saved key with `SESSIONDB_API_KEY`. Check access with `sessiondb status`. [Client configuration](cli.md#configuration)

Pass the server URL, key and timeout to the Rust SDK’s `Client::new`. All uploads and downloads use the SessionDB API. The server holds the separate object-store credentials.

## Provisioning and rotation

Provision the server key through the service environment. Keep it out of URLs, command arguments and logs. To rotate it, replace the server environment value, restart the server and reconnect clients with `sessiondb connect SERVER_URL`. Update any client environment overrides as well. [Server configuration](operations.md#configuration-and-credentials)
