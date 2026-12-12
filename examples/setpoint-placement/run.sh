#!/bin/sh
# Replay the example on a fresh copy of the published Setpoint crate.
set -eu
example=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/locus-setpoint.XXXXXXXX")
printf 'Example workspace: %s\n' "$work"
cd "$work"
curl -fsSL https://static.crates.io/crates/setpoint/setpoint-0.1.1.crate -o setpoint.crate
printf '%s  setpoint.crate\n' e326d68129a0122fcfbe416b92337767c18d082ceb2719207163c24fa4cc90b2 | sha256sum --check
tar -xzf setpoint.crate
cd setpoint-0.1.1

locus onboard
locus work onboard --onboarding --intent 'Map the four Setpoint entry modules'
cp "$example/locus.toml" "$example/architecture.locus" .
locus context setpoint.model --exact --work onboard
cat > onboard-feedback.toml <<'TOML'
outcome = "retain"
conclusion = "Status already matches conditions by type. The crate root re-exports Status."
evidence = ["src/model.rs", "src/lib.rs"]
TOML
locus check --complete onboard --feedback onboard-feedback.toml

locus work lookup --intent 'Look up a status condition by type' --activity implementation
locus context setpoint.model --exact --work lookup
locus context setpoint.api --exact --work lookup
cp "$example/placement.yaml" placement.yaml
locus work lookup --place placement.yaml
locus work lookup --status

patch --batch -p1 < "$example/lookup.patch"
cargo test --locked --doc '::condition' > condition-test.txt
cat condition-test.txt
grep -Fq '1 passed' condition-test.txt
cat > lookup-feedback.toml <<'TOML'
outcome = "retain"
conclusion = "The model handles present and absent condition types through the existing public re-export."
evidence = ["src/model.rs", "src/lib.rs", "condition-test.txt"]
TOML

patch --batch -p1 < "$example/duplicate.patch"
status=0
locus check --complete lookup --feedback lookup-feedback.toml > duplicate.txt 2>&1 || status=$?
cat duplicate.txt
if [ "$status" -ne 1 ] || ! grep -Fq 'split_responsibility (setpoint.api)' duplicate.txt || ! grep -Fq 'Architectural findings: 1' duplicate.txt; then
    printf '%s\n' 'Expected a single split_responsibility finding.' >&2
    exit 1
fi

patch --batch -R -p1 < "$example/duplicate.patch"
locus check --complete lookup --feedback lookup-feedback.toml
printf 'Completed work record: %s\n' "$PWD/.locus/work/lookup/completion.json"
