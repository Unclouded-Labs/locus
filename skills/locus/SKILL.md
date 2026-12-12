---
name: locus
description: Establish or maintain a project's architectural map with Locus. Use when adopting Locus in an unfamiliar repository, and before planning any code change in a project that uses it, to decide where the work belongs.
---

# Locus

Start from the architectural question and the decision it needs to support. A component identifies a lasting architectural role. A responsibility describes work that role performs. Ownership identifies the canonical source for a concept. Authority identifies who can make a decision in a given scope. A boundary constrains interactions, and a contract states what participants owe one another.

Keep three kinds of evidence distinct:

- **Intended** architecture comes from a requirement, accepted decision, or policy. Record whose decision it is and where it applies.
- **Declared** architecture comes from explicit descriptions, annotations, or a graph built from them. Cite the declaration.
- **Observed** architecture comes from independent source inspection or an exercised path. State what was inspected or executed and under which conditions. Label inferences and unresolved questions.

Locus combines declarations with supported Rust dependency evidence when `observation.rust_entry` is configured. Interpret results within the stated scope. Trace source or runtime behavior for guarantees the observer cannot establish.

## Establish a project map

1. Run `locus` from the project root. If it has no mapped components, read the project's instructions and trace one maintained operation with [locus-discover](../locus-discover/SKILL.md).
2. Use [locus-annotate](../locus-annotate/SKILL.md) to anchor the roles on that path. Preserve existing component IDs and architectural decisions. Record demonstrated responsibilities and explicit policy. Expand the map as development touches new paths.
3. Record the source scan in `locus.toml`. For a Rust project choose one crate root with `[observation]` and `rust_entry = "src/lib.rs"` or the actual binary entry. Review the overview and run `locus check`. Keep the configuration and source annotations in the repository. [CLI workflow](../../reference/cli.md)

## Decide where work belongs before planning

Do this before planning any code change, with detail proportional to the change.
It guards against one responsibility spread across components, two components
deciding the same thing, and one component collecting unrelated duties.

Skip the `work` commands only when registration says that learning is disabled,
even if it also reports a missing contract. The inspect step then drops
`--work`, and the plan states the owners and roles with no recorded placement. A
unit already open when learning was turned off still has to be placed and
closed; `locus check` reports it as `missing_feedback`. Every unit after
onboarding needs a source contract. If it is missing while learning is on,
restore a removed `[contract]`, or complete onboarding first when the first map
is still pending.

1. **Register.** Run `locus work <ID> --intent <INTENT> --activity <NAME>`. Read
   the whole component tree it prints.
2. **Inspect.** Run `locus context <COMPONENT> --work <ID>` without
   `--brief` for each candidate owner and each component the change may touch.
   Ask which component already decides this, and whether the change would give
   a second component a say. Trace the cited source.
3. **Place.** Write a [placement proposal](../../reference/proposals.md#place-the-responsibilities-of-a-work-unit)
   naming one owner per changed responsibility and a role for every other
   component involved, including entry points and tests. A component the work
   deletes goes in `removed_components` instead; inspect it before deleting it.
   Record the proposal with
   `locus work <ID> --place <FILE>`. A refusal means the decision or its
   evidence needs work.
4. **Plan.** Quote the accepted placement in the plan: each responsibility, its
   owner and action, and the supporting roles.
5. **Edit.** Start only after `locus work <ID> --status` reports `placed`. A unit
   already marked `reconciled` never reports it; continue, and it keeps the mark.
   `not_required` means proceed; the gate does not apply to an onboarding unit or
   one registered before placement existed.

When the work needs a different owner or another component, amend with
`--place <FILE> --reason <TEXT>` before continuing. If editing began before the
first placement, restore the inputs and place the work normally. Only when that
is impractical, `--reconcile --reason <TEXT>` records it late and marks the unit
permanently. Required skills only accumulate: no amendment drops one.
[Work states and findings](../../reference/skills.md#register-and-close-work)

## Develop with the map

Use `locus context <ID or task terms> --brief` to find your way. It does not count as inspection. Trace the cited source and use the existing seam where it fits. For changes to ownership, contracts, boundaries, or dependencies, author and evaluate a proposal against a saved map when the projected delta can answer a design question. After implementation, maintain affected declarations and compare against the saved map if there was a proposal. Run `locus check` on architectural changes. A local implementation change still registers and places. Its placement is one `extend` entry, with a `supporting` role for any other component whose files change. Verify its behavior with a focused check.

Read skills returned for the work, using `--activity <NAME>` when the activity
is known. Follow required procedures and inspect the evidence scope before
reusing experimental guidance. When a vertical establishes a reusable method
or a repeatable failure mode, preserve the evidence and update the relevant
[skill binding](../../reference/skills.md) if its applicability changes.

For an initial map, start `locus work <ID> --onboarding --intent <INTENT>`
before discovery. Onboarding takes no placement. Reconcile the evidence after
establishing the source contract. Register each subsequent vertical,
architectural change, or experiment and follow the order above.
Close it with `locus check --complete <ID> --feedback <RECEIPT>`. Completion
compares the finished work with its latest placement, and reports policy
weakened since registration. Restore it; record it under `[[policy_changes]]` in
the receipt, with its `change` and a `reason`, only when the task called for that
change. Cite evidence
and record `create`, `refine`, `invalidate`, `generalize`, or `retain`. Use
`retain` with an explicit conclusion when the work adds no reusable guidance.
For proposal comparison, pass the completed work ID to `locus diff --work`.
[Work-unit format](../../reference/skills.md#register-and-close-work)

## Update this guidance

After installing a new Locus version, run `locus onboard --update` from the
project root. It keeps edited text and lists what to merge; merge each listed
`.locus-new` file and printed block as it says, and copy nothing else in by hand.
When it changes nothing and prints work-unit commands, run them and merge before
closing that unit. [Update the guidance](../../reference/cli.md#update-the-guidance)

## Select the work

| Needed result | Open |
| --- | --- |
| Explain who owns state, makes decisions, calls whom, or what happens on a path | [locus-discover](../locus-discover/SKILL.md) |
| Develop a viable architecture from requirements and constraints | [locus-design](../locus-design/SKILL.md) |
| Try to falsify a proposal or assess a specific decision | [locus-critique](../locus-critique/SKILL.md) |
| Plan or implement a change in an existing architecture | [locus-evolve](../locus-evolve/SKILL.md) |
| Express known architecture in source annotations or project policies | [locus-annotate](../locus-annotate/SKILL.md) |
| Compare intent, declarations, and evidence for a baseline or change | [locus-verify](../locus-verify/SKILL.md) |

Read the chosen skill and only the knowledge it calls for. A direct task can start at its operational skill. A skill that edits files still follows [Decide where work belongs before planning](#decide-where-work-belongs-before-planning). Combine skills when their outputs are needed. Pass a discovery summary or a frozen proposal forward with its source evidence and open questions. Design and critique may be handed to different agents when delegation is part of the assignment.

Use existing architectural seams where they satisfy the need. Distinguish a violated invariant, a contextual trade-off, and a style preference. Preserve the evidence and stop once the requested decision or result is supported.
