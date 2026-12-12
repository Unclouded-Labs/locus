---
name: locus-discover
description: Explain how an existing system is organized or behaves by tracing architecture in source and runtime evidence. Use to locate authority, state owners, boundaries, contracts, or an unfamiliar execution path.
---

# Discover existing architecture

1. State the question and a representative operation. Scope the answer by entry point, feature flag, deployment mode, or lifecycle phase.
2. Read relevant architectural decisions and project instructions for intent. If a project has a Locus graph, use `locus context <ID or task terms> --brief` to locate candidates. Use the cited source anchors for deeper inspection. See [CLI usage](../../reference/cli.md) for the full result.
3. Follow one real entry point through delegation, the decision, and the state mutation or observable result. Follow relevant error or shutdown paths if they can change the answer. Record the path, scope, and source anchor or runtime receipt for each important claim.
4. Distinguish the component that decides, the component that stores or applies the decision, and the components that hold projections or report outcomes. Trace the writer, authorization, and recovery path before naming an owner. A name, import, or annotation alone supports a candidate, not observed authority.
5. Compare material declarations with the trace. Record omissions and conflicts with their evidence. Keep open alternatives where supported profiles take different paths or when source is insufficient.

Return a bounded architecture description with the key roles, a concrete path, relevant constraints, and unresolved questions. A task-scoped map is enough when it answers the request.

## Consult when needed

- [Authority](../../knowledge/authority.md), [ownership](../../knowledge/ownership.md), and [state](../../knowledge/state.md) for decisions, writers, and copies.
- [Behaviour](../../knowledge/behaviour.md) and [lifecycle](../../knowledge/lifecycle.md) for sequencing and transitions.
- [Boundaries](../../knowledge/boundaries.md) and [coupling](../../knowledge/coupling.md) for dependency and isolation questions.
