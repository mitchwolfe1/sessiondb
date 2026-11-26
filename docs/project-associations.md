# Project associations

A project is a catalog label for related sessions. A session can have zero, one or several projects, independently of its collecting source and launch directory.

```text
source root:        /home/ada/.claude/projects
starting directory: /home/ada
project:            payments
repository:         /home/ada/work/payments
```

## Collection and grouping

The client syncs its selected native stores, subject to local exclusions. A session with `project_ids: []` is unassigned and still participates in search. An upload can supply existing project IDs as initial labels. The server rejects unknown labels before storage. [Automatic sync](sync.md)

## Assignment

Project administration, later edits and directory matching rules are planned. The proposed `PATCH /sessions/{id}` replaces `project_ids`. Omit the field to keep existing associations or send `[]` to clear them. Sync preserves manual edits and the recorded cwd.

Proposed directory rules can assign several initial labels. An unmatched session still syncs. Repository paths mentioned in tool calls can suggest labels but do not establish ownership.

## Search and access

Use a project UUID for `--project` or select unassigned sessions with `sessiondb sessions list --unassigned`. A session matching several selected projects appears once. Every instance key holder can read the whole collection regardless of labels. [Data model](data-model.md) · [Access control](access-control.md)
