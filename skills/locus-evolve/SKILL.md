---
name: locus-evolve
description: Plan or implement a change within established architecture. Use to extend behavior, move responsibilities, change ownership or contracts, or introduce a justified new architectural role.
---

# Evolve established architecture

Decide where the change belongs before planning it.

1. Register the work with `locus work <ID> --intent <INTENT> --activity <NAME>` and read the component tree it prints. Skip the `work` commands only when registration says that learning is disabled, even if it also reports a missing contract. The inspect step then drops `--work`, and the plan states the owners and roles with no recorded placement. A unit already open when learning was turned off still has to be placed and closed; `locus check` reports it as `missing_feedback`. If registration asks for an initial checkpoint, complete onboarding first. Every unit after onboarding needs a source contract. If it is missing while learning is on, restore a removed `[contract]`, or complete onboarding first when the first map is still pending.
2. Identify the current owner, behavior, dependencies, and consumers of the requested change. Run `locus context <COMPONENT> --work <ID>` without `--brief` for every candidate owner and every component the work deletes, before deleting it. Inspect the active source path and relevant policy. Load [locus-discover](../locus-discover/SKILL.md) if these cannot be located directly.
3. Classify the change using the [proposal reference](../../reference/proposals.md). Prefer an existing role or contract when it can own the capability coherently. Surface moves of responsibility, ownership, contract, or policy before carrying them out. For changes spanning versions, give the transition, coexistence assumptions, and recovery path. Tie any compatibility work to real consumers or data.
4. Write the [placement proposal](../../reference/proposals.md#place-the-responsibilities-of-a-work-unit) and record it with `locus work <ID> --place <FILE>`. A local change needs one `extend` entry with where it is implemented today, and a `supporting` role for any other component whose files change. For a mutation or introduction, say why the current owner is wrong or which alternatives cannot absorb the work. Only those two classes may delete a component, listed in `removed_components`. When there is a declared graph and the projected delta can answer a design question, [evaluate the proposal](../../reference/cli.md) too.
5. Quote the accepted placement in the plan. Edit only after `locus work <ID> --status` reports `placed`. A unit already marked `reconciled` never reports it; continue, and it keeps the mark. `not_required` means proceed; the gate does not apply to an onboarding unit or one registered before placement existed. Amend with `--reason` when discovery changes an owner or adds a component. Required skills only accumulate: no amendment drops one.
6. Implement the smallest authorized slice through its normal entry point. Maintain affected declarations using [locus-annotate](../locus-annotate/SKILL.md) when the project uses them. Keep responsibility and policy changes visible in the diff.
7. Observe the changed path and compare the result with the placement. Use [locus-verify](../locus-verify/SKILL.md) when a conformance assessment is needed. Record material deviations and their effect.
8. Unless the work commands were skipped, close the unit with `locus check --complete <ID> --feedback <FILE>`. Restore any policy it reports as weakened; record one under `[[policy_changes]]` in the feedback file, with its `change` and a `reason`, only when the task called for that change. [Close the unit](../../reference/skills.md#close-the-unit)

Return the implemented or proposed change, its architectural consequences, and the evidence available at the end of the task.

## Consult when needed

- [Evolution](../../knowledge/evolution.md) for compatibility, migration, and reversibility.
- [Ownership](../../knowledge/ownership.md), [boundaries](../../knowledge/boundaries.md), and [contracts](../../knowledge/contracts.md) when moving duties or modifying seams.
- [Lifecycle](../../knowledge/lifecycle.md) and [failure](../../knowledge/failure.md) when transitions or partial completion affect the result.
