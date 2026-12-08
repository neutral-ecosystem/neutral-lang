// SPDX-License-Identifier: Apache-2.0

//! Tests the standalone probe command boundary.

use super::run;
use std::ffi::OsString;

#[test]
/// Verifies that the probe accepts its help flag.
fn smoke_probe_accepts_help() {
    assert!(run(["--help".into()]).is_ok());
}

#[test]
/// Verifies that the probe rejects a missing artifact.
fn package_shell_probe_rejects_empty_arguments() {
    assert!(run(Vec::new()).is_err());
}

#[test]
/// Verifies that the probe reports an unreadable artifact without panicking.
fn package_shell_probe_rejects_an_unreadable_artifact() {
    assert!(run(["definitely-missing-neutral-artifact.nir".into()]).is_err());
}

#[test]
/// Rejects invalid option lists at the command boundary.
fn probe_parses_version_and_rejects_malformed_option_lists() {
    assert!(run(["--version".into()]).is_ok());
    for arguments in [
        vec!["--root"],
        vec!["--json", "--json", "artifact.nir"],
        vec!["--unknown", "artifact.nir"],
        vec!["artifact-a.nir", "artifact-b.nir"],
    ] {
        assert!(run(arguments.into_iter().map(OsString::from)).is_err());
    }
    assert_eq!(
        run(["--root".into(), "--json".into(), "artifact.nir".into()]),
        Err("--root requires module::declaration".to_owned())
    );
}
