# Failure

Start with the invariant that must survive interrupted work and the ambiguity an observer faces. A timeout can mean the operation never started, committed without a reply, or still runs. A successful retry needs a way to distinguish these outcomes or a guarantee that repeating the operation is safe.

## Choose containment and recovery together

A single transaction can make several updates visible as a unit within one store. It offers a clear failure boundary at the cost of shared latency and availability. When steps span separate authorities, a durable workflow can track completed effects and resume or compensate them. Compensations are new effects. A cancellation may release inventory but cannot undo an email already delivered. State which obligations can be restored.

A fallback cache can keep reads available during an outage if its age and intended use are visible. For an operation that grants permission or consumes exclusive capacity, stale answers may violate the core invariant. An explicit unavailable result can preserve correctness there. Keep the fallback decision with the owner of the guarantee.

## Walk an interruption

- If a process stops immediately before or after the first committed effect, what state can each participant recover?
- Which error can the caller handle locally, and which failure must end a session or isolate an unhealthy dependency?
- Can a failed response trigger extra committed work on retry? What identifies the original attempt?
- Is backpressure bounded, and can a fallback propagate the outage by overloading a dependent service?
- What evidence distinguishes a temporarily delayed effect from a lost one?

Trace one meaningful interruption and include cleanup or reconciliation. Verify recovery by observing an end state or a subsequent accepted operation where feasible. A partial receipt supports the stage it records. See [contracts](contracts.md) for what the caller may infer from a particular error.
