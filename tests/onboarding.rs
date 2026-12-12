//! @locus component: locus.integration_tests
//! @locus depends: locus.cli

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::TempWorkspace;

const SUITE: &str = ".agents/skills/locus-suite";
const COORDINATOR: &str = "skills/locus/SKILL.md";
/// Historical public fixture files whose text differs from the current bundle.
const OUTDATED: [&str; 3] = [
    "reference/cli.md",
    COORDINATOR,
    "skills/locus-evolve/SKILL.md",
];
const BEGIN: &str = "<!-- BEGIN locus-onboarding -->";

fn repository(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The text that the release before manifests installed.
fn released(name: &str) -> String {
    repository(&format!("tests/fixtures/onboard-9906ff4/{name}"))
}

fn run(tmp: &TempWorkspace, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_locus"))
        .args(args)
        .current_dir(&tmp.path)
        .output()
        .expect("run locus")
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn exits(tmp: &TempWorkspace, args: &[&str], code: i32) -> String {
    let output = run(tmp, args);
    let said = text(&output);
    assert_eq!(output.status.code(), Some(code), "locus {args:?}\n{said}");
    said
}

fn update(tmp: &TempWorkspace, code: i32) -> String {
    exits(tmp, &["onboard", "--update"], code)
}

fn read(tmp: &TempWorkspace, relative: &str) -> String {
    fs::read_to_string(tmp.path.join(relative))
        .unwrap_or_else(|error| panic!("read {relative}: {error}"))
}

fn suite(name: &str) -> String {
    format!("{SUITE}/{name}")
}

fn beside(name: &str) -> String {
    format!("{SUITE}/{name}.locus-new")
}

/// Every file in the project with its bytes.
fn tree(tmp: &TempWorkspace) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![tmp.path.clone()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).expect("list project") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let bytes = fs::read(&path).expect("read project file");
                files.insert(path, bytes);
            }
        }
    }
    files
}

/// The guidance block that the current binary writes, from marker to marker.
fn current_block() -> String {
    let tmp = TempWorkspace::new("onboard-block");
    exits(&tmp, &["onboard"], 0);
    let agents = read(&tmp, "AGENTS.md");
    assert!(agents.starts_with(BEGIN), "{agents}");
    agents.trim_end_matches('\n').to_string()
}

fn released_block() -> String {
    released("agents-block.md")
        .trim_end_matches('\n')
        .to_string()
}

/// Turn an onboarded project into one that the released version onboarded.
fn downgrade(tmp: &TempWorkspace, agents: &str) {
    for name in OUTDATED {
        assert_ne!(released(name), repository(name), "{name}");
        tmp.write(&suite(name), &released(name));
    }
    fs::remove_file(tmp.path.join(suite("manifest.json"))).expect("remove the manifest");
    tmp.write("AGENTS.md", agents);
}

fn released_project(agents: &str) -> TempWorkspace {
    let tmp = TempWorkspace::new("onboard-released");
    exits(&tmp, &["onboard"], 0);
    downgrade(&tmp, agents);
    tmp
}

#[test]
fn update_replaces_released_guidance_and_only_the_block() {
    let around = ("# Mine\r\n\r\nKeep this.\n\n", "\n\n## After\nNo newline");
    let agents = format!("{}{}{}", around.0, released_block(), around.1);
    let tmp = released_project(&agents);
    let missing = suite("knowledge/state.md");
    fs::remove_file(tmp.path.join(&missing)).expect("remove a bundled file");

    update(&tmp, 0);

    for name in OUTDATED {
        assert_eq!(read(&tmp, &suite(name)), repository(name), "{name}");
        assert!(!tmp.path.join(beside(name)).exists(), "{name}");
    }
    assert_eq!(read(&tmp, &missing), repository("knowledge/state.md"));
    assert_eq!(
        read(&tmp, "AGENTS.md"),
        format!("{}{}{}", around.0, current_block(), around.1)
    );
    assert!(tmp.path.join(suite("manifest.json")).is_file());

    let before = tree(&tmp);
    update(&tmp, 0);
    assert_eq!(tree(&tmp), before);
    exits(&tmp, &["onboard"], 0);
    assert_eq!(tree(&tmp), before);
}

#[test]
fn onboarding_conflict_suggests_the_update_that_resolves_it() {
    let tmp = released_project(&released_block());
    let said = exits(&tmp, &["onboard"], 2);
    assert!(said.contains("locus onboard --update"), "{said}");
    update(&tmp, 0);
    exits(&tmp, &["onboard"], 0);
}

#[test]
fn update_accepts_the_project_path() {
    let tmp = released_project(&released_block());
    let elsewhere = TempWorkspace::new("onboard-elsewhere");
    let path = tmp.path.to_str().expect("UTF-8 path");
    exits(&elsewhere, &["onboard", path, "--update"], 0);
    assert_eq!(
        read(&tmp, &suite(COORDINATOR)),
        repository(COORDINATOR),
        "the named project is updated"
    );
    assert!(tree(&elsewhere).is_empty());
}

#[test]
fn edited_guidance_survives_until_the_owner_merges_it() {
    let block = released_block().replace("## Locus architecture", "## Our architecture");
    let tmp = released_project(&format!("Before.\n\n{block}\n"));
    let edited = format!("{}\nOur rule.\n", released(COORDINATOR));
    tmp.write(&suite(COORDINATOR), &edited);

    let said = update(&tmp, 1);

    assert_eq!(read(&tmp, &suite(COORDINATOR)), edited);
    assert_eq!(read(&tmp, &beside(COORDINATOR)), repository(COORDINATOR));
    assert_eq!(read(&tmp, "AGENTS.md"), format!("Before.\n\n{block}\n"));
    assert!(said.contains(&current_block()), "{said}");
    assert!(said.contains(&beside(COORDINATOR)), "{said}");
    // The files nobody edited are still refreshed.
    assert_eq!(
        read(&tmp, &suite("reference/cli.md")),
        repository("reference/cli.md")
    );

    let before = tree(&tmp);
    let said = update(&tmp, 1);
    assert_eq!(tree(&tmp), before);
    assert!(said.contains(&beside(COORDINATOR)), "{said}");

    // Recovery: merge, delete the new text, and keep own block text outside the markers.
    let merged = format!("{}\nOur rule.\n", repository(COORDINATOR));
    tmp.write(&suite(COORDINATOR), &merged);
    fs::remove_file(tmp.path.join(beside(COORDINATOR))).expect("remove the new text");
    let agents = format!("Before.\n\n{}\n\n## Our architecture\n", current_block());
    tmp.write("AGENTS.md", &agents);

    update(&tmp, 0);
    assert_eq!(read(&tmp, &suite(COORDINATOR)), merged);
    assert_eq!(read(&tmp, "AGENTS.md"), agents);
    assert!(!tmp.path.join(beside(COORDINATOR)).exists());
}

#[test]
fn a_merge_that_keeps_the_owner_text_is_not_offered_again() {
    let tmp = released_project(&released_block());
    tmp.write(&suite(COORDINATOR), "Ours only.\n");
    update(&tmp, 1);
    // Deleting the new text keeps the owner's version.
    fs::remove_file(tmp.path.join(beside(COORDINATOR))).expect("remove the new text");
    let said = update(&tmp, 0);
    assert!(said.contains(&suite(COORDINATOR)), "{said}");
    assert_eq!(read(&tmp, &suite(COORDINATOR)), "Ours only.\n");
    assert!(!tmp.path.join(beside(COORDINATOR)).exists());
}

#[test]
fn an_edited_file_without_newer_text_is_kept_without_a_merge() {
    let tmp = TempWorkspace::new("onboard-current");
    exits(&tmp, &["onboard"], 0);
    let agents = read(&tmp, "AGENTS.md").replace("## Locus architecture", "## Ours");
    tmp.write("AGENTS.md", &agents);
    tmp.write(&suite(COORDINATOR), "Ours.\n");
    let before = tree(&tmp);
    update(&tmp, 0);
    assert_eq!(tree(&tmp), before);
}

#[test]
fn an_edited_new_text_is_never_overwritten() {
    let tmp = released_project(&released_block());
    tmp.write(&suite(COORDINATOR), "Ours.\n");
    tmp.write(&beside(COORDINATOR), "Half merged.\n");

    let said = update(&tmp, 1);
    assert_eq!(read(&tmp, &beside(COORDINATOR)), "Half merged.\n");
    assert_eq!(read(&tmp, &suite(COORDINATOR)), "Ours.\n");
    assert!(said.contains("move it"), "{said}");

    // Recovery: move it aside and run again.
    fs::rename(
        tmp.path.join(beside(COORDINATOR)),
        tmp.path.join("merge.md"),
    )
    .expect("move it");
    update(&tmp, 1);
    assert_eq!(read(&tmp, &beside(COORDINATOR)), repository(COORDINATOR));

    // An untouched offer of an older Locus text is replaced by the newer one.
    tmp.write(&beside(COORDINATOR), &released(COORDINATOR));
    fs::remove_file(tmp.path.join(suite("manifest.json"))).expect("forget the offer");
    update(&tmp, 1);
    assert_eq!(read(&tmp, &beside(COORDINATOR)), repository(COORDINATOR));
}

#[test]
fn an_unreadable_manifest_never_overwrites_edits() {
    let tmp = released_project(&released_block());
    tmp.write(&suite("manifest.json"), "<<<<<<< ours\n");
    tmp.write(&suite(COORDINATOR), "Ours.\n");
    update(&tmp, 1);
    assert_eq!(read(&tmp, &suite(COORDINATOR)), "Ours.\n");
    assert_eq!(
        read(&tmp, &suite("reference/cli.md")),
        repository("reference/cli.md")
    );
    serde_json::from_str::<serde_json::Value>(&read(&tmp, &suite("manifest.json")))
        .expect("a rewritten manifest");
}

/// Split a printed command into arguments, keeping quoted text together.
fn arguments(command: &str) -> Vec<String> {
    command
        .split('"')
        .enumerate()
        .flat_map(|(index, part)| {
            if index % 2 == 0 {
                part.split_whitespace().map(str::to_string).collect()
            } else {
                vec![part.to_string()]
            }
        })
        .collect()
}

fn close(tmp: &TempWorkspace, id: &str, commands: &[Vec<String>]) {
    tmp.write("notes/evidence.txt", "Reviewed the change.\n");
    tmp.write(
        "notes/feedback.toml",
        "outcome = \"retain\"
conclusion = \"Guidance matches the installed version.\"
evidence = [\"notes/evidence.txt\"]
",
    );
    for command in commands {
        let args: Vec<_> = command
            .iter()
            .map(|argument| match argument.as_str() {
                "<ID>" => id,
                "<COMPONENT>" => "app.core",
                "<FILE>" => "notes/feedback.toml",
                "<PROPOSAL>" => "notes/placement.yaml",
                other => other,
            })
            .collect();
        exits(tmp, &args, 0);
    }
}

/// A contract project with one component, before any checkpoint.
fn contract_project(settings: &str) -> TempWorkspace {
    let tmp = TempWorkspace::new("onboard-checkpoint");
    tmp.write(
        "locus.toml",
        &format!("[contract]\nmap = \"architecture.locus\"\nsources = [\"src/**\"]\n{settings}"),
    );
    let component = ["component: app.core", "responsibility: Decide totals."];
    let annotated = |comment: &str| {
        component
            .map(|line| format!("{comment} @locus {line}\n"))
            .concat()
    };
    tmp.write("architecture.locus", &annotated("#"));
    tmp.write("src/core.rs", &annotated("//!"));
    tmp
}

/// Accept the project as it stands.
fn accept(tmp: &TempWorkspace) {
    exits(
        tmp,
        &["work", "start", "--onboarding", "--intent", "Start"],
        0,
    );
    exits(tmp, &["context", "app.core", "--work", "start"], 0);
    close(
        tmp,
        "start",
        &[arguments("check --complete <ID> --feedback <FILE>")],
    );
}

/// A released project with an accepted checkpoint and no open work unit.
fn checkpointed_with(settings: &str) -> TempWorkspace {
    let tmp = contract_project(settings);
    exits(&tmp, &["onboard"], 0);
    downgrade(&tmp, &released_block());
    accept(&tmp);
    tmp
}

fn checkpointed_project() -> TempWorkspace {
    checkpointed_with("")
}

fn register(tmp: &TempWorkspace, id: &str, code: i32) -> String {
    exits(
        tmp,
        &["work", id, "--intent", id, "--activity", "maintenance"],
        code,
    )
}

/// The commands a refusal prints.
fn printed(said: &str) -> Vec<Vec<String>> {
    said.lines()
        .filter_map(|line| line.strip_prefix("  locus "))
        .map(arguments)
        .collect()
}

#[test]
fn update_of_a_checkpointed_project_needs_a_work_unit_and_completes_in_one() {
    let tmp = checkpointed_project();
    let before = tree(&tmp);

    let said = update(&tmp, 1);
    assert_eq!(tree(&tmp), before, "{said}");
    let commands = printed(&said);
    assert_eq!(commands.len(), 4, "{said}");
    assert!(!said.contains("<PROPOSAL>"), "{said}");

    // The printed commands are the recovery.
    close(&tmp, "guidance", &commands);
    assert_eq!(read(&tmp, &suite(COORDINATOR)), repository(COORDINATOR));

    let accepted = tree(&tmp);
    update(&tmp, 0);
    assert_eq!(tree(&tmp), accepted);
    exits(
        &tmp,
        &[
            "work",
            "next",
            "--intent",
            "Next",
            "--activity",
            "implementation",
        ],
        0,
    );
}

#[test]
fn a_merge_left_at_closeout_is_still_listed_and_can_be_done_in_a_unit() {
    let tmp = checkpointed_project();
    let closing = [
        arguments("context <COMPONENT> --work <ID>"),
        arguments("check --complete <ID> --feedback <FILE>"),
    ];
    let unit = |id: &str| {
        exits(
            &tmp,
            &["work", id, "--intent", id, "--activity", "maintenance"],
            0,
        );
    };
    unit("edit");
    tmp.write(&suite(COORDINATOR), "Ours.\n");
    close(&tmp, "edit", &closing);
    unit("guidance");
    update(&tmp, 1);
    close(&tmp, "guidance", &closing);

    let before = tree(&tmp);
    let said = update(&tmp, 1);
    assert_eq!(tree(&tmp), before);
    assert!(said.contains(&beside(COORDINATOR)), "{said}");
    assert!(said.contains("locus work <ID>"), "{said}");

    unit("merge");
    fs::remove_file(tmp.path.join(beside(COORDINATOR))).expect("keep our version");
    update(&tmp, 0);
    close(&tmp, "merge", &closing);
    update(&tmp, 0);
    unit("next");
}

#[test]
fn a_merge_in_a_checkpointed_project_completes_in_the_same_unit() {
    let tmp = checkpointed_project();
    let edited = "Ours.\n";
    // The edit itself was accepted through a unit.
    let unit = |id: &str| {
        exits(
            &tmp,
            &["work", id, "--intent", id, "--activity", "maintenance"],
            0,
        );
    };
    unit("edit");
    tmp.write(&suite(COORDINATOR), edited);
    let closing = [
        arguments("context <COMPONENT> --work <ID>"),
        arguments("check --complete <ID> --feedback <FILE>"),
    ];
    close(&tmp, "edit", &closing);

    unit("guidance");
    update(&tmp, 1);
    assert_eq!(read(&tmp, &suite(COORDINATOR)), edited);
    let merged = format!("{}{edited}", repository(COORDINATOR));
    tmp.write(&suite(COORDINATOR), &merged);
    fs::remove_file(tmp.path.join(beside(COORDINATOR))).expect("remove the new text");
    update(&tmp, 0);
    close(&tmp, "guidance", &closing);

    assert_eq!(read(&tmp, &suite(COORDINATOR)), merged);
    unit("next");
}

fn crlf(text: &str) -> String {
    text.replace('\n', "\r\n")
}

/// Give the guidance the line endings of a Windows checkout.
fn check_out_with_crlf(tmp: &TempWorkspace) {
    for (path, bytes) in tree(tmp) {
        if path.ends_with("AGENTS.md") || path.starts_with(tmp.path.join(SUITE)) {
            let text = String::from_utf8(bytes).expect("UTF-8 guidance");
            fs::write(path, crlf(&text.replace("\r\n", "\n"))).expect("convert");
        }
    }
}

fn offered(tmp: &TempWorkspace) -> Vec<PathBuf> {
    tree(tmp)
        .into_keys()
        .filter(|path| path.to_string_lossy().ends_with(".locus-new"))
        .collect()
}

#[test]
fn a_crlf_checkout_of_a_release_updates_and_keeps_its_line_endings() {
    let around = ("# Mine\n\n", "\n\nAfter.\n");
    let tmp = released_project(&format!("{}{}{}", around.0, released_block(), around.1));
    check_out_with_crlf(&tmp);

    update(&tmp, 0);

    assert!(offered(&tmp).is_empty(), "{:?}", offered(&tmp));
    for name in OUTDATED {
        assert_eq!(read(&tmp, &suite(name)), crlf(&repository(name)), "{name}");
    }
    assert_eq!(
        read(&tmp, "AGENTS.md"),
        crlf(&format!("{}{}{}", around.0, current_block(), around.1))
    );

    // The manifest is checked out the same way the next time.
    check_out_with_crlf(&tmp);
    let before = tree(&tmp);
    update(&tmp, 0);
    exits(&tmp, &["onboard"], 0);
    assert_eq!(tree(&tmp), before);
}

#[test]
fn crlf_edits_are_merged_in_their_own_line_endings() {
    let block = released_block().replace("## Locus architecture", "## Ours");
    let tmp = released_project(&crlf(&format!("Before.\n\n{block}\n")));
    let edited = crlf(&format!("{}\nOur rule.\n", released(COORDINATOR)));
    tmp.write(&suite(COORDINATOR), &edited);

    update(&tmp, 1);
    assert_eq!(read(&tmp, &suite(COORDINATOR)), edited);
    assert_eq!(
        read(&tmp, &beside(COORDINATOR)),
        crlf(&repository(COORDINATOR))
    );

    // Recovery: merge, and paste the printed block as the editor saves it.
    let agents = crlf(&format!("Before.\n\n{}\n", current_block()));
    let merged = crlf(&format!("{}\nOur rule.\n", repository(COORDINATOR)));
    tmp.write("AGENTS.md", &agents);
    tmp.write(&suite(COORDINATOR), &merged);
    fs::remove_file(tmp.path.join(beside(COORDINATOR))).expect("remove the new text");
    update(&tmp, 0);
    assert_eq!(read(&tmp, "AGENTS.md"), agents);
    assert_eq!(read(&tmp, &suite(COORDINATOR)), merged);
    assert!(offered(&tmp).is_empty());
}

#[test]
fn the_block_is_added_in_the_line_endings_of_the_file() {
    let tmp = TempWorkspace::new("onboard-append");
    tmp.write("AGENTS.md", "# Mine\r\n\r\n");
    exits(&tmp, &["onboard"], 0);
    assert_eq!(
        read(&tmp, "AGENTS.md"),
        format!("# Mine\r\n\r\n{}", crlf(&format!("{}\n", current_block())))
    );
}

#[test]
fn unpaired_marker_lines_are_named_and_fixing_them_recovers() {
    let begin = "<!-- BEGIN locus-onboarding -->";
    let end = "<!-- END locus-onboarding -->";
    let block = released_block();
    let last = 4 + block.lines().count();
    let cases = [
        // An example quoted in a code fence, above the real block.
        (
            format!("```\n{begin}\n```\n\n{block}\n"),
            format!("BEGIN on lines 2, 5; END on line {last}"),
            format!("```\n    {begin}\n```\n\n{block}\n"),
        ),
        (
            format!("Notes.\n{begin}\nhalf\n"),
            "BEGIN on line 2; no END line".to_string(),
            "Notes.\nhalf\n".to_string(),
        ),
        (
            format!("{end}\nNotes.\n"),
            "no BEGIN line; END on line 1".to_string(),
            "Notes.\n".to_string(),
        ),
    ];
    for (broken, named, fixed) in cases {
        let tmp = released_project(&broken);
        let said = update(&tmp, 1);
        assert_eq!(read(&tmp, "AGENTS.md"), broken);
        assert!(said.contains(&named), "{named}\n{said}");
        assert!(!said.contains("was edited"), "{said}");
        assert!(!said.contains("## Locus architecture"), "{said}");

        tmp.write("AGENTS.md", &fixed);
        update(&tmp, 0);
        let agents = read(&tmp, "AGENTS.md");
        assert!(agents.contains(&current_block()), "{agents}");
        update(&tmp, 0);
    }
}

#[test]
fn a_tracked_agents_file_adds_the_placement_step() {
    let tmp = checkpointed_with("[learning]\nenabled = true\ntrack = [\"AGENTS.md\"]\n");
    let before = tree(&tmp);

    let said = update(&tmp, 1);
    assert_eq!(tree(&tmp), before, "{said}");
    let commands = printed(&said);
    let steps: Vec<_> = commands.iter().map(|command| command[0].as_str()).collect();
    assert_eq!(
        steps,
        ["work", "context", "work", "onboard", "check"],
        "{said}"
    );
    assert_eq!(commands[2][2], "--place", "{said}");

    // Recovery: fill the printed proposal and run the printed commands.
    let proposal: String = said
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .map(|line| format!("{line}\n"))
        .collect();
    let proposal = proposal
        .replace("<RESPONSIBILITY>", "Decide totals.")
        .replace("<COMPONENT>", "app.core")
        .replace("<SOURCE>", "src/core.rs");
    tmp.write("notes/placement.yaml", &proposal);
    close(&tmp, "guidance", &commands);

    assert!(read(&tmp, "AGENTS.md").contains(&current_block()));
    update(&tmp, 0);
    register(&tmp, "next", 0);
}

#[test]
fn an_edit_made_outside_a_unit_is_saved_restored_and_reapplied() {
    let tmp = checkpointed_project();
    let edited = format!("{}\nOur rule.\n", released(COORDINATOR));
    tmp.write(&suite(COORDINATOR), &edited);
    let before = tree(&tmp);

    let said = update(&tmp, 1);
    assert_eq!(tree(&tmp), before, "{said}");
    let warned = format!("already differs at {}", suite(COORDINATOR));
    assert!(said.contains(&warned), "{said}");
    assert!(said.contains("restore"), "{said}");
    let refused = register(&tmp, "guidance", 2);
    assert!(refused.contains("unregistered_work"), "{refused}");

    // Recovery: save the edit, restore the file, register, reapply.
    tmp.write(&suite(COORDINATOR), &released(COORDINATOR));
    let said = update(&tmp, 1);
    assert!(!said.contains("already differs"), "{said}");
    register(&tmp, "guidance", 0);
    tmp.write(&suite(COORDINATOR), &edited);
    update(&tmp, 1);
    let merged = format!("{}\nOur rule.\n", repository(COORDINATOR));
    tmp.write(&suite(COORDINATOR), &merged);
    fs::remove_file(tmp.path.join(beside(COORDINATOR))).expect("remove the new text");
    update(&tmp, 0);
    close(
        &tmp,
        "guidance",
        &[
            arguments("context <COMPONENT> --work <ID>"),
            arguments("check --complete <ID> --feedback <FILE>"),
        ],
    );
    assert_eq!(read(&tmp, &suite(COORDINATOR)), merged);
    register(&tmp, "next", 0);
}

#[test]
fn plain_onboarding_of_a_checkpointed_project_also_needs_a_unit() {
    let tmp = contract_project("");
    accept(&tmp);
    let before = tree(&tmp);

    let said = exits(&tmp, &["onboard"], 1);
    assert_eq!(tree(&tmp), before, "{said}");
    let commands = printed(&said);
    assert_eq!(commands.len(), 4, "{said}");
    assert_eq!(commands[1], ["onboard"], "{said}");

    close(&tmp, "guidance", &commands);
    assert!(tmp.path.join(suite("manifest.json")).is_file());
    let accepted = tree(&tmp);
    exits(&tmp, &["onboard"], 0);
    assert_eq!(tree(&tmp), accepted);
    register(&tmp, "next", 0);
}

#[test]
fn plain_onboarding_that_writes_nothing_tracked_needs_no_unit() {
    let tmp = contract_project("[skills]\nroots = [\"own-skills\"]\n");
    tmp.write("own-skills/notes.txt", "Project skills.\n");
    accept(&tmp);
    exits(&tmp, &["onboard"], 0);
    assert!(tmp.path.join(suite(COORDINATOR)).is_file());
    register(&tmp, "next", 0);
}
