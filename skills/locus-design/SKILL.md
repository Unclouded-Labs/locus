---
name: locus-design
description: Develop a viable architectural solution from requirements and constraints. Use for choosing roles, ownership, interfaces, or system composition and for producing a design proposal with alternatives and assumptions.
---

# Design an architectural solution

1. Identify the behavior to deliver, the constraints that matter, and the conditions under which the solution should work. For an existing system, request or obtain enough discovery evidence to name the current owners and seams.
2. Start with the smallest viable design that uses existing roles. Compare a second approach when it trades a property that matters, such as local availability against consistency or independent deployment against operational cost. State the deciding evidence or a threshold that would change the choice.
3. Trace the proposed path from entry to outcome. Identify the decision maker, canonical state writer, contract across each affected boundary, and relevant lifetime or failure behavior. For a proposal involving resources, explain when capacity is prepared, assigned, reclaimed, and bounded.
4. Choose and explain a design. Capture assumptions, affected roles, and the evidence that would distinguish a successful implementation from a plausible one. Where a material condition is unknown, make the recommendation conditional.
5. Hand off the proposal and cited inputs. Use the [proposal format](../../reference/proposals.md) for architectural changes. A later critique can challenge the frozen proposal without inheriting your private reasoning. When the project has a Locus map, save the baseline and [evaluate the proposed delta](../../reference/cli.md) to find invalid operations and projected rule findings.

The result is a viable, reviewable design and a record of the trade-off chosen.

## Consult when needed

- [Composition](../../knowledge/composition.md), [boundaries](../../knowledge/boundaries.md), and [contracts](../../knowledge/contracts.md) for structure and interfaces.
- [Authority](../../knowledge/authority.md), [state](../../knowledge/state.md), [lifecycle](../../knowledge/lifecycle.md), and [resources](../../knowledge/resources.md) for decisions, data, and capacity.
- [Trade-offs](../../knowledge/trade-offs.md) and [failure](../../knowledge/failure.md) when a choice depends on operating conditions.
