# @locus component: services.cycle_b
# @locus description: Second component in cycle and competing invoice policy claimant.
# @locus owns: billing.invoice_policy
# @locus depends: domain.cycle_a
# @locus unknown_directive: triggers invalid annotation diagnostic
# @locus boundary: services
class CycleB:
    pass


# @locus component: infra.postgres_store
# @locus description: Persistence adapter backed by PostgreSQL.
# @locus boundary: infrastructure
class PostgresStore:
    pass


# @locus component: infra.postgres_store
# @locus description: Duplicate component declaration colliding on identity.
# @locus boundary: infrastructure
class DuplicatePostgresStore:
    pass
