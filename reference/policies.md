# Project policies

`locus.toml` controls scan scope, declared boundary rules, and natural-language constraints. Load the file at the project root or pass [`--config`](cli.md) to select a file.

```toml
[scan]
include = ["src/**", "services/**"]
exclude = ["target/**", ".git/**", "vendor/**"]

[[rules]]
kind = "forbid_dependency"
from_boundary = "model_definition"
to_boundary = "orchestration"
reason = "The model describes computation. Deployment choices belong to orchestration."

[[rules]]
kind = "allow_only_dependencies"
from_boundary = "presentation"
allowed_boundaries = ["application"]
reason = "Presentation crosses into application through its public contracts."

[[constraints]]
component = "execution.scheduler"
description = "Admission assigns prepared capacity. A shortage reaches the caller as a rejection or a bounded wait."
```

## Structural observation

Set `[observation].rust_entry` to the project-relative crate root for
`locus observe`. Record reviewed attribution questions under
`[observation.ambiguous_items]` with a canonical Rust item path and reason.
The Rust observer reports source coverage and keeps unresolved attribution
separate from accepted relationships. [Observer scope](cli.md#observe-rust-dependencies)

## Record dependency knowledge

Annotate the dependency in the map and source as usual. Record how the claim
was established and whether a decision endorses it in `locus.toml`.

```toml
[dependency_coverage]
status = "partial"
scope = "First-party Rust component links. Cargo dependencies and runtime dispatch are outside this scope."

[[dependency]]
from = "api.media"
to = "storage.sqlite"
origin = "observed"
endorsement = "unreviewed"

[[rules]]
kind = "dependency_ratchet"
from_boundary = "api"
to_boundary = "persistence"
baseline = [{ from = "api.media", to = "storage.sqlite" }]
reason = "Preserve the existing dependency while reviewing provider ownership."
```

Use `origin = "observed"` for a relationship established from source or runtime
evidence and `origin = "inferred"` for a hypothesis. Existing declarations
default to `unspecified` and `unreviewed`. The structural graph can supply
`observed` when it has accepted evidence. To record explicit acceptance, set
`endorsement = "endorsed"` and provide a nonempty `decision` reference such as
an ADR identifier. An assessment attaches to an existing graph edge. Retaining
a record for a removed pair does not recreate the edge.

Set dependency coverage to `partial` or `complete` only with a named scope.
`complete` additionally requires an `evidence` reference for the authored
claim. The default is `unverified`. Rust structural observation always
reports partial coverage for its selected crate. File attribution is reported
separately. Unmodeled pairs remain unknown.

## What rules evaluate

- `forbid_dependency` forbids a directed boundary pair. `allow_only_dependencies` permits only listed cross-boundary destinations from its source boundary and leaves intra-boundary edges permitted. An empty allowed list prohibits all cross-boundary destinations for that source.
- `dependency_ratchet` rejects each modeled dependency across the selected boundary pair unless its exact directed component pair is in `baseline`. Removing a dependency is allowed. Other rules still apply independently. A ratchet or any other permission carries no endorsement.
- Every boundary named by a rule must be declared in the graph. An unknown `from_boundary`, `to_boundary`, or `allowed_boundaries` entry produces an `invalid_policy` error.
- The rules apply to resolved dependencies and valid `implements` edges in the selected graph. In effective mode, this includes dependencies supported by accepted structural evidence. Components with several boundary memberships are checked for every relevant pair. A component with no boundary membership supplies no pair to evaluate.
- Rules govern relationships visible in the selected graph. Other relationships may exist in source. Unresolved relationships are diagnosed separately.
- `[[constraints]]` holds a nonempty `description` and an optional `component` or `boundary` scope. Omit the scope for project-wide intent. Use it for conditions the graph cannot test, such as lease expiry, readiness, and operational exceptions. The check lists these as unverified. The graph export includes annotation constraints as relationships and the check also surfaces config constraints.

## Scan scope

Globs use paths relative to the project root. `**` can span directories. `*` and `?` match within a path segment. Excludes take priority. With no overrides, Locus includes all matching source text and excludes common generated, dependency, and VCS directories. Add the exclusions you need when supplying a custom list. A nonempty `comment_prefixes` list replaces the built-in prefixes.

Reuse the project's intended policy. Record a policy change as a deliberate architectural decision and state what behavior it permits or forbids. Use [verify](../skills/locus-verify/SKILL.md) for an assessment of implementation conformance.
