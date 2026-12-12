# Boundaries

A boundary constrains some interaction. Specify whether it governs source dependencies, data access, fault propagation, trust, or deployment. A package interface can limit who imports an implementation while every consumer still shares one runtime failure domain. A process boundary adds a transport and potentially an independent lifecycle. It may still expose the same mutable store to both sides.

## Name the right seam

In a domain-centric application, a domain type may own its invariants while an outer adapter owns network or database details. In a data-oriented pipeline, downstream stages may appropriately consume upstream record shapes. Introduce an adapter where the representations truly evolve independently, where enforcement matters, or where a documented selection seam has consumers. Wrapping every structural dependency can hide the path without changing who controls it.

Look at direction in the relevant dimension. An infrastructure plugin can implement a contract defined by a domain module, even while domain work invokes that plugin at runtime. Static dependency and runtime control flow can point in different directions. A boundary policy should specify which relationship it constrains.

## Test the boundary

- What property should cross-boundary callers lack, such as direct writes, a host handle, or access to private types?
- Can a caller reach that capability through a shared store, callback, or configuration path anyway?
- If the producer changes a field, timing guarantee, or limit, which consumers must update or deploy with it?
- Which crossing is deliberate, and where can its contract be inspected?

Trace an allowed interaction and a plausible bypass. Identify the enforcement point for each property. Keep coupling concerns separate from violations of a declared boundary. A deliberately shared contract can be worthwhile when it avoids incompatible representations. [Coupling](coupling.md) helps measure what changes together.
