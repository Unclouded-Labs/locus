---
name: locus-critique
description: Challenge an architectural proposal, decision, or alternative against its requirements and evidence. Use for independent design review, testing assumptions, and finding concrete failure or change scenarios.
---

# Critique an architectural decision

1. Take the proposal or existing decision as the subject. Record the constraints and promised properties it will be judged against. Keep the proposed design fixed while evaluating it.
2. Verify its consequential premises where evidence is available. Look for an existing authority the proposal bypasses, an obligation it leaves ambiguous, or a workload the recommended design assumes away. Scope claims to the path and conditions supported by the evidence.
3. Try a small number of credible scenarios that would break the promises. Trace who acts, what state each participant sees, and where the outcome diverges. Examine a competing valid design if it would change the verdict. Complexity or a named pattern alone provides little evidence.
4. For each material finding, report the claim, counterexample or evidence, impact, and smallest change or observation that would resolve it. Distinguish a supported defect from an unresolved premise and a deliberate trade-off.
5. Give a scoped conclusion tied to those findings. If the proposal survives the challenges, record which ones it survived and any consequential unknowns. Deliver the critique without editing the proposal.

A design review can happen before code exists. Use [locus-verify](../locus-verify/SKILL.md) when the question is whether a particular implementation conforms to an agreed decision.

Challenge the evidence behind an observed relationship, the premise behind an
inference, or the current justification for an endorsed decision. Check the
declared coverage before drawing conclusions about relationships absent from
the map. A ratchet establishes the allowed baseline.

## Consult when needed

- [Authority](../../knowledge/authority.md), [ownership](../../knowledge/ownership.md), and [state](../../knowledge/state.md) for competing decisions and stale or ambiguous data.
- [Failure](../../knowledge/failure.md), [coupling](../../knowledge/coupling.md), and [lifecycle](../../knowledge/lifecycle.md) for scenario construction.
- [Resources](../../knowledge/resources.md), [contracts](../../knowledge/contracts.md), and [trade-offs](../../knowledge/trade-offs.md) for evaluating claims under pressure or change.
