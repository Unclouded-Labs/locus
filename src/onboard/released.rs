//! @locus component: locus.cli

//! Revisions of the guidance installed by releases that wrote no manifest: ee96726 and
//! 9906ff4 (0.1.0-rc.1). Each hash is `locus::learning::fingerprint` of the released bytes.

/// Bundled file and the revision a release installed.
pub(super) const FILES: &[(&str, &str)] = &[
    ("knowledge/authority.md", "40f9712b5a57b2ac"),
    ("knowledge/behaviour.md", "b88a9adae96b62eb"),
    ("knowledge/boundaries.md", "089499473b522f25"),
    ("knowledge/composition.md", "3b01e799b7c4ebe6"),
    ("knowledge/contracts.md", "70113f759263efdf"),
    ("knowledge/coupling.md", "495fbe5dbf8da9bc"),
    ("knowledge/evolution.md", "8374f793d468f9ff"),
    ("knowledge/failure.md", "5ea14613f91c1583"),
    ("knowledge/lifecycle.md", "bf315991d1392b90"),
    ("knowledge/ownership.md", "16d277db144841c9"),
    ("knowledge/resources.md", "444cad24b9cbfac7"),
    ("knowledge/state.md", "b3d6202be8ebf8e7"),
    ("knowledge/trade-offs.md", "fc2a180812b03bc3"),
    ("reference/annotations.md", "43178d661ce445d5"),
    ("reference/annotations.md", "5bd3bf945715d04a"),
    ("reference/cli.md", "69ad0320488d4c91"),
    ("reference/cli.md", "8362d3591ee9b8eb"),
    ("reference/contracts.md", "5ff80225704109da"),
    ("reference/policies.md", "76f27ead24059644"),
    ("reference/policies.md", "c12e8eab824c1865"),
    ("reference/proposals.md", "0d24533ab61f169a"),
    ("reference/skills.md", "f16fe78ef282701c"),
    ("skills/locus-annotate/SKILL.md", "4709ea7f20798a83"),
    ("skills/locus-annotate/SKILL.md", "ebffb9a536e44a4d"),
    ("skills/locus-critique/SKILL.md", "1bcf9c187d9255ea"),
    ("skills/locus-critique/SKILL.md", "d228236c20a7475c"),
    ("skills/locus-design/SKILL.md", "5e3f7cb5cc4fc91e"),
    ("skills/locus-discover/SKILL.md", "655dd9a15ea9fe35"),
    ("skills/locus-evolve/SKILL.md", "221a66694439a210"),
    ("skills/locus-verify/SKILL.md", "0b73262e2655a794"),
    ("skills/locus-verify/SKILL.md", "bb60ab3b4c1be3b3"),
    ("skills/locus/SKILL.md", "84b7aa59a00f1132"),
    ("skills/locus/SKILL.md", "a22b215b566afed9"),
];

/// The AGENTS.md block of 9906ff4, from marker to marker. ee96726 wrote none.
pub(super) const AGENTS_BLOCK: &str = "14e7260dc62d0e16";
