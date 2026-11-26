# Local sync exclusions

Status: accepted. Extends [collection and project associations](0008-collection-and-project-associations.md) and [team history](0024-team-history.md).

A workstation shares sessions in its configured stores by default. Its owner can exclude one or more launch directories, including descendants, before sending originals. The same decision applies to new snapshots and previously queued uploads. Directory rules use native launch metadata and apply across destinations. With exclusions configured, an unresolved launch directory defers collection. Removing a rule permits backfill. Already accepted generations retain their existing access and retention.

For a private session within an otherwise shared workspace, the client launches the harness with a separate local store. The sync scanner skips this store regardless of the launch directory. All key holders retain access to everything uploaded to the instance. These controls require only a client change.
