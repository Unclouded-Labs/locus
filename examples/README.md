# Locus Examples

Start with the [Setpoint placement replay](../README.md#daily-workflow) to register, place, and close a change on the published Setpoint 0.1.1 crate. The two small projects below demonstrate multi-language mapping and diagnostics.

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
