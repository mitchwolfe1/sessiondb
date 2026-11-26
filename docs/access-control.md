# Access control

Each SessionDB instance has one shared collection. Anyone with its API key can search every session, download originals and artifacts, upload files and change source labels. Member handles, devices and projects describe the work. They confer no permissions. Use a separate instance, database and object namespace when two collections need independent access. [Instance-key decision](decisions/0013-instance-api-key.md)

## What gets shared

Each workstation chooses its native stores. Starting sync backfills their history. Client v0.4.0 also supports exclusions by launch directory and private harness sessions. Once uploaded, a session stays accessible even if its local file disappears. [Team setup](cli.md#set-up-a-teammate) · [Local privacy](sync.md#local-privacy)

## Server access

Every `/v1` route requires the key, including `/v1/info`, exports and original file reads. Health, readiness and the static OpenAPI contract are public. Protect remote traffic with HTTPS or a private encrypted network. Restrict the metrics listener and storage endpoints separately. [Authentication](authentication.md) · [Operations](operations.md)

## Revocation

Replacing the instance key revokes future access for all clients using the old key. Distribute the new key to the people who should retain access. [Rotation procedure](authentication.md#provisioning-and-rotation)
