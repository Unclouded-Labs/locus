//! @locus component: locus.install
//! @locus responsibility: Embed the portable skill suite in the CLI for offline project onboarding.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn main() -> io::Result<()> {
    let out =
        env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("Cargo did not set OUT_DIR"))?;
    let mut files = Vec::new();
    for directory in ["skills", "knowledge", "reference"] {
        println!("cargo:rerun-if-changed={directory}");
        collect_markdown(Path::new(directory), &mut files)?;
    }
    files.sort();

    let mut bundle = fs::File::create(PathBuf::from(out).join("onboarding_bundle.rs"))?;
    writeln!(bundle, "&[")?;
    for file in files {
        let relative = file
            .to_str()
            .ok_or_else(|| io::Error::other("The onboarding bundle requires UTF-8 paths"))?
            .replace(std::path::MAIN_SEPARATOR, "/");
        writeln!(
            bundle,
            "    ({relative:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {relative:?}))),"
        )?;
    }
    writeln!(bundle, "]")
}

fn collect_markdown(directory: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect_markdown(&path, files)?;
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    Ok(())
}
