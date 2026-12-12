---
name: locus-verify
description: Evaluate architectural conformance by comparing intent, declarations, and implementation evidence. Use after a change, to investigate locus check findings, or to audit whether annotations and policy reflect source or runtime behavior.
---

# Verify architectural conformance

1. Collect the intended decision, rules, and scope. When verifying a change, read its pre-edit proposal or diff baseline and identify what should differ. Mark missing intent explicitly.
2. Inspect affected declarations and run [`locus check`](../../reference/cli.md). Review source attribution, justified exclusions, and findings. If you have a saved map and proposal, use `locus diff` to identify missing and unexpected changes. Read [policy semantics](../../reference/policies.md) to establish what each rule tests.
3. Independently trace relevant source or run the focused behavior. Select evidence that can expose the proposed violation. For ownership, trace the actual write or decision. For lifecycle, trace the transition and cleanup. For boundary direction, inspect the active caller and callee rather than relying on naming. Record how the path was selected and which cases remain untested.
4. Compare the intended behavior, current declarations, and observed evidence for each material claim. A missing declaration, source divergence, and insufficient evidence are different results. Read the observer scope before making implementation claims.
5. Report a scoped verdict with evidence and concrete discrepancies. Preserve the declared policy and evidence while reporting conflicts. Changes to annotations or implementation require the task to authorize them.

For closeout, link evidence in the [work-unit feedback](../../reference/skills.md#register-and-close-work)
and run `locus check --complete <ID> --feedback <RECEIPT>`. Pass the completed
work ID to `locus diff --work` for proposal comparison.

## Consult when needed

- [Behaviour](../../knowledge/behaviour.md), [lifecycle](../../knowledge/lifecycle.md), and [failure](../../knowledge/failure.md) for selecting tests and tracing runtime claims.
- [Ownership](../../knowledge/ownership.md), [state](../../knowledge/state.md), and [contracts](../../knowledge/contracts.md) for conformance claims about writes, projections, and callers.
