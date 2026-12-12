# Bind procedural knowledge to components

Bind at least one skill as required when the project has discovered skills.
Declare the skill packages and their applicability in the project's `locus.toml`.
Without explicit roots, discovery uses `.agents/skills` and `skills`.
Discovery skips the `.agents/skills/locus-suite/` bundle when walking a parent
root. To bind a bundled skill, add its individual directory to `[skills].roots`.

```toml
[skills]
roots = [".agents/skills"]

[skills.evidence]
search-ranking = ["docs/evidence/search-cases.txt"]

[[skills.bindings]]
component = "catalog.search"
skill = "search-ranking"
required = true
applies_to = ["implementation", "verification"]
requires_dependencies = ["catalog.index"]
```

Locus discovers nonempty `SKILL.md` files below each project-relative root,
including at the root itself. The package directory supplies the skill ID.
IDs must be unique across the configured roots. Names in `applies_to` are
case-sensitive. Omitting `required` marks the binding as recommended.

`locus context catalog.search --exact --activity verification` returns the
skill along with its applicability, document location, binding source, and
evidence paths. Without `--activity`, context returns all valid bindings for
the selected components.

`locus evaluate` uses the `evaluation` activity. Bind `locus-critique` or a
project-specific critique skill to the components it should review and add
`"evaluation"` to `applies_to`. Evaluation surfaces those validated bindings
when the proposal names the component or changes a relationship involving it.

`locus check` rejects the following conditions.

| Finding | Condition |
| --- | --- |
| `missing_skill` | The project has no required binding, or a referenced package has no available `SKILL.md`. |
| `unbound_skill` | A discovered package has no component binding. |
| `stale_skill` | A bound component or required declared direct dependency is absent. |
| `unsupported_skill` | A skill listed in `[skills.evidence]` has no references, or a referenced artifact is absent, empty, or outside the project. |

Use `[skills.evidence]` for empirically derived guidance. Locus checks artifact
availability. Review the artifacts to judge the scope and strength of the
guidance.

## Register and close work

Start a cold project or establish the initial checkpoint for a project with
older work records by registering onboarding before authoring the map.

```sh
locus work onboard --onboarding --intent "Discover and map the existing architecture"
```

After discovery, configure the authored source contract, then request a known
component with `locus context <COMPONENT> --work onboard`. Record a real
procedure if one emerged. An evidence-backed `retain` result can close cold
onboarding without a seed skill.

A successful closeout records the effective configuration, authored map,
scoped source files, configured skill trees and skill evidence, and regular
files under `results/` and `evidence/`. Add project-relative inputs elsewhere
with `[learning].track`. Work metadata under `.locus/` is outside this
snapshot. The next `locus check` rejects changed inputs with
`unregistered_work` when no unit is open. Start normal work from the last
accepted snapshot. One unit can be open at a time in a checkout.
Update the guidance Locus installed with
[`locus onboard --update`](cli.md#update-the-guidance), which says when the
change needs a unit.

Learning is enabled for authored contracts by default. Register each vertical,
architectural change, or experiment before editing. A work unit has a unique ID,
an intent, and an activity. `--component` is optional and names a starting
component. Registration is refused while tracked inputs differ from the last
accepted snapshot.

### Place the work before planning it

A unit registered after onboarding needs a placement, a decision about which
component owns each responsibility the work changes. Such a unit needs a
[source contract](contracts.md): without `[contract]`, registration is refused,
and so is `--place`, with `contract_required`. Follow this order.

1. Register the unit. Locus saves the declared map and the source attribution as
   the unit's baseline and prints the component tree. It saves observed
   dependencies too when `observation.rust_entry` is configured.
2. Inspect the candidate owners with `locus context <COMPONENT> --work <ID>`.
   Every component in a full response counts as inspected. `--brief` output
   records the returned skills and no inspection.
3. Write a [placement proposal](proposals.md#place-the-responsibilities-of-a-work-unit)
   and record it with `--place`.
4. Quote the accepted placement in the plan.
5. Edit once `--status` reports `placed`, or `not_required` for a unit the gate
   does not apply to.

```sh
locus work title-search --intent "Improve catalog title suggestions" --activity verification
locus context catalog.search --work title-search
locus work title-search --place docs/title-search-placement.yaml
locus work title-search --status
```

The first placement is accepted while the implementation inputs still match the
snapshot the unit started from. Those inputs are the source files, the authored
map, `[learning].track` paths, and the effective settings apart from `[skills]`.
Skills, design notes, the proposal file, and `results/` or `evidence/` files
outside those inputs may change first.

When the work turns out differently, amend the placement. Each accepted
placement is a numbered revision, the earlier ones are kept, and completion
compares against the latest.

```sh
locus work title-search --place docs/title-search-placement.yaml --reason "The catalog index also supplies alternate titles"
```

An amendment is also accepted once implementation has started, and the unit
stays `placed`. Locus records on that revision, as `after_implementation`,
whether the implementation inputs already differed from the snapshot when it was
made. `--status --json` and the completion record report `after_implementation`
if any amendment did. `check --complete` lists every revision after the first
with its reason and whether it came after implementation, on stderr with
`--json`. Review those reasons, because a late amendment can bring the placement
into line with whatever was built.

If implementation started before the first placement, restore the inputs and
place the work. When that is impractical, record it late with
`--reconcile --reason`. The unit is then marked `reconciled` for good, `--status`
exits 1, and `check --complete` prints the mark. `--reconcile` marks the unit
even when nothing had changed. It is refused on an amendment. A reconciled unit
never reports `placed`. Its work continues and keeps the mark.

`--status` accepts `--json` and exits 0 only for `placed`, so a harness can call
it before approving a plan. The JSON holds `work`, `state`, `revision`, and
`after_implementation`.

| State | Meaning |
| --- | --- |
| `unplaced` | The unit needs a placement and has none. |
| `placed` | A placement is accepted. |
| `reconciled` | A first placement was declared late. |
| `closed` | The unit is complete. |
| `not_required` | The open unit is onboarding or predates placement. Proceed; the gate does not apply. |

The unit's required skills only accumulate. Registration requires those of
`--component` for the unit's activity. Each placement and amendment adds the
skills that required bindings put on its owners and supporting components for
that activity, whether the binding was in force at registration or is now. A
skill an earlier revision required stays required after an amendment that
names other components, so request its context from the component it is bound
to. A removed component counts as placed here. A required skill is released only when completion records, as a policy
change, the weakening of every binding that put it on the unit, none of those
component and skill pairs still requires it for the unit's activity, and no
current binding requires it of the unit; then neither completion nor
`locus diff --work` asks for its context.

### Close the unit

After verification, save a project-relative feedback file with a specific
conclusion and at least one separate evidence artifact.

```toml
outcome = "retain"
skill = "search-ranking"
conclusion = "The recorded queries returned the expected titles in the expected order."
evidence = ["docs/evidence/search-cases.txt"]
```

| Outcome | Required change |
| --- | --- |
| `create` | Name a new skill bound, for the work activity, to the registered or a placed component. Onboarding accepts any valid binding. |
| `refine` | Name an existing skill whose document changed. |
| `invalidate` | Name an existing skill retired from active discovery and bindings. Preserve the historical evidence. Removing a required binding is also a policy change, recorded as below. |
| `generalize` | Name an existing skill whose valid bindings expanded while preserving its previous scope. |
| `retain` | Explain why the existing guidance is sufficient or the result is inconclusive. A named skill must have been returned by the recorded context request. |

Set `contradicts_skill = true` and name the existing skill when evidence
contradicts its guidance. Close that work with a corresponding refinement or
retirement.

Registration also saves the policy in force: `[[rules]]`, `[[constraints]]` and
`constraint:` annotations in the map, required skill bindings,
`[learning].track` paths, and whether learning is enabled. `check --complete`
reports each weakening since then as `policy_change`, with an identifier as its
subject:

| Weakening | Identifier |
| --- | --- |
| A rule removed, or loosened: a wider `allow_only_dependencies` list or a larger ratchet baseline | `rule:<kind>:<from>-><to>`, or `rule:allow_only_dependencies:<from>` |
| A constraint removed or reworded, in `locus.toml` or the map, other than one of a component that was [removed as declared](proposals.md#remove-a-component) | `constraint:<scope>:<hash>` |
| A required binding removed, made optional, or losing an activity | `skill_binding:<component>:<skill>` |
| A tracked path removed | `track:<path>` |
| Learning disabled | `learning:disabled` |

Restore the policy, or record each change in the feedback file with a reason.
A placement proposal cannot express policy changes.

```toml
[[policy_changes]]
change = "skill_binding:catalog.search:search-ranking"
reason = "The procedure is retired; the evidence contradicted it."
```

An entry that matches no weakening, or that has an empty reason, is
`unresolved_feedback`. The completion record keeps the entries, and completion
prints one `Policy change: <identifier> (<reason>)` line for each, on stderr with
`--json`. New or stricter rules, constraints, bindings and tracked paths, edited
skill text, and edited descriptions report nothing. Onboarding, and a unit
registered before the policy was saved, compare none, so any entry in their
feedback is `unresolved_feedback`; remove it.

```sh
locus check --complete title-search --feedback docs/title-search-feedback.toml
locus diff proposal.yaml --baseline baseline.json --work title-search
```

`check --complete <ID>` without `--feedback` lists what still blocks closeout,
including the placement findings, and writes nothing. A unit that changed no
implementation input can close without a placement.

`locus check` reports registered work with missing context or completion even
when the source has no changes. A scoped closeout checks one work unit alongside
the current architecture and skill bindings. A proposal diff requires a
completed unit with matching intent. Work records live under `.locus/work/`.

| Finding | Condition |
| --- | --- |
| `unregistered_work` | The project has no accepted checkpoint, or tracked inputs changed without an open work unit. |
| `missing_feedback` | Registered work has no validated closeout. |
| `unresolved_feedback` | Evidence is unavailable, feedback is incomplete, or the outcome has no corresponding skill change. |
| `contradicted_skill` | Reported contradictory evidence has no corresponding refinement or retirement. |
| `missing_skill_context` | The scoped context request was absent or omitted a required skill. |
| `unplaced_work` | An implementation input changed while the open unit has no placement. |
| `contract_required` | `[contract]` was removed while a unit that takes a placement is open. Restore it. |
| `policy_change` | Policy was weakened after the unit was registered. Restore it, or record it under `[[policy_changes]]` in the feedback file. |
| `placement_scope` | A changed source file involves a component the placement does not name, or is attributed to no component. |
| `split_responsibility` | A supporting component gained a responsibility or concept, or a responsibility placed on one owner was also added to another component. |
| `unplanned_change` | A component, responsibility, concept ownership, `depends`, `implements`, or boundary change is absent from the placement, or a newly observed dependency is not in it. |
| `unrealized_placement` | A change in the placement is missing from the result. |
| `unverified_dependencies` | Dependencies were observed at registration and no crate root can be observed now, or a module file of the crate exists outside the source scope. Restore the root or set `observation.rust_entry` to where it moved; list the module in the contract sources or remove the `mod`. |

`locus check` reports `unplaced_work` and `contract_required`. The other five
placement findings and `policy_change` appear only under `check --complete`.
While `contract_required` stands, nothing can be compared with the baseline, so
neither `unplaced_work`, those five, nor `policy_change` are reported.

A placement names a component as an owner, as `supporting`, as the previous
owner in `removed_responsibilities` or `ownership_changes`, or in
`removed_components`. Files of those components are in scope. A component is
[removed](proposals.md#remove-a-component) only when `removed_components` lists
it: another removal is `unplanned_change`, and a listed component that is still
declared is `unrealized_placement`. The placement review does not compare
changes to descriptions, kinds, and constraints; a removed or reworded
constraint is a policy change.

Completion compares observed dependencies when the baseline recorded them. It
observes the current tree under the scan settings and contract `sources` and
exclusions recorded at registration, and under the current ones, from both the
registered crate root and the configured `observation.rust_entry`. The
ambiguous items recorded at registration apply to both, so adding one hides no
dependency; one whose item no longer has a unique definition is dropped, which
only reveals dependencies. A dependency either view finds that the baseline neither observed
nor declared must be in the placement's `new_dependencies`. When the scope or
settings changed, completion prints that both views were compared, and a
dependency only the current view finds may have been added or merely become
visible: declare it and add it to `new_dependencies`, or remove the use. When
no crate root is in either scope, completion reports `unverified_dependencies`;
restore the root, or set `observation.rust_entry` to where it moved. A module
of the crate whose file exists outside the source scope is reported as
`unverified_dependencies` too, unless it was outside the scope at registration;
list it in the contract sources and attribute it, or remove the `mod`. A unit
registered without `observation.rust_entry` compares nothing.

The records establish registration, context returned by Locus, placement
revisions, evidence availability, and observable skill changes. Placement
findings compare declarations, changed files, and supported observations.
Responsibilities match by exact text, so a reworded duplicate passes. Logic
duplicated inside a placed file without a new annotation is not detected.

Review the evidence to assess the conclusion. Changes outside the listed inputs
remain outside snapshot comparison. The snapshots record state at check and
closeout time.

Use a justified exception for projects that should skip learning enforcement.
The architectural overview displays the reason.

```toml
[learning]
enabled = false
reason = "Generated third-party bindings"
```

Turning learning off, or removing what turns it on, does not release an open
unit that takes a placement. `check`, `check --complete`, `--place`,
`context --work`, and the completion that `diff` asks for still apply to it, and
they load and check the project's skills as before.
