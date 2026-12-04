//! The binary as it is started.

use std::process::Command;

#[test]
fn it_starts_and_succeeds() {
    let status = Command::new(env!("CARGO_BIN_EXE_reef"))
        .status()
        .expect("the binary starts");
    assert!(status.success());
}
