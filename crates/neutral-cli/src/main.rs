// SPDX-License-Identifier: Apache-2.0

//! Host-facing command line for Neutral.
//!
//! This package owns explicit filesystem and process adapters for capture,
//! compile, validate, and format commands. It does not provide inspection,
//! which remains the independent `neutral-probe` responsibility.

use std::io::{self, Write as _};

/// Starts the host-facing Neutral command-line shell.
fn main() {
    if let Err(failure) = neutral_cli::execute_os(std::env::args_os().skip(1)) {
        let mut stderr = io::stderr().lock();
        for message in failure.messages() {
            let _ = writeln!(stderr, "{} {message}", neutral_cli::constants::ERROR);
        }
        std::process::exit(i32::from(failure.class().code()));
    }
}
