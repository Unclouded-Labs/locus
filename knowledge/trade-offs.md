# Trade-offs

Architectural evaluation starts with the properties required by the workload and the people operating it. Some properties are constraints, such as a correctness guarantee or a memory limit. Others are objectives, such as lowering median latency. Comparing options is useful when the competing benefits and costs are observable and tied to conditions.

## Compare viable designs

A shared database transaction can preserve an invariant immediately and reduce coordination code. Independent stores can make ownership and scaling clearer, with asynchronous coordination and repair as the price. Decide whether delayed visibility is allowed and how failure is handled before comparing operational flexibility.

A local replica can reduce latency at the cost of synchronization and freshness. Direct reads may be adequate for rare decisions that need the latest committed state. Different paths can use different guarantees when their purpose is explicit. A measurement of cache hit latency alone says little about the slow path or the number of invalidation failures.

## Make the preference testable

- What must hold in every acceptable design, and what are users willing to trade?
- What changes between typical and stress conditions? Which tail or recovery cost dominates?
- Who bears each cost, on which operation, and how often? What extra state or decisions must they manage?
- Which observation would make the second option preferable? Can the design be reversed once that evidence arrives?
- Are the alternatives genuinely different in behavior, or do they move complexity between layers?

Write a short decision with conditions, the alternative considered, and the evidence or threshold that could reverse it. Keep preferences separate from policy violations. Where measurements are unavailable, label assumptions and choose the smallest test that would invalidate a consequential one. See [coupling](coupling.md) for coordination cost and [evolution](evolution.md) for the cost of reversal.
