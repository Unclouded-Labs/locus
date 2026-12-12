# Authored architecture contracts

An authored map defines components, responsibilities, ownership, boundaries,
and declared relationships. Source annotations attest the parts of that map
implemented in each file. `locus check` compares the two and evaluates the
boundary rules in `locus.toml`. [Dependency knowledge and enforcement](policies.md#record-dependency-knowledge)
record origin, endorsement, coverage, and permission separately.

## Define the first-party scope

```toml
[contract]
map = "architecture.locus"
sources = ["src/**", "ui/src/**/*.vue", "scripts/**/*.sh"]

[contract.exclusions]
"src/generated/**" = "Regenerated from the vendor protocol schema."
```

The patterns are relative to the project root and should cover all first-party
source, including languages with custom comment prefixes. Every file matched
by `sources` needs attribution unless a matching exclusion has a reason.
Literal file paths in `sources` must exist. Update these entries when moving
files. Wildcard patterns cover the files they match at check time.
`[contract]` supplies the scope when enabled. `[scan].comment_prefixes` still
selects the comment markers used in implementation files.

## Author the map and attest it in source

Use `#`-prefixed [annotation blocks](annotations.md) in `architecture.locus`.
Define an external system as a component of kind `external`.

```text
# @locus component: worker
# @locus responsibility: Identify inventory from QR evidence.
# @locus depends: store
# @locus external: codex
# @locus boundary: processing

# @locus component: store
# @locus owns: inventory.records
# @locus boundary: persistence

# @locus component: codex
# @locus kind: external
# @locus boundary: services
```

Attribute `src/worker.rs` and attest the relationships it uses.

```rust
// @locus component: worker
// @locus depends: store
// @locus external: codex
```

Repeat `@locus component: worker` in each file implementing that role.
Each mapped `depends`, `external`, or `implements` relationship needs at least
one matching annotation in source attributed to its originating component.
`store` needs attributed source too. External components are outside the
implementation obligation. Source can repeat role metadata from the map.

## Check the contract

Run `locus check` or use `locus check --json` in automation. Every finding,
including warnings, fails the check. The source coverage report counts all
files matched by `sources`, including exclusions. It lists each excluded file
with its reason. A file counts as attributed if it names a known internal
component. Findings identify unmapped files, invalid or orphaned annotations,
and components without implementation.

| Code | Reason |
| --- | --- |
| `L001` | A selected source file lacks an attribution |
| `L002` | A source relationship annotation is absent from the map |
| `L003` | A source annotation refers to an unknown component or assigns first-party source to an external component |
| `L005` | A mapped relationship violates a configured boundary rule |
| `L006` | A mapped first-party component has no attributed implementation |
| `L007` | A mapped relationship has no source annotation |
| `L008` | The scope, map location, or an exclusion is invalid |
| `L009` | A source annotation is malformed, contradicts map metadata, or uses the wrong relationship syntax for an external target |
| `L010` | A literal file path listed in `sources` was not found |

A passing check establishes annotation coverage and consistency within the
configured scope. A dependency introduced entirely in code can escape the
check. Use [`locus observe --entry src/lib.rs`](cli.md#observe-rust-dependencies)
to investigate Rust evidence separately.
