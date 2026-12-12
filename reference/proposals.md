# Architectural change proposals

Use a proposal to record an intended architectural change before code changes. A local behavior change within an established role can use a brief prose rationale. For significant changes, preserve the proposal and its source or decision links so critique and verification can assess the same intent.

## Classify the change

| Class | Meaning |
| --- | --- |
| `implementation` | Changes behavior within an existing responsibility and architectural seam |
| `extension` | Adds a capability or consumer while preserving current ownership, contracts, and boundaries |
| `architectural_mutation` | Moves a responsibility or owner, changes a contract or boundary, or revises policy |
| `architectural_introduction` | Introduces a genuinely new role, concept, contract, or boundary |

Choose the class that describes the main architectural consequence. Surface any additional structural consequence in the relevant fields or rationale.

## Describe the delta

```yaml
intent: Suggest titles when a catalog search has no exact match.
change: extension
affected_components:
  - catalog.search
new_responsibilities:
  - owner: catalog.search
    responsibility: Suggest titles for queries with no exact match.
rationale: >
  The search component already chooses which titles to return. Its existing
  catalog index provides the candidate titles.
```

Use declared IDs when available. Label source-inferred or proposed names so a reader can tell whether they resolve to the baseline graph. List changed components in `affected_components` and explain consulted or reused roles in the rationale. Describe each new dependency with the source and destination IDs. Identify the previous and proposed owner, membership, or contract when changing one.

Distinguish a new responsibility from clarification of existing behavior. Record clarifications as evidence notes separate from the proposed delta. Add the requirements, sources, assumptions, and observable acceptance or failure cases in accompanying prose when they matter. A critique can challenge those claims while leaving the submitted proposal intact.

## Evaluate a proposal

Save the YAML as one document. `intent` and `change` are required. `rationale` and operation lists may be omitted. The `affected_components` list may name existing components and components being added. The CLI checks IDs in that list without treating it as an implicit operation.

| Field | Operation fields |
| --- | --- |
| `new_components` | `id`, and optional `description`, `kind`, and `boundary` |
| `removed_components` | Component IDs. See [Remove a component](#remove-a-component) |
| `new_responsibilities`, `removed_responsibilities` | `owner` and `responsibility` |
| `new_dependencies`, `removed_dependencies` | `from`, `to`, optional `kind` (`depends` by default, or `implements`), optional `scope` (`relationship` by default, or `declaration`), and optional explanatory `contract` text |
| `ownership_changes` | `concept`, `from`, and `to` |
| `boundary_changes` | `component`, `from`, and `to` |
| `placement` | `responsibility`, `owner`, `action`, and `today` |
| `supporting` | `component` and `role` |
| `alternatives` | `owner` and `rejected_because` |

Omit `from` to add an owner or boundary membership. Omit `to` to remove one. Supply both for a transfer or move. Ownership changes require the proposed prior owner to agree with the baseline. Boundary additions may introduce a new boundary ID. New dependency endpoints must resolve to components. Removing an existing declaration can address an unresolved edge by its exact target ID.

IDs use the same spelling and grammar as [annotation IDs](annotations.md). Responsibility and description values are trimmed and must be representable on one annotation line. Duplicate operations and additions already in the baseline fail validation. Adding and removing the same declaration in one proposal is contradictory. The CLI reports the rejected operation before producing a projection. Policy edits and arbitrary annotation rewrites are outside this operation set. Record weakened policy under `[[policy_changes]]` in the [completion feedback](skills.md#close-the-unit) instead.

Use `scope: declaration` to add an annotation for an already observed dependency or remove a redundant annotation. A supported relationship survives the removal. An unqualified `removed_dependencies` operation expects the effective relationship to disappear, including its declaration and implementation support where present. Remaining usage that still supports the edge will produce a missing semantic change in `diff`.

The change class, rationale, and optional `contract` note record intent. The analyzer checks projected declarations and configured rules. Behavioral claims still require critique or independent evidence. New projected facts cite the YAML file and operation index. They carry proposal origin and a `line` value of `0` to indicate that the exact YAML source line is unavailable.

Use [evaluate and diff](cli.md) with the same baseline and proposal to compare the intended change with the later graph.

`evaluate` parses the placement fields and does not validate them. `work --place` does.

## Remove a component

List each component that goes in `removed_components`. Only an
`architectural_mutation` or an `architectural_introduction` may remove one.

```yaml
intent: Retire the total store
change: architectural_mutation
rationale: Core recomputes totals, so nothing needs them stored.
removed_components:
  - app.store
removed_responsibilities:
  - owner: app.store
    responsibility: Persist totals.
removed_dependencies:
  - from: app.view
    to: app.store
```

The projection removes the component's declaration and every claim of its own.
The proposal has to say what happens to what others rely on. Each responsibility
of the component needs a `removed_responsibilities` entry, and each concept it
owns an `ownership_changes` entry, so that nothing is dropped silently. Each
surviving `depends` or `implements` on the component needs a
`removed_dependencies` entry without `scope: declaration`, with
`kind: implements` for the latter. Nothing may be added to a removed component
or point at it.

| Code | Cause |
| --- | --- |
| `unknown_id` | The component is not in the baseline. |
| `contradictory_operation` | The component is also in `new_components`, or an operation adds something to it or a dependency on it. |
| `redundant_removal` | The component is listed twice. |
| `class_requirement` | The change class does not remove components. |
| `component_not_empty` | A responsibility or concept of the component is neither removed nor moved. |
| `component_in_use` | A surviving component still depends on or implements it. |

A placement is required even when a removal changes no responsibility, as with
an empty component. Give it an entry for a surviving owner, such as an `extend`
of what that owner already declares. At completion, a removal that the placement does not list is
`unplanned_change`, and a listed component that is still declared is
`unrealized_placement`.

The component's `constraint:` annotations and `[[constraints]]` entries go with
it and are not a `policy_change`. A required skill binding on it has to be
removed, which is one: [record it](skills.md#close-the-unit) in the feedback
file.

## Place the responsibilities of a work unit

A placement is a proposal that names the owner of each responsibility the work changes. `locus work <ID> --place <FILE>` checks it against the baseline saved at registration. It needs a
[source contract](contracts.md). Each placement can add required skills, and no
amendment drops one. [Work order and states](skills.md#register-and-close-work)

```yaml
intent: Show the rounded total
change: extension
placement:
  - responsibility: Decide totals.
    owner: app.core
    action: extend
    today: src/core.rs:12
supporting:
  - component: app.view
    role: Show the total that core computes. Makes no rounding decision.
```

| Field | Rules |
| --- | --- |
| `placement[].responsibility` | The responsibility text, matched exactly after trimming. |
| `placement[].owner` | The one component that decides it. |
| `placement[].action` | `extend` names a responsibility the owner already declares. `introduce` needs a matching `new_responsibilities` entry. `move` needs that entry and a `removed_responsibilities` entry for another owner. |
| `placement[].today` | Where it is implemented now, as `path` or `path:line`. Required for `extend` and `move`. The path must be a source file in the baseline, attributed to the owner for `extend` and to the previous owner, the one in `removed_responsibilities`, for `move`. |
| `supporting` | Components that take part without deciding. Each needs a `role` and may gain no responsibility or concept. Include every other component whose files will change, such as entry points and tests. Listing an owner here is refused. |
| `alternatives` | Existing components considered and rejected. A proposed component cannot be inspected, so naming one is refused. |

Every `new_responsibilities` entry needs a placement entry. An `ownership_changes` destination must be an owner. `affected_components`, when present, must equal the owners and supporting components; removed components may be listed too. The `intent` must equal the work unit's intent.

| Class | Additional requirement |
| --- | --- |
| `implementation` | Only `extend` entries and no graph operations. |
| `extension` | None. |
| `architectural_mutation` | A `rationale` saying why the current owner is wrong. |
| `architectural_introduction` | At least one entry in `alternatives`. |

Only the last two classes may carry `removed_components`. The files of a removed
component may change without listing it in `supporting`.

Each existing owner, every removed component and every alternative must have been inspected through `locus context --work` without `--brief`. Context records nothing about a component that is already gone: restore it, inspect it, then delete it again. A first placement made after that deletion needs `--reconcile`, like any other late placement. A new owner needs at least one inspected existing component in `alternatives` with the reason it cannot absorb the work. Add every new dependency to `new_dependencies`, or completion reports it as unplanned.

Use `source_exclusions` to account for a file such as a local probe that was absent
from the registered attribution but would be selected under the original source
scope. Declare the exact project-relative path and its reason in the placement.

```yaml
source_exclusions:
  src/local_probe.rs: Local scan probe outside the maintained implementation.
```

Keep the file present and add the same exact path and reason to
`[contract.exclusions]` in `locus.toml`. Completion checks each entry against
both source scopes and reports unrealized exclusions. Dependency observation
still checks both scopes when the unit has an observed baseline.

Locus does not match `alternatives` to new owners. One qualifying entry satisfies
the check for every new component owner in the proposal. When a proposal adds
several, give the alternatives considered for each, so a reviewer can assess
them.

A moved responsibility looks like this.

```yaml
intent: Move the total decision
change: architectural_mutation
rationale: Core is the wrong owner because the decision is presentational.
new_responsibilities:
  - owner: app.view
    responsibility: Decide totals.
removed_responsibilities:
  - owner: app.core
    responsibility: Decide totals.
placement:
  - responsibility: Decide totals.
    owner: app.view
    action: move
    today: src/core.rs
```

A refused placement reports one of these codes or an operation rejection, such as `redundant_addition` or `owner_mismatch`, as `evaluate` reports it.

| Code | Cause |
| --- | --- |
| `missing_placement` | `placement` is empty. A removal also needs an entry for a surviving owner. |
| `class_requirement` | A field the change class needs is missing, or the class does not allow the content. |
| `split_responsibility` | One responsibility has two owners, a supporting component gains ownership, or an introduced or moved responsibility is still declared elsewhere. |
| `placement_mismatch` | The placement disagrees with the baseline, the operations, the component lists, or the source files. |
| `not_inspected` | An existing owner, removed component or alternative was not inspected. |
| `unjustified_owner` | A new owner lacks an inspected, rejected existing component. |
| `projected_errors` | The projected architecture has error findings. A boundary the placement empties is a warning instead: see below. |
| `intent_mismatch` | The proposal and work intents differ. |
| `implementation_started` | Implementation inputs changed before the first placement. |
| `reason_required` | `--reason` is missing from an amendment or reconciliation. |
| `amendment_not_reconciled` | `--reconcile` was given for a unit that is already placed. |
| `placement_not_required` | The unit takes no placement. |
| `contract_required` | `locus.toml` has no source contract. Restore `[contract]`. |
| `work_closed` | The unit is complete. |

A `[[rules]]` entry may name a boundary that the placement empties, by removing
its last component or with `boundary_changes`. The rule cannot be changed before
the placement, so the placement is accepted and prints the unknown boundary as
something that would block closeout. Change the rule once placed, and record each
`policy_change` completion then reports. A boundary that was already unknown is
still refused.
