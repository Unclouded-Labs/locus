# Locus

Locus helps you and your coding agent decide where a change belongs. You keep
a map of the project's components and their responsibilities in
`architecture.locus`. Short `@locus` comments connect the map to source files.

Before editing, the agent reads the component tree, inspects the likely owners,
and records which component should do the work. Locus calls this decision a
*placement*. When the agent finishes, Locus can flag a file changed outside
that plan or a second component claiming the same responsibility.

## Install the Linux preview

The source installer builds the CLI with Cargo and installs the matching agent
skills. You need Rust, Cargo, and a C linker. Version **0.1.0-rc.2** was tested
on x86-64 Linux with Rust 1.100.0. [Release notes](https://github.com/ztripez/locus-preview/releases/tag/v0.1.0-rc.2)

```sh
curl -fLO https://github.com/ztripez/locus-preview/releases/download/v0.1.0-rc.2/locus-0.1.0-rc.2.tar.gz
tar -xzf locus-0.1.0-rc.2.tar.gz
cd locus-0.1.0-rc.2
sh scripts/install.sh
export PATH="$HOME/.local/bin:$PATH"
locus --version
```

The version line should read `locus 0.1.0-rc.2`. To change the default
destinations, set `LOCUS_PREFIX` (defaults to `~/.local`) or
`LOCUS_SKILLS_DIR` (defaults to `~/.agents/skills`) before running the installer.

## Use Locus in your project

Run this in the root of the project you want to map.

```sh
locus onboard
```

This creates starter map files and adds instructions to your project's
`AGENTS.md`. Start a fresh agent session in that project and ask it to
map one familiar feature.

> Use Locus to map how this project loads its configuration. Trace the code
> from the file read to the first place a setting is used. Show me which
> component owns each step and save that map as our starting point.

Closing the onboarding work records this map as the starting point for future
changes. Run `locus` to see the tree or `locus context <component>` to
inspect one component's responsibilities. [Project setup and work commands](reference/skills.md#register-and-close-work)

## An example from Setpoint

Imagine a dashboard that needs to show whether a resource is ready. Setpoint,
a Rust library for managing resources, stores that information in a list of
named conditions. The example adds `status.condition("Ready")` so a caller
can look up that entry directly.

Where should the lookup live? In Setpoint 0.1.1, `src/model.rs` defines
`Status` and already finds a condition by name when updating it. The crate
root, `src/lib.rs`, exposes `Status` to callers. Adding the method to
`Status` in the model makes it available through the existing public API.
The demo inspects both components and records `setpoint.model` as the owner
before editing. [Setpoint model source](https://docs.rs/crate/setpoint/0.1.1/source/src/model.rs)

The new lookup passes its Rust test. The demo then deliberately adds an
`@locus` comment to `src/lib.rs` and a matching entry in the map saying the
API also owns condition matching. Locus reports `split_responsibility`
because two components claim the same job. Removing the extra claim makes
the architectural check pass with the lookup still in the model.

To try it, run this from the extracted **Locus** directory. The script works
on a temporary copy of the published Setpoint crate. [Walkthrough and recorded output](examples/README.md#setpoint)

```sh
sh examples/setpoint-placement/run.sh
```

## What the preview checks

- Ownership checks compare declared responsibility text. Reworded duplicates
  and copied logic inside an attributed file can pass.
- A placement can change as you learn. Amendments keep the earlier revisions,
  the reason, and whether implementation had already started.
- Locus checks the map and tracked files. Enabling Rust observation adds checks
  for supported dependencies. Use behavioral tests to verify what the code does.

[CLI commands](reference/cli.md) · [Placement format](reference/proposals.md) · [Agent skills](SKILL.md) · [Give feedback](https://github.com/ztripez/locus-preview/issues) · [Apache License 2.0](LICENSE)
