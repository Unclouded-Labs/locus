# Behaviour

A dependency graph can identify participants in an operation. It cannot tell you which runs first, which waits, or when an effect becomes visible. Start with an entry point and a representative request. Carry the relevant inputs through guards, branches, callbacks, and acknowledgments. Conclude with what a caller or downstream component can actually observe.

## Reason about execution choices

A synchronous call chain makes a success reply easier to interpret when the requested effect must complete during the call. It also extends blocking and propagates failure across the chain. A job submission can reply after durable acceptance and complete later. That design needs an identity and an explicit way to distinguish accepted, applied, failed, and unknown. Calling both replies “success” conceals a contract difference.

An orchestrator can make ordering explicit when steps share a transaction or must release resources together. An event-driven flow can isolate producers and allow independent work, but ordering across consumers may require version constraints, durable checkpoints, or reconciliation. Use the actual dependency between outcomes to decide whether a sequence is necessary.

## Trace by scenario

- What is the last guard before the first irreversible state change or dispatch?
- Which failures are recoverable in the current request and which terminate an owning session?
- If a callback or queued job runs later, what state and authority does it observe?
- What can start before readiness, and what evidence confirms the whole operation versus one preceding step?
- Under concurrency, which ordering is required and where is it enforced?

Compare a normal path with a rejection or retry. Find the dispatch, state mutation, error reply, and cleanup instead of inferring behavior from method names. Runtime observations establish the exercised configuration and path. [Lifecycle](lifecycle.md) covers validity across operations, while [failure](failure.md) covers effects interrupted between steps.
