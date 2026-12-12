#!/bin/sh
# @locus component: locus.install
# @locus boundary: distribution
# @locus responsibility: Build and install the CLI and copy the portable skills and references.
# @locus depends: locus.cli
set -eu

if [ "${1:-}" = "--help" ]; then
    printf '%s\n' 'Usage: sh scripts/install.sh' \
        'Build and install Locus and its portable agent skills for the current user.' \
        'LOCUS_PREFIX defaults to ~/.local. LOCUS_SKILLS_DIR defaults to ~/.agents/skills.'
    exit 0
fi
if [ "$#" -ne 0 ]; then
    printf '%s\n' 'Unexpected arguments. See --help.' >&2
    exit 2
fi

project=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
prefix=${LOCUS_PREFIX:-"$HOME/.local"}
skills_dir=${LOCUS_SKILLS_DIR:-"$HOME/.agents/skills"}
bundle="$skills_dir/locus-suite"
if [ -e "$bundle" ] && [ ! -f "$bundle/.locus-install" ]; then
    printf 'Skill bundle path already exists: %s\n' "$bundle" >&2
    exit 1
fi

cargo install --locked --force --path "$project" --root "$prefix"
mkdir -p "$bundle"
touch "$bundle/.locus-install"
for directory in skills knowledge reference; do
    mkdir -p "$bundle/$directory"
    cp -R "$project/$directory/." "$bundle/$directory/"
done
printf 'CLI: %s/bin/locus\nSkills: %s\n' "$prefix" "$bundle/skills"
printf '%s\n' 'Ensure the bin directory is on PATH and start a fresh agent session.'
