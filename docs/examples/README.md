# Contract examples

These synthetic files illustrate the wire schemas and config formats. For a runnable local server, see [Build and run](../development.md#local-services).

| File | Example |
| --- | --- |
| [server.toml](server.toml) | Listener, object store, telemetry and file limit. Server secrets come from the environment. |
| [client.toml](client.toml) | Default URL, members, native stores and sync settings. |
| [source-create.json](source-create.json) | Register a native store. |
| [session.json](session.json) · [session-unassigned.json](session-unassigned.json) | A session with a project label and one with none. |
| [message.json](message.json) · [content-reference.json](content-reference.json) | Assistant text, tool input and a pointer to full content. |
| [session-update.json](session-update.json) | Proposed project reassignment. |
| [search-request.json](search-request.json) · [search-response.json](search-response.json) | Filtered keyword search, citations and coverage. |
| [file-upload.json](file-upload.json) · [file-upload-result.json](file-upload-result.json) | Metadata for a new path and its successful per-file receipt. |
| [embedding-profile.json](embedding-profile.json) | Optional semantic/hybrid profile. |
| [problem.json](problem.json) | RFC 9457 error with an application code. |

Upload sizes and hashes are illustrative. For a real upload, compute them from the exact bytes you send. The contract checker validates each JSON example against its [OpenAPI schema](../openapi.yaml) and parses the TOML files.
