# Locus 0.1.0-rc.2

This public preview gives coding agents a source-anchored architectural map,
requires a recorded ownership plan for gated work, and checks completed changes
against that plan.

## Install

Download `locus-0.1.0-rc.2.tar.gz`, extract it, and run `sh scripts/install.sh`
from the extracted directory with Cargo on your path. The installer builds
from `Cargo.lock` and installs the CLI, skills, and references. The exercised
platform is x86-64 Linux with Rust 1.100.0. [Installation instructions](https://github.com/ztripez/locus-preview/blob/v0.1.0-rc.2/README.md#install-the-linux-preview)

## Try a placement on Setpoint

From the extracted archive, run `sh examples/setpoint-placement/run.sh`. The
replay downloads the published Setpoint 0.1.1 crate and supplies a four-file
contract. Setpoint's model already matches status conditions by type. The
example records that owner and adds a read-only lookup. Its Rust test passes
for a present and an absent condition. Declaring the same responsibility on
the public API makes closeout exit 1 with `split_responsibility`. Removing the
duplicate lets the original placement complete with zero findings. [Worked example](https://github.com/ztripez/locus-preview/blob/v0.1.0-rc.2/README.md#daily-workflow)

## Preview limits

- Responsibility matching uses declared text. Reworded duplicates and copied
  logic inside an attributed file can pass.
- Amendments require a reason and preserve prior revisions. The record marks
  amendments made after implementation started.
- Checks cover declarations, tracked inputs, and supported Rust dependency
  observations when enabled. Overall behavioral conformance remains unverified.

Feedback from a real change is welcome, especially where inspecting the map or
recording the placement changed what you did. [Share feedback](https://github.com/ztripez/locus-preview/issues)
