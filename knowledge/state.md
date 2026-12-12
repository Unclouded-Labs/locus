# State

Reason about an invariant over reads and writes. “Consistent” is too broad. A display may tolerate a stale account name while a withdrawal must not observe a balance older than the last committed withdrawal. Separate canonical records, derived data, local process state, and acknowledgments. For each copy, ask which version it represents and when it can be used.

## Choose semantics by use

A write-through cache can reduce read latency with explicit invalidation or version validation. It still needs a recovery story if the writer commits while invalidation fails. An asynchronously materialized projection can handle high fan-out and rebuild from a history, but consumers must tolerate its lag or wait for a known version. A source read is often the simplest choice for a rare, decision-critical operation.

Partitioning independent keys can give each key a clear write path. An invariant across keys then needs a coordinator, transaction, or an explicit compensating protocol. If concurrent changes commute, merging may be valid. Check deletions, ordering, and duplicate delivery before generalizing a merge rule from successful updates.

## Probe the awkward reads

- Can a reader observe an old value after a write was acknowledged? Does read-your-writes apply across hosts or only within a session?
- What does a lost invalidation, replayed update, or eviction followed by a refill do to the observed version?
- Who applies a tombstone, and can an older replica resurrect a deleted value?
- Which state is durable, reconstructible, or local to a process or device? Which starts empty after recovery?

Use one read-after-write or restart timeline to identify the guarantee the design actually provides. Record the writer, version, acknowledgment, and admissible lag at the read point. [Lifecycle](lifecycle.md) helps when a state transfer or reset changes when a copy becomes valid.
