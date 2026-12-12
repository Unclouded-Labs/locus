# Authority

Authority is the right to make a decision for a scope and time. Name the decision before naming the authority. A host can refuse execution because a local limit is exhausted while a scheduler remains responsible for choosing among hosts. The host's veto and the scheduler's placement choice are distinct decisions with different inputs. Carry that distinction through delegation and reporting.

## Choose where a decision is made

A central admission service can enforce a global quota and order competing requests. That works when the latency and availability of the service fit the workload. An alternative is to delegate bounded quota to each worker. Those workers can admit requests locally during an interruption, but the grants must collectively preserve the global bound. The trade-off is visible when demand shifts between workers and an unused grant is stranded on a quiet host.

Multiple parties can act on one object if they decide on disjoint partitions, during non-overlapping terms, or by a defined merge rule. For exclusive actions, follow the fencing token or equivalent check to the operation that commits the effect. A coordinator electing a new owner is insufficient if the old owner can still perform writes.

## Trace the decision and its enforcement

- Who defines the eligibility policy, who applies it, and who can veto it? Which caller can change a rule?
- What grants authority and what expires or revokes it? What prevents an old grant from surviving revocation at the point of effect?
- Can an observation such as “ready” or “cached” be mistaken for permission to act? What operation actually authorizes the next step?
- If two parties disagree or lose contact, does one block, may both proceed, or is a reconciliation rule part of the contract?

Inspect where a decision is made, where permission is checked, and what happens on a stale, missing, or conflicting grant. A failure can manifest as duplicate execution, a valid placement that cannot proceed, or an unowned decision that each participant assumes another has made. Read [ownership](ownership.md) when the same participants also persist or mutate the underlying state.
