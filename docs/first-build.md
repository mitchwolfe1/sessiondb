# First build

The baseline demonstrated a complete round trip. A client collected an unassigned native session, synced it and read or exported it through the CLI and API. PostgreSQL held the catalog, SeaweedFS 4.54 held original bytes, and one instance key authenticated the client. [Architecture decision](decisions/0014-sessions-and-synchronous-files.md) · [Validation record](validation/first-build.md)

## Baseline operation subset

OpenAPI marks these 15 original operations with `x-first-build: true`. The current server implements 24 operations. [OpenAPI](openapi.yaml) · [Current capabilities](implementation.md)

| Area | Operation IDs |
| --- | --- |
| Service | `getLiveness`, `getReadiness`, `getServerInfo` |
| Sources and originals | `listSources`, `createSource`, `getSource`, `listSourceFiles`, `getOriginalContent` |
| File upload | `uploadSourceFile` |
| Sessions | `listSessions`, `getSession`, `listSessionMessages`, `getMessage`, `getMessageContent`, `exportSession` |

## Acceptance

- Backfill a home-directory session with no project label.
- Verify bytes and validate every native record before storage. Reject a malformed file without changing previously accepted data.
- Checkpoint each HTTP 200 receipt independently. Recover a lost response or outage without duplicate messages and reject stale conflicting writes.
- Preserve verified appends, rewrite generations, catalog edits, branches, subagents, ranges, artifacts and exact native export bytes.
- Require the shared key on all `/v1` reads and writes. Verify equal access for two clients and restore a working catalog and original store from backup.

Subsequent milestones added polling, login services, team attribution and search. [Delivery plan](roadmap.md)
