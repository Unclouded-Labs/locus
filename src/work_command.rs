//! @locus component: locus.cli

use crate::CommonTargetArgs;
use anyhow::{Context, Result, ensure};
use clap::Args;
use locus::config::ProjectConfig;
use locus::export::{
    render_map_overview, render_proposal_issue_text, render_work_status_json,
    render_work_status_text,
};
use locus::learning::{
    ImplementationInputs, PlaceRequest, PlacementState, WorkBaseline, WorkPolicy, WorkUnit,
    WorkspaceState, latest_placement, load_work_skills, observed_dependencies, place,
    placement_state, require_gated_settings, source_attribution,
};
use locus::proposal::{ProposalIssue, placement_notes};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, Args)]
pub(crate) struct WorkArgs {
    /// Unique project work ID.
    id: String,
    /// Intent of the work or experiment.
    #[arg(
        long,
        required_unless_present_any = ["place", "status"],
        conflicts_with_all = ["place", "status"]
    )]
    intent: Option<String>,
    /// Register the first unit before an authored map or skills exist.
    #[arg(long, conflicts_with_all = ["place", "status"])]
    onboarding: bool,
    /// Owning architectural component, if already known.
    #[arg(long, conflicts_with_all = ["onboarding", "place", "status"])]
    component: Option<String>,
    /// Activity used to select required skills.
    #[arg(
        long,
        required_unless_present_any = ["onboarding", "place", "status"],
        conflicts_with_all = ["onboarding", "place", "status"]
    )]
    activity: Option<String>,
    /// Record a placement proposal as the unit's next revision.
    #[arg(long, value_name = "FILE", conflicts_with = "status")]
    place: Option<PathBuf>,
    /// Why the placement is late or amended.
    #[arg(
        long,
        requires = "place",
        conflicts_with_all = ["status", "onboarding", "intent", "component", "activity"]
    )]
    reason: Option<String>,
    /// Accept a late first placement, after implementation started; the unit never reports as placed.
    #[arg(
        long,
        requires = "place",
        conflicts_with_all = ["status", "onboarding", "intent", "component", "activity"]
    )]
    reconcile: bool,
    /// Report the placement state; succeeds only for a placed unit.
    #[arg(long)]
    status: bool,
    /// Print the status as JSON.
    #[arg(
        long,
        requires = "status",
        conflicts_with_all = ["place", "onboarding", "intent", "component", "activity"]
    )]
    json: bool,
    #[command(flatten)]
    target: CommonTargetArgs,
}

pub(crate) fn run(args: WorkArgs) -> Result<ExitCode> {
    if args.status {
        status(&args)
    } else if let Some(proposal) = &args.place {
        place_proposal(&args, proposal)
    } else {
        register(args)
    }
}

fn status(args: &WorkArgs) -> Result<ExitCode> {
    let status = placement_state(&args.target.path, &args.id)?;
    let state = status.state.as_str();
    if args.json {
        println!(
            "{}",
            render_work_status_json(
                &args.id,
                state,
                status.revision,
                status.after_implementation
            )?
        );
    } else {
        print!(
            "{}",
            render_work_status_text(&args.id, state, status.revision)
        );
    }
    Ok(if status.state == PlacementState::Placed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn place_proposal(args: &WorkArgs, proposal: &Path) -> Result<ExitCode> {
    let root = &args.target.path;
    let mut view = args.target.load()?;
    load_work_skills(
        root,
        view.config_source.as_deref(),
        &view.config,
        &view.graph,
        &mut view.report,
    )?;
    let inputs = ImplementationInputs::collect(root, &view.config, &view.scan)?;
    let request = PlaceRequest {
        proposal,
        reason: args.reason.as_deref(),
        reconcile: args.reconcile,
        current: &view.graph,
    };
    let placed = place(
        root,
        &args.id,
        request,
        &view.config,
        &WorkspaceState::capture(root, &view.config)?,
        &inputs,
        &view.report,
    );
    match placed {
        Ok(accepted) => {
            println!("Recorded placement revision {}", accepted.revision);
            let status = placement_state(root, &args.id)?;
            print!(
                "{}",
                render_work_status_text(&args.id, status.state.as_str(), status.revision)
            );
            print_notes(&accepted.warnings);
            print_notes(&placed_notes(root, &args.id));
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            let Some(issue) = error.downcast_ref::<ProposalIssue>() else {
                return Err(error);
            };
            print!("{}", render_proposal_issue_text(issue));
            Ok(ExitCode::FAILURE)
        }
    }
}

fn register(args: WorkArgs) -> Result<ExitCode> {
    let intent = args.intent.context("Work needs an intent")?;
    if args.onboarding {
        let config = ProjectConfig::load(&args.target.path, args.target.config.as_deref())?;
        ensure!(
            config
                .learning
                .as_ref()
                .is_none_or(|learning| learning.enabled),
            "Learning is disabled for this project"
        );
        let existing = config
            .learning_enabled()
            .then(|| args.target.load())
            .transpose()?;
        WorkUnit::begin(
            &args.target.path,
            &args.id,
            intent,
            None,
            existing.as_ref().map(|view| &view.report),
            None,
            None,
        )?;
        println!("Registered work {}", args.id);
    } else {
        let view = args.target.load()?;
        require_gated_settings(&view.config)?;
        let activity = args.activity.context("Work needs an activity")?;
        if let Some(component) = &args.component {
            ensure!(
                view.graph.components.contains_key(component),
                "Unknown work component '{component}'"
            );
        }
        let overview = render_map_overview(&view.graph, &view.report);
        let observed = observed_dependencies(&args.target.path, &view)?;
        // Asked now because the graph and observation move into the baseline below.
        let components = view.graph.components.keys().map(String::as_str).collect();
        let edges = observed.as_ref().map(|observed| &observed.edges);
        let notes = placement_notes(&view.graph, &components, edges);
        let baseline = WorkBaseline {
            attribution: source_attribution(&args.target.path, &view.config, &view.scan)?,
            graph: view.graph,
            observed,
            contract: view.config.contract.clone(),
            scan: Some(view.config.scan.clone()),
            policy: Some(WorkPolicy::of(&view.config)),
        };
        let state = WorkspaceState::capture(&args.target.path, &view.config)?;
        WorkUnit::begin(
            &args.target.path,
            &args.id,
            intent,
            Some((args.component, activity)),
            Some(&view.report),
            Some(&state),
            Some(&baseline),
        )?;
        let id = &args.id;
        println!("Registered work {id}\n{}", overview.trim_end());
        println!(
            "Next: locus context <COMPONENT> --work {id}, then locus work {id} --place <proposal.yaml>"
        );
        print_notes(&notes);
    }
    Ok(ExitCode::SUCCESS)
}

/// The questions about the owners and supporting components of an accepted placement.
///
/// Best effort: the placement is already saved, so a record that cannot be read is reported
/// among the notes instead of failing the command.
fn placed_notes(root: &Path, id: &str) -> Vec<String> {
    let load = || -> Result<Vec<String>> {
        let proposal = latest_placement(root, id)?.context("No placement is saved")?;
        let baseline = WorkBaseline::load(root, id)?;
        let participants = proposal.participants();
        // A previous owner takes on no work, so there is nothing to ask about it.
        let taking_on = participants
            .owners
            .iter()
            .chain(&participants.supporting)
            .map(String::as_str)
            .collect();
        let edges = baseline.observed.as_ref().map(|observed| &observed.edges);
        Ok(placement_notes(&baseline.graph, &taking_on, edges))
    };
    load().unwrap_or_else(|error| vec![format!("Advisory notes unavailable: {error:#}")])
}

/// Print advisory questions and warnings; they never change the exit code.
fn print_notes(notes: &[String]) {
    for note in notes {
        eprintln!("{note}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_records_leave_the_notes_unavailable() {
        let notes = placed_notes(Path::new("/nonexistent/project"), "round");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].starts_with("Advisory notes unavailable: "),
            "{notes:?}"
        );
    }
}
