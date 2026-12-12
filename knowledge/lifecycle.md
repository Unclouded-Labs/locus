# Lifecycle

Model the transitions that change what a resource or state can do. Typical distinctions include declared, prepared, ready, assigned, draining, and released. Use only the states that change a guarantee. For each transition, name its owner, preconditions, trigger, durable acknowledgment if any, and what remains true when it fails.

## Prepare, reuse, retire

A prepared execution session can warm reusable workers and buffers before readiness. Admission then binds existing capacity to requests and exposes shortages explicitly. This puts work and storage up front in exchange for bounded request-path behavior. A sparse workload can choose on-demand allocation if startup delays and resource limits are explicit in its contract. If both paths coexist, explain which is selected and how operators can tell which ran.

Ownership transfer needs a precise cutover. Copy may finish while destination data is still invalid. A protocol can fence writes at the source, validate the destination, publish the new owner, then retire the old copy. Another protocol can replay history under a planned dual operation period if write identities and final reconciliation are defined. Both need a decisive termination point.

## Review transition edges

- What actually proves readiness, and who invalidates it after expiry or failure?
- What gets reset between requests and what remains resident or owned?
- Can new work enter while the owner is draining? What must drain before release?
- Where does an interrupted transition resume, and can it safely run twice?
- Does a timeout revoke authority, indicate uncertainty, or trigger an explicit policy?

Choose one transition that can fail and trace both sides of its acknowledgment. Stop assumptions from crossing a lifetime boundary. Startup configuration does not prove a live lease. Cached bytes do not prove that an executor is ready to use them. See [authority](authority.md) for the effects of revocation and [resources](resources.md) for capacity boundaries.
