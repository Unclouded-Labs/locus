---
name: locus
description: Establish or maintain a project's architectural map with Locus. Use when adopting Locus in an unfamiliar repository or choosing a proportional architecture workflow for a development task.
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

## Develop with the map

Start work that crosses components with `locus context <ID or task terms> --brief`. Trace the cited source and use the existing seam where it fits. For changes to ownership, contracts, boundaries, or dependencies, author and evaluate a proposal against a saved map when the projected delta can answer a design question. After implementation, maintain affected declarations and compare against the saved map if there was a proposal. Run `locus check` on architectural changes. A local implementation change can use a brief context lookup and focused behavior verification.

Read skills returned for the work, using `--activity <NAME>` when the activity
is known. Follow required procedures and inspect the evidence scope before
reusing experimental guidance. When a vertical establishes a reusable method
or a repeatable failure mode, preserve the evidence and update the relevant
[skill binding](../../reference/skills.md) if its applicability changes.

For an initial map, start `locus work <ID> --onboarding --intent <INTENT>`
before discovery. Reconcile the evidence after establishing the source contract.
Register each subsequent vertical, architectural change, or experiment with `locus work`
and request its component context with `locus context --work` before starting.
Close it with `locus check --complete <ID> --feedback <RECEIPT>`. Cite evidence
and record `create`, `refine`, `invalidate`, `generalize`, or `retain`. Use
`retain` with an explicit conclusion when the work adds no reusable guidance.
For proposal comparison, pass the completed work ID to `locus diff --work`.
[Work-unit format](../../reference/skills.md#register-and-close-work)

## Select the work

| Needed result | Open |
| --- | --- |
| Explain who owns state, makes decisions, calls whom, or what happens on a path | [locus-discover](../locus-discover/SKILL.md) |
| Develop a viable architecture from requirements and constraints | [locus-design](../locus-design/SKILL.md) |
| Try to falsify a proposal or assess a specific decision | [locus-critique](../locus-critique/SKILL.md) |
| Plan or implement a change in an existing architecture | [locus-evolve](../locus-evolve/SKILL.md) |
| Express known architecture in source annotations or project policies | [locus-annotate](../locus-annotate/SKILL.md) |
| Compare intent, declarations, and evidence for a baseline or change | [locus-verify](../locus-verify/SKILL.md) |

Read the chosen skill and only the knowledge it calls for. A direct task can start at its operational skill. Combine skills when their outputs are needed. Pass a discovery summary or a frozen proposal forward with its source evidence and open questions. Design and critique may be handed to different agents when delegation is part of the assignment.

Use existing architectural seams where they satisfy the need. Distinguish a violated invariant, a contextual trade-off, and a style preference. Preserve the evidence and stop once the requested decision or result is supported.
