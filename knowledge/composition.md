# Composition

Composition combines responsibilities into a working flow. Choose boundaries around reasons to change and independently testable obligations. An orchestration component may select and order work without becoming the canonical owner of the participants' state. A caller choosing several mechanisms should exercise their public guarantees, including cleanup and partial failures.

## Pick where coordination belongs

A single application service can coordinate validation, mutation, and response for a small transaction. Splitting those steps into separate services can increase coordination cost without buying independence. When workflows need different providers, parallelism, or distinct recovery policies, a visible orchestration layer can own the sequence while delegating storage and execution.

Decentralized consumers of events can compose by agreeing on facts and independent reactions. This fits when downstream effects do not need to finish before upstream success. If domain rules require several changes to be visible together, explicit coordination may be easier to reason about. Identify the code that remembers pending work and handles updates that arrive after failure.

## Test a proposed decomposition

- Which group of work changes for the same reason, and what is the first requirement that makes it vary independently?
- Who chooses the order or provider? Is the choice meaningful enough to justify a contract?
- Where are ownership and rollback boundaries? Can the orchestrator compensate without writing another component's internal state?
- Does a new interface hide meaningful variation, enforce a constraint, or shift one call through more names?
- Can one full request be traced without relying on invisible subscriptions or assumptions about shared mutable state?

Sketch one path and one alternative before introducing a general framework. Describe the responsibilities exchanged at each seam. [Contracts](contracts.md) covers obligations at the seam, and [behaviour](behaviour.md) covers the resulting order and coordination.
