# Locus examples

## Setpoint

This walkthrough adds a method for reading a named condition from a resource's
status. It runs on a temporary copy of the published Setpoint 0.1.1 crate. From
the root of the extracted Locus archive, with the installed `locus` on your
path, run the following command. The script uses Cargo, curl, tar, sha256sum,
and patch. It prints the temporary directory so you can inspect the result.

```sh
sh examples/setpoint-placement/run.sh
```

**Read the map.** Setpoint ships component names and dependency annotations.
The walkthrough supplies a four-file contract covering the public API and the
model, runtime, and store module entry points. Its map assigns “Match status
conditions by type.” to the model, where `Status::set_condition` already
does that work. [Example map](setpoint-placement/architecture.locus) · [Published crate root](https://docs.rs/crate/setpoint/0.1.1/source/src/lib.rs)

**Record the plan.** Inside the temporary Setpoint project the script runs
these commands before applying the code change. The proposal places the new
lookup on the model. The API's job is to expose the existing `Status` type.
[Placement proposal](setpoint-placement/placement.yaml)

```sh
locus work lookup --intent 'Look up a status condition by type' --activity implementation
locus context setpoint.model --exact --work lookup
locus context setpoint.api --exact --work lookup
locus work lookup --place placement.yaml
locus work lookup --status
```

**Check the change.** The script adds `Status::condition` to `src/model.rs`
and runs its Rust documentation test. It then deliberately gives the public
API the same responsibility in `src/lib.rs` and `architecture.locus`. The
completion command reports `split_responsibility (setpoint.api)` and exits 1.
The script removes those two declarations and repeats the command. The same
placement now completes with four attributed files and zero findings.
[Lookup patch](setpoint-placement/lookup.patch) · [Duplicate declaration](setpoint-placement/duplicate.patch) · [Recorded output](https://github.com/ztripez/locus-preview/releases/download/v0.1.0-rc.2/setpoint-0.1.1-placement.txt)

```sh
locus check --complete lookup --feedback lookup-feedback.toml
```

## 1. `polyglot_execution` — Clean Multi-Language Architecture & Context Retrieval

Combines **Rust**, **Python**, and **TypeScript** components in one shared architectural graph:

- `examples/polyglot_execution/src/scheduler.rs` — `execution.scheduler` and `execution.executor_contract` (`kind: contract`)
- `examples/polyglot_execution/src/executor.rs` — `execution.executor` (`implements: execution.executor_contract`)
- `examples/polyglot_execution/services/resource_registry.py` — `execution.resource_registry`
- `examples/polyglot_execution/api/gateway.ts` — `api.gateway`
- `examples/polyglot_execution/locus.toml` — explicit boundary rules and constraints

### Complete Agent Workflow Demonstration

1. **Pre-implementation context lookup** before adding scheduling retry/queueing logic:
   ```bash
   cargo run -- context scheduling --path examples/polyglot_execution
   ```
   Output immediately shows:
   - `execution.scheduler` (`boundary=orchestration`) is the canonical owner of `execution.scheduling_policy`.
   - Neighbors `execution.resource_registry`, `execution.executor_contract`, `execution.executor`, and `api.gateway`.
   - Constraint: `"Scheduling decisions belong to orchestration."`
   - Boundary policies forbidding `resource_management` from depending on `orchestration` or `api`.
   An agent can therefore determine that scheduling retry policy belongs inside `execution.scheduler` rather than duplicating scheduling state in `api.gateway` or `execution.resource_registry`.

2. **Map and verify after updating annotations:**
   ```bash
   cargo run -- map --path examples/polyglot_execution
   cargo run -- map --path examples/polyglot_execution --format d2
   cargo run -- check --path examples/polyglot_execution
   ```

## 2. `architectural_conflicts` — Deterministic Finding Detection

Demonstrates all seven deterministic finding categories across Rust and Python components with file and line provenance:

- `duplicate_identity`
- `duplicate_ownership`
- `unresolved_dependency`
- `unresolved_contract`
- `boundary_violation`
- `dependency_cycle`
- `invalid_annotation`

Run:

```bash
cargo run -- check --path examples/architectural_conflicts
cargo run -- check --path examples/architectural_conflicts --json
```
