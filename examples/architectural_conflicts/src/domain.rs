/// @locus component: domain.billing
/// @locus description: Evaluates billing rules and invoice totals.
/// @locus responsibility: Compute canonical invoice totals.
/// @locus owns: billing.invoice_policy
/// @locus depends: infra.postgres_store
/// @locus depends: missing.audit_sink
/// @locus implements: billing.missing_contract
/// @locus boundary: domain
pub struct BillingEngine;

/// @locus component: domain.cycle_a
/// @locus description: First component in an explicit dependency cycle.
/// @locus depends: services.cycle_b
/// @locus boundary: domain
pub struct CycleA;
