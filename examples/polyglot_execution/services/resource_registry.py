# @locus component: execution.resource_registry
# @locus description: Maintains known execution resources.
# @locus responsibility: Track resource availability.
# @locus owns: execution.resource_state
# @locus boundary: resource_management


class ResourceRegistry:
    def list_available(self):
        return []
