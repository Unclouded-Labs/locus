# Resources

Resources are constrained by locality, capacity, ownership, and time. Name a unit that represents the actual bottleneck, such as resident bytes, warmed slots, transfer bandwidth, or one exclusive device lease. Inventory describes what exists. Eligibility concerns what can meet the task. Availability and expected completion can change after planning.

## Place and prepare deliberately

A fixed placement can be appropriate for pinned data, a required numerical implementation, or a dedicated workload. Dynamic placement can choose among prepared candidates as demand shifts. It needs compatible execution paths and a cost model that includes queueing, setup, transfer, computation, and downstream work. The geographically closest or nominally fastest device may complete last once these costs are included.

Ahead-of-time preparation can bound request-path cost by reserving or warming capacity before requests arrive. On-demand work can reduce idle capacity for intermittent workloads with a looser latency contract. If demand exceeds prepared capacity, rejection preserves resource bounds, a bounded queue trades wait for completion, and an explicitly admitted cold path trades startup cost for flexibility. Each choice needs visible outcomes and a limit.

## Follow capacity through the path

- When does capacity become usable, who owns it, and which acknowledgment demonstrates that state?
- Are cached bytes local, resident in execution memory, or bound to an admitted slot? What cost remains between them?
- Which constraints exclude a candidate, and which costs rank the eligible candidates?
- What must drain before reuse or release? Can stale grants still consume a resource?
- Which outcome exposes shortage and who decides whether to queue, reject, or prepare more?

Compare one saturated or degraded path with the normal case. Record units, location, and phase in any capacity or performance claim. Use [lifecycle](lifecycle.md) for readiness transitions and [authority](authority.md) for enforcement at reservation and use.
