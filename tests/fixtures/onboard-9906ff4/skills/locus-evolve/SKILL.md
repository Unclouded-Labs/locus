---
name: locus-evolve
description: Plan or implement a change within established architecture. Use to extend behavior, move responsibilities, change ownership or contracts, or introduce a justified new architectural role.
---

# Evolve established architecture

1. Identify the current owner, behavior, dependencies, and consumers of the requested change. Inspect the active source path and relevant policy before choosing where work belongs. Load [locus-discover](../locus-discover/SKILL.md) if these cannot be located directly.
2. Classify the change using the [proposal reference](../../reference/proposals.md). For a local implementation change, a short rationale and affected responsibility usually suffice. For a significant extension, mutation, or introduction, capture the intended change before editing. Distinguish newly added behavior from previously implicit behavior being declared. When there is a declared graph, retain a baseline map and [evaluate the proposal](../../reference/cli.md) against it.
3. Prefer an existing role or contract when it can own the capability coherently. Surface moves of responsibility, ownership, contract, or policy before carrying them out. For changes spanning versions, give the transition, coexistence assumptions, and recovery path. Tie any compatibility work to real consumers or data.
4. Implement the smallest authorized slice through its normal entry point. Maintain affected declarations using [locus-annotate](../locus-annotate/SKILL.md) when the project uses them. Keep responsibility and policy changes visible in the diff.
5. Observe the changed path and compare the result with the intended change. Use [locus-verify](../locus-verify/SKILL.md) when a conformance assessment is needed. Record material deviations and their effect.

Return the implemented or proposed change, its architectural consequences, and the evidence available at the end of the task.

## Consult when needed

- [Evolution](../../knowledge/evolution.md) for compatibility, migration, and reversibility.
- [Ownership](../../knowledge/ownership.md), [boundaries](../../knowledge/boundaries.md), and [contracts](../../knowledge/contracts.md) when moving duties or modifying seams.
- [Lifecycle](../../knowledge/lifecycle.md) and [failure](../../knowledge/failure.md) when transitions or partial completion affect the result.
