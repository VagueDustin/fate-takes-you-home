// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Compiles the interface, and gives the program its icon, its version and its manifest.

use std::path::Path;

const ICON: &str = "../../src/FateTakesYouHome/Assets/Icons/app.ico";
const MANIFEST: &str = "windows/app.manifest";

fn main() {
    // The fluent style is only a base for the few built-in widgets used; everything on screen is
    // drawn by the components in ui/.
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", config).expect("the interface compiles");
    describe_program();
}

/// What Explorer, Task Manager and Windows itself read from the file without running it.
fn describe_program() {
    for file in [ICON, MANIFEST] {
        assert!(Path::new(file).exists(), "{file} is missing");
        println!("cargo::rerun-if-changed={file}");
    }
    // The numbers come from the package's own version, which leaves out a suffix like "-dev". The
    // text beside them keeps it.
    let mut program = winresource::WindowsResource::new();
    program
        .set_icon(ICON)
        .set_manifest_file(MANIFEST)
        // English, United Kingdom.
        .set_language(0x0809)
        .set("ProductName", "Fate Takes You Home")
        // The name Task Manager shows.
        .set("FileDescription", "Fate Takes You Home")
        .set("CompanyName", "VagueDustin Enterprises")
        .set("LegalCopyright", "Copyright © 2026 VagueDustin Enterprises")
        .set("FileVersion", env!("CARGO_PKG_VERSION"))
        .set("ProductVersion", env!("CARGO_PKG_VERSION"));
    program.compile().expect("the resource compiler runs");
}
