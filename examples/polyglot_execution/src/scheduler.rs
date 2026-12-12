/// @locus component: execution.scheduler
/// @locus description: Coordinates execution of submitted work.
/// @locus responsibility: Select an available execution resource.
/// @locus responsibility: Coordinate execution lifecycle.
/// @locus owns: execution.scheduling_policy
/// @locus depends: execution.resource_registry
/// @locus depends: execution.executor_contract
/// @locus boundary: orchestration
/// @locus constraint: Scheduling decisions belong to orchestration.
pub struct Scheduler;

/// @locus component: execution.executor_contract
/// @locus kind: contract
/// @locus description: Execution contract invoked by the scheduler to run work units.
/// @locus responsibility: Define a uniform execution interface independent of backend runtime.
/// @locus boundary: orchestration
pub trait ExecutorContract {
    fn run(&self, task_id: &str);
}
