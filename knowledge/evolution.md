# Evolution

Architectural change affects existing callers, data, obligations, and operating practices. Treat transition as part of the design whenever two versions can overlap or old data can return. A smaller local patch can have broader architectural consequences than a large change inside an existing role.

## Choose a transition that fits the consumers

A coordinated cutover can be simple when all consumers can stop, migrate, and restart together. It needs a recoverable checkpoint and a way to detect an incomplete cutover. An expand-and-contract migration supports independent releases by first adding a compatible path, moving actual consumers, then removing the old path once evidence shows they no longer use it. A compatibility seam earns its cost when a real consumer needs that overlap.

Changing the writer is more than changing a read endpoint. A migration can initially mirror writes to a destination and reconcile discrepancies before transferring authority. After cutover, an old writer can reintroduce inconsistency unless it is fenced or redirected. A rollback may require replaying newer writes. Restoring old code alone can revive a schema or authority that no longer matches stored state.

## Establish the before, during, and after

- Which responsibilities or guarantees change, and which existing behavior must remain visible through the transition?
- What old configuration, persisted data, or inactive client might return after deployment?
- Can a migration repeat or resume after interruption? Who checks progress and decides when to retire the old path?
- At which point can the change still be reversed? What evidence supports rolling backwards after new writes?
- Does a changed declaration express newly added behavior or clarify a previous omission?

Trace one old consumer, one new consumer, and a failure at the transition when relevant. Capture the actual authority change and retirement evidence. [State](state.md) addresses data compatibility and reconstruction. [Contracts](contracts.md) addresses versioned obligations.
