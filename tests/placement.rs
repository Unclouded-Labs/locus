//! @locus component: locus.integration_tests
//! @locus depends: locus.cli
//! @locus depends: locus.proposal

mod support;

use locus::analysis::FindingRule;
use locus::learning::{
    WorkBaseline, WorkUnit, latest_placement, new_dependencies, source_attribution,
};
use locus::load_workspace;
use locus::proposal::{Proposal, ProposalIssue, compare, placement_notes, review_placement};
use std::collections::BTreeSet;
use std::fs::File;
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use support::TempWorkspace;

const EXTEND: &str = "intent: Round totals
change: implementation
placement:
  - responsibility: Decide totals.
    owner: app.core
    action: extend
    today: src/core.rs:1
";

const INTRODUCE: &str = "intent: Report totals
change: architectural_introduction
new_components:
  - id: app.report
new_responsibilities:
  - owner: app.report
    responsibility: Report totals.
placement:
  - responsibility: Report totals.
    owner: app.report
    action: introduce
alternatives:
  - owner: app.view
    rejected_because: View renders and must not decide what is reported.
";

const MOVE: &str = "intent: Move the total decision
change: architectural_mutation
rationale: Core is the wrong owner because the decision is presentational.
new_responsibilities:
  - owner: app.view
    responsibility: Decide totals.
removed_responsibilities:
  - owner: app.core
    responsibility: Decide totals.
placement:
  - responsibility: Decide totals.
    owner: app.view
    action: move
    today: src/core.rs
";

fn project() -> TempWorkspace {
    let tmp = TempWorkspace::new("placement");
    tmp.write(
        "locus.toml",
        "[contract]\nmap = \"architecture.locus\"\nsources = [\"src/**\"]\n",
    );
    tmp.write(
        "architecture.locus",
        "# @locus component: app.core
# @locus responsibility: Decide totals.

# @locus component: app.view
# @locus responsibility: Render totals.
# @locus depends: app.core

# @locus component: app.store
# @locus responsibility: Persist totals.
",
    );
    tmp.write(
        "src/core.rs",
        "//! @locus component: app.core\n//! @locus responsibility: Decide totals.\n",
    );
    tmp.write(
        "src/view.rs",
        "//! @locus component: app.view\n//! @locus responsibility: Render totals.\n//! @locus depends: app.core\n",
    );
    tmp.write(
        "src/store.rs",
        "//! @locus component: app.store\n//! @locus responsibility: Persist totals.\n",
    );
    tmp
}

fn check(tmp: &TempWorkspace, yaml: &str, inspected: &[&str]) -> Result<(), ProposalIssue> {
    tmp.write("proposal.yaml", yaml);
    let proposal = Proposal::read(&tmp.path.join("proposal.yaml")).expect("read proposal");
    let graph = load_workspace(&tmp.path, None)
        .expect("load workspace")
        .graph;
    let inspected = inspected.iter().map(ToString::to_string).collect();
    let sources = ["core", "view", "store"]
        .map(|name| (format!("src/{name}.rs"), names(&[&format!("app.{name}")])))
        .into();
    proposal.check_placement(&graph, &graph, &inspected, &sources)
}

fn issue(yaml: &str, inspected: &[&str]) -> Option<&'static str> {
    check(&project(), yaml, inspected)
        .err()
        .map(|issue| issue.code)
}

/// Replace one fragment of a fixture, failing loudly if the fixture changed.
fn with(yaml: &str, from: &str, to: &str) -> String {
    assert!(yaml.contains(from), "fixture lacks {from:?}");
    yaml.replacen(from, to, 1)
}

#[test]
fn implementation_needs_only_owner_extend_and_today() {
    assert_eq!(issue(EXTEND, &["app.core"]), None);
}

#[test]
fn uninspected_owner_is_refused() {
    assert_eq!(issue(EXTEND, &[]), Some("not_inspected"));
    let message = check(&project(), EXTEND, &[])
        .expect_err("uninspected owner")
        .message;
    assert!(
        message.contains("locus context app.core --work <unit>"),
        "{message}"
    );
    assert!(message.contains("without --brief"), "{message}");
}

#[test]
fn uninspected_alternative_is_refused() {
    assert_eq!(issue(INTRODUCE, &[]), Some("not_inspected"));
}

#[test]
fn supporting_component_cannot_gain_a_responsibility() {
    let yaml = with(EXTEND, "change: implementation", "change: extension")
        + "supporting:
  - component: app.view
    role: Show the rounded total.
new_responsibilities:
  - owner: app.view
    responsibility: Round totals.
";
    assert_eq!(
        issue(&yaml, &["app.core", "app.view"]),
        Some("split_responsibility")
    );
}

#[test]
fn supporting_component_cannot_gain_a_concept() {
    let yaml = with(EXTEND, "change: implementation", "change: extension")
        + "supporting:
  - component: app.view
    role: Show the rounded total.
ownership_changes:
  - concept: app.total
    to: app.view
";
    assert_eq!(
        issue(&yaml, &["app.core", "app.view"]),
        Some("split_responsibility")
    );
}

#[test]
fn new_owner_passes_with_an_inspected_alternative() {
    let tmp = project();
    let map = tmp.path.join("architecture.locus");
    let before = std::fs::read_to_string(&map).expect("read map");
    let result = check(&tmp, INTRODUCE, &["app.view"]);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(std::fs::read_to_string(&map).expect("read map"), before);
}

#[test]
fn new_owner_without_alternative_is_refused() {
    let extension = with(
        INTRODUCE,
        "change: architectural_introduction",
        "change: extension",
    );
    let (none, _) = extension
        .split_once("alternatives:")
        .expect("alternatives block");
    assert_eq!(issue(none, &["app.view"]), Some("unjustified_owner"));

    let blank = with(
        &extension,
        "View renders and must not decide what is reported.",
        "'  '",
    );
    assert_eq!(issue(&blank, &["app.view"]), Some("unjustified_owner"));
}

#[test]
fn a_proposed_component_is_not_an_alternative() {
    let proposed = with(INTRODUCE, "owner: app.view", "owner: app.report");
    let refusal = check(&project(), &proposed, &[]).expect_err("proposed alternative");
    assert_eq!(refusal.code, "placement_mismatch");
    assert_eq!(
        refusal.message,
        "'app.report' is proposed; alternatives must be existing components"
    );
}

#[test]
fn introduction_without_alternatives_is_refused() {
    let (yaml, _) = INTRODUCE
        .split_once("alternatives:")
        .expect("alternatives block");
    assert_eq!(issue(yaml, &["app.view"]), Some("class_requirement"));
}

#[test]
fn today_accepts_dot_prefix_and_rejects_unknown_files() {
    let dotted = with(EXTEND, "src/core.rs:1", "./src/core.rs:12");
    assert_eq!(issue(&dotted, &["app.core"]), None);
    let unknown = with(EXTEND, "src/core.rs:1", "src/missing.rs:1");
    assert_eq!(issue(&unknown, &["app.core"]), Some("placement_mismatch"));
}

#[test]
fn today_must_be_a_file_of_the_component_that_decides_it_now() {
    let other = with(EXTEND, "src/core.rs:1", "src/view.rs:1");
    let refusal = check(&project(), &other, &["app.core"]).expect_err("another file");
    assert_eq!(refusal.code, "placement_mismatch");
    assert_eq!(
        refusal.message,
        "'src/view.rs:1' is not attributed to 'app.core', which decides this now"
    );
    // A move names where the previous owner decides it, not where the new owner will.
    let moved = with(MOVE, "today: src/core.rs", "today: src/view.rs");
    let refusal = check(&project(), &moved, &["app.core", "app.view"]).expect_err("new owner");
    assert_eq!(refusal.code, "placement_mismatch");
    assert!(
        refusal.message.contains("'app.core'"),
        "{}",
        refusal.message
    );
}

#[test]
fn move_needs_a_matching_remove_and_add() {
    let inspected = ["app.core", "app.view"];
    assert_eq!(issue(MOVE, &inspected), None);
    let unremoved = with(
        MOVE,
        "removed_responsibilities:
  - owner: app.core
    responsibility: Decide totals.
",
        "",
    );
    assert_eq!(issue(&unremoved, &inspected), Some("placement_mismatch"));
    let unadded = with(
        MOVE,
        "new_responsibilities:
  - owner: app.view
    responsibility: Decide totals.
",
        "",
    );
    assert_eq!(issue(&unadded, &inspected), Some("placement_mismatch"));
}

#[test]
fn placement_is_required() {
    let (yaml, _) = EXTEND.split_once("placement:").expect("placement block");
    assert_eq!(issue(yaml, &["app.core"]), Some("missing_placement"));
}

#[test]
fn change_class_sets_the_required_detail() {
    let inspected = ["app.core", "app.view"];
    let cases = [
        with(EXTEND, "    today: src/core.rs:1\n", ""),
        with(MOVE, "    today: src/core.rs\n", ""),
        with(EXTEND, "action: extend", "action: introduce"),
        EXTEND.to_string() + "new_dependencies:\n  - from: app.core\n    to: app.store\n",
        with(
            MOVE,
            "rationale: Core is the wrong owner because the decision is presentational.\n",
            "",
        ),
    ];
    for yaml in cases {
        assert_eq!(
            issue(&yaml, &inspected),
            Some("class_requirement"),
            "{yaml}"
        );
    }
}

#[test]
fn placement_and_operations_cannot_disagree() {
    let inspected = ["app.core", "app.view"];
    let extension = with(EXTEND, "change: implementation", "change: extension");
    let cases = [
        with(&extension, "Decide totals.", "Round totals."),
        with(&extension, "action: extend", "action: introduce"),
        extension.clone()
            + "new_responsibilities:\n  - owner: app.core\n    responsibility: Round totals.\n",
        extension.clone() + "affected_components: [app.core, app.view]\n",
        extension.clone() + "supporting:\n  - component: app.core\n    role: Also wires it.\n",
    ];
    for yaml in cases {
        assert_eq!(
            issue(&yaml, &inspected),
            Some("placement_mismatch"),
            "{yaml}"
        );
    }
    let matching = extension
        + "supporting:\n  - component: app.view\n    role: Show it.\naffected_components: [app.view, app.core]\n";
    assert_eq!(issue(&matching, &inspected), None);
}

#[test]
fn participants_separate_owners_supporting_and_previous() {
    let tmp = project();
    tmp.write(
        "proposal.yaml",
        &(MOVE.to_string()
            + "supporting:
  - component: app.store
    role: Keep the stored total.
ownership_changes:
  - concept: app.total
    from: app.core
    to: app.view
removed_components:
  - app.old
"),
    );
    let participants = Proposal::read(&tmp.path.join("proposal.yaml"))
        .expect("read proposal")
        .participants();
    let set = |ids: &[&str]| -> BTreeSet<String> { ids.iter().map(ToString::to_string).collect() };
    assert_eq!(participants.owners, set(&["app.view"]));
    assert_eq!(participants.supporting, set(&["app.store"]));
    assert_eq!(participants.previous, set(&["app.core"]));
    assert_eq!(participants.removed, set(&["app.old"]));
    assert_eq!(
        participants.all(),
        BTreeSet::from(["app.core", "app.old", "app.store", "app.view"])
    );
}

#[test]
fn supporting_component_must_be_known_and_have_a_role() {
    let inspected = ["app.core", "app.view"];
    let extension = with(EXTEND, "change: implementation", "change: extension");
    let unknown = extension.clone() + "supporting:\n  - component: app.ghost\n    role: Show it.\n";
    assert_eq!(issue(&unknown, &inspected), Some("placement_mismatch"));
    let blank = extension + "supporting:\n  - component: app.view\n    role: '  '\n";
    assert_eq!(issue(&blank, &inspected), Some("class_requirement"));
    let proposed =
        INTRODUCE.to_string() + "supporting:\n  - component: app.cache\n    role: Hold it.\n";
    let proposed = with(
        &proposed,
        "  - id: app.report\n",
        "  - id: app.report\n  - id: app.cache\n",
    );
    assert_eq!(issue(&proposed, &["app.view"]), None);
}

#[test]
fn extended_responsibility_cannot_also_be_removed() {
    let yaml = with(EXTEND, "change: implementation", "change: extension")
        + "removed_responsibilities:\n  - owner: app.core\n    responsibility: Decide totals.\n";
    assert_eq!(issue(&yaml, &["app.core"]), Some("placement_mismatch"));
}

#[test]
fn concept_can_only_go_to_a_participant() {
    let extension = with(EXTEND, "change: implementation", "change: extension");
    let outsider =
        extension.clone() + "ownership_changes:\n  - concept: app.total\n    to: app.store\n";
    assert_eq!(issue(&outsider, &["app.core"]), Some("placement_mismatch"));
    let owner = extension + "ownership_changes:\n  - concept: app.total\n    to: app.core\n";
    assert_eq!(issue(&owner, &["app.core"]), None);
}

#[test]
fn one_responsibility_cannot_have_two_owners() {
    let yaml = with(EXTEND, "change: implementation", "change: extension")
        + "  - responsibility: '  Decide totals.  '
    owner: app.view
    action: introduce
new_responsibilities:
  - owner: app.view
    responsibility: Decide totals.
";
    assert_eq!(
        issue(&yaml, &["app.core", "app.view"]),
        Some("split_responsibility")
    );
}

#[test]
fn unknown_alternative_is_reported_as_unknown() {
    let yaml = with(INTRODUCE, "owner: app.view", "owner: app.ghost");
    let issue = check(&project(), &yaml, &[]).expect_err("unknown alternative");
    assert_eq!(issue.code, "placement_mismatch");
    assert!(
        issue.message.contains("unknown component 'app.ghost'"),
        "{}",
        issue.message
    );
}

fn command(tmp: &TempWorkspace, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_locus"));
    command.args(args).current_dir(&tmp.path);
    command
}

/// Run the binary inside the workspace.
fn run(tmp: &TempWorkspace, args: &[&str]) -> Output {
    command(tmp, args).output().expect("run locus")
}

fn succeed(tmp: &TempWorkspace, args: &[&str]) -> String {
    let output = run(tmp, args);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "locus {args:?} failed\n{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

/// Close the onboarding unit so normal work can be registered.
fn onboard(tmp: &TempWorkspace) {
    succeed(
        tmp,
        &[
            "work",
            "onboard",
            "--onboarding",
            "--intent",
            "Accept the start",
        ],
    );
    succeed(tmp, &["context", "app.core", "--work", "onboard"]);
    tmp.write("notes/onboard.txt", "Reviewed the starting map.\n");
    tmp.write(
        "notes/onboard.toml",
        "outcome = \"retain\"
conclusion = \"The starting map matches the source.\"
evidence = [\"notes/onboard.txt\"]
",
    );
    succeed(
        tmp,
        &[
            "check",
            "--complete",
            "onboard",
            "--feedback",
            "notes/onboard.toml",
        ],
    );
}

/// The fixture project with an accepted checkpoint.
fn onboarded() -> TempWorkspace {
    let tmp = project();
    onboard(&tmp);
    tmp
}

/// Register an implementation unit owned by `app.core`.
fn register(tmp: &TempWorkspace, id: &str) {
    succeed(
        tmp,
        &[
            "work",
            id,
            "--intent",
            "Round totals",
            "--component",
            "app.core",
            "--activity",
            "implementation",
        ],
    );
}

/// A set of names saved in a work unit's record, if the record exists.
fn saved_names(tmp: &TempWorkspace, id: &str, file: &str) -> Option<BTreeSet<String>> {
    let path = tmp.path.join(".locus/work").join(id).join(file);
    path.exists().then(|| {
        let body = std::fs::read(&path).expect("read record");
        serde_json::from_slice(&body).expect("parse record")
    })
}

fn names(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(ToString::to_string).collect()
}

#[test]
fn context_receipts_accumulate_across_components() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--exact", "--work", "round"]);
    succeed(
        &tmp,
        &["context", "app.store", "--exact", "--work", "round"],
    );
    assert_eq!(
        saved_names(&tmp, "round", "inspected.json"),
        Some(names(&["app.core", "app.store"]))
    );
}

#[test]
fn full_context_records_neighbors_and_ranked_matches() {
    let tmp = onboarded();
    register(&tmp, "round");
    let unmatched = run(&tmp, &["context", "zzz", "--work", "round"]);
    assert!(!unmatched.status.success());
    assert_eq!(saved_names(&tmp, "round", "inspected.json"), None);
    assert_eq!(saved_names(&tmp, "round", "context.json"), None);

    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    assert_eq!(
        saved_names(&tmp, "round", "inspected.json"),
        Some(names(&["app.core", "app.view"]))
    );
    succeed(&tmp, &["context", "persist", "--work", "round", "--json"]);
    assert_eq!(
        saved_names(&tmp, "round", "inspected.json"),
        Some(names(&["app.core", "app.store", "app.view"]))
    );
}

#[test]
fn brief_context_records_no_inspection() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--brief", "--work", "round"]);
    assert_eq!(saved_names(&tmp, "round", "inspected.json"), None);
    assert!(saved_names(&tmp, "round", "context.json").is_some());
}

#[test]
fn required_skills_may_arrive_in_separate_requests() {
    const BINDING: &str = "
[[skills.bindings]]
component = \"app.core\"
skill = \"second\"
required = true
applies_to = [\"implementation\"]
";
    let config = format!(
        "[contract]
map = \"architecture.locus\"
sources = [\"src/**\"]

[skills]
roots = [\"skills/first\", \"skills/second\"]
{}{BINDING}",
        BINDING.replace("second", "first")
    );
    let tmp = project();
    tmp.write("locus.toml", &config);
    tmp.write("skills/first/SKILL.md", "Check the totals.\n");
    tmp.write("skills/second/SKILL.md", "Check the rounding.\n");
    onboard(&tmp);
    register(&tmp, "round");
    // Rebind one required skill so no single request can return both.
    tmp.write(
        "locus.toml",
        &with(&config, BINDING, &BINDING.replace("app.core", "app.store")),
    );
    let missing = |tmp: &TempWorkspace| {
        String::from_utf8_lossy(&run(tmp, &["check"]).stdout).contains("missing_skill_context")
    };

    succeed(&tmp, &["context", "app.core", "--exact", "--work", "round"]);
    assert!(missing(&tmp));
    succeed(
        &tmp,
        &["context", "app.store", "--exact", "--work", "round"],
    );
    assert_eq!(
        saved_names(&tmp, "round", "context.json"),
        Some(names(&["first", "second"]))
    );
    assert!(!missing(&tmp));
}

#[test]
fn parallel_context_requests_keep_every_receipt() {
    let tmp = onboarded();
    register(&tmp, "round");
    // A large record keeps each process between its read and its write long
    // enough for the others to read the same state.
    let filler: Vec<String> = (0..20_000).map(|n| format!("filler.{n}")).collect();
    let seed = serde_json::to_string(&filler).expect("serialize filler");
    let components = ["app.core", "app.store", "app.view"];
    for round in 0..5 {
        tmp.write(".locus/work/round/inspected.json", &seed);
        let children: Vec<_> = components
            .iter()
            .map(|id| {
                command(&tmp, &["context", id, "--exact", "--work", "round"])
                    .stdout(Stdio::null())
                    .spawn()
                    .expect("spawn locus")
            })
            .collect();
        for mut child in children {
            assert!(child.wait().expect("wait for locus").success());
        }
        let saved = saved_names(&tmp, "round", "inspected.json").expect("inspection record");
        let missing: Vec<_> = components
            .iter()
            .filter(|id| !saved.contains(**id))
            .collect();
        assert!(missing.is_empty(), "round {round} lost {missing:?}");
    }
    let ignore = std::fs::read_to_string(tmp.path.join(".locus/locks/.gitignore"))
        .expect("lock directory is ignored");
    assert_eq!(ignore.trim(), "*");
}

#[test]
fn completion_waits_for_the_work_lock() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    tmp.write(
        "notes/round.toml",
        "outcome = \"retain\"
conclusion = \"Nothing changed.\"
evidence = [\"notes/onboard.txt\"]
",
    );
    tmp.write(".locus/locks/round.lock", "");
    let lock = File::open(tmp.path.join(".locus/locks/round.lock")).expect("open lock");
    lock.lock().expect("hold lock");
    let mut child = command(
        &tmp,
        &[
            "check",
            "--complete",
            "round",
            "--feedback",
            "notes/round.toml",
        ],
    )
    .stdout(Stdio::null())
    .spawn()
    .expect("spawn locus");
    std::thread::sleep(Duration::from_millis(300));
    let waiting = child.try_wait().expect("poll locus").is_none();
    drop(lock);
    assert!(child.wait().expect("wait for locus").success());
    assert!(waiting, "completion ignored the work lock");
}

#[test]
fn stale_temporary_record_is_overwritten() {
    let tmp = onboarded();
    register(&tmp, "round");
    let stale = tmp.path.join(".locus/work/round/inspected.json.tmp");
    tmp.write(".locus/work/round/inspected.json.tmp", "left by a crash");
    succeed(&tmp, &["context", "app.core", "--exact", "--work", "round"]);
    assert_eq!(
        saved_names(&tmp, "round", "inspected.json"),
        Some(names(&["app.core"]))
    );
    assert!(!stale.exists(), "the temporary record was not reused");
}

#[test]
fn unchanged_receipts_are_not_rewritten() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--exact", "--work", "round"]);
    // Compact JSON differs from what a rewrite would produce.
    let record = tmp.path.join(".locus/work/round/inspected.json");
    let compact = "[\"app.core\"]";
    tmp.write(".locus/work/round/inspected.json", compact);
    succeed(&tmp, &["context", "app.core", "--exact", "--work", "round"]);
    assert_eq!(
        std::fs::read_to_string(record).expect("read record"),
        compact
    );
}

#[test]
fn context_for_a_completed_unit_leaves_its_records_alone() {
    let tmp = onboarded();
    let records = |tmp: &TempWorkspace| {
        ["context.json", "inspected.json"]
            .map(|file| std::fs::read(tmp.path.join(".locus/work/onboard").join(file)).ok())
    };
    let before = records(&tmp);
    let output = succeed(
        &tmp,
        &["context", "app.store", "--exact", "--work", "onboard"],
    );
    assert!(output.contains("app.store"), "{output}");
    assert_eq!(records(&tmp), before);
}

/// A JSON record saved for a work unit.
fn record(tmp: &TempWorkspace, id: &str, file: &str) -> serde_json::Value {
    let path = tmp.path.join(".locus/work").join(id).join(file);
    let body = std::fs::read(&path).unwrap_or_else(|error| panic!("read {file}: {error}"));
    serde_json::from_slice(&body).expect("parse record")
}

/// Register an implementation unit that names no component.
fn register_unowned(tmp: &TempWorkspace, id: &str) -> String {
    succeed(
        tmp,
        &[
            "work",
            id,
            "--intent",
            "Round totals",
            "--activity",
            "implementation",
        ],
    )
}

#[test]
fn registration_without_component_saves_a_baseline_and_prints_the_tree() {
    let tmp = onboarded();
    let output = register_unowned(&tmp, "round");
    for expected in [
        "app.core",
        "app.view",
        "app.store",
        "Next: locus context <COMPONENT> --work round, then locus work round --place <proposal.yaml>",
    ] {
        assert!(
            output.contains(expected),
            "missing {expected:?} in {output}"
        );
    }

    let baseline = record(&tmp, "round", "baseline.json");
    assert_eq!(
        baseline["attribution"]["src/core.rs"],
        serde_json::json!(["app.core"])
    );
    assert!(baseline["graph"]["components"]["app.store"].is_object());
    assert!(baseline["observed"].is_null());
    let unit = record(&tmp, "round", "unit.json");
    assert_eq!(unit["placement_required"], true);
    assert_eq!(unit["component"], "");
}

#[test]
fn registration_with_component_still_works() {
    let tmp = onboarded();
    let unknown = run(
        &tmp,
        &[
            "work",
            "round",
            "--intent",
            "Round totals",
            "--component",
            "app.ghost",
            "--activity",
            "implementation",
        ],
    );
    assert!(!unknown.status.success());
    assert!(!tmp.path.join(".locus/work/round").exists());

    register(&tmp, "round");
    let unit = record(&tmp, "round", "unit.json");
    assert_eq!(unit["component"], "app.core");
    assert_eq!(unit["placement_required"], true);
    assert_eq!(
        record(&tmp, "round", "baseline.json")["attribution"]["src/view.rs"],
        serde_json::json!(["app.view"])
    );
}

#[test]
fn onboarding_needs_no_baseline_and_old_units_need_no_placement() {
    let tmp = onboarded();
    let unit = record(&tmp, "onboard", "unit.json");
    assert_eq!(unit["placement_required"], false);
    assert!(!tmp.path.join(".locus/work/onboard/baseline.json").exists());

    let mut old = unit;
    old.as_object_mut()
        .expect("unit object")
        .remove("placement_required");
    tmp.write(".locus/work/onboard/unit.json", &old.to_string());
    let unit = WorkUnit::read(&tmp.path, "onboard").expect("read an older unit");
    assert!(!unit.placement_required);
}

#[test]
fn findings_for_a_unit_without_a_component_name_no_component() {
    let tmp = onboarded();
    register_unowned(&tmp, "round");
    let output = run(&tmp, &["check", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("parse report");
    let findings = report["findings"].as_array().expect("findings");
    assert!(!findings.is_empty());
    for finding in findings {
        assert_eq!(finding["components"], serde_json::json!([]), "{finding}");
    }
    let context = findings
        .iter()
        .find(|finding| finding["rule"] == "missing_skill_context")
        .expect("missing context finding");
    assert_eq!(
        context["message"],
        "Request implementation context with locus context <COMPONENT> --work round"
    );
}

#[test]
fn attribution_lists_every_source_file_without_a_contract() {
    let tmp = project();
    tmp.write("locus.toml", "");
    tmp.write("src/loose.rs", "// Nothing is attributed here.\n");
    let workspace = load_workspace(&tmp.path, None).expect("load workspace");
    let attribution = source_attribution(&tmp.path, &workspace.config, &workspace.scan)
        .expect("source attribution");
    assert_eq!(attribution.get("src/loose.rs"), Some(&BTreeSet::new()));
    assert_eq!(attribution.get("src/core.rs"), Some(&names(&["app.core"])));
}

/// Run `locus work <id> --place <yaml>` with any further flags.
fn place(tmp: &TempWorkspace, id: &str, yaml: &str, extra: &[&str]) -> Output {
    tmp.write("proposal.yaml", yaml);
    let mut args = vec!["work", id, "--place", "proposal.yaml"];
    args.extend_from_slice(extra);
    run(tmp, &args)
}

fn accept(tmp: &TempWorkspace, id: &str, yaml: &str, extra: &[&str]) {
    let output = place(tmp, id, yaml, extra);
    assert!(
        output.status.success(),
        "placement failed\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Expect a refused placement with exit code 1 and return what it printed.
fn refused(tmp: &TempWorkspace, id: &str, yaml: &str, extra: &[&str], code: &str) -> String {
    let output = place(tmp, id, yaml, extra);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(
        output.status.code(),
        Some(1),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains(&format!("Proposal rejected [{code}]")),
        "{stdout}"
    );
    stdout
}

/// The exit code and JSON of `locus work <id> --status`.
fn status(tmp: &TempWorkspace, id: &str) -> (Option<i32>, serde_json::Value) {
    let output = run(tmp, &["work", id, "--status", "--json"]);
    let value = serde_json::from_slice(&output.stdout).expect("parse status");
    (output.status.code(), value)
}

fn expect_status(tmp: &TempWorkspace, state: &str, revision: Option<u32>) {
    expect_amended_status(tmp, state, revision, false);
}

fn expect_amended_status(
    tmp: &TempWorkspace,
    state: &str,
    revision: Option<u32>,
    after_implementation: bool,
) {
    let code = if state == "placed" { 0 } else { 1 };
    assert_eq!(
        status(tmp, "round"),
        (
            Some(code),
            serde_json::json!({
                "work": "round",
                "state": state,
                "revision": revision,
                "after_implementation": after_implementation,
            })
        )
    );
}

/// A registered unit whose owner has been inspected.
fn inspected_unit(tmp: &TempWorkspace) {
    register(tmp, "round");
    succeed(tmp, &["context", "app.core", "--work", "round"]);
}

fn ready() -> TempWorkspace {
    let tmp = onboarded();
    inspected_unit(&tmp);
    tmp
}

/// Change a source file without touching any annotation.
fn edit_source(tmp: &TempWorkspace) {
    let path = tmp.path.join("src/core.rs");
    let body = std::fs::read_to_string(&path).expect("read source");
    tmp.write(
        "src/core.rs",
        &format!("{body}// Rounding now happens here.\n"),
    );
}

/// Every file under the unit's placement directory, with its contents.
fn revisions(tmp: &TempWorkspace) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(tmp.path.join(".locus/work/round/placement")) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .map(|entry| {
            let entry = entry.expect("read entry");
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read_to_string(entry.path()).expect("read revision"),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn accepted_placement_reports_placed_and_exits_zero() {
    let tmp = ready();
    expect_status(&tmp, "unplaced", None);
    accept(&tmp, "round", EXTEND, &[]);
    let saved = tmp.path.join(".locus/work/round/placement/1.yaml");
    assert_eq!(
        std::fs::read_to_string(saved).expect("saved proposal"),
        EXTEND
    );
    assert_eq!(
        record(&tmp, "round", "placement/1.json"),
        serde_json::json!({"reason": null, "reconciled": false, "after_implementation": false})
    );
    assert_eq!(
        record(&tmp, "round", "unit.json")["placed"],
        serde_json::json!(["app.core"])
    );
    expect_status(&tmp, "placed", Some(1));
    let text = succeed(&tmp, &["work", "round", "--status"]);
    assert_eq!(text.trim(), "Work round: placed (revision 1)");
}

#[test]
fn status_of_unknown_or_exempt_units_is_not_success() {
    let tmp = onboarded();
    let unknown = run(&tmp, &["work", "ghost", "--status"]);
    assert_eq!(unknown.status.code(), Some(2));

    register(&tmp, "round");
    let mut unit = record(&tmp, "round", "unit.json");
    unit.as_object_mut()
        .expect("unit object")
        .remove("placement_required");
    tmp.write(".locus/work/round/unit.json", &unit.to_string());
    expect_status(&tmp, "not_required", None);
    // A finished unit is closed, whether or not it took a placement.
    assert_eq!(
        status(&tmp, "onboard"),
        (
            Some(1),
            serde_json::json!({
                "work": "onboard",
                "state": "closed",
                "revision": null,
                "after_implementation": false,
            })
        )
    );
}

#[test]
fn intent_is_required_only_to_register() {
    let tmp = onboarded();
    let output = run(&tmp, &["work", "round", "--activity", "implementation"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--intent"));
    // Placement and status flags are refused, not ignored, on other forms.
    let registration = ["--intent", "Round totals", "--activity", "implementation"];
    let onboarding = ["--intent", "Round totals", "--onboarding"];
    let status = ["--status"];
    let cases: [(&[&str], &[&str]); 7] = [
        (&registration, &["--reconcile"]),
        (&registration, &["--reason", "Late."]),
        (&registration, &["--json"]),
        (&onboarding, &["--reason", "Late."]),
        (&status, &["--reconcile"]),
        (&status, &["--reason", "Late."]),
        (&["--place", "proposal.yaml"], &["--json"]),
    ];
    for (form, flag) in cases {
        let args = [&["work", "round"][..], form, flag].concat();
        let output = run(&tmp, &args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr.contains("Usage:"), "{args:?}: {stderr}");
    }
    assert!(!tmp.path.join(".locus/work/round").exists());
}

#[test]
fn first_placement_after_a_source_edit_is_refused() {
    let tmp = ready();
    edit_source(&tmp);
    let output = refused(&tmp, "round", EXTEND, &[], "implementation_started");
    assert!(output.contains("src/core.rs"), "{output}");
    assert!(output.contains("--reconcile"), "{output}");
    assert_eq!(revisions(&tmp), []);
}

#[test]
fn added_deleted_map_and_tracked_changes_count_as_implementation() {
    let tmp = project();
    tmp.write(
        "locus.toml",
        "[contract]
map = \"architecture.locus\"
sources = [\"src/**\"]

[learning]
enabled = true
track = [\"./schema\"]
",
    );
    tmp.write("schema/totals.sql", "-- totals\n");
    onboard(&tmp);
    inspected_unit(&tmp);
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let store = std::fs::read_to_string(tmp.path.join("src/store.rs")).expect("read store");
    let refused_for = |path: &str| {
        let output = refused(&tmp, "round", EXTEND, &[], "implementation_started");
        assert!(output.contains(path), "{path} missing in {output}");
    };

    tmp.write("src/added.rs", "//! @locus component: app.core\n");
    refused_for("src/added.rs");
    std::fs::remove_file(tmp.path.join("src/added.rs")).expect("remove added");

    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    refused_for("src/store.rs");
    tmp.write("src/store.rs", &store);

    tmp.write("architecture.locus", &format!("{map}\n# A note.\n"));
    refused_for("architecture.locus");
    tmp.write("architecture.locus", &map);

    tmp.write("schema/totals.sql", "-- rounded totals\n");
    refused_for("schema/totals.sql");
    tmp.write("schema/totals.sql", "-- totals\n");

    accept(&tmp, "round", EXTEND, &[]);
}

#[test]
fn design_notes_may_change_before_placement() {
    let tmp = ready();
    tmp.write("docs/plan.md", "Round in core.\n");
    tmp.write("results/run.txt", "Measured.\n");
    tmp.write("evidence/note.txt", "Observed.\n");
    accept(&tmp, "round", EXTEND, &[]);
    expect_status(&tmp, "placed", Some(1));
}

#[test]
fn a_settings_change_counts_as_implementation() {
    let tmp = ready();
    let config = std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config");
    tmp.write(
        "locus.toml",
        &format!("{config}\n[scan]\nexclude = [\"vendor/**\"]\n"),
    );
    let output = refused(&tmp, "round", EXTEND, &[], "implementation_started");
    assert!(output.contains("locus.toml settings"), "{output}");
    assert_eq!(revisions(&tmp), []);
}

#[test]
fn a_skill_file_may_change_before_placement() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    tmp.write("skills/store/SKILL.md", "Keep the stored, rounded total.\n");
    accept(&tmp, "round", EXTEND, &[]);
    expect_status(&tmp, "placed", Some(1));
}

#[test]
fn reconciled_placement_never_reports_placed() {
    let tmp = ready();
    edit_source(&tmp);
    let flags = ["--reconcile", "--reason", "  "];
    refused(&tmp, "round", EXTEND, &flags, "reason_required");
    refused(&tmp, "round", EXTEND, &["--reconcile"], "reason_required");
    assert_eq!(revisions(&tmp), []);

    let flags = ["--reconcile", "--reason", "Edited before planning."];
    accept(&tmp, "round", EXTEND, &flags);
    assert_eq!(
        record(&tmp, "round", "placement/1.json"),
        serde_json::json!({
            "reason": "Edited before planning.",
            "reconciled": true,
            "after_implementation": false,
        })
    );
    expect_status(&tmp, "reconciled", Some(1));
    accept(&tmp, "round", EXTEND, &["--reason", "Amended."]);
    expect_amended_status(&tmp, "reconciled", Some(2), true);
}

#[test]
fn amendment_requires_a_reason_and_keeps_revision_one() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    let first = revisions(&tmp);
    let amended = with(EXTEND, "src/core.rs:1", "src/core.rs:2");
    refused(&tmp, "round", &amended, &[], "reason_required");
    assert_eq!(revisions(&tmp), first);

    // Implementation has started by now, which an amendment allows.
    edit_source(&tmp);
    accept(
        &tmp,
        "round",
        &amended,
        &["--reason", "Found a better line."],
    );
    let saved = revisions(&tmp);
    let files: Vec<_> = saved.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(files, ["1.json", "1.yaml", "2.json", "2.yaml"]);
    assert_eq!(saved[..2], first[..]);
    assert_eq!(saved[3].1, amended);
    assert_eq!(
        record(&tmp, "round", "placement/2.json"),
        serde_json::json!({
            "reason": "Found a better line.",
            "reconciled": false,
            "after_implementation": true,
        })
    );
    expect_amended_status(&tmp, "placed", Some(2), true);
}

#[test]
fn completion_lists_every_amendment_and_when_it_came() {
    const EARLY: &str = "Placement revision 2 amended before implementation: Better line.";
    const LATE: &str =
        "Placement revision 3 amended after implementation had started: Matched the code.";
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    accept(&tmp, "round", EXTEND, &["--reason", "Better line."]);
    expect_status(&tmp, "placed", Some(2));
    edit_source(&tmp);
    accept(&tmp, "round", EXTEND, &["--reason", "Matched the code."]);
    expect_amended_status(&tmp, "placed", Some(3), true);

    // Listed while closeout is still blocked, when it is closed, and afterwards.
    let blocked = run(&tmp, &["check", "--complete", "round"]);
    let blocked = String::from_utf8_lossy(&blocked.stdout);
    assert!(
        blocked.contains(EARLY) && blocked.contains(LATE),
        "{blocked}"
    );
    let mut args = vec!["check"];
    args.extend(completion(&tmp));
    for _ in 0..2 {
        let output = succeed(&tmp, &args);
        assert!(output.contains(EARLY) && output.contains(LATE), "{output}");
        assert!(!output.contains("reconciled"), "{output}");
    }
    let saved = record(&tmp, "round", "completion.json");
    assert_eq!(saved["after_implementation"], true);
    assert_eq!(saved["reconciled"], false);
    // JSON output stays parseable; the list goes to the error stream.
    args.push("--json");
    let json = run(&tmp, &args);
    serde_json::from_slice::<serde_json::Value>(&json.stdout).expect("parse report");
    let stderr = String::from_utf8_lossy(&json.stderr);
    assert!(stderr.contains(EARLY) && stderr.contains(LATE), "{stderr}");
}

#[test]
fn a_revision_without_the_late_amendment_field_still_loads() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    tmp.write(
        ".locus/work/round/placement/1.json",
        "{\"reason\": null, \"reconciled\": false}",
    );
    expect_status(&tmp, "placed", Some(1));
    let mut args = vec!["check"];
    args.extend(completion(&tmp));
    let output = succeed(&tmp, &args);
    assert!(!output.contains("Placement revision"), "{output}");
    assert_eq!(
        record(&tmp, "round", "completion.json")["after_implementation"],
        false
    );
}

#[test]
fn projected_warnings_are_printed_without_refusing_the_placement() {
    let tmp = ready();
    // app.view already depends on app.core, so the other direction closes a cycle.
    let cycle = with(EXTEND, "change: implementation", "change: extension")
        + "supporting:
  - component: app.view
    role: Supply the rounding preference.
new_dependencies:
  - from: app.core
    to: app.view
";
    let output = place(&tmp, "round", &cycle, &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("Projected dependency_cycle would block closeout: "),
        "{stderr}"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Projected"));
    expect_status(&tmp, "placed", Some(1));
}

#[test]
fn an_amendment_cannot_be_reconciled() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    let first = revisions(&tmp);
    let flags = ["--reconcile", "--reason", "Found a better line."];
    let output = refused(&tmp, "round", EXTEND, &flags, "amendment_not_reconciled");
    assert!(output.contains("only --reason"), "{output}");
    assert_eq!(revisions(&tmp), first);
    expect_status(&tmp, "placed", Some(1));
    let help = succeed(&tmp, &["work", "--help"]);
    assert!(help.contains("late first placement"), "{help}");
}

#[test]
fn refused_placement_leaves_no_revision_or_mark() {
    let tmp = onboarded();
    register(&tmp, "round");
    edit_source(&tmp);
    let unit = record(&tmp, "round", "unit.json");
    let flags = ["--reconcile", "--reason", "Edited before planning."];
    let bad = place(&tmp, "round", "placement: [", &flags);
    assert_eq!(bad.status.code(), Some(2));
    refused(&tmp, "round", EXTEND, &flags, "not_inspected");
    assert_eq!(revisions(&tmp), []);
    assert_eq!(record(&tmp, "round", "unit.json"), unit);
    expect_status(&tmp, "unplaced", None);
}

#[test]
fn brief_only_owner_is_told_to_rerun_without_brief() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--brief", "--work", "round"]);
    let output = refused(&tmp, "round", EXTEND, &[], "not_inspected");
    assert!(output.contains("without --brief"), "{output}");
}

#[test]
fn placement_is_validated_against_the_unit_and_the_baseline() {
    let tmp = ready();
    let other = with(EXTEND, "intent: Round totals", "intent: Something else");
    refused(&tmp, "round", &other, &[], "intent_mismatch");

    // An unknown new owner satisfies the placement checks and fails evaluation.
    let ghost = with(
        &with(INTRODUCE, "intent: Report totals", "intent: Round totals"),
        "new_components:\n  - id: app.report\n",
        "",
    );
    let ghost = with(&ghost, "owner: app.view", "owner: app.core");
    refused(&tmp, "round", &ghost, &[], "unknown_id");

    // The operations are valid; the graph they produce is not.
    let unfulfillable = with(
        &with(INTRODUCE, "intent: Report totals", "intent: Round totals"),
        "  - id: app.report\n",
        "  - id: app.report
    kind: service
new_dependencies:
  - from: app.core
    to: app.report
    kind: implements
",
    );
    let output = refused(&tmp, "round", &unfulfillable, &[], "projected_errors");
    assert!(output.contains("not a contract"), "{output}");
    assert_eq!(revisions(&tmp), []);
}

#[test]
fn placement_is_refused_for_units_that_take_none() {
    let tmp = ready();
    let mut unit = record(&tmp, "round", "unit.json");
    unit.as_object_mut()
        .expect("unit object")
        .remove("placement_required");
    tmp.write(".locus/work/round/unit.json", &unit.to_string());
    refused(&tmp, "round", EXTEND, &[], "placement_not_required");
    refused(&tmp, "onboard", EXTEND, &[], "placement_not_required");
    assert_eq!(revisions(&tmp), []);

    let fresh = project();
    succeed(
        &fresh,
        &["work", "round", "--onboarding", "--intent", "Round totals"],
    );
    refused(&fresh, "round", EXTEND, &[], "placement_not_required");
}

#[test]
fn placement_is_refused_after_completion() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    close(&tmp, "outcome = \"retain\"");
    refused(&tmp, "round", EXTEND, &["--reason", "Late."], "work_closed");
    // A harness holding the old ID must not pass its gate with it.
    expect_status(&tmp, "closed", Some(1));
    let text = run(&tmp, &["work", "round", "--status"]);
    assert_eq!(text.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&text.stdout).trim(),
        "Work round: closed (revision 1)"
    );
}

/// Complete the `round` unit with the given outcome fields, which may end in tables.
fn close(tmp: &TempWorkspace, outcome: &str) -> String {
    tmp.write(
        "notes/round.toml",
        &format!(
            "conclusion = \"Reviewed.\"
evidence = [\"notes/onboard.txt\"]
{outcome}
"
        ),
    );
    succeed(
        tmp,
        &[
            "check",
            "--complete",
            "round",
            "--feedback",
            "notes/round.toml",
        ],
    )
}

#[test]
fn saved_baseline_round_trips_into_the_live_component_set() {
    let tmp = onboarded();
    register(&tmp, "round");
    let baseline = WorkBaseline::load(&tmp.path, "round").expect("load baseline");
    let live = load_workspace(&tmp.path, None)
        .expect("load workspace")
        .graph;
    assert_eq!(
        baseline.graph.components.keys().collect::<Vec<_>>(),
        live.components.keys().collect::<Vec<_>>()
    );
    assert_eq!(baseline.attribution["src/core.rs"], names(&["app.core"]));
}

#[test]
fn a_missing_or_empty_baseline_is_an_error() {
    let tmp = ready();
    tmp.write(".locus/work/round/baseline.json", "{}");
    let output = place(&tmp, "round", EXTEND, &[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("attribution"));
    std::fs::remove_file(tmp.path.join(".locus/work/round/baseline.json")).expect("remove");
    assert!(WorkBaseline::load(&tmp.path, "round").is_err());
    assert_eq!(place(&tmp, "round", EXTEND, &[]).status.code(), Some(2));
    assert_eq!(revisions(&tmp), []);
}

/// The fixture with one required implementation skill bound to `app.store`.
fn with_store_skill() -> TempWorkspace {
    let tmp = project();
    tmp.write(
        "locus.toml",
        "[contract]
map = \"architecture.locus\"
sources = [\"src/**\"]

[skills]
roots = [\"skills/store\"]

[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]
",
    );
    tmp.write("skills/store/SKILL.md", "Keep the stored total.\n");
    onboard(&tmp);
    tmp
}

fn supported_by_store() -> String {
    with(EXTEND, "change: implementation", "change: extension")
        + "supporting:\n  - component: app.store\n    role: Keep the rounded total.\n"
}

#[test]
fn placement_requires_skills_of_supporting_components() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    let missing = |tmp: &TempWorkspace| {
        let output = run(tmp, &["check", "--json"]);
        let report: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("parse report");
        report["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .find(|finding| finding["rule"] == "missing_skill_context")
            .map(|finding| finding["message"].as_str().expect("message").to_string())
    };
    assert_eq!(missing(&tmp), None);

    accept(&tmp, "round", &supported_by_store(), &[]);
    assert_eq!(
        missing(&tmp).as_deref(),
        Some("Request implementation context with locus context app.store --work round")
    );
    tmp.write(
        "notes/round.toml",
        "outcome = \"retain\"
conclusion = \"Reviewed.\"
evidence = [\"notes/onboard.txt\"]
",
    );
    let completion = run(
        &tmp,
        &[
            "check",
            "--complete",
            "round",
            "--feedback",
            "notes/round.toml",
        ],
    );
    assert!(String::from_utf8_lossy(&completion.stdout).contains("missing_skill_context"));
    assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    assert_eq!(missing(&tmp), None);
    close(&tmp, "outcome = \"retain\"");
}

#[test]
fn a_created_skill_may_be_scoped_to_any_placed_component() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_store(), &[]);
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    let config = std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config");
    let config = with(
        &config,
        "\"skills/store\"",
        "\"skills/store\", \"skills/rounding\"",
    ) + "
[[skills.bindings]]
component = \"app.store\"
skill = \"rounding\"
applies_to = [\"implementation\"]
";
    tmp.write("locus.toml", &config);
    tmp.write("skills/rounding/SKILL.md", "Round before storing.\n");
    close(&tmp, "outcome = \"create\"\nskill = \"rounding\"");
}

#[test]
fn an_amendment_to_a_different_owner_keeps_the_earlier_required_skill() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    let latest = || latest_placement(&tmp.path, "round").expect("latest placement");
    assert!(latest().is_none());
    accept(&tmp, "round", &supported_by_store(), &[]);
    assert_eq!(
        record(&tmp, "round", "unit.json")["required"],
        serde_json::json!(["store"])
    );
    accept(
        &tmp,
        "round",
        EXTEND,
        &["--reason", "The store is unaffected."],
    );
    let participants = latest().expect("revision two").participants();
    assert!(participants.supporting.is_empty());
    let unit = record(&tmp, "round", "unit.json");
    assert_eq!(unit["placed"], serde_json::json!(["app.core"]));
    assert_eq!(unit["required"], serde_json::json!(["store"]));

    // The context is still owed, and the finding says where it is returned.
    let found = reported(&tmp, &completion(&tmp));
    assert_eq!(
        found,
        [(
            "missing_skill_context".to_string(),
            "Request implementation context with locus context app.store --work round".to_string()
        )]
    );
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    close(&tmp, "outcome = \"retain\"");
}

/// The `unplaced_work` messages of a check run, which must fail if there are any.
fn unplaced(tmp: &TempWorkspace, args: &[&str]) -> Vec<String> {
    let mut all = vec!["check", "--json"];
    all.extend_from_slice(args);
    let output = run(tmp, &all);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("parse report");
    let messages: Vec<String> = report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter(|finding| finding["rule"] == "unplaced_work")
        .map(|finding| finding["message"].as_str().expect("message").to_string())
        .collect();
    if !messages.is_empty() {
        assert_eq!(output.status.code(), Some(1));
    }
    messages
}

/// Write reconciliation feedback for `round` and return the arguments that complete it.
fn completion(tmp: &TempWorkspace) -> [&'static str; 4] {
    tmp.write(
        "notes/round.toml",
        "outcome = \"retain\"
conclusion = \"Reviewed.\"
evidence = [\"notes/onboard.txt\"]
",
    );
    ["--complete", "round", "--feedback", "notes/round.toml"]
}

#[test]
fn source_edit_without_placement_is_unplaced_work() {
    let tmp = ready();
    assert_eq!(unplaced(&tmp, &[]), Vec::<String>::new());
    edit_source(&tmp);

    let output = run(&tmp, &["check"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("unplaced_work"));
    let messages = unplaced(&tmp, &[]);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("src/core.rs"), "{messages:?}");
    assert!(
        messages[0].contains("locus work round --place"),
        "{messages:?}"
    );

    // Completion reports it too, with or without feedback, and records nothing.
    assert_eq!(unplaced(&tmp, &["--complete", "round"]), messages);
    let complete = completion(&tmp);
    assert_eq!(unplaced(&tmp, &complete), messages);
    assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

    let flags = ["--reconcile", "--reason", "Edited before planning."];
    accept(&tmp, "round", EXTEND, &flags);
    assert_eq!(unplaced(&tmp, &[]), Vec::<String>::new());
    close(&tmp, "outcome = \"retain\"");
    assert_eq!(unplaced(&tmp, &[]), Vec::<String>::new());
}

#[test]
fn a_deleted_source_file_without_placement_is_unplaced_work() {
    let tmp = project();
    tmp.write("src/extra.rs", "//! @locus component: app.core\n");
    onboard(&tmp);
    inspected_unit(&tmp);
    std::fs::remove_file(tmp.path.join("src/extra.rs")).expect("remove source");
    let messages = unplaced(&tmp, &[]);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("src/extra.rs"), "{messages:?}");
    assert_eq!(unplaced(&tmp, &completion(&tmp)), messages);
}

#[test]
fn unit_with_no_source_change_completes_unplaced() {
    let tmp = ready();
    tmp.write("results/run.txt", "Measured.\n");
    assert_eq!(unplaced(&tmp, &[]), Vec::<String>::new());
    close(&tmp, "outcome = \"retain\"");
    assert!(tmp.path.join(".locus/work/round/completion.json").exists());
    succeed(&tmp, &["check"]);
}

#[test]
fn unit_without_placement_fields_completes_as_before() {
    let tmp = ready();
    // A unit registered before the gate has neither the field nor a baseline.
    let mut unit = record(&tmp, "round", "unit.json");
    unit.as_object_mut()
        .expect("unit object")
        .remove("placement_required");
    tmp.write(".locus/work/round/unit.json", &unit.to_string());
    std::fs::remove_file(tmp.path.join(".locus/work/round/baseline.json")).expect("remove");
    edit_source(&tmp);
    assert_eq!(unplaced(&tmp, &[]), Vec::<String>::new());
    close(&tmp, "outcome = \"retain\"");
    succeed(&tmp, &["check"]);
}

/// Bind one more skill to `app.core`, which edits only `[skills]`.
fn bind_rounding_skill(tmp: &TempWorkspace) {
    let config = std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config");
    let config = with(
        &config,
        "\"skills/store\"",
        "\"skills/store\", \"skills/rounding\"",
    ) + "
[[skills.bindings]]
component = \"app.core\"
skill = \"rounding\"
applies_to = [\"implementation\"]
";
    tmp.write("locus.toml", &config);
    tmp.write("skills/rounding/SKILL.md", "Round before storing.\n");
}

#[test]
fn binding_a_skill_is_not_implementation() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    bind_rounding_skill(&tmp);
    assert_eq!(unplaced(&tmp, &[]), Vec::<String>::new());
    close(&tmp, "outcome = \"create\"\nskill = \"rounding\"");
    succeed(&tmp, &["check"]);
}

#[test]
fn a_skill_may_be_bound_before_the_first_placement() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    bind_rounding_skill(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    expect_status(&tmp, "placed", Some(1));
}

#[test]
fn a_binding_made_outside_work_is_still_unregistered() {
    let tmp = with_store_skill();
    bind_rounding_skill(&tmp);
    let output = run(&tmp, &["check"]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("unregistered_work"), "{stdout}");
    assert!(stdout.contains("locus.toml settings"), "{stdout}");
}

#[test]
fn a_checkpoint_without_implementation_settings_counts_every_setting() {
    let tmp = with_store_skill();
    let mut completion = record(&tmp, "onboard", "completion.json");
    completion["state"]
        .as_object_mut()
        .expect("checkpoint state")
        .remove("implementation_settings");
    tmp.write(
        ".locus/work/onboard/completion.json",
        &completion.to_string(),
    );
    succeed(&tmp, &["check"]);
    inspected_unit(&tmp);
    bind_rounding_skill(&tmp);
    let messages = unplaced(&tmp, &[]);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("locus.toml settings"), "{messages:?}");
}

/// Add an annotation to a component in both the authored map and its source file.
fn declare(tmp: &TempWorkspace, component: &str, line: &str) {
    let block = format!("# @locus component: {component}\n");
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    tmp.write(
        "architecture.locus",
        &with(&map, &block, &format!("{block}# @locus {line}\n")),
    );
    let file = format!("src/{}.rs", component.trim_start_matches("app."));
    let body = std::fs::read_to_string(tmp.path.join(&file)).expect("read source");
    tmp.write(&file, &format!("{body}//! @locus {line}\n"));
}

/// Change a source file without touching its annotations.
fn touch(tmp: &TempWorkspace, file: &str) {
    let body = std::fs::read_to_string(tmp.path.join(file)).expect("read source");
    tmp.write(file, &format!("{body}// Worked on.\n"));
}

/// Try to complete `round`, returning each finding as its rule, subject and components.
///
/// The completion record must exist exactly when nothing was found.
fn findings(tmp: &TempWorkspace) -> Vec<(String, String, Vec<String>)> {
    let mut args = vec!["check", "--json"];
    args.extend(completion(tmp));
    let output = run(tmp, &args);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!("{}", String::from_utf8_lossy(&output.stderr));
    });
    let text = |value: &serde_json::Value| value.as_str().expect("string").to_string();
    let findings: Vec<_> = report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .map(|finding| {
            let components = finding["components"].as_array().expect("components");
            (
                text(&finding["rule"]),
                text(&finding["subject"]),
                components.iter().map(text).collect(),
            )
        })
        .collect();
    assert_eq!(
        tmp.path.join(".locus/work/round/completion.json").exists(),
        findings.is_empty(),
        "{findings:?}"
    );
    assert_eq!(output.status.success(), findings.is_empty());
    findings
}

fn finding(rule: &str, subject: &str, components: &[&str]) -> (String, String, Vec<String>) {
    (
        rule.into(),
        subject.into(),
        components.iter().map(ToString::to_string).collect(),
    )
}

/// An extension owned by `app.core` that `app.view` supports.
fn supported_by_view() -> String {
    with(EXTEND, "change: implementation", "change: extension")
        + "supporting:\n  - component: app.view\n    role: Show the rounded total.\n"
}

#[test]
fn second_owner_in_a_supporting_component_is_split_responsibility() {
    let tmp = ready();
    accept(&tmp, "round", &supported_by_view(), &[]);
    touch(&tmp, "src/core.rs");
    declare(&tmp, "app.view", "responsibility: Decide totals.");
    // Reported before any reconciliation is offered.
    let early = run(&tmp, &["check", "--complete", "round"]);
    assert!(String::from_utf8_lossy(&early.stdout).contains("split_responsibility"));
    assert_eq!(
        findings(&tmp),
        [finding("split_responsibility", "app.view", &["app.view"])]
    );
}

#[test]
fn supporting_component_gaining_ownership_is_split_responsibility() {
    let tmp = ready();
    accept(&tmp, "round", &supported_by_view(), &[]);
    declare(&tmp, "app.view", "responsibility: Format totals.");
    declare(&tmp, "app.view", "owns: app.total");
    let split = finding("split_responsibility", "app.view", &["app.view"]);
    assert_eq!(findings(&tmp), [split.clone(), split]);
}

#[test]
fn placed_responsibility_on_an_unplaced_component_is_split_responsibility() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    declare(&tmp, "app.store", "responsibility: Decide totals.");
    assert_eq!(
        findings(&tmp),
        [
            finding("placement_scope", "src/store.rs", &["app.store"]),
            finding("split_responsibility", "app.store", &["app.store"]),
        ]
    );
}

#[test]
fn owner_with_two_supporting_components_completes() {
    let tmp = ready();
    let yaml =
        supported_by_view() + "  - component: app.store\n    role: Keep the rounded total.\n";
    accept(&tmp, "round", &yaml, &[]);
    for file in ["src/core.rs", "src/view.rs", "src/store.rs"] {
        touch(&tmp, file);
    }
    assert_eq!(findings(&tmp), []);
    assert_eq!(
        record(&tmp, "round", "completion.json")["reconciled"],
        false
    );
}

/// The fixture with a second source file for one component, accepted and placed on `app.core`.
fn placed_with_extra(component: &str) -> TempWorkspace {
    let tmp = project();
    tmp.write(
        "src/extra.rs",
        &format!("//! @locus component: {component}\n"),
    );
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    tmp
}

#[test]
fn deleting_an_unplaced_components_file_is_placement_scope() {
    let tmp = placed_with_extra("app.store");
    std::fs::remove_file(tmp.path.join("src/extra.rs")).expect("remove source");
    assert_eq!(
        findings(&tmp),
        [finding("placement_scope", "src/extra.rs", &["app.store"])]
    );
}

#[test]
fn reattributing_a_file_checks_both_owners() {
    for (before, after) in [("app.store", "app.core"), ("app.core", "app.store")] {
        let tmp = placed_with_extra(before);
        tmp.write("src/extra.rs", &format!("//! @locus component: {after}\n"));
        assert_eq!(
            findings(&tmp),
            [finding("placement_scope", "src/extra.rs", &["app.store"])],
            "{before} to {after}"
        );
    }
}

#[test]
fn unattributed_in_scope_file_blocks_completion() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    tmp.write("src/loose.rs", "// Nothing is attributed here.\n");
    assert_eq!(
        findings(&tmp),
        [
            finding("contract_violation", "src/loose.rs", &[]),
            finding("placement_scope", "src/loose.rs", &[]),
        ]
    );
}

#[test]
fn undeclared_dependency_is_unplanned_change() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    declare(&tmp, "app.core", "depends: app.store");
    assert_eq!(
        findings(&tmp),
        [finding(
            "unplanned_change",
            "app.core",
            &["app.core", "app.store"]
        )]
    );
    // The same edge, once placed, is what was intended.
    let amended = with(EXTEND, "change: implementation", "change: extension")
        + "new_dependencies:\n  - from: app.core\n    to: app.store\n";
    accept(&tmp, "round", &amended, &["--reason", "Totals are stored."]);
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_changed_primary_property_is_unplanned_change() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    declare(&tmp, "app.core", "boundary: model");
    let unplanned = finding("unplanned_change", "app.core", &["app.core"]);
    // Both the added claim and the property that now resolves differently.
    let primary = finding(
        "unplanned_change",
        "app.core primary boundary",
        &["app.core"],
    );
    assert_eq!(findings(&tmp), [unplanned, primary]);
}

/// An extension that gives `app.core` a second responsibility.
fn introducing_rounding() -> String {
    with(EXTEND, "change: implementation", "change: extension")
        + "  - responsibility: Round totals.
    owner: app.core
    action: introduce
new_responsibilities:
  - owner: app.core
    responsibility: Round totals.
"
}

#[test]
fn missing_new_responsibility_is_unrealized_placement() {
    let tmp = ready();
    accept(&tmp, "round", &introducing_rounding(), &[]);
    touch(&tmp, "src/core.rs");
    assert_eq!(
        findings(&tmp),
        [finding("unrealized_placement", "app.core", &["app.core"])]
    );
}

#[test]
fn completion_uses_the_latest_revision() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    declare(&tmp, "app.core", "responsibility: Round totals.");
    assert_eq!(
        findings(&tmp),
        [finding("unplanned_change", "app.core", &["app.core"])]
    );
    accept(
        &tmp,
        "round",
        &introducing_rounding(),
        &["--reason", "Rounding is its own decision."],
    );
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_realized_move_completes() {
    let tmp = ready();
    succeed(&tmp, &["context", "app.view", "--work", "round"]);
    let yaml = with(
        MOVE,
        "intent: Move the total decision",
        "intent: Round totals",
    );
    accept(&tmp, "round", &yaml, &[]);
    for file in ["architecture.locus", "src/core.rs"] {
        let body = std::fs::read_to_string(tmp.path.join(file)).expect("read");
        let line = body
            .lines()
            .find(|line| line.ends_with("responsibility: Decide totals."))
            .expect("moved line");
        tmp.write(file, &with(&body, &format!("{line}\n"), ""));
    }
    declare(&tmp, "app.view", "responsibility: Decide totals.");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_realized_introduction_completes() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.view", "--work", "round"]);
    let yaml = with(INTRODUCE, "intent: Report totals", "intent: Round totals");
    accept(&tmp, "round", &yaml, &[]);
    let block = "@locus component: app.report\n";
    let claim = "@locus responsibility: Report totals.\n";
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    tmp.write("architecture.locus", &format!("{map}\n# {block}# {claim}"));
    tmp.write("src/report.rs", &format!("//! {block}//! {claim}"));
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_completed_unit_is_not_reviewed_against_a_later_tree() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    assert_eq!(findings(&tmp), []);
    declare(&tmp, "app.store", "responsibility: Decide totals.");
    let mut args = vec!["check", "--json"];
    args.extend(completion(&tmp));
    let stdout = String::from_utf8_lossy(&run(&tmp, &args).stdout).into_owned();
    assert!(stdout.contains("unregistered_work"), "{stdout}");
    for rule in [
        "placement_scope",
        "split_responsibility",
        "unplanned_change",
    ] {
        assert!(!stdout.contains(rule), "{stdout}");
    }
}

#[test]
fn reconciled_unit_completes_and_keeps_the_mark() {
    const MARK: &str = "Placement: reconciled after implementation had started";
    let tmp = ready();
    edit_source(&tmp);
    let flags = ["--reconcile", "--reason", "Edited before planning."];
    accept(&tmp, "round", EXTEND, &flags);
    // An amendment does not clear the mark.
    accept(&tmp, "round", EXTEND, &["--reason", "Amended."]);
    let mut args = vec!["check"];
    args.extend(completion(&tmp));
    let output = succeed(&tmp, &args);
    assert!(output.contains(MARK), "{output}");
    assert_eq!(record(&tmp, "round", "completion.json")["reconciled"], true);
    assert!(succeed(&tmp, &args).contains(MARK));
    // JSON output stays parseable; the mark goes to the error stream.
    args.push("--json");
    let json = run(&tmp, &args);
    serde_json::from_slice::<serde_json::Value>(&json.stdout).expect("parse report");
    assert!(String::from_utf8_lossy(&json.stderr).contains(MARK));
}

#[test]
fn an_unmarked_completion_prints_no_placement_line() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    let mut args = vec!["check"];
    args.extend(completion(&tmp));
    let output = succeed(&tmp, &args);
    assert!(!output.contains("Placement:"), "{output}");
}

#[test]
fn a_newly_observed_dependency_must_be_placed() {
    let tmp = project();
    let graph = load_workspace(&tmp.path, None).expect("load").graph;
    let edges = [("app.core".to_string(), "app.store".to_string())].into();
    let planned = EXTEND.to_string() + "new_dependencies:\n  - from: app.core\n    to: app.store\n";
    let rules = |yaml: &str| {
        tmp.write("proposal.yaml", yaml);
        let proposal = Proposal::read(&tmp.path.join("proposal.yaml")).expect("read proposal");
        let comparison = compare(&graph, &graph, &graph);
        review_placement(&proposal, &comparison, &[], &edges, &BTreeSet::new())
            .into_iter()
            .map(|violation| violation.rule)
            .collect::<Vec<_>>()
    };
    assert_eq!(rules(EXTEND), [FindingRule::UnplannedChange]);
    assert_eq!(rules(&planned), []);
}

#[test]
fn a_declared_responsibility_cannot_gain_a_second_owner() {
    let existing = with(EXTEND, "change: implementation", "change: extension")
        .replace("owner: app.core", "owner: app.view")
        .replace(
            "action: extend\n    today: src/core.rs:1",
            "action: introduce",
        )
        + "new_responsibilities:\n  - owner: app.view\n    responsibility: ' Decide totals. '\n";
    assert_eq!(
        issue(&existing, &["app.view"]),
        Some("split_responsibility")
    );

    let new = INTRODUCE.replace("Report totals.", "Decide totals.");
    assert_eq!(issue(&new, &["app.view"]), Some("split_responsibility"));

    // A move that takes it from a component other than the one declaring it.
    let moved = with(
        MOVE,
        "  - owner: app.core\n    responsibility: Decide totals.\nplacement:",
        "  - owner: app.store\n    responsibility: Decide totals.\nplacement:",
    );
    assert_eq!(
        issue(&moved, &["app.core", "app.view"]),
        Some("split_responsibility")
    );
}

#[test]
fn description_kind_and_constraint_claims_are_not_reported() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    declare(&tmp, "app.core", "description: Totals, rounded.");
    declare(&tmp, "app.core", "kind: service");
    declare(&tmp, "app.core", "constraint: Round half to even.");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn an_unwritten_description_does_not_block_an_introduction() {
    let tmp = onboarded();
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.view", "--work", "round"]);
    let yaml = with(INTRODUCE, "intent: Report totals", "intent: Round totals");
    let yaml = with(
        &yaml,
        "  - id: app.report\n",
        "  - id: app.report\n    description: Reports.\n    kind: service\n",
    );
    accept(&tmp, "round", &yaml, &[]);
    let block = "@locus component: app.report\n";
    let claim = "@locus responsibility: Report totals.\n";
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    tmp.write("architecture.locus", &format!("{map}\n# {block}# {claim}"));
    tmp.write("src/report.rs", &format!("//! {block}//! {claim}"));
    assert_eq!(findings(&tmp), []);
}

/// A project where `app.store` has its own claims and `app.view` depends on it.
///
/// The context of `app.core` covers its neighbour `app.store` too.
fn with_retirable_store(extra: &str) -> TempWorkspace {
    let tmp = project();
    let store = format!(
        "@locus component: app.store
@locus description: Keeps totals.
@locus boundary: storage
@locus responsibility: Persist totals.
@locus depends: app.core
{extra}"
    );
    let annotate = |prefix: &str| -> String {
        store
            .lines()
            .map(|line| format!("{prefix}{line}\n"))
            .collect()
    };
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let map = with(
        &map,
        "# @locus component: app.store\n# @locus responsibility: Persist totals.\n",
        &annotate("# "),
    );
    let map = with(
        &map,
        "# @locus depends: app.core\n",
        "# @locus depends: app.core\n# @locus depends: app.store\n",
    );
    tmp.write("architecture.locus", &map);
    tmp.write("src/store.rs", &annotate("//! "));
    let view = std::fs::read_to_string(tmp.path.join("src/view.rs")).expect("read view");
    tmp.write(
        "src/view.rs",
        &format!("{view}//! @locus depends: app.store\n"),
    );
    onboard(&tmp);
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    tmp
}

const RETIRE: &str = "intent: Round totals
change: architectural_mutation
rationale: Storage is the wrong owner because core recomputes totals.
placement:
  - responsibility: Persist totals.
    owner: app.core
    action: move
    today: src/store.rs
supporting:
  - component: app.view
    role: Read totals from core.
new_responsibilities:
  - owner: app.core
    responsibility: Persist totals.
removed_responsibilities:
  - owner: app.store
    responsibility: Persist totals.
";

const UNUSE_STORE: &str = "removed_dependencies:
  - from: app.view
    to: app.store
";

/// Delete `app.store` from the map and the source, giving its responsibility to `app.core`.
fn retire_store(tmp: &TempWorkspace) {
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let (kept, _) = map
        .split_once("# @locus component: app.store\n")
        .expect("store block");
    tmp.write(
        "architecture.locus",
        &with(kept, "# @locus depends: app.store\n", ""),
    );
    let view = std::fs::read_to_string(tmp.path.join("src/view.rs")).expect("read view");
    tmp.write(
        "src/view.rs",
        &with(&view, "//! @locus depends: app.store\n", ""),
    );
    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    declare(tmp, "app.core", "responsibility: Persist totals.");
}

const DROP_STORE: &str = "removed_components:
  - app.store
";

/// The whole declared removal of `app.store`.
fn retirement() -> String {
    format!("{RETIRE}{UNUSE_STORE}{DROP_STORE}")
}

/// Accept the declared removal after a refusal, carry it out and complete.
fn recover_removal(tmp: &TempWorkspace) {
    accept(tmp, "round", &retirement(), &[]);
    retire_store(tmp);
    assert_eq!(findings(tmp), []);
}

#[test]
fn a_declared_removal_completes() {
    let tmp = with_retirable_store("");
    accept(&tmp, "round", &retirement(), &[]);
    retire_store(&tmp);
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_removed_component_may_be_listed_as_affected() {
    let tmp = with_retirable_store("");
    for affected in ["[app.core, app.view]", "[app.core, app.view, app.store]"] {
        let yaml = retirement() + &format!("affected_components: {affected}\n");
        accept(&tmp, "round", &yaml, &["--reason", "List the components."]);
    }
}

#[test]
fn an_undeclared_removal_is_unplanned_until_it_is_declared() {
    let tmp = with_retirable_store("");
    accept(&tmp, "round", &format!("{RETIRE}{UNUSE_STORE}"), &[]);
    retire_store(&tmp);
    let store = finding("unplanned_change", "app.store", &["app.store"]);
    let found = findings(&tmp);
    // The component, its boundary and its own dependency.
    assert_eq!(found.len(), 3, "{found:?}");
    assert_eq!(found[0], store, "{found:?}");
    let messages = reported(&tmp, &completion(&tmp));
    assert!(
        messages.iter().any(|(_, message)| message.starts_with(
            "- component 'app.store': it is not listed in removed_components; restore it"
        )),
        "{messages:?}"
    );

    accept(
        &tmp,
        "round",
        &retirement(),
        &["--reason", "The store is removed."],
    );
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_declared_removal_that_is_not_done_is_unrealized() {
    let tmp = with_retirable_store("");
    accept(&tmp, "round", &retirement(), &[]);
    // The duty moves and the store stays.
    for file in ["architecture.locus", "src/store.rs"] {
        let body = std::fs::read_to_string(tmp.path.join(file)).expect("read");
        let line = body
            .lines()
            .find(|line| line.ends_with("responsibility: Persist totals."))
            .expect("moved line");
        tmp.write(file, &with(&body, &format!("{line}\n"), ""));
    }
    for file in ["architecture.locus", "src/view.rs"] {
        let body = std::fs::read_to_string(tmp.path.join(file)).expect("read");
        let line = body
            .lines()
            .find(|line| line.ends_with("depends: app.store"))
            .expect("dependency line");
        tmp.write(file, &with(&body, &format!("{line}\n"), ""));
    }
    declare(&tmp, "app.core", "responsibility: Persist totals.");
    let found = findings(&tmp);
    assert!(
        found.contains(&finding(
            "unrealized_placement",
            "app.store",
            &["app.store"]
        )),
        "{found:?}"
    );
    assert!(
        found.iter().all(|found| found.0 == "unrealized_placement"),
        "{found:?}"
    );

    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let (kept, rest) = map
        .split_once("# @locus component: app.store\n")
        .expect("store block");
    let (_, after) = rest.split_once("\n\n").unwrap_or((rest, ""));
    tmp.write("architecture.locus", &format!("{kept}{after}"));
    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_removed_component_must_be_inspected() {
    // Nothing connects the store to the inspected component here.
    let tmp = ready();
    let removal = unconnected_removal();
    let output = refused(&tmp, "round", &removal, &[], "not_inspected");
    assert!(
        output.contains("removed_components[1]")
            && output.contains("locus context app.store --work <unit>")
            && !output.contains("restore"),
        "{output}"
    );

    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    accept(&tmp, "round", &removal, &[]);
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let (kept, _) = map
        .split_once("# @locus component: app.store\n")
        .expect("store block");
    tmp.write("architecture.locus", kept);
    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    declare(&tmp, "app.core", "responsibility: Persist totals.");
    assert_eq!(findings(&tmp), []);
}

/// The removal of the store from the base project, where nothing depends on it.
fn unconnected_removal() -> String {
    let removal = format!("{RETIRE}{DROP_STORE}");
    let (before, after) = removal.split_once("supporting:\n").expect("supporting");
    let (_, after) = after
        .split_once("new_responsibilities:\n")
        .expect("operations");
    format!("{before}new_responsibilities:\n{after}")
}

/// Delete the store from the base project, handing its duty to core.
///
/// Returns the edited files as they were.
fn delete_store(tmp: &TempWorkspace) -> Vec<(&'static str, Option<String>)> {
    let before: Vec<_> = ["architecture.locus", "src/store.rs", "src/core.rs"]
        .into_iter()
        .map(|file| (file, std::fs::read_to_string(tmp.path.join(file)).ok()))
        .collect();
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let (kept, _) = map
        .split_once("# @locus component: app.store\n")
        .expect("store block");
    tmp.write("architecture.locus", kept);
    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    declare(tmp, "app.core", "responsibility: Persist totals.");
    before
}

#[test]
fn a_component_deleted_before_its_inspection_is_restored_to_be_inspected() {
    const RECOVERY: &str = "'app.store' was not inspected and no longer exists; restore it, run \
        `locus context app.store --work <unit>` without --brief, then delete it again";
    // A first placement, which is late once the code is gone, and an amendment.
    for amendment in [false, true] {
        let tmp = ready();
        let removal = unconnected_removal();
        let flags: &[&str] = if amendment {
            accept(&tmp, "round", EXTEND, &[]);
            &["--reason", "The store is removed."]
        } else {
            &["--reconcile", "--reason", "The store was removed first."]
        };
        let before = delete_store(&tmp);
        let output = refused(&tmp, "round", &removal, flags, "not_inspected");
        assert!(output.contains(RECOVERY), "{output}");
        if !amendment {
            let output = refused(&tmp, "round", &removal, &[], "not_inspected");
            assert!(output.contains(RECOVERY), "{output}");
        }

        restore(&tmp, &before);
        succeed(&tmp, &["context", "app.store", "--work", "round"]);
        delete_store(&tmp);
        accept(&tmp, "round", &removal, flags);
        assert_eq!(findings(&tmp), []);
    }
}

#[test]
fn a_boundary_the_placement_empties_is_a_warning_at_placement() {
    const RULE: &str = "
[[rules]]
kind = \"forbid_dependency\"
from_boundary = \"storage\"
to_boundary = \"storage\"
";
    const UNBOUND: &str = "intent: Round totals
change: architectural_mutation
rationale: The store no longer needs a boundary of its own.
placement:
  - responsibility: Persist totals.
    owner: app.store
    action: extend
    today: src/store.rs
boundary_changes:
  - component: app.store
    from: storage
";
    for removing in [true, false] {
        let tmp = project();
        configure(&tmp, RULE);
        declare(&tmp, "app.store", "boundary: storage");
        onboard(&tmp);
        register(&tmp, "round");
        succeed(&tmp, &["context", "app.core", "--work", "round"]);
        succeed(&tmp, &["context", "app.store", "--work", "round"]);
        let yaml = if removing {
            unconnected_removal()
        } else {
            UNBOUND.to_string()
        };
        let output = place(&tmp, "round", &yaml, &[]);
        let printed = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{printed}");
        assert!(
            printed.contains(
                "Projected invalid_policy would block closeout: Unknown boundary 'storage' in \
                 boundary policy; this placement empties it, so change the rule once placed and \
                 record any policy_change completion reports"
            ),
            "{printed}"
        );

        if removing {
            delete_store(&tmp);
        } else {
            edit(
                &tmp,
                "architecture.locus",
                "# @locus boundary: storage\n",
                "",
            );
            edit(&tmp, "src/store.rs", "//! @locus boundary: storage\n", "");
        }
        let found = findings(&tmp);
        assert!(
            found.iter().all(|found| found.0 == "invalid_policy") && !found.is_empty(),
            "{found:?}"
        );
        edit(&tmp, "locus.toml", RULE, "");
        let weakening = "rule:forbid_dependency:storage->storage";
        assert_eq!(findings(&tmp), [finding("policy_change", weakening, &[])]);
        close(
            &tmp,
            &format!(
                "outcome = \"retain\"\n[[policy_changes]]\nchange = \"{weakening}\"\n\
                 reason = \"The boundary is gone.\""
            ),
        );
    }
}

#[test]
fn a_boundary_that_was_already_unknown_still_refuses_the_placement() {
    let tmp = ready();
    let config = std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config");
    configure(
        &tmp,
        "
[[rules]]
kind = \"forbid_dependency\"
from_boundary = \"ghost\"
to_boundary = \"ghost\"
",
    );
    let output = refused(&tmp, "round", EXTEND, &[], "projected_errors");
    assert!(output.contains("Unknown boundary 'ghost'"), "{output}");
    tmp.write("locus.toml", &config);
    accept(&tmp, "round", EXTEND, &[]);
    assert_eq!(findings(&tmp), []);
}

#[test]
fn removing_an_empty_component_still_places_a_surviving_owner() {
    let tmp = project();
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    tmp.write(
        "architecture.locus",
        &format!("{map}\n# @locus component: app.unused\n"),
    );
    tmp.write("src/unused.rs", "//! @locus component: app.unused\n");
    onboard(&tmp);
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    succeed(&tmp, &["context", "app.unused", "--work", "round"]);
    let removal = "intent: Round totals
change: architectural_mutation
rationale: Nothing is left for the component to do.
removed_components:
  - app.unused
";
    let output = refused(&tmp, "round", removal, &[], "missing_placement");
    assert!(
        output.contains("a removal needs a placement entry for a surviving owner"),
        "{output}"
    );
    let placed = format!(
        "{removal}placement:
  - responsibility: Decide totals.
    owner: app.core
    action: extend
    today: src/core.rs
"
    );
    accept(&tmp, "round", &placed, &[]);
    tmp.write("architecture.locus", &map);
    std::fs::remove_file(tmp.path.join("src/unused.rs")).expect("remove unused");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn missing_context_is_not_requested_from_a_component_that_is_gone() {
    const VIEW: &str = "
[skills]
roots = [\"skills/store\"]

[[skills.bindings]]
component = \"app.view\"
skill = \"store\"
required = true
applies_to = [\"review\"]
";
    const STORE: &str = "
[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]
";
    let tmp = project();
    configure(&tmp, VIEW);
    tmp.write("skills/store/SKILL.md", "Keep the stored total.\n");
    onboard(&tmp);
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    // Bound after the inspection, so no context request has returned it.
    configure(&tmp, STORE);
    accept(&tmp, "round", &unconnected_removal(), &[]);
    delete_store(&tmp);
    let messages = reported(&tmp, &completion(&tmp));
    let (_, message) = messages
        .iter()
        .find(|(rule, _)| rule == "missing_skill_context")
        .expect("missing context");
    assert!(!message.contains("app.store"), "{message}");

    edit(&tmp, "locus.toml", STORE, "");
    close(
        &tmp,
        "outcome = \"retain\"\n[[policy_changes]]\nchange = \"skill_binding:app.store:store\"\n\
         reason = \"The store is removed.\"",
    );
}

#[test]
fn removing_an_unknown_or_new_component_is_refused() {
    let tmp = with_retirable_store("");
    let unknown = with(
        &retirement(),
        "- app.store\n",
        "- app.store\n  - app.ghost\n",
    );
    let output = refused(&tmp, "round", &unknown, &[], "unknown_id");
    assert!(output.contains("unknown component 'app.ghost'"), "{output}");

    let added = with(
        &retirement(),
        "- app.store\n",
        "- app.store\n  - app.ghost\n",
    ) + "new_components:\n  - id: app.ghost\n";
    let output = refused(&tmp, "round", &added, &[], "contradictory_operation");
    assert!(output.contains("also in new_components"), "{output}");

    let twice = with(
        &retirement(),
        "- app.store\n",
        "- app.store\n  - app.store\n",
    );
    refused(&tmp, "round", &twice, &[], "redundant_removal");
    recover_removal(&tmp);
}

#[test]
fn only_a_mutation_or_introduction_removes_a_component() {
    let tmp = with_retirable_store("");
    for class in ["extension", "implementation"] {
        let yaml = with(
            &retirement(),
            "change: architectural_mutation",
            &format!("change: {class}"),
        );
        refused(&tmp, "round", &yaml, &[], "class_requirement");
    }
    // Evaluation holds the same operation to the same classes.
    tmp.write(
        "evaluated.yaml",
        "intent: Drop the store
change: extension
removed_components:
  - app.store
",
    );
    let output = run(&tmp, &["evaluate", "evaluated.yaml"]);
    assert_eq!(output.status.code(), Some(1));
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        printed.contains("Proposal rejected [class_requirement] removed_components"),
        "{printed}"
    );
    recover_removal(&tmp);
}

#[test]
fn a_component_that_still_decides_something_cannot_be_removed() {
    let tmp =
        with_retirable_store("@locus responsibility: Archive totals.\n@locus owns: app.ledger\n");
    let output = refused(&tmp, "round", &retirement(), &[], "component_not_empty");
    assert!(
        output.contains("responsibility 'Archive totals.'") && output.contains("app.ledger"),
        "{output}"
    );
    assert!(!output.contains("Persist totals"), "{output}");

    let emptied = with(
        &retirement(),
        "placement:\n",
        "placement:
  - responsibility: Archive totals.
    owner: app.core
    action: move
    today: src/store.rs
",
    );
    let emptied = with(
        &emptied,
        "new_responsibilities:\n",
        "new_responsibilities:
  - owner: app.core
    responsibility: Archive totals.
",
    );
    let emptied = with(
        &emptied,
        "removed_responsibilities:\n",
        "removed_responsibilities:
  - owner: app.store
    responsibility: Archive totals.
",
    ) + "ownership_changes:
  - concept: app.ledger
    from: app.store
    to: app.core
";
    accept(&tmp, "round", &emptied, &[]);
    retire_store(&tmp);
    declare(&tmp, "app.core", "responsibility: Archive totals.");
    declare(&tmp, "app.core", "owns: app.ledger");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn surviving_components_must_stop_depending_on_a_removed_one() {
    let tmp = with_retirable_store("");
    let used = format!("{RETIRE}{DROP_STORE}");
    let output = refused(&tmp, "round", &used, &[], "component_in_use");
    assert!(
        output.contains("'app.view' depends on 'app.store'")
            && output.contains("removed_dependencies"),
        "{output}"
    );
    recover_removal(&tmp);
}

#[test]
fn nothing_can_be_added_to_a_removed_component() {
    let tmp = with_retirable_store("");
    let gains = retirement() + "new_dependencies:\n  - from: app.core\n    to: app.store\n";
    let output = refused(&tmp, "round", &gains, &[], "contradictory_operation");
    assert!(output.contains("app.store is removed"), "{output}");
    recover_removal(&tmp);
}

/// The store's constraint leaves with it, and only with it.
#[test]
fn constraints_of_a_removed_component_are_not_a_weakened_policy() {
    const SETTING: &str = "
[[constraints]]
component = \"app.store\"
description = \"Stored totals are append only.\"
";
    let tmp = project();
    configure(&tmp, SETTING);
    let store = "@locus component: app.store\n@locus responsibility: Persist totals.\n";
    let constraint = "@locus constraint: Keep every total.";
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    tmp.write(
        "architecture.locus",
        &with(
            &map,
            "# @locus responsibility: Persist totals.\n",
            &format!("# @locus responsibility: Persist totals.\n# {constraint}\n"),
        ),
    );
    tmp.write(
        "src/store.rs",
        &format!(
            "{}//! {constraint}\n",
            store
                .lines()
                .map(|line| format!("//! {line}\n"))
                .collect::<String>()
        ),
    );
    onboard(&tmp);
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    let removal = format!("{RETIRE}{DROP_STORE}");
    accept(&tmp, "round", &removal, &[]);

    // Listed but still there, the constraints are still owed.
    let files = ["locus.toml", "architecture.locus", "src/store.rs"];
    let before: Vec<_> = files
        .iter()
        .map(|file| std::fs::read_to_string(tmp.path.join(file)).expect("read"))
        .collect();
    edit(&tmp, "locus.toml", SETTING, "");
    edit(&tmp, "architecture.locus", &format!("# {constraint}\n"), "");
    edit(&tmp, "src/store.rs", &format!("//! {constraint}\n"), "");
    let found = findings(&tmp);
    assert_eq!(
        found
            .iter()
            .filter(|found| found.0 == "policy_change")
            .count(),
        2,
        "{found:?}"
    );
    for (file, body) in files.iter().zip(&before) {
        tmp.write(file, body);
    }

    edit(&tmp, "locus.toml", SETTING, "");
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let (kept, _) = map
        .split_once("# @locus component: app.store\n")
        .expect("store block");
    tmp.write("architecture.locus", kept);
    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    declare(&tmp, "app.core", "responsibility: Persist totals.");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_skill_binding_of_a_removed_component_is_released_by_recording_it() {
    const BINDING: &str = "
[skills]
roots = [\"skills/store\"]

[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]

[[skills.bindings]]
component = \"app.view\"
skill = \"store\"
required = true
applies_to = [\"review\"]
";
    let tmp = project();
    configure(&tmp, BINDING);
    tmp.write("skills/store/SKILL.md", "Keep the stored total.\n");
    onboard(&tmp);
    register(&tmp, "round");
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    accept(&tmp, "round", &format!("{RETIRE}{DROP_STORE}"), &[]);
    assert_eq!(
        record(&tmp, "round", "unit.json")["required"],
        serde_json::json!(["store"])
    );
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let (kept, _) = map
        .split_once("# @locus component: app.store\n")
        .expect("store block");
    tmp.write("architecture.locus", kept);
    std::fs::remove_file(tmp.path.join("src/store.rs")).expect("remove store");
    declare(&tmp, "app.core", "responsibility: Persist totals.");
    edit(
        &tmp,
        "locus.toml",
        "
[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]
",
        "",
    );
    let found = findings(&tmp);
    assert_eq!(
        found,
        [finding(
            "policy_change",
            "skill_binding:app.store:store",
            &[]
        )]
    );

    tmp.write("notes/removed.txt", "The store is gone.\n");
    let feedback = recording(&[("skill_binding:app.store:store", "The store is removed.")])
        .replacen(
            "outcome = \"retain\"\n",
            "outcome = \"retain\"\nconclusion = \"Reviewed.\"\nevidence = [\"notes/removed.txt\"]\n",
            1,
        );
    tmp.write("notes/round.toml", &feedback);
    succeed(
        &tmp,
        &[
            "check",
            "--complete",
            "round",
            "--feedback",
            "notes/round.toml",
        ],
    );
}

/// Append to the project's settings.
fn configure(tmp: &TempWorkspace, addition: &str) {
    let config = std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config");
    tmp.write("locus.toml", &format!("{config}{addition}"));
}

#[test]
fn a_new_file_cannot_be_hidden_from_the_source_contract() {
    let excluded = ready();
    accept(&excluded, "round", EXTEND, &[]);
    excluded.write("src/hidden.rs", "fn decide() {}\n");
    configure(
        &excluded,
        "[contract.exclusions]\n\"src/hidden.rs\" = \"Not ours.\"\n",
    );
    assert_eq!(
        findings(&excluded),
        [finding("placement_scope", "src/hidden.rs", &[])]
    );

    let narrowed = ready();
    accept(&narrowed, "round", EXTEND, &[]);
    narrowed.write("src/deep/hidden.rs", "fn decide() {}\n");
    let config = std::fs::read_to_string(narrowed.path.join("locus.toml")).expect("read config");
    narrowed.write("locus.toml", &with(&config, "src/**", "src/*.rs"));
    assert_eq!(
        findings(&narrowed),
        [finding("placement_scope", "src/deep/hidden.rs", &[])]
    );
}

#[test]
fn a_declared_local_probe_exclusion_requires_the_present_file_and_matching_reason() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    let amendment = format!("{EXTEND}source_exclusions:\n  src/local.rs: Local scan probe.\n");
    accept(&tmp, "round", &amendment, &["--reason", "Keep the probe."]);
    configure(
        &tmp,
        "[contract.exclusions]\n\"src/local.rs\" = \"Different reason.\"\n",
    );
    let unrealized = finding("unrealized_placement", "src/local.rs", &[]);
    assert_eq!(findings(&tmp), [unrealized.clone()]);

    let probe = "//! @locus component: example.probe\nfn probe() {}\n";
    tmp.write("src/local.rs", probe);
    assert!(findings(&tmp).contains(&unrealized));
    reconfigure(&tmp, "Different reason.", "Local scan probe.");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(tmp.path.join("src/local.rs")).unwrap(),
        probe
    );
}

#[test]
fn a_declared_exclusion_does_not_waive_unverified_dependencies() {
    let tmp = placed_crate(OBSERVATION, "");
    let amendment = supported_by_view() + "source_exclusions:\n  src/local.rs: Local scan probe.\n";
    accept(&tmp, "round", &amendment, &["--reason", "Keep the probe."]);
    tmp.write("src/local.rs", USE_STORE);
    append(&tmp, "src/lib.rs", "mod local;\n");
    reconfigure(
        &tmp,
        "\n[observation]\n",
        "\n[contract.exclusions]\n\"src/local.rs\" = \"Local scan probe.\"\n\n[observation]\n",
    );
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!(code, Some(1), "{messages:?} {stderr}");
    assert!(
        messages.iter().any(|message| message
            .starts_with("src/local.rs is a module of the crate outside the source scope")),
        "{messages:?}"
    );
}

#[test]
fn a_file_excluded_at_both_ends_is_not_checked() {
    let tmp = project();
    configure(
        &tmp,
        "[contract.exclusions]\n\"src/generated/**\" = \"Generated.\"\n",
    );
    tmp.write("src/generated/old.rs", "// Generated.\n");
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    tmp.write("src/generated/old.rs", "// Regenerated.\n");
    tmp.write("src/generated/new.rs", "// Generated.\n");
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_file_that_loses_its_attribution_is_placement_scope() {
    let tmp = placed_with_extra("app.core");
    tmp.write("src/extra.rs", "// Attributed to nothing.\n");
    assert_eq!(
        findings(&tmp),
        [
            finding("contract_violation", "src/extra.rs", &[]),
            finding("placement_scope", "src/extra.rs", &[]),
        ]
    );
}

#[test]
fn findings_that_suggest_amending_give_the_command() {
    const COMMAND: &str =
        "amend the placement with locus work round --place <proposal.yaml> --reason \"...\"";
    let tmp = ready();
    accept(&tmp, "round", &introducing_rounding(), &[]);
    declare(&tmp, "app.core", "boundary: model");
    declare(&tmp, "app.store", "responsibility: Decide totals.");
    tmp.write("src/loose.rs", "// Nothing is attributed here.\n");
    let mut args = vec!["check", "--json"];
    args.extend(completion(&tmp));
    let report: serde_json::Value =
        serde_json::from_slice(&run(&tmp, &args).stdout).expect("parse report");
    let mut rules = BTreeSet::new();
    for finding in report["findings"].as_array().expect("findings") {
        let rule = finding["rule"].as_str().expect("rule");
        let message = finding["message"].as_str().expect("message");
        if rule == "contract_violation" {
            continue;
        }
        rules.insert(rule.to_string());
        // Only attributing the file resolves this one.
        if finding["subject"] == "src/loose.rs" {
            assert!(!message.contains("amend"), "{message}");
        } else {
            assert!(message.contains(COMMAND), "{rule}: {message}");
        }
    }
    assert_eq!(
        rules,
        names(&[
            "placement_scope",
            "split_responsibility",
            "unplanned_change",
            "unrealized_placement",
        ])
    );
}

#[test]
fn a_baseline_without_recorded_scan_settings_still_holds_files_to_its_contract() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    let mut baseline = record(&tmp, "round", "baseline.json");
    baseline
        .as_object_mut()
        .expect("baseline object")
        .remove("scan")
        .expect("recorded scan settings");
    tmp.write(".locus/work/round/baseline.json", &baseline.to_string());
    tmp.write("src/hidden.rs", "fn decide() {}\n");
    configure(
        &tmp,
        "[contract.exclusions]\n\"src/hidden.rs\" = \"Not ours.\"\n",
    );
    assert_eq!(
        findings(&tmp),
        [finding("placement_scope", "src/hidden.rs", &[])]
    );
}

#[test]
fn a_map_moved_into_the_source_scope_is_not_a_new_source() {
    for map in ["src/architecture.locus", "./src/architecture.locus"] {
        let tmp = ready();
        accept(&tmp, "round", EXTEND, &[]);
        std::fs::rename(
            tmp.path.join("architecture.locus"),
            tmp.path.join("src/architecture.locus"),
        )
        .expect("move map");
        // The sources at registration cover the new place; the current ones do not.
        tmp.write(
            "locus.toml",
            &format!("[contract]\nmap = \"{map}\"\nsources = [\"src/**/*.rs\"]\n"),
        );
        let found = reported(&tmp, &completion(&tmp));
        assert!(
            !rules(&found).contains(&"placement_scope"),
            "{map}: {found:?}"
        );
    }
}

/// A placed unit whose baseline holds `src/helper.rs` as attributed to nothing.
///
/// An accepted checkpoint holds no unattributed source, so the record is edited to reach this.
fn unattributed_at_registration() -> TempWorkspace {
    let tmp = project();
    tmp.write("src/helper.rs", HELPER);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    let mut baseline = record(&tmp, "round", "baseline.json");
    baseline["attribution"]["src/helper.rs"] = serde_json::json!([]);
    tmp.write(".locus/work/round/baseline.json", &baseline.to_string());
    tmp
}

const HELPER: &str = "//! @locus component: app.core\n";

/// The message of the only `placement_scope` finding about `file` at completion.
fn scope_message(tmp: &TempWorkspace, file: &str) -> String {
    let mut args = vec!["check", "--json"];
    args.extend(completion(tmp));
    let report: serde_json::Value =
        serde_json::from_slice(&run(tmp, &args).stdout).expect("parse report");
    let messages: Vec<_> = report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter(|finding| finding["rule"] == "placement_scope" && finding["subject"] == file)
        .map(|finding| finding["message"].as_str().expect("message").to_string())
        .collect();
    assert_eq!(messages.len(), 1, "{report}");
    messages[0].clone()
}

#[test]
fn a_file_unattributed_at_registration_is_to_be_restored() {
    for changed in [
        "//! @locus component: app.core\n// Rounds.\n",
        "//! @locus component: app.store\n",
        "// Still nothing.\n",
    ] {
        let tmp = unattributed_at_registration();
        tmp.write("src/helper.rs", changed);
        let message = scope_message(&tmp, "src/helper.rs");
        assert_eq!(
            message,
            "src/helper.rs changed and had no component attribution at registration, \
             which no placement covers; restore it",
            "{changed}"
        );
        tmp.write("src/helper.rs", HELPER);
        assert_eq!(findings(&tmp), [], "{changed}");
    }

    let deleted = unattributed_at_registration();
    std::fs::remove_file(deleted.path.join("src/helper.rs")).expect("remove source");
    assert!(scope_message(&deleted, "src/helper.rs").ends_with("; restore it"));
}

#[test]
fn a_hidden_file_is_to_be_brought_back_into_scope() {
    let message = |file: &str| {
        format!(
            "{file} is left out of the source scope it was registered under and is attributed to \
             no component; lift the exclusion or restore the earlier source patterns"
        )
    };
    let new = ready();
    accept(&new, "round", EXTEND, &[]);
    new.write("src/hidden.rs", "fn decide() {}\n");
    configure(
        &new,
        "[contract.exclusions]\n\"src/hidden.rs\" = \"Not ours.\"\n",
    );
    assert_eq!(
        scope_message(&new, "src/hidden.rs"),
        message("src/hidden.rs")
    );

    let existing = unattributed_at_registration();
    configure(
        &existing,
        "[contract.exclusions]\n\"src/helper.rs\" = \"Not ours.\"\n",
    );
    assert_eq!(
        scope_message(&existing, "src/helper.rs"),
        message("src/helper.rs")
    );
}

#[test]
fn a_new_unattributed_file_is_to_be_attributed() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    tmp.write("src/loose.rs", "// Nothing is attributed here.\n");
    assert_eq!(
        scope_message(&tmp, "src/loose.rs"),
        "src/loose.rs changed and is attributed to no component; attribute it in the source \
         contract to a placed one"
    );
    tmp.write("src/loose.rs", "//! @locus component: app.core\n");
    assert_eq!(findings(&tmp), []);
}

const OBSERVATION: &str = "\n[observation]\nrust_entry = \"src/lib.rs\"\n";
const USE_STORE: &str = "use crate::store::save;\npub fn render() { save(); }\n";
const NOT_COMPARED: &str = "Observed dependencies not compared: ";

fn append(tmp: &TempWorkspace, file: &str, code: &str) {
    let body = std::fs::read_to_string(tmp.path.join(file)).expect("read source");
    tmp.write(file, &format!("{body}{code}"));
}

/// The fixture as a Rust crate, with `view` added to `src/view.rs` from the start.
fn rust_crate(view: &str) -> TempWorkspace {
    let tmp = project();
    tmp.write(
        "src/lib.rs",
        "//! @locus component: app.core\nmod core;\nmod store;\nmod view;\n",
    );
    append(&tmp, "src/core.rs", "pub fn total() {}\n");
    append(&tmp, "src/store.rs", "pub fn save() {}\n");
    append(&tmp, "src/view.rs", view);
    tmp
}

/// An accepted crate with a placed unit, `app.view` supporting its owner.
fn placed_crate(settings: &str, view: &str) -> TempWorkspace {
    let tmp = rust_crate(view);
    configure(&tmp, settings);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_view(), &[]);
    tmp
}

/// Complete `round`, returning the exit code, the findings' messages and the error stream.
fn complete(tmp: &TempWorkspace) -> (Option<i32>, Vec<String>, String) {
    let mut args = vec!["check", "--json"];
    args.extend(completion(tmp));
    let output = run(tmp, &args);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{stderr}"));
    let messages = report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .map(|finding| finding["message"].as_str().expect("message").to_string())
        .collect();
    (output.status.code(), messages, stderr)
}

#[test]
fn registration_saves_the_observed_dependencies() {
    let tmp = placed_crate(OBSERVATION, USE_STORE);
    let observed = &record(&tmp, "round", "baseline.json")["observed"];
    assert_eq!(observed["entry"], "src/lib.rs");
    assert_eq!(
        observed["edges"],
        serde_json::json!([["app.view", "app.store"]])
    );
    let settings: serde_json::Value =
        serde_json::from_str(observed["settings"].as_str().expect("settings")).expect("JSON");
    assert_eq!(settings[0]["include"], serde_json::json!(["**"]));
    assert_eq!(settings[1], serde_json::json!({}));
}

#[test]
fn newly_observed_edge_is_unplanned_change() {
    let tmp = placed_crate(OBSERVATION, "");
    append(&tmp, "src/view.rs", USE_STORE);
    assert_eq!(
        findings(&tmp),
        [finding(
            "unplanned_change",
            "app.view",
            &["app.view", "app.store"]
        )]
    );
    let (_, messages, stderr) = complete(&tmp);
    assert!(
        messages[0].starts_with("app.view is now observed depending on app.store"),
        "{messages:?}"
    );
    assert!(!stderr.contains(NOT_COMPARED), "{stderr}");

    // Placed and declared, it is what was intended.
    let amended =
        supported_by_view() + "new_dependencies:\n  - from: app.view\n    to: app.store\n";
    accept(&tmp, "round", &amended, &["--reason", "View stores."]);
    let map = std::fs::read_to_string(tmp.path.join("architecture.locus")).expect("read map");
    let declared = "# @locus depends: app.core\n";
    tmp.write(
        "architecture.locus",
        &with(
            &map,
            declared,
            &format!("{declared}# @locus depends: app.store\n"),
        ),
    );
    let view = std::fs::read_to_string(tmp.path.join("src/view.rs")).expect("read view");
    let declared = "//! @locus depends: app.core\n";
    tmp.write(
        "src/view.rs",
        &with(
            &view,
            declared,
            &format!("{declared}//! @locus depends: app.store\n"),
        ),
    );
    assert_eq!(findings(&tmp), []);
}

#[test]
fn a_dependency_newly_declared_and_used_is_reported_once() {
    let tmp = placed_crate(OBSERVATION, "");
    declare(&tmp, "app.view", "depends: app.store");
    append(&tmp, "src/view.rs", USE_STORE);
    assert_eq!(
        findings(&tmp),
        [finding(
            "unplanned_change",
            "app.view",
            &["app.view", "app.store"]
        )]
    );
}

#[test]
fn a_dependency_observed_at_the_baseline_is_not_new() {
    let tmp = placed_crate(OBSERVATION, USE_STORE);
    touch(&tmp, "src/view.rs");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
    assert!(!stderr.contains(NOT_COMPARED), "{stderr}");
}

#[test]
fn a_declared_dependency_first_used_now_is_not_new() {
    let tmp = placed_crate(OBSERVATION, "");
    append(
        &tmp,
        "src/view.rs",
        "use crate::core::total;\npub fn render() { total(); }\n",
    );
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
    assert!(!stderr.contains(NOT_COMPARED), "{stderr}");
}

#[test]
fn observation_enabled_mid_unit_reports_no_new_edges() {
    let tmp = placed_crate("", "");
    configure(&tmp, OBSERVATION);
    append(&tmp, "src/view.rs", USE_STORE);
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "{NOT_COMPARED}none were observed when the work was registered"
        )),
        "{stderr}"
    );
}

const BOTH_VIEWS: &str = "Observed dependencies compared under both the registered and the \
                          current source scope and observation settings";
const UNPLACED_STORE: &str = "app.view is now observed depending on app.store, which the \
                              placement does not add; remove the use";
const REVEALED_STORE: &str = "app.view is observed depending on app.store, which was added or \
                              became visible with the change of source scope or observation \
                              settings; declare it and add it to new_dependencies, or remove \
                              the use";

/// Change one fragment of `locus.toml`.
fn reconfigure(tmp: &TempWorkspace, from: &str, to: &str) {
    let config = std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config");
    tmp.write("locus.toml", &with(&config, from, to));
}

/// Expect completion to be refused with exactly one finding that starts with `message`.
fn refused_with(tmp: &TempWorkspace, message: &str) -> String {
    let (code, messages, stderr) = complete(tmp);
    assert_eq!(code, Some(1), "{messages:?} {stderr}");
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].starts_with(message), "{messages:?}");
    stderr
}

const LISTED: &str =
    "sources = [\"src/core.rs\", \"src/lib.rs\", \"src/store.rs\", \"src/view.rs\"]";

#[test]
fn a_source_file_added_to_a_listed_contract_is_still_compared() {
    let tmp = rust_crate("");
    configure(&tmp, OBSERVATION);
    reconfigure(&tmp, "sources = [\"src/**\"]", LISTED);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_view(), &[]);

    tmp.write(
        "src/screen.rs",
        &format!("//! @locus component: app.view\n{USE_STORE}"),
    );
    append(&tmp, "src/lib.rs", "mod screen;\n");
    reconfigure(
        &tmp,
        "\"src/view.rs\"]",
        "\"src/view.rs\", \"src/screen.rs\"]",
    );
    let stderr = refused_with(&tmp, REVEALED_STORE);
    assert!(stderr.contains(BOTH_VIEWS), "{stderr}");
    assert!(!stderr.contains(NOT_COMPARED), "{stderr}");
}

#[test]
fn changing_the_rust_entry_keeps_the_registered_root() {
    let cases = [
        (OBSERVATION, ""),
        (
            "rust_entry = \"src/lib.rs\"",
            "rust_entry = \"src/view.rs\"",
        ),
    ];
    for (from, to) in cases {
        let tmp = placed_crate(OBSERVATION, "");
        reconfigure(&tmp, from, to);
        append(&tmp, "src/view.rs", USE_STORE);
        let stderr = refused_with(&tmp, UNPLACED_STORE);
        assert!(stderr.contains(BOTH_VIEWS), "{stderr}");
    }
}

#[test]
fn an_added_ambiguous_item_hides_no_dependency() {
    let tmp = placed_crate(OBSERVATION, "");
    configure(
        &tmp,
        "\n[observation.ambiguous_items]\n\"crate::store::save\" = \"Shared.\"\n",
    );
    append(&tmp, "src/view.rs", USE_STORE);
    let stderr = refused_with(&tmp, UNPLACED_STORE);
    assert!(stderr.contains(BOTH_VIEWS), "{stderr}");
}

#[test]
fn a_widened_scope_shows_an_undeclared_dependency_until_it_is_placed() {
    let cases = [
        (
            "sources = [\"src/**\"]",
            "sources = [\"src/core.rs\", \"src/lib.rs\", \"src/screen.rs\", \"src/store.rs\"]",
        ),
        (
            "sources = [\"src/**\"]\n",
            "sources = [\"src/**\"]\n[contract.exclusions]\n\"src/view.rs\" = \"Not yet.\"\n",
        ),
    ];
    for (wide, narrow) in cases {
        let tmp = rust_crate(USE_STORE);
        tmp.write(
            "src/screen.rs",
            "//! @locus component: app.view\n//! @locus depends: app.core\n",
        );
        configure(&tmp, OBSERVATION);
        reconfigure(&tmp, wide, narrow);
        onboard(&tmp);
        inspected_unit(&tmp);
        accept(&tmp, "round", &supported_by_view(), &[]);
        assert!(
            record(&tmp, "round", "baseline.json")["observed"]["edges"]
                .as_array()
                .expect("edges")
                .is_empty()
        );
        reconfigure(&tmp, narrow, wide);

        let stderr = refused_with(&tmp, REVEALED_STORE);
        assert!(stderr.contains(BOTH_VIEWS), "{stderr}");

        // Declared and placed, the dependency is accounted for.
        let amended =
            supported_by_view() + "new_dependencies:\n  - from: app.view\n    to: app.store\n";
        accept(&tmp, "round", &amended, &["--reason", "View stores."]);
        for (file, prefix) in [("architecture.locus", "#"), ("src/view.rs", "//!")] {
            let body = std::fs::read_to_string(tmp.path.join(file)).expect("read source");
            let declared = format!("{prefix} @locus depends: app.core\n");
            tmp.write(
                file,
                &with(
                    &body,
                    &declared,
                    &format!("{declared}{prefix} @locus depends: app.store\n"),
                ),
            );
        }
        assert_eq!(findings(&tmp), []);
    }
}

#[test]
fn a_missing_crate_root_is_unverified_until_restored() {
    let tmp = placed_crate(OBSERVATION, "");
    let lib = std::fs::read_to_string(tmp.path.join("src/lib.rs")).expect("read root");
    std::fs::remove_file(tmp.path.join("src/lib.rs")).expect("remove root");
    tmp.write("src/main.rs", &lib);
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        messages.contains(
            &"no crate root can be observed: src/lib.rs is missing from the source scope; \
              restore it, or set observation.rust_entry to where it moved"
                .to_string()
        ),
        "{messages:?}"
    );
    assert_eq!(
        findings(&tmp)
            .into_iter()
            .filter(|(rule, _, _)| rule == "unverified_dependencies")
            .count(),
        1
    );

    // Pointing the entry at the moved root observes it again.
    let moved = placed_crate(OBSERVATION, "");
    std::fs::remove_file(moved.path.join("src/lib.rs")).expect("remove root");
    moved.write("src/main.rs", &lib);
    reconfigure(&moved, "src/lib.rs", "src/main.rs");
    append(&moved, "src/view.rs", USE_STORE);
    refused_with(&moved, UNPLACED_STORE);

    // Restored, the unit completes.
    std::fs::remove_file(tmp.path.join("src/main.rs")).expect("remove moved root");
    tmp.write("src/lib.rs", &lib);
    touch(&tmp, "src/view.rs");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
}

#[test]
fn an_unchanged_observation_prints_no_note() {
    let tmp = placed_crate(OBSERVATION, USE_STORE);
    touch(&tmp, "src/view.rs");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
    assert!(!stderr.contains(BOTH_VIEWS), "{stderr}");
    assert!(!stderr.contains("Observed dependencies"), "{stderr}");
}

const REVIEWED_TOTAL: &str =
    "\n[observation.ambiguous_items]\n\"crate::core::total\" = \"Shared.\"\n";

/// A placed crate under `contract`, with `crate::core::total` reviewed as ambiguous.
fn placed_reviewed_crate(contract: &str) -> TempWorkspace {
    let tmp = rust_crate("");
    configure(&tmp, &format!("{OBSERVATION}{REVIEWED_TOTAL}"));
    reconfigure(&tmp, "sources = [\"src/**\"]", contract);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_view(), &[]);
    tmp
}

#[test]
fn a_reviewed_item_renamed_away_does_not_stop_completion() {
    let tmp = placed_reviewed_crate("sources = [\"src/**\"]");
    let core = std::fs::read_to_string(tmp.path.join("src/core.rs")).expect("read core");
    tmp.write(
        "src/core.rs",
        &with(&core, "pub fn total()", "pub fn round()"),
    );
    reconfigure(&tmp, REVIEWED_TOTAL, "");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
}

#[test]
fn a_reviewed_item_moved_out_of_the_registered_scope_does_not_stop_completion() {
    let tmp = placed_reviewed_crate(LISTED);
    let core = std::fs::read_to_string(tmp.path.join("src/core.rs")).expect("read core");
    std::fs::remove_file(tmp.path.join("src/core.rs")).expect("remove core");
    tmp.write("src/core/mod.rs", &core);
    reconfigure(&tmp, "\"src/core.rs\"", "\"src/core/mod.rs\"");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
}

const UNLISTED_SCREEN: &str = "src/screen.rs is a module of the crate outside the source scope, \
                               so its dependencies cannot be observed; include it in the contract \
                               sources, remove any matching exclusion, and attribute it, or remove the `mod`";

/// A placed crate under a listed contract to which an unlisted `screen` module was added.
fn unlisted_screen() -> TempWorkspace {
    let tmp = rust_crate("");
    configure(&tmp, OBSERVATION);
    reconfigure(&tmp, "sources = [\"src/**\"]", LISTED);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_view(), &[]);
    tmp.write(
        "src/screen.rs",
        &format!("//! @locus component: app.view\n{USE_STORE}"),
    );
    append(&tmp, "src/lib.rs", "mod screen;\n");
    tmp
}

#[test]
fn a_module_outside_the_scope_is_unverified_until_listed_or_removed() {
    let listed = unlisted_screen();
    refused_with(&listed, UNLISTED_SCREEN);
    // Listed, its dependency is compared, and one the placement allows completes.
    reconfigure(
        &listed,
        "\"src/view.rs\"]",
        "\"src/view.rs\", \"src/screen.rs\"]",
    );
    refused_with(&listed, REVEALED_STORE);
    listed.write(
        "src/screen.rs",
        "//! @locus component: app.view\nuse crate::core::total;\npub fn show() { total(); }\n",
    );
    let (code, messages, stderr) = complete(&listed);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");

    let removed = unlisted_screen();
    refused_with(&removed, UNLISTED_SCREEN);
    let lib = std::fs::read_to_string(removed.path.join("src/lib.rs")).expect("read root");
    removed.write("src/lib.rs", &with(&lib, "mod screen;\n", ""));
    let (code, messages, stderr) = complete(&removed);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
}

#[test]
fn an_excluded_module_is_unverified_until_the_exclusion_is_removed() {
    let tmp = unlisted_screen();
    let listed = "\"src/view.rs\", \"src/screen.rs\"]";
    let excluded =
        format!("{listed}\n[contract.exclusions]\n\"src/screen.rs\" = \"Temporarily excluded.\"");
    reconfigure(&tmp, "\"src/view.rs\"]", &excluded);
    refused_with(&tmp, UNLISTED_SCREEN);

    reconfigure(&tmp, &excluded, listed);
    refused_with(&tmp, REVEALED_STORE);
    tmp.write(
        "src/screen.rs",
        "//! @locus component: app.view\nuse crate::core::total;\npub fn show() { total(); }\n",
    );
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
}

#[test]
fn a_module_outside_the_scope_at_registration_still_completes() {
    let tmp = rust_crate("");
    tmp.write("src/extra.rs", "pub fn help() {}\n");
    append(&tmp, "src/lib.rs", "mod extra;\n");
    configure(&tmp, OBSERVATION);
    reconfigure(&tmp, "sources = [\"src/**\"]", LISTED);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_view(), &[]);
    assert_eq!(
        record(&tmp, "round", "baseline.json")["observed"]["skipped"],
        serde_json::json!(["src/extra.rs"])
    );
    touch(&tmp, "src/view.rs");
    let (code, messages, stderr) = complete(&tmp);
    assert_eq!((code, messages), (Some(0), Vec::new()), "{stderr}");
}

#[test]
fn an_unobservable_crate_stops_registration_and_completion() {
    let broken = rust_crate("");
    configure(&broken, OBSERVATION);
    append(&broken, "src/lib.rs", "fn ;\n");
    onboard(&broken);
    let output = run(
        &broken,
        &[
            "work",
            "round",
            "--intent",
            "Round totals",
            "--activity",
            "implementation",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot parse Rust module"));
    assert!(!broken.path.join(".locus/work/round").exists());

    let tmp = placed_crate(OBSERVATION, "");
    append(&tmp, "src/lib.rs", "fn ;\n");
    let mut args = vec!["check"];
    args.extend(completion(&tmp));
    let output = run(&tmp, &args);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot parse Rust module"));
    assert!(!tmp.path.join(".locus/work/round/completion.json").exists());
}

#[test]
fn only_a_reviewed_completion_observes() {
    // Without a placement, and after completion, there is nothing to compare.
    let tmp = rust_crate("");
    configure(&tmp, OBSERVATION);
    onboard(&tmp);
    inspected_unit(&tmp);
    let (code, _, stderr) = complete(&tmp);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(!stderr.contains(NOT_COMPARED), "{stderr}");
    append(&tmp, "src/lib.rs", "fn ;\n");
    let (_, _, stderr) = complete(&tmp);
    assert!(!stderr.contains("cannot parse"), "{stderr}");
}

#[test]
fn learning_decides_which_observed_edges_are_new() {
    let tmp = placed_crate(OBSERVATION, "");
    append(&tmp, "src/view.rs", USE_STORE);
    let compare = || {
        let workspace = load_workspace(&tmp.path, None).expect("load workspace");
        new_dependencies(&tmp.path, "round", &workspace).expect("compare observations")
    };
    let found = compare();
    assert_eq!(
        found.edges,
        [("app.view".to_string(), "app.store".to_string())].into()
    );
    assert!(found.revealed.is_empty(), "{found:?}");
    assert_eq!((found.note, found.unverified), (None, Vec::new()));

    // The registered root is still observed without a configured one.
    reconfigure(&tmp, OBSERVATION, "");
    let unconfigured = compare();
    assert_eq!(unconfigured.edges, found.edges);
    assert!(unconfigured.revealed.is_empty(), "{unconfigured:?}");
    assert_eq!(unconfigured.note, Some(BOTH_VIEWS));
}

const OVERSIZED_CORE: &str = "app.core has 5 responsibilities: does the new work belong with them?";

/// The fixture with `component` given `count` further responsibilities.
fn burden(tmp: &TempWorkspace, component: &str, count: usize) {
    for index in 1..=count {
        declare(tmp, component, &format!("responsibility: Also do {index}."));
    }
}

#[test]
fn notes_for_an_oversized_owner_do_not_change_exit_codes() {
    let tmp = project();
    burden(&tmp, "app.core", 4);
    burden(&tmp, "app.store", 4);
    burden(&tmp, "app.view", 3);
    onboard(&tmp);

    let registered = run(
        &tmp,
        &[
            "work",
            "round",
            "--intent",
            "Round totals",
            "--activity",
            "implementation",
        ],
    );
    let stderr = String::from_utf8_lossy(&registered.stderr);
    assert_eq!(registered.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains(OVERSIZED_CORE), "{stderr}");
    assert!(
        stderr.contains("app.store has 5 responsibilities"),
        "{stderr}"
    );
    assert!(!stderr.contains("app.view"), "{stderr}");

    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    let placed = place(&tmp, "round", EXTEND, &[]);
    let stderr = String::from_utf8_lossy(&placed.stderr);
    assert_eq!(placed.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains(OVERSIZED_CORE), "{stderr}");
    // Only the components taking part are asked about.
    assert!(!stderr.contains("app.store"), "{stderr}");
    let stdout = String::from_utf8_lossy(&placed.stdout);
    assert!(!stdout.contains("responsibilities:"), "{stdout}");
    expect_status(&tmp, "placed", Some(1));
}

/// A map in which `app.hub` depends on `dependencies` components and owns `app.total`.
fn hub(dependencies: usize, others: &str, observed: Option<&[&str]>) -> Vec<String> {
    let tmp = project();
    let mut map = "# @locus component: app.hub\n# @locus owns: app.total\n".to_string();
    for index in 1..=dependencies {
        map += &format!("# @locus depends: app.d{index}\n");
    }
    for index in 1..=dependencies {
        map += &format!("\n# @locus component: app.d{index}\n");
    }
    tmp.write("architecture.locus", &format!("{map}\n{others}"));
    let graph = load_workspace(&tmp.path, None).expect("load").graph;
    let observed = observed.map(|targets| {
        targets
            .iter()
            .map(|target| ("app.hub".to_string(), target.to_string()))
            .collect()
    });
    placement_notes(
        &graph,
        &["app.hub", "app.unknown"].into(),
        observed.as_ref(),
    )
}

#[test]
fn many_dependencies_are_questioned_with_their_evidence() {
    assert_eq!(hub(7, "", None), Vec::<String>::new());
    assert_eq!(
        hub(8, "", None),
        ["app.hub has 8 dependencies (all declared, unverified): \
          does it decide anything beyond coordinating them?"]
    );
}

#[test]
fn observed_dependencies_are_counted_among_the_declared_ones() {
    let note = |evidence: &str| {
        [format!(
            "app.hub has 8 dependencies ({evidence}): does it decide anything beyond \
             coordinating them?"
        )]
    };
    assert_eq!(
        hub(8, "", Some(&["app.d1", "app.other"])),
        note("all declared; 1 observed, 7 unverified")
    );
    assert_eq!(
        hub(8, "", Some(&[])),
        note("all declared; 0 observed, 8 unverified")
    );
    // An observed dependency that is not declared does not count toward the threshold.
    assert_eq!(hub(7, "", Some(&["app.other"])), Vec::<String>::new());
}

#[test]
fn a_concept_named_in_another_responsibility_is_questioned() {
    let named = "# @locus component: app.report
# @locus responsibility: Format app.total.

# @locus component: app.audit
# @locus responsibility: Check (app.total) daily.
";
    assert_eq!(
        hub(0, named, None),
        [
            "app.hub owns app.total, which responsibilities of app.audit, app.report name: \
          who decides it?"
        ]
    );
    let other_names = "# @locus component: app.report
# @locus responsibility: Format app.totals, app.total.net, x.app.total and app.total-net.
";
    assert_eq!(hub(0, other_names, None), Vec::<String>::new());
}

/// An accepted observed crate in which `app.view` declares eight dependencies and uses one.
fn observed_hub() -> TempWorkspace {
    let tmp = rust_crate(USE_STORE);
    let others: Vec<_> = (1..=6).map(|index| format!("app.d{index}")).collect();
    for (index, id) in others.iter().enumerate() {
        append(
            &tmp,
            "architecture.locus",
            &format!("\n# @locus component: {id}\n"),
        );
        tmp.write(
            &format!("src/d{}.rs", index + 1),
            &format!("//! @locus component: {id}\n"),
        );
    }
    for (file, prefix) in [("architecture.locus", "#"), ("src/view.rs", "//!")] {
        let body = std::fs::read_to_string(tmp.path.join(file)).expect("read source");
        let declared = format!("{prefix} @locus depends: app.core\n");
        let more: String = std::iter::once("app.store")
            .chain(others.iter().map(String::as_str))
            .map(|id| format!("{prefix} @locus depends: {id}\n"))
            .collect();
        tmp.write(file, &with(&body, &declared, &format!("{declared}{more}")));
    }
    configure(&tmp, OBSERVATION);
    onboard(&tmp);
    tmp
}

#[test]
fn dependency_notes_report_what_was_observed() {
    const NOTE: &str = "app.view has 8 dependencies (all declared; 1 observed, 7 unverified)";
    let tmp = observed_hub();
    let registered = run(
        &tmp,
        &[
            "work",
            "round",
            "--intent",
            "Round totals",
            "--activity",
            "implementation",
        ],
    );
    let stderr = String::from_utf8_lossy(&registered.stderr);
    assert_eq!(registered.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains(NOTE), "{stderr}");

    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    let placed = place(&tmp, "round", &supported_by_view(), &[]);
    let stderr = String::from_utf8_lossy(&placed.stderr);
    assert_eq!(placed.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains(NOTE), "{stderr}");
}

#[test]
fn placement_does_not_question_a_previous_owner() {
    let tmp = project();
    burden(&tmp, "app.core", 4);
    burden(&tmp, "app.view", 4);
    onboard(&tmp);
    inspected_unit(&tmp);
    succeed(&tmp, &["context", "app.view", "--work", "round"]);
    let moved = with(
        MOVE,
        "intent: Move the total decision",
        "intent: Round totals",
    );
    let placed = place(&tmp, "round", &moved, &[]);
    let stderr = String::from_utf8_lossy(&placed.stderr);
    assert_eq!(placed.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("app.view has 5 responsibilities"),
        "{stderr}"
    );
    assert!(!stderr.contains("app.core"), "{stderr}");
}

const REGISTER: [&str; 6] = [
    "work",
    "round",
    "--intent",
    "Round totals",
    "--activity",
    "implementation",
];
const DISABLED: &str = "\n[learning]\nenabled = false\nreason = \"Paused.\"\n";
/// A retained outcome that records turning learning off during the unit.
const PAUSED: &str = "outcome = \"retain\"

[[policy_changes]]
change = \"learning:disabled\"
reason = \"Learning is paused for this project.\"";

fn config_of(tmp: &TempWorkspace) -> String {
    std::fs::read_to_string(tmp.path.join("locus.toml")).expect("read config")
}

/// Every finding of `locus check --json` with `args`, as its rule and message.
fn reported(tmp: &TempWorkspace, args: &[&str]) -> Vec<(String, String)> {
    let mut all = vec!["check", "--json"];
    all.extend_from_slice(args);
    let output = run(tmp, &all);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let text = |value: &serde_json::Value| value.as_str().expect("string").to_string();
    report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .map(|finding| (text(&finding["rule"]), text(&finding["message"])))
        .collect()
}

fn rules(findings: &[(String, String)]) -> Vec<&str> {
    findings.iter().map(|(rule, _)| rule.as_str()).collect()
}

/// Registration must fail for want of a contract and leave no record.
fn refused_registration(tmp: &TempWorkspace) {
    let output = run(tmp, &REGISTER);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(
        stderr.contains("Gated work needs a source contract"),
        "{stderr}"
    );
    assert!(!tmp.path.join(".locus/work/round").exists());
}

#[test]
fn gated_work_cannot_be_registered_without_a_source_contract() {
    for settings in ["", "[learning]\nenabled = true\n", DISABLED] {
        let tmp = onboarded();
        let contract = config_of(&tmp);
        tmp.write("locus.toml", settings);
        refused_registration(&tmp);
        // A project that opted out is still told so, and may skip the work commands.
        assert_eq!(
            String::from_utf8_lossy(&run(&tmp, &REGISTER).stderr)
                .contains("learning is also disabled"),
            settings == DISABLED
        );
        if settings == DISABLED {
            tmp.write("locus.toml", &format!("{contract}{DISABLED}"));
            let output = run(&tmp, &REGISTER);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains("Learning is disabled"), "{stderr}");
        }

        tmp.write("locus.toml", &contract);
        inspected_unit(&tmp);
        accept(&tmp, "round", EXTEND, &[]);
        close(&tmp, "outcome = \"retain\"");
    }
}

#[test]
fn a_new_project_adds_the_contract_during_onboarding() {
    let tmp = project();
    let contract = config_of(&tmp);
    tmp.write("locus.toml", "");
    refused_registration(&tmp);

    succeed(
        &tmp,
        &["work", "onboard", "--onboarding", "--intent", "Start"],
    );
    tmp.write("locus.toml", &contract);
    succeed(&tmp, &["context", "app.core", "--work", "onboard"]);
    tmp.write("notes/onboard.txt", "Reviewed the starting map.\n");
    tmp.write(
        "notes/onboard.toml",
        "outcome = \"retain\"
conclusion = \"The starting map matches the source.\"
evidence = [\"notes/onboard.txt\"]
",
    );
    succeed(
        &tmp,
        &[
            "check",
            "--complete",
            "onboard",
            "--feedback",
            "notes/onboard.toml",
        ],
    );
    inspected_unit(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    close(&tmp, "outcome = \"retain\"");
}

#[test]
fn placement_is_refused_without_a_source_contract() {
    for tmp in [ready(), with_store_skill()] {
        if !tmp.path.join(".locus/work/round").exists() {
            inspected_unit(&tmp);
        }
        let contract = config_of(&tmp);
        let without = contract
            .split_once("\n[skills]")
            .map_or(String::new(), |(_, skills)| format!("[skills]{skills}"));
        tmp.write("locus.toml", &without);
        let unit = record(&tmp, "round", "unit.json");
        for extra in [&[][..], &["--reconcile", "--reason", "Late."]] {
            let stdout = refused(&tmp, "round", EXTEND, extra, "contract_required");
            assert!(stdout.contains("restore [contract]"), "{stdout}");
        }
        assert!(!tmp.path.join(".locus/work/round/placement").exists());
        assert_eq!(record(&tmp, "round", "unit.json"), unit);

        tmp.write("locus.toml", &contract);
        accept(&tmp, "round", EXTEND, &[]);
        close(&tmp, "outcome = \"retain\"");
    }
}

#[test]
fn a_removed_contract_is_one_finding_until_it_is_restored() {
    for placed in [false, true] {
        for settings in ["", DISABLED] {
            let tmp = ready();
            if placed {
                accept(&tmp, "round", EXTEND, &[]);
                edit_source(&tmp);
                tmp.write("src/loose.rs", "// Nothing is attributed here.\n");
            }
            let contract = config_of(&tmp);
            tmp.write("locus.toml", settings);

            let complete = completion(&tmp);
            for args in [&[][..], &complete[..]] {
                let found = reported(&tmp, args);
                let removed: Vec<_> = found
                    .iter()
                    .filter(|(rule, _)| rule == "contract_required")
                    .collect();
                assert_eq!(removed.len(), 1, "{found:?}");
                assert!(
                    removed[0].1.contains("restore [contract] in locus.toml"),
                    "{found:?}"
                );
                for rule in ["placement_scope", "unplaced_work", "unplanned_change"] {
                    assert!(!rules(&found).contains(&rule), "{rule}: {found:?}");
                }
            }
            assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

            tmp.write("locus.toml", &contract);
            if placed {
                std::fs::remove_file(tmp.path.join("src/loose.rs")).expect("remove");
            }
            close(&tmp, "outcome = \"retain\"");
            succeed(&tmp, &["check"]);
        }
    }
}

#[test]
fn disabled_learning_does_not_stop_the_review() {
    let tmp = ready();
    accept(&tmp, "round", EXTEND, &[]);
    configure(&tmp, DISABLED);
    touch(&tmp, "src/store.rs");
    assert_eq!(
        findings(&tmp),
        [
            finding("placement_scope", "src/store.rs", &["app.store"]),
            finding("policy_change", "learning:disabled", &[]),
        ]
    );
    // The recovery the finding names stays available.
    accept(
        &tmp,
        "round",
        &supported_by_store(),
        &["--reason", "The store takes part."],
    );
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    close(&tmp, PAUSED);
}

#[test]
fn disabled_learning_leaves_the_gate_and_its_recoveries_in_place() {
    let tmp = onboarded();
    register(&tmp, "round");
    configure(&tmp, DISABLED);
    edit_source(&tmp);
    let found = reported(&tmp, &[]);
    for rule in ["unplaced_work", "missing_skill_context"] {
        assert!(rules(&found).contains(&rule), "{rule}: {found:?}");
    }
    succeed(&tmp, &["context", "app.core", "--work", "round"]);
    accept(
        &tmp,
        "round",
        EXTEND,
        &["--reconcile", "--reason", "Edited first."],
    );
    close(&tmp, PAUSED);
}

#[test]
fn disabled_learning_cannot_shed_a_required_skill() {
    for (first, late) in [
        (Some(EXTEND), &["--reason", "The store takes part."][..]),
        (None, &["--reconcile", "--reason", "Planned late."][..]),
    ] {
        let tmp = with_store_skill();
        inspected_unit(&tmp);
        if let Some(yaml) = first {
            accept(&tmp, "round", yaml, &[]);
        }
        let enabled = config_of(&tmp);
        configure(&tmp, DISABLED);
        accept(&tmp, "round", &supported_by_store(), late);
        assert_eq!(
            record(&tmp, "round", "unit.json")["required"],
            serde_json::json!(["store"])
        );

        tmp.write("locus.toml", &enabled);
        let found = reported(&tmp, &completion(&tmp));
        assert_eq!(rules(&found), ["missing_skill_context"], "{found:?}");
        succeed(&tmp, &["context", "app.store", "--work", "round"]);
        close(&tmp, "outcome = \"retain\"");
    }
}

#[test]
fn required_skill_context_can_be_requested_while_learning_is_off() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_store(), &[]);
    configure(&tmp, DISABLED);
    let found = reported(&tmp, &completion(&tmp));
    assert_eq!(
        rules(&found),
        ["policy_change", "missing_skill_context"],
        "{found:?}"
    );
    assert_eq!(
        found[1].1,
        "Request implementation context with locus context app.store --work round"
    );
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    assert_eq!(
        saved_names(&tmp, "round", "context.json"),
        Some(names(&["store"]))
    );
    close(&tmp, PAUSED);
}

#[test]
fn disabled_learning_judges_skill_outcomes_against_the_skills() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    accept(&tmp, "round", &supported_by_store(), &[]);
    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    configure(&tmp, DISABLED);

    // The skill is still there, so it was not retired.
    tmp.write(
        "notes/round.toml",
        "outcome = \"invalidate\"
skill = \"store\"
contradicts_skill = true
conclusion = \"Reviewed.\"
evidence = [\"notes/onboard.txt\"]
",
    );
    let found = reported(
        &tmp,
        &["--complete", "round", "--feedback", "notes/round.toml"],
    );
    assert_eq!(
        rules(&found),
        ["policy_change", "contradicted_skill"],
        "{found:?}"
    );
    assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

    tmp.write("skills/store/SKILL.md", "Keep the rounded total.\n");
    close(
        &tmp,
        &PAUSED.replace("\"retain\"", "\"refine\"\nskill = \"store\""),
    );
}

#[test]
fn diff_requires_completion_of_a_unit_that_stays_checked() {
    let tmp = ready();
    let map = succeed(&tmp, &["map", "--json"]);
    tmp.write("baseline.json", &map);
    accept(&tmp, "round", EXTEND, &[]);
    let enabled = config_of(&tmp);
    configure(&tmp, DISABLED);

    let diff = ["diff", "proposal.yaml", "--baseline", "baseline.json"];
    let named = [&diff[..], &["--work", "round"]].concat();
    for (args, code) in [
        (&diff[..], "missing_feedback"),
        (&named, "unresolved_feedback"),
    ] {
        let output = run(&tmp, args);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{stdout}");
        assert!(stdout.contains(code), "{stdout}");
    }

    tmp.write("locus.toml", &enabled);
    close(&tmp, "outcome = \"retain\"");
    succeed(&tmp, &named);
    // With nothing left to check, an opted-out project compares without a completion.
    configure(&tmp, DISABLED);
    succeed(&tmp, &diff);
}

const POLICY_RULES: &str = "
[[rules]]
kind = \"forbid_dependency\"
from_boundary = \"core\"
to_boundary = \"ui\"

[[rules]]
kind = \"allow_only_dependencies\"
from_boundary = \"ui\"
allowed_boundaries = [\"core\", \"data\"]
";
const POLICY_CONSTRAINT: &str = "
[[constraints]]
component = \"app.core\"
description = \"Totals are exact.\"
";
const STORE_BINDING: &str = "
[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\", \"review\"]
";
/// The skills, with a second binding so that the project keeps a required one.
const POLICY_SKILLS: &str = "
[skills]
roots = [\"skills/store\"]

[[skills.bindings]]
component = \"app.view\"
skill = \"store\"
required = true
applies_to = [\"review\"]
";
const POLICY_LEARNING: &str = "
[learning]
track = [\"./schema\"]
";
const MAP_CONSTRAINT: &str = "constraint: Round half to even.";

/// A placed unit in a project with every kind of policy that completion compares.
fn under_policy() -> TempWorkspace {
    let tmp = project();
    tmp.write(
        "locus.toml",
        &format!(
            "{}{POLICY_RULES}{POLICY_CONSTRAINT}{POLICY_SKILLS}{STORE_BINDING}{POLICY_LEARNING}",
            config_of(&tmp)
        ),
    );
    tmp.write("skills/store/SKILL.md", "Keep the stored total.\n");
    tmp.write("schema/totals.sql", "-- totals\n");
    for (component, boundary) in [
        ("app.core", "core"),
        ("app.view", "ui"),
        ("app.store", "data"),
    ] {
        declare(&tmp, component, &format!("boundary: {boundary}"));
    }
    declare(&tmp, "app.core", MAP_CONSTRAINT);
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    tmp
}

/// The files a policy change edits, with their contents.
fn policy_files(tmp: &TempWorkspace) -> Vec<(&'static str, Option<String>)> {
    [
        "locus.toml",
        "architecture.locus",
        "src/core.rs",
        "skills/store/SKILL.md",
    ]
    .into_iter()
    .map(|file| (file, std::fs::read_to_string(tmp.path.join(file)).ok()))
    .collect()
}

fn restore(tmp: &TempWorkspace, files: &[(&str, Option<String>)]) {
    for (file, body) in files {
        if let Some(body) = body {
            tmp.write(file, body);
        }
    }
}

fn edit(tmp: &TempWorkspace, file: &str, from: &str, to: &str) {
    let body = std::fs::read_to_string(tmp.path.join(file)).expect("read file");
    tmp.write(file, &with(&body, from, to));
}

/// Apply one weakening and return the start of the identifier it is reported under.
fn weaken(tmp: &TempWorkspace, weakening: usize) -> &'static str {
    let settings = |from: &str, to: &str| edit(tmp, "locus.toml", from, to);
    match weakening {
        0 => {
            settings(
                "kind = \"forbid_dependency\"\nfrom_boundary = \"core\"\nto_boundary = \"ui\"",
                "kind = \"forbid_dependency\"\nfrom_boundary = \"core\"\nto_boundary = \"data\"",
            );
            "rule:forbid_dependency:core->ui"
        }
        1 => {
            settings("[\"core\", \"data\"]", "[\"core\", \"data\", \"ui\"]");
            "rule:allow_only_dependencies:ui"
        }
        2 => {
            settings("Totals are exact.", "Totals are close enough.");
            "constraint:component=app.core:"
        }
        3 => {
            edit(
                tmp,
                "architecture.locus",
                &format!("# @locus {MAP_CONSTRAINT}\n"),
                "",
            );
            edit(
                tmp,
                "src/core.rs",
                &format!("//! @locus {MAP_CONSTRAINT}\n"),
                "",
            );
            "constraint:component=app.core:"
        }
        4 => {
            settings(
                STORE_BINDING,
                &STORE_BINDING.replace("required = true", "required = false"),
            );
            "skill_binding:app.store:store"
        }
        5 => {
            settings("[\"implementation\", \"review\"]", "[\"implementation\"]");
            "skill_binding:app.store:store"
        }
        6 => {
            settings(STORE_BINDING, "");
            "skill_binding:app.store:store"
        }
        7 => {
            settings("track = [\"./schema\"]\n", "");
            "track:schema"
        }
        _ => {
            settings(
                "[learning]\n",
                "[learning]\nenabled = false\nreason = \"Paused.\"\n",
            );
            "learning:disabled"
        }
    }
}

/// The findings of completing `round` with `args`, as rule, subject and message.
fn completion_findings(tmp: &TempWorkspace, feedback: &str) -> Vec<(String, String, String)> {
    let output = run(
        tmp,
        &[
            "check",
            "--json",
            "--complete",
            "round",
            "--feedback",
            feedback,
        ],
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let text = |value: &serde_json::Value| value.as_str().expect("string").to_string();
    report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .map(|finding| {
            (
                text(&finding["rule"]),
                text(&finding["subject"]),
                text(&finding["message"]),
            )
        })
        .collect()
}

/// Feedback that records the given policy changes.
fn recording(changes: &[(&str, &str)]) -> String {
    let mut feedback = "outcome = \"retain\"\n".to_string();
    for (change, reason) in changes {
        feedback.push_str(&format!(
            "\n[[policy_changes]]\nchange = \"{change}\"\nreason = \"{reason}\"\n"
        ));
    }
    feedback
}

#[test]
fn each_weakened_policy_is_reported_until_restored_or_recorded() {
    for weakening in 0..9 {
        for record_it in [false, true] {
            let tmp = under_policy();
            let files = policy_files(&tmp);
            let expected = weaken(&tmp, weakening);
            completion(&tmp);
            let found = completion_findings(&tmp, "notes/round.toml");
            assert_eq!(found.len(), 1, "{weakening}: {found:?}");
            let (rule, change, message) = &found[0];
            assert_eq!(rule, "policy_change", "{weakening}: {found:?}");
            assert!(change.starts_with(expected), "{weakening}: {found:?}");
            for advice in [
                change.as_str(),
                "restore it",
                "[[policy_changes]]",
                "a placement proposal cannot express",
            ] {
                assert!(message.contains(advice), "{advice}: {message}");
            }
            assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

            if record_it {
                let out = close(&tmp, &recording(&[(change, "Loosened on purpose.")]));
                assert!(
                    out.contains(&format!("Policy change: {change} (Loosened on purpose.)")),
                    "{out}"
                );
                assert_eq!(
                    record(&tmp, "round", "completion.json")["feedback"]["policy_changes"],
                    serde_json::json!([{"change": change, "reason": "Loosened on purpose."}])
                );
            } else {
                restore(&tmp, &files);
                let out = close(&tmp, "outcome = \"retain\"");
                assert!(!out.contains("Policy change"), "{out}");
            }
        }
    }
}

#[test]
fn a_recorded_policy_change_needs_a_match_and_a_reason() {
    let tmp = under_policy();
    weaken(&tmp, 8);
    tmp.write(
        "notes/round.toml",
        &format!(
            "conclusion = \"Reviewed.\"\nevidence = [\"notes/onboard.txt\"]\n{}",
            recording(&[("learning:disabled", " "), ("track:elsewhere", "Moved.")])
        ),
    );
    let found = completion_findings(&tmp, "notes/round.toml");
    let rules: Vec<_> = found.iter().map(|(rule, ..)| rule.as_str()).collect();
    assert_eq!(
        rules,
        [
            "unresolved_feedback",
            "unresolved_feedback",
            "policy_change"
        ],
        "{found:?}"
    );
    assert!(found[0].2.contains("learning:disabled"), "{found:?}");
    assert!(found[1].2.contains("track:elsewhere"), "{found:?}");
    assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

    // Stderr carries the lines when the report is JSON.
    tmp.write(
        "notes/round.toml",
        &format!(
            "conclusion = \"Reviewed.\"\nevidence = [\"notes/onboard.txt\"]\n{}",
            recording(&[("learning:disabled", "Paused for a release.")])
        ),
    );
    let output = run(
        &tmp,
        &[
            "check",
            "--json",
            "--complete",
            "round",
            "--feedback",
            "notes/round.toml",
        ],
    );
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("Policy change: learning:disabled (Paused for a release.)")
    );
}

#[test]
fn strengthened_policy_and_edited_guidance_report_nothing() {
    let tmp = under_policy();
    let settings = |from: &str, to: &str| edit(&tmp, "locus.toml", from, to);
    settings("[\"core\", \"data\"]", "[\"core\"]");
    settings("track = [\"./schema\"]", "track = [\"./schema\", \"docs\"]");
    configure(
        &tmp,
        "
[[rules]]
kind = \"forbid_dependency\"
from_boundary = \"data\"
to_boundary = \"ui\"

[[constraints]]
boundary = \"data\"
description = \"Stored totals are rounded.\"

[[skills.bindings]]
component = \"app.view\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]
",
    );
    tmp.write(
        "skills/store/SKILL.md",
        "Keep the stored and rounded total.\n",
    );
    declare(&tmp, "app.core", "description: Decides every total.");
    let out = close(&tmp, "outcome = \"retain\"");
    assert!(!out.contains("Policy change"), "{out}");
}

#[test]
fn an_amendment_after_removing_a_required_binding_keeps_the_skill() {
    for placed_first in [true, false] {
        let tmp = with_store_skill();
        inspected_unit(&tmp);
        let contract = config_of(&tmp)
            .split_once("\n[skills]")
            .expect("skills section")
            .0
            .to_string();
        if placed_first {
            accept(&tmp, "round", &supported_by_store(), &[]);
        }
        tmp.write("locus.toml", &contract);
        std::fs::remove_dir_all(tmp.path.join("skills/store")).expect("remove skill");
        let extra: &[&str] = if placed_first {
            &["--reason", "The store still takes part."]
        } else {
            &[]
        };
        accept(&tmp, "round", &supported_by_store(), extra);
        assert_eq!(
            record(&tmp, "round", "unit.json")["required"],
            serde_json::json!(["store"])
        );

        completion(&tmp);
        let found = completion_findings(&tmp, "notes/round.toml");
        let rules: Vec<_> = found.iter().map(|(rule, ..)| rule.as_str()).collect();
        assert_eq!(
            rules,
            ["policy_change", "missing_skill_context"],
            "{found:?}"
        );
        assert_eq!(found[0].1, "skill_binding:app.store:store");
        close(
            &tmp,
            &recording(&[(
                "skill_binding:app.store:store",
                "The store skill is retired.",
            )]),
        );
        succeed(&tmp, &["check"]);
    }
}

#[test]
fn a_retired_skill_recorded_in_feedback_does_not_strand_the_unit() {
    let tmp = with_store_skill();
    inspected_unit(&tmp);
    let map = succeed(&tmp, &["map", "--json"]);
    tmp.write("baseline.json", &map);
    accept(&tmp, "round", &supported_by_store(), &[]);
    let contract = config_of(&tmp)
        .split_once("\n[skills]")
        .expect("skills section")
        .0
        .to_string();
    tmp.write("locus.toml", &contract);
    std::fs::remove_dir_all(tmp.path.join("skills/store")).expect("remove skill");

    let feedback = recording(&[("skill_binding:app.store:store", "Retired; it misled.")])
        .replace("\"retain\"", "\"invalidate\"\nskill = \"store\"");
    close(&tmp, &feedback);
    succeed(&tmp, &["check"]);
    succeed(
        &tmp,
        &[
            "diff",
            "proposal.yaml",
            "--baseline",
            "baseline.json",
            "--work",
            "round",
        ],
    );
    // The next unit starts from the retired state.
    succeed(
        &tmp,
        &[
            "work",
            "next",
            "--intent",
            "Round totals",
            "--component",
            "app.store",
            "--activity",
            "implementation",
        ],
    );
}

#[test]
fn an_unrelated_binding_recorded_as_weakened_releases_nothing() {
    let tmp = project();
    tmp.write(
        "locus.toml",
        "[contract]
map = \"architecture.locus\"
sources = [\"src/**\"]

[skills]
roots = [\"skills/store\"]
",
    );
    let other = "
[[skills.bindings]]
component = \"app.view\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]
";
    configure(
        &tmp,
        &format!(
            "
[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]
{other}"
        ),
    );
    tmp.write("skills/store/SKILL.md", "Keep the stored total.\n");
    onboard(&tmp);
    register(&tmp, "round");
    // Exactly the owner, so that no neighbour returns the skill.
    succeed(&tmp, &["context", "app.core", "--exact", "--work", "round"]);
    assert_eq!(saved_names(&tmp, "round", "context.json"), Some(names(&[])));
    accept(&tmp, "round", &supported_by_store(), &[]);
    accept(
        &tmp,
        "round",
        EXTEND,
        &["--reason", "The store is unaffected."],
    );
    edit(&tmp, "locus.toml", other, "");

    let feedback = recording(&[("skill_binding:app.view:store", "View no longer needs it.")]);
    tmp.write(
        "notes/round.toml",
        &format!("conclusion = \"Reviewed.\"\nevidence = [\"notes/onboard.txt\"]\n{feedback}"),
    );
    let found = completion_findings(&tmp, "notes/round.toml");
    let rules: Vec<_> = found.iter().map(|(rule, ..)| rule.as_str()).collect();
    assert_eq!(rules, ["missing_skill_context"], "{found:?}");
    assert!(
        found[0].2.contains("locus context app.store --work round"),
        "{found:?}"
    );
    assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

    succeed(&tmp, &["context", "app.store", "--work", "round"]);
    close(&tmp, &feedback);
}

/// Feedback for `id` that records a change no comparison can confirm.
fn fabricated(tmp: &TempWorkspace, id: &str, recorded: bool) {
    let changes: &[(&str, &str)] = if recorded {
        &[("learning:disabled", "Paused.")]
    } else {
        &[]
    };
    tmp.write(
        &format!("notes/{id}.toml"),
        &format!(
            "conclusion = \"Reviewed.\"\nevidence = [\"notes/onboard.txt\"]\n{}",
            recording(changes)
        ),
    );
}

#[test]
fn recorded_changes_are_refused_where_no_policy_is_compared() {
    // Onboarding takes no placement and saves no policy.
    let tmp = project();
    succeed(
        &tmp,
        &[
            "work",
            "onboard",
            "--onboarding",
            "--intent",
            "Accept the start",
        ],
    );
    succeed(&tmp, &["context", "app.core", "--work", "onboard"]);
    tmp.write("notes/onboard.txt", "Reviewed the starting map.\n");
    fabricated(&tmp, "onboard", true);
    let args = [
        "check",
        "--complete",
        "onboard",
        "--feedback",
        "notes/onboard.toml",
    ];
    let output = run(&tmp, &args);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("unresolved_feedback"), "{stdout}");
    assert!(stdout.contains("remove it"), "{stdout}");
    assert!(!stdout.contains("Policy change:"), "{stdout}");
    assert!(
        !tmp.path
            .join(".locus/work/onboard/completion.json")
            .exists()
    );
    fabricated(&tmp, "onboard", false);
    succeed(&tmp, &args);

    // A baseline saved before policy was recorded compares none.
    let tmp = ready();
    let mut baseline = record(&tmp, "round", "baseline.json");
    baseline
        .as_object_mut()
        .expect("baseline object")
        .remove("policy");
    tmp.write(".locus/work/round/baseline.json", &baseline.to_string());
    fabricated(&tmp, "round", true);
    let found = completion_findings(&tmp, "notes/round.toml");
    let rules: Vec<_> = found.iter().map(|(rule, ..)| rule.as_str()).collect();
    assert_eq!(rules, ["unresolved_feedback"], "{found:?}");
    assert!(found[0].2.contains("remove it"), "{found:?}");
    fabricated(&tmp, "round", false);
    succeed(
        &tmp,
        &[
            "check",
            "--complete",
            "round",
            "--feedback",
            "notes/round.toml",
        ],
    );
}

#[test]
fn the_suggested_entry_can_be_pasted_for_any_identifier() {
    let tmp = project();
    configure(&tmp, "\n[learning]\ntrack = ['doc\\\"x']\n");
    onboard(&tmp);
    inspected_unit(&tmp);
    accept(&tmp, "round", EXTEND, &[]);
    edit(&tmp, "locus.toml", "track = ['doc\\\"x']\n", "");
    completion(&tmp);
    let found = completion_findings(&tmp, "notes/round.toml");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "track:doc\\\"x");
    let message = &found[0].2;
    let suggested = message
        .split_once("change = ")
        .and_then(|(_, rest)| rest.split_once(" and a reason"))
        .expect("suggested entry")
        .0;
    close(
        &tmp,
        &format!(
            "outcome = \"retain\"\n\n[[policy_changes]]\nchange = {suggested}\nreason = \"Not needed.\"\n"
        ),
    );
}

#[test]
fn a_binding_that_still_applies_to_the_activity_releases_nothing() {
    let both = "
[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\", \"review\"]
";
    let split = "
[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"implementation\"]

[[skills.bindings]]
component = \"app.store\"
skill = \"store\"
required = true
applies_to = [\"review\"]
";
    let narrowed = both.replace("\"implementation\", \"review\"", "\"implementation\"");
    // The duplicate entry that only adds the review activity is deleted.
    let first = format!("{}\n", split.split_once("\n\n[[").expect("two bindings").0);
    for (registered, weakened) in [(both, narrowed.as_str()), (split, first.as_str())] {
        let tmp = project();
        configure(
            &tmp,
            &format!("\n[skills]\nroots = [\"skills/store\"]\n{registered}"),
        );
        tmp.write("skills/store/SKILL.md", "Keep the stored total.\n");
        onboard(&tmp);
        inspected_unit(&tmp);
        accept(&tmp, "round", &supported_by_store(), &[]);
        accept(
            &tmp,
            "round",
            EXTEND,
            &["--reason", "The store is unaffected."],
        );
        edit(&tmp, "locus.toml", registered, weakened);

        let feedback = recording(&[("skill_binding:app.store:store", "Review needs no skill.")]);
        tmp.write(
            "notes/round.toml",
            &format!("conclusion = \"Reviewed.\"\nevidence = [\"notes/onboard.txt\"]\n{feedback}"),
        );
        let found = completion_findings(&tmp, "notes/round.toml");
        let rules: Vec<_> = found.iter().map(|(rule, ..)| rule.as_str()).collect();
        assert_eq!(rules, ["missing_skill_context"], "{weakened}: {found:?}");
        assert!(
            found[0].2.contains("locus context app.store --work round"),
            "{found:?}"
        );
        assert!(!tmp.path.join(".locus/work/round/completion.json").exists());

        succeed(&tmp, &["context", "app.store", "--work", "round"]);
        close(&tmp, &feedback);
    }
}
