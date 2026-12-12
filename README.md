# Locus

Locus helps developers and coding agents decide where a change belongs. Its map
connects components, responsibilities, and dependencies to source files. For
gated work, the agent inspects the owners, records a placement before editing,
and checks the result against that placement at completion.

## Install the Linux preview

Download the source archive for **0.1.0-rc.2**. The installer builds the CLI
from its lockfile and installs the matching agent skills and references. You
need a Rust toolchain with Cargo and a C linker. The release was exercised on
x86-64 Linux with Rust 1.100.0. [Release notes](https://github.com/ztripez/locus-preview/releases/tag/v0.1.0-rc.2)

```sh
curl -fLO https://github.com/ztripez/locus-preview/releases/download/v0.1.0-rc.2/locus-0.1.0-rc.2.tar.gz
tar -xzf locus-0.1.0-rc.2.tar.gz
cd locus-0.1.0-rc.2
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
locus --version
```

The version line reads `locus 0.1.0-rc.2`. Defaults are `~/.local/bin/locus`
and `~/.agents/skills/locus-suite`. Set `LOCUS_PREFIX` or `LOCUS_SKILLS_DIR`
to select other destinations. Start a fresh agent session to load the skills.

## Daily workflow

**Who should decide how to find a status condition?** In Setpoint 0.1.1,
`Status::set_condition` already matches conditions by type in `src/model.rs`.
The crate root re-exports `Status`. Its source annotations declare that
`setpoint.api` depends on `setpoint.model`, `setpoint.runtime`, and
`setpoint.store`. [Published model](https://docs.rs/crate/setpoint/0.1.1/source/src/model.rs) · [Published crate root](https://docs.rs/crate/setpoint/0.1.1/source/src/lib.rs)

Run this from the extracted Locus archive. It downloads Setpoint's published
crate into a fresh temporary directory, prints that directory, and leaves the
edits and work records there. The replay uses Cargo, curl, tar, sha256sum, and
patch.

```sh
sh examples/setpoint-placement/run.sh
```

The example supplies a four-file source contract for the crate root and the
model, runtime, and store module entry points. It records the responsibility
“Match status conditions by type.” on `setpoint.model`. With that baseline
accepted, the change is to add a read-only `Status::condition` lookup.

1. **Register and inspect.** Registration prints the component tree. Read both
   the model's responsibilities and the role of the public API.

   ```sh
   locus work lookup --intent 'Look up a status condition by type' --activity implementation
   locus context setpoint.model --exact --work lookup
   locus context setpoint.api --exact --work lookup
   ```

2. **Record the owner.** The proposal extends the model's existing responsibility
   and names the API's re-export as support. Status reports `placed (revision 1)`.
   [Placement YAML](examples/setpoint-placement/placement.yaml)

   ```sh
   locus work lookup --place placement.yaml
   locus work lookup --status
   ```

3. **Try the wrong owner.** The example adds the lookup to the model. Its Rust
   documentation test checks a present condition and a missing one. Then the
   example declares the same responsibility on the API in both its source and
   the map. Completion exits 1 with a single finding.

   ```text
   [error] split_responsibility (setpoint.api)
   ```

4. **Correct and complete.** Remove the duplicate API declaration and keep
   the working lookup in the model. The same completion command accepts
   revision 1 with four attributed files and zero findings. Its feedback cites
   the source and the Rust test result. [Worked example](examples/setpoint-placement/run.sh)

   ```sh
   locus check --complete lookup --feedback lookup-feedback.toml
   ```

## Onboard a project

Run `locus onboard` in the project root. It installs project-local guidance
under `.agents/skills/locus-suite`, adds instructions to `AGENTS.md`, and
creates starter architecture files. Register the initial onboarding unit, trace
one representative flow, and declare its source contract and annotations. Close
the unit to establish the checkpoint for subsequent placements. After an
upgrade, `locus onboard --update` refreshes managed guidance and flags local
edits for review. [Work registration and feedback](reference/skills.md#register-and-close-work) · [Source contracts](reference/contracts.md)

## What the preview checks

| Area | Scope |
| --- | --- |
| Responsibility ownership | The placement check compares declared responsibility text. A reworded duplicate or copied logic inside an attributed file can pass. |
| Amendments | A unit can amend its placement with a reason. Earlier revisions remain available. A late amendment records that implementation had already started. |
| Implementation | Checks cover the authored map, tracked inputs, and supported Rust dependencies when observation is configured. Overall behavioral conformance remains unverified. The Setpoint example exercises declaration checking. |

Run `locus` for the tree, `locus context <component>` for source locations,
and `locus check` for findings. The preview welcomes reports of real changes
where the placement helped or got in the way. [CLI reference](reference/cli.md) · [Proposal format](reference/proposals.md) · [Agent skills](SKILL.md) · [Report feedback](https://github.com/ztripez/locus-preview/issues)

Locus is available under the [Apache License 2.0](LICENSE).
