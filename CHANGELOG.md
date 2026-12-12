# Locus 0.1.0-rc.3

This public preview gives coding agents a source-anchored architectural map,
requires a recorded ownership plan for gated work, and checks completed changes
against that plan.

This release updates the source archive with the current installation guide
and Setpoint walkthrough. The Cargo manifest, download links, and feedback
links now point to Unclouded Labs.

## Install

Download `locus-0.1.0-rc.3.tar.gz`, extract it, and run `sh scripts/install.sh`
from the extracted directory with Cargo on your path. The installer builds
from `Cargo.lock` and installs the CLI, skills, and references. The exercised
platform is x86-64 Linux with Rust 1.100.0. [Installation instructions](README.md#install-the-linux-preview)

## Try a placement on Setpoint

Run `sh examples/setpoint-placement/run.sh` from the extracted Locus archive.
The example adds `status.condition("Ready")` to a temporary copy of Setpoint
0.1.1. Its model already finds conditions by name, so the example records
the model as the owner before adding the lookup. The Rust test passes. When
the public API also declares that it owns condition matching, Locus reports
`split_responsibility`. Removing the duplicate declaration makes the same
placement pass. [Worked example](README.md#an-example-from-setpoint) · [Verification transcript](https://github.com/Unclouded-Labs/locus/releases/download/v0.1.0-rc.3/setpoint-0.1.1-placement.txt)

## Preview limits

- Responsibility matching uses declared text. Reworded duplicates and copied
  logic inside an attributed file can pass.
- Amendments require a reason and preserve prior revisions. The record marks
  amendments made after implementation started.
- Checks cover declarations, tracked inputs, and supported Rust dependency
  observations when enabled. Overall behavioral conformance remains unverified.

Feedback from a real change is welcome, especially where inspecting the map or
recording the placement changed what you did. [Share feedback](https://github.com/Unclouded-Labs/locus/issues)

## Previous release

[0.1.0-rc.2](https://github.com/Unclouded-Labs/locus/releases/tag/v0.1.0-rc.2) introduced the public preview and includes its original source archive and Setpoint verification.
