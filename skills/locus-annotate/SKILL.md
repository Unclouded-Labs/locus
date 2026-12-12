---
name: locus-annotate
description: Express understood architecture with source-anchored @locus component declarations and locus.toml policies. Use when annotating roles, responsibilities, owners, contracts, or dependencies or repairing declaration drift.
---

# Annotate architectural knowledge

1. Establish the role and evidence to declare. Use [locus-discover](../locus-discover/SKILL.md) when the source or decision record does not yet establish it. Identify which facts describe source and which express intent.
2. Reuse existing component IDs. Put each significant role near its representative source, and declare only relevant responsibilities, ownership, dependencies, and contracts. Use the [annotation syntax](../../reference/annotations.md). Explain role or dependency ambiguity in prose when the schema cannot express it faithfully.
3. If the request includes policy, use [policy syntax](../../reference/policies.md) to encode a grounded boundary rule. Put lifecycle, conditional authority, and other obligations that require manual review in explicit constraints.
4. Read back the changed declarations with [`locus map` and `locus check`](../../reference/cli.md) when available. If a result is missing, inspect scan scope, block placement, or target IDs. Trace the corresponding source before assigning a finding to the implementation.
5. Preserve honest declarations. Correct unsupported claims with source evidence, and surface inaccurate or conflicting implementation and policy separately. Renaming a concept cannot resolve competing ownership. Deleting a declaration or weakening a rule only to clear a finding conceals the conflict.

When `[contract]` is configured, the [authored map](../../reference/contracts.md) supplies component IDs and declared relationships. Attribute every in-scope file and attest each cross-component relationship in the source that uses it.

During cold onboarding, record demonstrated dependencies as observed and
unreviewed. Use an exact-pair ratchet when preserving an existing baseline.
Record endorsement only with an explicit decision reference. Declare the
dependency coverage of the map separately from source attribution.

Return the declared roles and relations, their evidence, and any important details that remain prose or unobserved.

## Consult when needed

- [Ownership](../../knowledge/ownership.md) to distinguish a canonical owner from a reader or holder.
- [Boundaries](../../knowledge/boundaries.md) and [contracts](../../knowledge/contracts.md) to distinguish dependency, membership, and implementation relationships.
