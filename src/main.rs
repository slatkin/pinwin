//! The `pinwin` binary: a thin facade over the library's command-line
//! entry (add-embed-library DE5). All behaviour lives in the library; this
//! file only hands the process to it.

use std::process::ExitCode;

fn main() -> ExitCode {
    pinwin::binary::cli_main()
}
