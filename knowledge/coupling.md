# Coupling

Coupling is a requirement that two parts know about, coordinate with, or change with one another. It can be structural through types, temporal through ordering and availability, spatial through shared placement, or semantic through an unwritten agreement. Removing an import can leave the strongest coupling intact.

## Trace what changes together

A direct in-process call is visible, cheap, and easy to move with its caller. That relationship may suit two pieces that always release together. A versioned event can decouple deployment and execution timing, while giving consumers a lasting dependency on event meaning, key identity, and replay behavior. A queue solves a temporal availability problem only if the producer's work can complete before the consumer acts.

A device-local cache can make transfers cheap but tie placement to a particular host and memory budget. An independent service can centralize consistency rules while adding failure and latency coupling to its callers. Choose which dependency matters and inspect the operational path that carries it.

## Diagnose the actual cost

- What other component must change if this schema, invariant, limit, or timing changes?
- Must these participants run together, co-locate, deploy in order, or share a clock?
- If an implementation is replaced behind its interface, which callers still assume details of its results or timing?
- Is an adapter containing a real dependency, or moving that knowledge into documentation and retry logic?
- What is the cost of preserving a small shared contract versus giving each side a separate representation?

Trace one plausible change from its origin to affected consumers. List mandatory modifications and coordination points. Separate a potential path from a demonstrated constraint. [Boundaries](boundaries.md) helps express the isolation being sought. [Evolution](evolution.md) covers the changes that can be staged over time.
