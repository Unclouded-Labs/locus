# Ownership

Identify the exact concept or invariant before assigning an owner. A canonical definition, custody of bytes, permission to mutate, and the duty to reconcile can reside in different components. One conceptual owner can span a group of processes or a replicated store if they follow one write and conflict-resolution contract. Similar value names in two modules are a reason to inspect the paths, not proof of competing truth.

## Compare valid arrangements

An order service may own order status and publish a read model to support queries. That read model can lag when the contract permits it. Its consumer should identify the projection version when using the answer to make a consequential decision. A different system can put inventory and order updates under one transaction if the two invariants require atomicity. That reduces inter-service disagreement but couples their data and operational lifecycles.

A shared domain rule may be calculated in several places. Compiling all copies from a versioned source and ensuring that effectful consumers accept only matching versions can preserve one definition. Two teams interpreting the same rule independently can produce conflicting results even if one service writes the final value.

## Follow writes and repair

- Where is a value first created, which paths can mutate it, and what reconciles disagreement?
- Does a cache, dashboard, or importer republish data with preserved lineage, or originate an authoritative update?
- For a migration, can the old writer still commit after the authority has moved? Who repairs writes made in the transition?
- If the persisted representation is lost, what rebuilds it and what information cannot be reconstructed?

Follow one real change from the initiating command to durable state. Include an alternate writer, retry, or reconciliation path if it affects the invariant. When names and screens disagree with write behavior, state the ownership criterion and cite the actual writer or reconciliation rule. Use [authority](authority.md) for who may decide and [state](state.md) for what consumers can rely on after the write.
