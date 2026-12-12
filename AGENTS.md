# Locus development

## Architecture

This project uses Locus to represent and maintain its architecture. Use its
skills before planning any code change, with detail proportional to the change.
Consult the graph before adding or moving responsibilities, ownership,
dependencies, or contracts.

Maintain the authored architecture in `architecture.locus` and the matching source
annotations. Run `locus check` to identify unintended architectural changes.

Decide where a change belongs before planning it. Register it with
`locus work <ID> --intent <INTENT> --activity <NAME>` and read the component tree it prints.
Inspect the candidate owners with full `locus context <COMPONENT> --work <ID>` (not `--brief`),
write a placement proposal, record it with `locus work <ID> --place <FILE>`, and quote that
placement in the plan. Edit only after `locus work <ID> --status` reports `placed`. A unit
already marked `reconciled` never reports it; continue, and it keeps the mark.
`not_required` means proceed; the gate does not apply to that unit.
See `reference/skills.md`.
