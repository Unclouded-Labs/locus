# Contracts

A contract binds participants to guarantees and obligations. A type or message schema can constrain data shape. Semantics such as idempotency, ordering, context lifetime, a usable error reply, or safe retries may depend on an implementation or protocol rule. Name the party responsible for each promise and the evidence that a caller can use.

## Choose the amount of separation

A direct call to a concrete component can be appropriate when caller and implementation evolve together. A stable contract is valuable when multiple backends are independently selected, an adapter hides details a caller should never learn, or releases across a seam overlap. If implementations accept the same typed input but differ in rounding, retention, or error effects, interchangeable syntax is an inadequate contract.

Additive fields often support mixed versions when producers and consumers agree on omission and defaults. Adding an optional field can still change semantics if an old receiver silently ignores a requested guarantee. For an opt-in property, decide who negotiates support and what failure looks like when it is absent.

## Inspect both sides

- Which inputs are valid, who validates them, and at what point are they rejected?
- Does a failure mean no effect, a partial effect, or an unknown effect? What can be retried, and with which identity?
- What resources or state does the call borrow, transfer, reserve, or consume?
- Which compatible versions are actually deployed, and who first acts on new behavior?
- Is there a focused acceptance or rejection case that works through each supported implementation?

Read the callers as well as the declaring interface. A caller may rely on an unstated guarantee established in practice. Compare possible changes against that observable obligation. Use [evolution](evolution.md) to reason about changing the contract without making existing data or callers unusable.
