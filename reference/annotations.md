# Source annotations

Use `@locus` to record a significant role next to representative source. A block begins with `@locus component: <id>` and continues through contiguous annotation lines. A blank, ordinary comment, or code line ends the block. Another component directive starts a new block. Use the comment style of the source language.

```rust
//! @locus component: execution.scheduler
//! @locus description: Coordinates execution of submitted work.
//! @locus responsibility: Select an eligible prepared execution resource.
//! @locus owns: execution.scheduling_policy
//! @locus depends: execution.resource_registry
//! @locus depends: execution.executor_contract
//! @locus boundary: orchestration
```

```python
# @locus component: execution.resource_registry
# @locus responsibility: Track the current availability of execution resources.
# @locus owns: execution.resource_state
# @locus boundary: resource_management
```

```typescript
// @locus component: execution.executor_contract
// @locus kind: contract
```

| Key | Value | Meaning |
| --- | --- | --- |
| `component` | Identifier | Opens the block with a stable role ID |
| `description` | Text | Explains the role's purpose |
| `responsibility` | Text | Names work the role performs |
| `owns` | Concept ID | Declares canonical ownership |
| `depends` | Component ID | Declares that this role relies on another role |
| `external` | External component ID | Declares a dependency on an external system in an [authored contract](contracts.md) |
| `boundary` | Identifier | Declares membership in a boundary |
| `kind` | Identifier | Describes the role, such as `contract` or `orchestrator` |
| `implements` | Component ID | References a contract this role fulfils |
| `constraint` | Text | Records an obligation that needs independent verification |

Use separate lines for multiple responsibilities, owned concepts, dependencies, boundaries, contracts, or constraints. IDs use ASCII letters, digits, dots, hyphens, and underscores. Leading, trailing, or consecutive dots are invalid. Choose IDs that survive file moves. Declare a component once in the architectural graph. With an [authored contract](contracts.md), cite that ID in every source file that implements the component.

Prefer explicit `kind: contract` on a contract component. The current analyzer also recognizes `interface`, `protocol`, and `trait` and accepts a target with no kind for an `implements` edge. The declaration establishes the relationship, and source inspection establishes actual implementation.

The scanner recognizes line prefixes `///`, `//!`, `//`, `#`, `--`, `;`, `<!--`, `/*`, and `*` by default. It checks selected lines for annotations. For Rust, token locations distinguish literal text from source annotations. A tokenization error blocks attribution in that file. Use `//!` in the module documentation area or attach `///` to an item that accepts documentation. Configure scan scope and custom prefixes in [locus.toml](policies.md).

Read back declarations with [map and check](cli.md) after editing.
