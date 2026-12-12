# Locus CLI

Run `locus` from the project root to open the architectural map, or pass `--path` for a different root. From this repository, substitute `cargo run --` for `locus` to run the same commands from source.

| Command | Use | Formats |
| --- | --- | --- |
| `locus onboard` | Install project-local guidance and starter architecture files | `text` |
| `locus map` | See findings, component roles, ownership, and relationships with their evidence origins | `overview` (default), `text`, `json`, `d2` |
| `locus work <ID>` | Register the intent, component, and activity before a vertical or experiment | `text` |
| `locus check` | Check graph consistency, configured boundary rules, and any authored source contract | `text`, `json` |
| `locus context <QUERY>` | Locate relevant roles, owners, relationships and constraints. Use `--brief` for navigation. | `text`, `json` |
| `locus evaluate <PROPOSAL>` | Validate operations, project a hypothetical graph, and run the existing rules | `text`, `json` |
| `locus diff <PROPOSAL> --baseline <MAP>` | Compare the projection and later architecture against the same baseline | `text`, `json` |
| `locus observe` | Compare Rust witnesses with declarations. Uses the configured entry or `--entry <RS_FILE>`. | `text`, `json` |

Other commands default to text. Graph commands accept `--format` and `--json`. Use `--config <FILE>` to override the project configuration on commands that read the graph. A relative config path is checked in the current directory and then under the requested root. Without it, Locus uses the root's `locus.toml` or [default scan settings](policies.md).

```sh
locus context "scheduling" --path examples/polyglot_execution
locus map --path examples/polyglot_execution --format d2
locus check --path examples/architectural_conflicts --json
```

`check` exits 1 for any finding, including warnings such as dependency cycles.
CLI or workspace errors exit 2. Projects with an [authored contract](contracts.md)
get a file coverage report with attribution counts, missing files, and justified
exclusions. The `--strict` flag remains accepted and checks are strict by default.

## Onboard a project

Run `locus onboard` from the project root or use `locus onboard --path <project>`.
The command installs the portable skills, knowledge, and references under
`.agents/skills/locus-suite/`, creates missing starter `locus.toml` and
`architecture.locus` files, and adds one guidance block to `AGENTS.md`.
It preserves existing project configuration, maps, and instructions.
If the existing source scope includes the bundle, exclude
`.agents/skills/locus-suite/**` from the scan before onboarding.

Follow the [work registration and closeout steps](skills.md#register-and-close-work)
to turn the starter files into a source-backed architecture.

## Navigate architecture

Context includes [bound skills](skills.md) for the returned components. Pass
`--activity <NAME>` to select procedures for a specific activity. Full text and
JSON include binding and evidence locations.

The overview groups components by boundary, lists roles and ownership, and labels dependencies by their evidence. The `!` marker flags findings and unresolved relationships. Use `--format text` for the detailed component tree. The D2 export includes finding summaries, highlights affected nodes and edges, and labels relationship evidence. Run `locus check` for complete source evidence. Use `locus context <QUERY> --brief` for up to three ranked components by default and a short selection of relevant relationships, constraints and findings. Use the full context output for complete details.

`locus context <ID> --exact` resolves the whole, case-sensitive ID in the component, concept, and boundary namespaces. It skips lexical fallback and neighbor expansion, and exits 1 for an unknown ID. Without `--exact`, a complete ID still takes priority and can include declared neighbors. Free text ranks component IDs mentioned in the query first, then ranks whole-word matches by term coverage and field relevance. Direct matches appear before graph neighbors. The default limit is eight components. Use `--limit <N>` to change it. Empty free-text matches report `matched: false` and exit 0.

## Project and compare

```sh
locus map --path before --json > baseline.json
locus evaluate proposal.yaml --path before --baseline baseline.json
locus diff proposal.yaml --path after --baseline baseline.json --work change-id
```

`evaluate` can scan the baseline directly when `--baseline` is omitted. It uses the same configured graph as `map`, `check`, and `context`. JSON output includes the baseline graph, hypothetical graph, baseline and projected findings, intended changes, and effective config. It exits 1 for a rejected operation or projected errors. `--strict` also fails on projected warnings.

`diff` reconstructs the projection using the saved map and the same YAML. It scans the later root and reports intended, actual, realized, missing, and unexpected changes and effective property or resolution mismatches. A saved declaration-only map uses the existing declaration comparison and reads configuration from the selected project or `--config`.

Previously saved effective baselines can still be evaluated and compared.
For those baselines, `diff` uses the saved crate entry and tracks accepted
witnesses separately from architectural and declaration changes.
New maps are declaration-based.

`diff` exits 1 for a rejected operation, missing or invalid required feedback,
a semantic or declaration mismatch,
or invalid annotations. Evidence-only changes are reported separately for
effective baselines. Input, configuration, and CLI errors exit 2.
[Proposal operations](proposals.md)

Projects with an authored contract require a [feedback receipt](skills.md#register-and-close-work)
recorded for the matching work unit unless learning has been disabled.


## Observe Rust dependencies

```sh
locus observe --path . --entry src/lib.rs --json
```

Select one Rust crate root relative to the project. It must be in the configured scan. The observer follows inline modules, conventional `mod` files, and literal relative `#[path]` attributes that resolve to scanned Rust files. A remapped module retains its declared name and cites the file it loads. The observer resolves qualified uses such as `worker::run()` when a module declaration is visible in that module scope. It supports explicit `crate`, `self`, and `super` paths and usages through imports rooted in those qualifiers, including groups and aliases. A nearer lexical binding can shadow a module name. An associated-member expression establishes a reference to the containing item. [Rust paths](https://doc.rust-lang.org/reference/paths.html) · [Rust scopes](https://doc.rust-lang.org/reference/names/scopes.html)

The nearest component annotation attached as Rust documentation anchors a module or module-level item. A module's anchor can apply to child files. Each dependency row separates `declarations` from `observations`. A structural witness retains the written path, canonical item path, reference and definition locations, and available component anchors. Text shows a representative witness per dependency, and JSON retains every witness. The report includes counts for unresolved paths and resolved paths lacking component anchors.

Resolved references with competing component anchors are reported under `unresolved_evidence`. An optional configuration lets a project record a previously reviewed attribution ambiguity at the level of a named Rust item. Each configured path must resolve to a unique indexed item in the selected crate.

Competing Rust bindings or indexed definitions are reported under
`ambiguous_references`, with their written path, source location, and reason.
These cases supply no dependency evidence. The coverage report counts
qualified paths with unsupported bindings separately from supported paths
whose definitions were not found. Unsupported paths include external and
type-associated names that the observer cannot resolve.

```toml
[observation.ambiguous_items]
"crate::runtime::call_worker" = "Review found that this helper spans placement and transport responsibilities."
```

When a pair already has a resolved `implements` relationship, its witnesses are retained for contract interpretation. A separate declared dependency on the same pair can still be corroborated by those witnesses. Unresolved evidence includes the reason, available candidate anchors, and the source witness.

Declarations come from the whole configured project scan. Structural witnesses come from the selected Rust crate, so a declaration outside that crate may appear without a witness.

| State | Meaning |
| --- | --- |
| `corroborated` | A declaration and a structural witness both exist |
| `potential_undeclared_dependency` | A structural witness exists and the declaration is absent |
| `declared_but_uncorroborated` | A declaration exists and the selected observer found no witness |
| Unknown | Neither source of evidence supplied the pair, so it is omitted |

The observer covers a source-level subset. It skips conditional module-level definitions and modules outside the configured scan. Glob imports, re-export chains, full compiler name resolution, macro expansion, and runtime dispatch are outside its scope. A source witness establishes a reference within that scope. Compilation, reachability across configurations, and overall conformance remain unverified. `observe` exits 0 when it produces a report.

## Check an authored architecture contract

Configure `[contract]` to check the first-party source scope against an authored
map. `locus check` enforces attribution and consistency. `locus observe` separately
reports Rust structural evidence. See [architecture contracts](contracts.md)
for configuration and diagnostics.
