/// @locus component: execution.executor
/// @locus description: Executes dispatched tasks on local worker slots.
/// @locus responsibility: Run task workloads and report completion status.
/// @locus owns: execution.worker_pool
/// @locus implements: execution.executor_contract
/// @locus boundary: execution
pub struct LocalExecutor;
