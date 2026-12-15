// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#![allow(clippy::expect_used)]

use std::process::Command;

use divan::Bencher;

fn main() {
    divan::main();
}

/// Exercises the Bazel-backed end-to-end benchmark path with a cheap,
/// deterministic PolyAct invocation. Richer scenarios can add separate
/// benchmark binaries without making the shared harness depend on them.
#[divan::bench(sample_count = 20, sample_size = 1)]
fn polyact_help(bencher: Bencher) {
    let polyact = polyact_utils_cargo_bin::cargo_bin("polyact")
        .expect("polyact binary should be available through Bazel runfiles");

    bencher.bench_local(move || {
        let output = Command::new(&polyact)
            .arg("--help")
            .output()
            .expect("polyact --help should run");
        assert!(output.status.success(), "polyact --help should succeed");
    });
}
