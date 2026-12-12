//! @locus component: locus.integration_tests
//! @locus boundary: verification
//! @locus responsibility: Exercise architectural checks, graph navigation, and structural observation on disposable projects and bundled examples.
//! @locus depends: locus.analysis
//! @locus depends: locus.cli
//! @locus depends: locus.config
//! @locus depends: locus.export
//! @locus depends: locus.facts
//! @locus depends: locus.graph
//! @locus depends: locus.observe
//! @locus depends: locus.query
//! @locus depends: locus.workspace
//! @locus depends: locus.workspace_bundle

mod support;

use locus::analysis::{FindingRule, Severity};
use locus::config::{PolicyRule, ProjectConfig};
use locus::export::{
    render_check_json, render_check_text, render_context_text, render_map_d2, render_map_json,
    render_map_text,
};
use locus::facts::{FactKind, OriginType};
use locus::graph::RelationshipKind;
use locus::load_workspace;
use locus::observe::{DependencyStatus, effective_rust_graph, observe_rust};
use locus::query::retrieve_context;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::TempWorkspace;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn epistemic_integrity_keeps_endorsement_separate_from_the_exact_ratchet() {
    let tmp = TempWorkspace::new("epistemic_integrity");
    tmp.write(
        "src/media.rs",
        "//! @locus component: api.media\n//! @locus boundary: api\n//! @locus depends: storage.sqlite\n",
    );
    for (file, id, boundary) in [
        ("src/admin.rs", "api.admin", "api"),
        ("src/sqlite.rs", "storage.sqlite", "persistence"),
        ("src/other.rs", "storage.other", "persistence"),
    ] {
        tmp.write(
            file,
            &format!("//! @locus component: {id}\n//! @locus boundary: {boundary}\n"),
        );
    }
    let config = r#"
[dependency_coverage]
status = "partial"
scope = "First-party API-to-storage links"

[[dependency]]
from = "api.media"
to = "storage.sqlite"
origin = "observed"

[[dependency]]
from = "api.admin"
to = "storage.sqlite"
origin = "inferred"
endorsement = "endorsed"
decision = "ADR-7"

[[rules]]
kind = "dependency_ratchet"
from_boundary = "api"
to_boundary = "persistence"
baseline = [{ from = "api.media", to = "storage.sqlite" }]

[[rules]]
kind = "allow_only_dependencies"
from_boundary = "api"
allowed_boundaries = ["persistence"]
"#;
    tmp.write("locus.toml", config);
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_locus"))
            .args(args)
            .current_dir(&tmp.path)
            .output()
            .expect("run locus")
    };
    let check = run(&["check"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    assert!(String::from_utf8_lossy(&check.stdout).contains("Dependency coverage · partial"));
    let context = run(&["context", "api.media", "--brief"]);
    assert!(context.status.success());
    let context = String::from_utf8_lossy(&context.stdout);
    assert!(context.contains("[observed, unreviewed]"), "{context}");
    assert!(context.contains("Unmodeled dependency pairs are unknown"));
    assert!(
        load_workspace(&tmp.path, None)
            .expect("load dependency records")
            .graph
            .dependency_knowledge("api.admin", "storage.sqlite")
            .is_none()
    );

    tmp.write(
        "skills/locus-critique/SKILL.md",
        "Challenge the proposal against source.",
    );
    tmp.write(
        "locus.toml",
        &format!(
            r#"{config}
[skills]
roots = ["skills/locus-critique"]

[[skills.bindings]]
component = "storage.sqlite"
skill = "locus-critique"
applies_to = ["evaluation"]
required = true
"#
        ),
    );
    tmp.write(
        "proposal.yaml",
        r#"
intent: Add two persistence consumers
change: extension
new_dependencies:
  - from: api.admin
    to: storage.sqlite
  - from: api.media
    to: storage.other
"#,
    );
    let evaluated = run(&["evaluate", "proposal.yaml"]);
    assert!(!evaluated.status.success());
    let output = String::from_utf8_lossy(&evaluated.stdout);
    for expected in [
        "locus-critique for storage.sqlite",
        "no baseline pair 'api.admin' -> 'storage.sqlite'",
        "no baseline pair 'api.media' -> 'storage.other'",
    ] {
        assert!(output.contains(expected), "{output}");
    }
    let ordinary = run(&[
        "context",
        "storage.sqlite",
        "--exact",
        "--brief",
        "--activity",
        "implementation",
    ]);
    assert!(!String::from_utf8_lossy(&ordinary.stdout).contains("locus-critique"));
}

#[test]
fn multi_language_annotations_merge_into_single_graph() {
    let tmp = TempWorkspace::new("polyglot");
    tmp.write(
        "src/coordinator.rs",
        r#"
/// @locus component: core.coordinator
/// @locus description: Coordinates polyglot steps.
/// @locus depends: store.sql_schema
/// @locus depends: worker.python_runner
/// @locus boundary: orchestration
pub struct Coordinator;
"#,
    );
    tmp.write(
        "worker/runner.py",
        r#"
# @locus component: worker.python_runner
# @locus responsibility: Execute Python jobs.
# @locus depends: api.gateway_ts
# @locus boundary: execution
class Runner:
    pass
"#,
    );
    tmp.write(
        "api/gateway.ts",
        r#"
// @locus component: api.gateway_ts
// @locus owns: api.routes
// @locus boundary: edge
export const routes = [];
"#,
    );
    tmp.write(
        "db/schema.sql",
        r#"
-- @locus component: store.sql_schema
-- @locus owns: store.tables
-- @locus boundary: persistence
CREATE TABLE jobs (id INT PRIMARY KEY);
"#,
    );

    let ws = load_workspace(&tmp.path, None).expect("load polyglot temp workspace");
    assert_eq!(ws.graph.components.len(), 4);
    assert_eq!(ws.report.findings.len(), 0);
    assert!(ws.graph.relationships.iter().all(|r| r.resolved));
}

#[test]
fn map_outputs_expose_structure_and_epistemic_status() {
    let example = repo_root().join("examples/polyglot_execution");
    let ws = load_workspace(&example, None).expect("load polyglot_execution");

    let text = render_map_text(&ws.graph);
    assert!(text.contains("execution"));
    assert!(text.contains("scheduler"));
    assert!(text.contains("owns: execution.scheduling_policy"));
    assert!(text.contains("Observation mode: annotations"));
    assert!(text.contains("Overall implementation conformance: unverified"));

    let d2 = render_map_d2(&ws.graph, &ws.report);
    assert!(d2.contains("boundary_orchestration"));
    assert!(d2.contains("depends on"));
    assert!(d2.contains("implements"));
    assert!(d2.contains("owns"));

    let json_raw = render_map_json(&ws.graph).expect("serialize map json");
    let parsed: serde_json::Value = serde_json::from_str(&json_raw).expect("parse map json");
    assert_eq!(parsed["observation_mode"], "annotations");
    assert_eq!(
        parsed["implementation_conformance"],
        "not_independently_verified"
    );
    assert!(parsed["components"]["execution.scheduler"].is_object());
}

#[test]
fn provenance_traces_facts_and_findings_to_declarations() {
    let conflicts = repo_root().join("examples/architectural_conflicts");
    let ws = load_workspace(&conflicts, None).expect("load architectural_conflicts");

    assert!(!ws.facts.is_empty());
    for fact in &ws.facts {
        assert_eq!(fact.provenance.origin, OriginType::Annotation);
        assert!(!fact.provenance.file.is_empty());
        assert!(fact.provenance.line >= 1);
        assert!(fact.provenance.declaration.contains("@locus"));
    }

    let dup_own = ws
        .report
        .findings
        .iter()
        .find(|f| f.rule == FindingRule::DuplicateOwnership)
        .expect("duplicate ownership finding");
    assert_eq!(dup_own.concept.as_deref(), Some("billing.invoice_policy"));
    assert_eq!(dup_own.evidence.len(), 2);
    assert_eq!(dup_own.evidence[0].file, "services/worker.py");
    assert_eq!(dup_own.evidence[0].line, 3);
    assert_eq!(dup_own.evidence[1].file, "src/domain.rs");
    assert_eq!(dup_own.evidence[1].line, 4);
}

#[test]
fn detects_all_seven_deterministic_findings_and_allow_only_rule() {
    let conflicts = repo_root().join("examples/architectural_conflicts");
    let ws = load_workspace(&conflicts, None).expect("load architectural_conflicts");

    let counts = &ws.report.finding_counts;
    assert_eq!(counts.duplicate_identity, 1);
    assert_eq!(counts.duplicate_ownership, 1);
    assert_eq!(counts.unresolved_dependency, 1);
    assert_eq!(counts.unresolved_contract, 1);
    assert_eq!(counts.boundary_violation, 1);
    assert_eq!(counts.dependency_cycle, 1);
    assert_eq!(counts.invalid_annotation, 1);
    assert!(ws.report.has_errors());

    let cycle = ws
        .report
        .findings
        .iter()
        .find(|f| f.rule == FindingRule::DependencyCycle)
        .expect("cycle finding");
    assert_eq!(cycle.severity, Severity::Warning);

    // Also verify `allow_only_dependencies` policy rule and non-contract `implements` check.
    let tmp = TempWorkspace::new("allow_only");
    tmp.write(
        "locus.toml",
        r#"
[[rules]]
kind = "allow_only_dependencies"
from_boundary = "app"
allowed_boundaries = ["domain"]
"#,
    );
    tmp.write(
        "src/app.rs",
        r#"
/// @locus component: app.handler
/// @locus depends: domain.service
/// @locus depends: infra.db
/// @locus implements: domain.service
/// @locus boundary: app
pub struct Handler;

/// @locus component: domain.service
/// @locus kind: service
/// @locus boundary: domain
pub struct DomainService;

/// @locus component: infra.db
/// @locus boundary: infra
pub struct Db;
"#,
    );

    let custom_ws = load_workspace(&tmp.path, None).expect("load allow_only workspace");
    assert_eq!(custom_ws.report.finding_counts.boundary_violation, 1);
    assert_eq!(custom_ws.report.finding_counts.unresolved_contract, 1);

    tmp.write(
        "locus.toml",
        r#"
[[rules]]
kind = "forbid_dependency"
from_boundary = "app"
to_boundary = "infa"

[[rules]]
kind = "allow_only_dependencies"
from_boundary = "ap"
allowed_boundaries = ["domain"]

[[rules]]
kind = "allow_only_dependencies"
from_boundary = "app"
allowed_boundaries = ["doman"]
"#,
    );
    let invalid_ws = load_workspace(&tmp.path, None).expect("load misspelled boundary rules");
    let invalid_rules: Vec<_> = invalid_ws
        .report
        .findings
        .iter()
        .filter(|finding| finding.rule == FindingRule::InvalidPolicy)
        .collect();
    assert_eq!(invalid_rules.len(), 3);
    assert_eq!(invalid_ws.report.finding_counts.boundary_violation, 0);
    for (field, name) in [
        ("rules[0].to_boundary", "infa"),
        ("rules[1].from_boundary", "ap"),
        ("rules[2].allowed_boundaries", "doman"),
    ] {
        assert!(invalid_rules.iter().any(|finding| finding.subject == field
            && finding.severity == Severity::Error
            && finding.message.contains(&format!("'{name}'"))));
    }
}

#[test]
fn context_retrieval_guides_capability_placement_and_ownership() {
    let example = repo_root().join("examples/polyglot_execution");
    let ws = load_workspace(&example, None).expect("load polyglot_execution");

    let ctx = retrieve_context("scheduling", &ws.graph, &ws.report, &ws.config);
    assert!(ctx.matched);

    let comp_ids: Vec<&str> = ctx
        .relevant_components
        .iter()
        .map(|c| c.id.as_str())
        .collect();
    assert!(comp_ids.contains(&"execution.scheduler"));
    assert!(comp_ids.contains(&"execution.resource_registry"));
    assert!(comp_ids.contains(&"execution.executor_contract"));
    assert!(comp_ids.contains(&"execution.executor"));
    assert!(comp_ids.contains(&"api.gateway"));

    let owner = ctx
        .canonical_ownership
        .iter()
        .find(|o| o.concept == "execution.scheduling_policy")
        .expect("scheduling_policy ownership");
    assert_eq!(owner.owners, vec!["execution.scheduler".to_string()]);

    assert!(
        ctx.existing_responsibilities
            .iter()
            .any(|r| r.component == "execution.scheduler")
    );
    assert!(
        ctx.existing_contracts
            .iter()
            .any(|c| c.contract == "execution.executor_contract"
                && c.implemented_by == vec!["execution.executor".to_string()])
    );
    assert!(ctx.relevant_constraints.iter().any(|c| {
        !c.mechanically_verified
            && c.constraint
                .contains("Scheduling decisions belong to orchestration")
    }));

    let rendered = render_context_text(&ctx);
    assert!(rendered.contains("execution.scheduler"));
    assert!(rendered.contains("execution.scheduling_policy -> execution.scheduler"));
    assert!(rendered.contains("Observation mode: annotations"));
}

#[test]
fn unmatched_context_query_is_reported_explicitly() {
    let example = repo_root().join("examples/polyglot_execution");
    let ws = load_workspace(&example, None).expect("load polyglot_execution");

    let ctx = retrieve_context(
        "nonexistent_xyz_capability",
        &ws.graph,
        &ws.report,
        &ws.config,
    );
    assert!(!ctx.matched);
    assert!(!ctx.available_components.is_empty());
    assert!(!ctx.available_boundaries.is_empty());

    let text = render_context_text(&ctx);
    assert!(text.contains("No architectural match found"));
    assert!(text.contains("Available boundaries:"));
}

#[test]
fn updated_declarations_are_reflected_immediately_in_subsequent_graph() {
    let tmp = TempWorkspace::new("evolution");
    tmp.write(
        "src/sched.rs",
        r#"
/// @locus component: execution.scheduler
/// @locus description: Coordinates execution.
/// @locus responsibility: Select available execution resource.
/// @locus owns: execution.scheduling_policy
/// @locus boundary: orchestration
pub struct Scheduler;
"#,
    );

    let before = load_workspace(&tmp.path, None).expect("initial load");
    assert_eq!(before.graph.components.len(), 1);
    assert_eq!(before.report.summary.responsibilities, 1);

    tmp.write(
        "src/sched.rs",
        r#"
/// @locus component: execution.scheduler
/// @locus description: Coordinates execution.
/// @locus responsibility: Select available execution resource.
/// @locus responsibility: Apply exponential retry backoff policy.
/// @locus owns: execution.scheduling_policy
/// @locus depends: execution.retry_queue
/// @locus boundary: orchestration
pub struct Scheduler;
"#,
    );
    tmp.write(
        "services/retry_queue.py",
        r#"
# @locus component: execution.retry_queue
# @locus description: Buffers deferred retry attempts.
# @locus owns: execution.retry_state
# @locus boundary: orchestration
class RetryQueue:
    pass
"#,
    );

    let after = load_workspace(&tmp.path, None).expect("reloaded workspace");
    assert_eq!(after.graph.components.len(), 2);
    assert_eq!(after.report.summary.responsibilities, 2);
    assert_eq!(after.report.findings.len(), 0);

    let ctx = retrieve_context("retry backoff", &after.graph, &after.report, &after.config);
    assert!(ctx.matched);
    assert!(
        ctx.relevant_components
            .iter()
            .any(|c| c.id == "execution.scheduler")
    );
    assert!(
        ctx.relevant_components
            .iter()
            .any(|c| c.id == "execution.retry_queue")
    );
}

#[test]
fn self_inspection_reports_clean_architecture_and_epistemic_boundaries() {
    let root = repo_root();
    let ws = load_workspace(&root, None).expect("self-load locus repository");

    assert!(ws.report.findings.is_empty());
    let coverage = ws
        .report
        .source_coverage
        .as_ref()
        .expect("self-check coverage");
    assert!(coverage.attributed_files > 0);
    assert_eq!(coverage.unmapped_files, 0);
    assert!(coverage.excluded_files.is_empty());
    assert!(
        ws.scan
            .blocks
            .iter()
            .any(|block| block.file == "tests/vertical_01.rs"
                && block.component_id == "locus.integration_tests")
    );
    assert_eq!(
        coverage.discovered_files,
        coverage.attributed_files + coverage.excluded_files.len()
    );
    assert_eq!(ws.report.observation_mode, "annotations");
    assert_eq!(
        ws.report.implementation_conformance,
        "not_independently_verified"
    );
    assert!(!ws.report.unverified_constraints.is_empty());
    assert!(
        ws.report
            .unverified_constraints
            .iter()
            .all(|c| c.verification_status == "not_mechanically_verified")
    );

    let check_text = render_check_text(&ws.report);
    assert!(check_text.starts_with("Architecture contract accepted"));
    assert!(check_text.contains("Source coverage"));
    assert!(!check_text.contains("Rust files parsed"));
    assert!(check_text.contains("Overall implementation conformance: unverified"));

    let check_json = render_check_json(&ws.report).expect("serialize self-check json");
    let json_val: serde_json::Value = serde_json::from_str(&check_json).expect("parse check json");
    assert_eq!(
        json_val["source_coverage"]["discovered_files"],
        coverage.discovered_files
    );
    assert_eq!(json_val["summary"]["components"], ws.graph.components.len());

    // Ensure ProjectConfig default check does not collide with custom override test.
    let default_cfg = ProjectConfig::load(Path::new("/nonexistent_dir_for_default_cfg"), None)
        .expect("default config");
    assert!(default_cfg.rules.is_empty());
    assert!(
        PolicyRule::ForbidDependency {
            from_boundary: "a".into(),
            to_boundary: "b".into(),
            reason: None
        } != PolicyRule::AllowOnlyDependencies {
            from_boundary: "a".into(),
            allowed_boundaries: vec![],
            reason: None
        }
    );
}

#[test]
fn cli_binary_executes_all_commands_with_expected_exit_codes() {
    let bin = env!("CARGO_BIN_EXE_locus");
    let root = repo_root();

    let self_check = Command::new(bin)
        .arg("check")
        .current_dir(&root)
        .output()
        .expect("run locus check");
    assert!(self_check.status.success());

    let poly_map = Command::new(bin)
        .args([
            "map",
            "--path",
            "examples/polyglot_execution",
            "--format",
            "d2",
        ])
        .current_dir(&root)
        .output()
        .expect("run locus map d2");
    assert!(poly_map.status.success());
    let d2_out = String::from_utf8_lossy(&poly_map.stdout);
    assert!(d2_out.contains("boundary_orchestration"));

    let poly_ctx = Command::new(bin)
        .args([
            "context",
            "scheduling",
            "--path",
            "examples/polyglot_execution",
            "--json",
        ])
        .current_dir(&root)
        .output()
        .expect("run locus context json");
    assert!(poly_ctx.status.success());
    let ctx_json: serde_json::Value =
        serde_json::from_slice(&poly_ctx.stdout).expect("parse context json");
    assert_eq!(ctx_json["matched"], true);

    let conflict_check = Command::new(bin)
        .args([
            "check",
            "--path",
            "examples/architectural_conflicts",
            "--json",
        ])
        .current_dir(&root)
        .output()
        .expect("run locus check on conflicts");
    assert_eq!(conflict_check.status.code(), Some(1));
    let conflict_json: serde_json::Value =
        serde_json::from_slice(&conflict_check.stdout).expect("parse conflict json");
    assert_eq!(conflict_json["finding_counts"]["duplicate_ownership"], 1);
    assert_eq!(conflict_json["finding_counts"]["boundary_violation"], 1);
}

#[test]
fn structural_observation_uses_item_anchors_and_does_not_guess_names() {
    let tmp = TempWorkspace::new("structural-scopes");
    tmp.write(
        "src/lib.rs",
        r#"
        //! @locus component: app.main
        mod store;

        /// @locus component: storage.alternate
        mod alternate { pub struct Entry; }

        /// @locus component: app.reader
        /// @locus depends: storage.alternate
        fn read() {
            use crate::alternate::Entry as Imported;
            let _ = "crate::alternate::Entry";
            // crate::alternate::Entry
            let _ = crate::store::Entry;
            let _ = crate::store::nested::Item;
        }

        fn direct() { let _ = crate::alternate::Entry; }
        "#,
    );
    tmp.write(
        "src/store.rs",
        "//! @locus component: storage.primary\npub struct Entry;\npub mod nested;\n",
    );
    tmp.write("src/store/nested.rs", "pub struct Item;\n");

    let workspace = load_workspace(&tmp.path, None).expect("load the fixture declarations");
    let report = observe_rust(&tmp.path, Path::new("src/lib.rs"), &workspace)
        .expect("observe fixture source");
    let edge = |subject: &str, target: &str| {
        report
            .dependencies
            .iter()
            .find(|edge| edge.subject == subject && edge.target == target)
            .expect("find the expected dependency")
    };

    let primary = edge("app.reader", "storage.primary");
    assert_eq!(
        primary.status,
        DependencyStatus::PotentialUndeclaredDependency
    );
    assert_eq!(primary.observations.len(), 2);
    assert!(primary.observations.iter().all(|witness| {
        witness
            .target_anchor
            .as_ref()
            .is_some_and(|anchor| anchor.file == "src/store.rs")
    }));
    assert!(
        primary
            .observations
            .iter()
            .any(|witness| witness.definition.file == "src/store/nested.rs")
    );
    assert_eq!(
        edge("app.reader", "storage.alternate").status,
        DependencyStatus::DeclaredButUncorroborated
    );
    assert_eq!(
        edge("app.main", "storage.alternate").observations[0]
            .definition
            .file,
        "src/lib.rs"
    );

    let effective = effective_rust_graph(&tmp.path, Path::new("src/lib.rs"), &workspace)
        .expect("derive the fixture's effective graph");
    let supported: Vec<_> = effective
        .relationships
        .iter()
        .filter(|edge| {
            edge.kind == RelationshipKind::DependsOn
                && edge.from == "app.reader"
                && edge.to == "storage.primary"
        })
        .collect();
    assert_eq!(supported.len(), 1);
    let evidence = supported[0]
        .evidence
        .as_ref()
        .expect("retain both witnesses");
    assert_eq!(evidence.status(), "observed_only");
    assert_eq!(evidence.observed.len(), 2);
    let declared = effective.declaration_facts();
    assert!(
        declared
            .iter()
            .all(|fact| fact.provenance.origin == OriginType::Annotation)
    );
    assert!(declared.iter().any(|fact| fact.component.as_deref() == Some("app.reader")
        && matches!(&fact.kind, FactKind::Depends(target) if target == "storage.alternate")));
}

#[test]
fn structural_observation_follows_explicit_module_paths() {
    let tmp = TempWorkspace::new("structural-module-paths");
    tmp.write(
        "src/lib.rs",
        "//! @locus component: app.main\nmod placement;\nmod host;\nfn start(_: crate::placement::session::Capacity) {}\n",
    );
    tmp.write(
        "src/placement.rs",
        r#"
//! @locus component: placement.expert
#[path = "prepared_session.rs"]
pub mod session;
#[cfg(test)]
#[path = "test_session.rs"]
mod test_session;
"#,
    );
    tmp.write(
        "src/prepared_session.rs",
        "use crate::host::Permit;\nmod admission;\npub struct Capacity;\nfn admit(_: Permit) {}\n",
    );
    tmp.write(
        "src/admission.rs",
        "fn validate(_: crate::host::Permit) {}\n",
    );
    tmp.write(
        "src/host.rs",
        "//! @locus component: resources.host\npub struct Permit;\n",
    );

    let workspace = load_workspace(&tmp.path, None).expect("load source");
    let report =
        observe_rust(&tmp.path, Path::new("src/lib.rs"), &workspace).expect("observe module paths");
    assert_eq!(report.scope.coverage.parsed_files, 5);
    assert_eq!(report.scope.coverage.skipped_modules.len(), 1);
    assert_eq!(
        report.scope.coverage.skipped_modules[0].module,
        "crate::placement::test_session"
    );

    let dependency = |subject: &str, target: &str| {
        report
            .dependencies
            .iter()
            .find(|edge| edge.subject == subject && edge.target == target)
            .expect("resolve the dependency")
    };
    let model = &dependency("app.main", "placement.expert").observations[0];
    assert_eq!(model.resolved_path, "crate::placement::session::Capacity");
    assert_eq!(model.definition.file, "src/prepared_session.rs");

    let support = &dependency("placement.expert", "resources.host").observations;
    assert_eq!(support.len(), 2);
    assert_eq!(support[0].reference.file, "src/admission.rs");
    assert_eq!(support[1].reference.file, "src/prepared_session.rs");
}

#[test]
fn structural_invariance_across_import_refactorings() {
    let tmp = TempWorkspace::new("structural-invariance");
    tmp.write(
        "src/storage.rs",
        "//! @locus component: storage.policy\n//! @locus boundary: policy\npub enum Rule { Allow }\npub fn tick() {}\n",
    );
    tmp.write(
        "locus.toml",
        r#"
[[rules]]
kind = "forbid_dependency"
from_boundary = "client"
to_boundary = "policy"
"#,
    );
    let header = "//! @locus component: app.client\n//! @locus boundary: client\nmod storage;\n";
    let qualified = "fn choose(_: crate::storage::Rule) {}";
    let imported = "use crate::storage::Rule; fn choose(_: Rule) {}";
    let variants = [
        ("qualified", qualified, Some("Rule")),
        ("ordinary", "fn choose() { storage::tick(); }", Some("tick")),
        (
            "same_name_function_and_module",
            "fn storage() {} fn choose() { storage::tick(); }",
            Some("tick"),
        ),
        (
            "self_qualified",
            "fn choose() { self::storage::tick(); }",
            Some("tick"),
        ),
        (
            "parent_qualified",
            "mod nested { fn choose() { super::storage::tick(); } }",
            Some("tick"),
        ),
        (
            "value_shadows_module_name",
            "fn choose() { let storage = 0; storage::tick(); let _ = storage; }",
            Some("tick"),
        ),
        (
            "local_module_shadows_name",
            "fn choose() { mod storage { pub fn tick() {} } storage::tick(); }",
            None,
        ),
        ("imported", imported, Some("Rule")),
        (
            "aliased",
            "use crate::storage::{Rule as Policy}; fn choose(_: Policy) {}",
            Some("Rule"),
        ),
        (
            "module_alias",
            "use crate::storage as data; fn choose(_: data::Rule) {}",
            Some("Rule"),
        ),
        (
            "unused",
            "use crate::storage::Rule; fn choose(_: u8) {}",
            None,
        ),
        (
            "type_item_shadow",
            "use crate::storage::Rule; fn choose() { type Rule = u8; let _: Rule = 0; }",
            None,
        ),
        (
            "type_generic_shadow",
            "use crate::storage::Rule; fn choose<Rule>(_: Rule) {}",
            None,
        ),
        (
            "value_parameter_shadow",
            "use crate::storage::tick as run; fn choose(run: fn()) { run(); }",
            None,
        ),
        (
            "value_local_shadow",
            "use crate::storage::tick as run; fn choose() { let run = || {}; run(); }",
            None,
        ),
        (
            "closure_shadow",
            "use crate::storage::tick as run; fn choose() { let _ = |run: fn()| run(); }",
            None,
        ),
        (
            "value_shadow_type_use",
            "use crate::storage::Rule as policy; fn choose() { let policy = 0; let _: Option<policy> = None; let _ = policy; }",
            Some("Rule"),
        ),
        (
            "let_initializer_uses_import",
            "use crate::storage::tick as run; fn choose() { let run = run; run(); }",
            Some("tick"),
        ),
        (
            "block_import_and_shadow",
            "fn choose() { use crate::storage::tick as run; run(); let run = || {}; run(); }",
            Some("tick"),
        ),
        (
            "formatting",
            "use crate :: storage :: Rule;\n// Reference to a type\nfn choose(\n    _: /* type */ Rule,\n) {}\n",
            Some("Rule"),
        ),
        (
            "usage_removed",
            "use crate::storage::Rule; fn choose() { let _ = (); }",
            None,
        ),
    ];
    for (name, body, expected_symbol) in variants {
        tmp.write("src/lib.rs", &format!("{header}{body}\n"));
        let workspace = load_workspace(&tmp.path, None).expect("load variant");
        let effective = effective_rust_graph(&tmp.path, Path::new("src/lib.rs"), &workspace)
            .expect("derive the variant's graph");
        let evidence = effective.dependency_evidence("app.client", "storage.policy");
        if let Some(symbol) = expected_symbol {
            let witnesses = &evidence.expect(name).observed;
            assert_eq!(witnesses.len(), 1, "{name}");
            assert_eq!(
                witnesses[0].resolved_path,
                format!("crate::storage::{symbol}"),
                "{name}"
            );
        } else {
            assert!(evidence.is_none(), "{name}");
        }
        let check = locus::analysis::analyze(&effective, &workspace.config);
        assert_eq!(
            check.finding_counts.boundary_violation,
            usize::from(expected_symbol.is_some()),
            "{name}"
        );
    }
}

#[test]
fn structural_coverage_separates_ambiguous_paths() {
    let tmp = TempWorkspace::new("structural-path-coverage");
    tmp.write(
        "src/lib.rs",
        r#"
//! @locus component: app.caller
#[cfg(unix)] mod r#async { pub fn run() {} }
#[cfg(not(unix))] mod r#async { pub fn run() {} }
fn start() {
    r#async :: run();
    self::r#async::run();
    crate::r#async::run();
    std::mem::drop(());
}
"#,
    );
    let workspace = load_workspace(&tmp.path, None).expect("load source");
    let report = observe_rust(&tmp.path, Path::new("src/lib.rs"), &workspace)
        .expect("observe path coverage");
    assert!(report.dependencies.is_empty());
    assert_eq!(report.scope.coverage.unresolved_references, 0);
    assert_eq!(report.scope.coverage.unsupported_qualified_paths, 1);
    assert_eq!(report.scope.ambiguous_references.len(), 3);
    let ambiguous = &report.scope.ambiguous_references[0];
    assert_eq!(ambiguous.path, "r#async :: run");
    assert_eq!(ambiguous.reference.file, "src/lib.rs");
    assert_eq!(ambiguous.reference.line, 6);
}

#[test]
fn structural_value_path_keeps_skipped_function_outside_type_evidence() {
    let tmp = TempWorkspace::new("structural-value-namespace");
    tmp.write(
        "src/lib.rs",
        r#"
//! @locus component: app.caller
mod worker {
    /// @locus component: demo.record
    pub struct Run {}
    #[cfg(unix)]
    /// @locus component: demo.worker
    pub fn Run() {}
}
fn start() { worker::Run(); }
fn attach(_: worker::Run) {}
"#,
    );
    let workspace = load_workspace(&tmp.path, None).expect("load source");
    let report = observe_rust(&tmp.path, Path::new("src/lib.rs"), &workspace)
        .expect("observe value and type paths");
    assert_eq!(report.scope.coverage.skipped_conditional_items, 1);
    assert_eq!(report.scope.coverage.unresolved_references, 1);
    assert_eq!(report.dependencies.len(), 1);
    let dependency = &report.dependencies[0];
    assert_eq!(dependency.target, "demo.record");
    assert_eq!(dependency.observations.len(), 1);
    assert_eq!(
        dependency.observations[0].reference_item.as_deref(),
        Some("crate::attach")
    );
}

#[test]
fn structural_attribution_retains_conflicts_and_unresolved_paths() {
    let tmp = TempWorkspace::new("structural-attribution");
    tmp.write(
        "src/lib.rs",
        r#"
        //! @locus component: app.base
        mod storage {
            //! @locus component: storage.policy
            pub enum Rule { Allow }
            pub fn run() {}
        }
        mod facade { pub use crate::storage::run; }
        use crate::facade::run;
        fn indirect() { run(); }

        /// @locus component: app.first

        /// @locus component: app.second
        fn disputed(_: crate::storage::Rule) {}
        "#,
    );
    let workspace = load_workspace(&tmp.path, None).expect("load ambiguous source");
    let effective = effective_rust_graph(&tmp.path, Path::new("src/lib.rs"), &workspace)
        .expect("derive graph with unresolved evidence");
    assert!(
        effective
            .relationships
            .iter()
            .all(|edge| edge.kind != RelationshipKind::DependsOn)
    );
    let scope = effective.observation_scope.expect("structural scope");
    assert_eq!(scope.coverage.unresolved_references, 1);
    assert_eq!(scope.unresolved_evidence.len(), 1);
    let record = &scope.unresolved_evidence[0];
    assert_eq!(
        record.reason,
        locus::facts::UnresolvedReason::AmbiguousAnchors
    );
    assert_eq!(record.witness.resolved_path, "crate::storage::Rule");
    assert_eq!(
        record
            .subject_candidates
            .iter()
            .map(|candidate| candidate.component.as_str())
            .collect::<Vec<_>>(),
        ["app.first", "app.second"]
    );
}

#[test]
fn structural_contract_evidence_keeps_relationship_meanings_separate() {
    let tmp = TempWorkspace::new("structural-contract");
    let entry = Path::new("src/lib.rs");
    let body = r#"
mod seam {
    //! @locus component: seam.driver
    //! @locus kind: contract
    pub trait Driver {}
}
struct Widget;
impl crate::seam::Driver for Widget {}
"#;
    let header = "//! @locus component: app.client\n//! @locus implements: seam.driver\n";
    for declared_dependency in [false, true] {
        let dependency = if declared_dependency {
            "//! @locus depends: seam.driver\n"
        } else {
            ""
        };
        tmp.write("src/lib.rs", &format!("{header}{dependency}{body}"));
        let workspace = load_workspace(&tmp.path, None).expect("load contract fixture");
        let effective = effective_rust_graph(&tmp.path, entry, &workspace).expect("derive graph");
        assert!(
            effective
                .relationships
                .iter()
                .any(|edge| edge.kind == RelationshipKind::Implements)
        );
        let dependency = effective.dependency_evidence("app.client", "seam.driver");
        let scope = effective
            .observation_scope
            .as_ref()
            .expect("structural scope");
        if declared_dependency {
            assert!(scope.unresolved_evidence.is_empty());
            assert_eq!(
                dependency.expect("separate dependency").status(),
                "corroborated"
            );
        } else {
            assert!(dependency.is_none());
            assert_eq!(scope.unresolved_evidence.len(), 1);
            assert_eq!(
                scope.unresolved_evidence[0].reason,
                locus::facts::UnresolvedReason::ContractInterpretation
            );
        }
    }
}
