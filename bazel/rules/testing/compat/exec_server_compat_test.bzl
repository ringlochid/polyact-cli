# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Bazel coverage for app-server and exec-server release compatibility."""

load("//:defs.bzl", "workspace_root_test")

def exec_server_compat_test(
        name,
        comparison_binary = None,
        current_binary = "//polyact-rs/cli:polyact",
        release = None,
        tags = []):
    """Tests both executor directions against another PolyAct build or release.

    Args:
        name: Name of the generated compatibility test target.
        comparison_binary: Built PolyAct executable to compare with the current build.
        current_binary: Built PolyAct executable representing the current version.
        release: External release repository exposing `:polyact` and `:package`.
        tags: Additional Bazel tags for the generated test target.
    """
    if (comparison_binary == None) == (release == None):
        fail("exactly one of comparison_binary and release must be set")

    comparison = comparison_binary if release == None else release + "//:polyact"
    data = [] if release == None else [release + "//:package"]
    comparison_alias = name + "-comparison-binary"
    native.alias(
        name = comparison_alias,
        actual = comparison,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )

    workspace_root_test(
        name = name,
        args = ["--test-threads=1"],
        data = data,
        runfile_env = {
            "//polyact-rs/bwrap:bwrap": "CARGO_BIN_EXE_bwrap",
            current_binary: "POLYACT_TEST_CURRENT_POLYACT",
            ":" + comparison_alias: "POLYACT_TEST_RELEASED_POLYACT",
        },
        tags = ["no-sandbox"] + tags,
        target_compatible_with = [
            "@platforms//cpu:x86_64",
            "@platforms//os:linux",
        ],
        test_bin = "//bazel/rules/testing/compat:exec-server-compat-test-bin",
        workspace_root_marker = "//polyact-rs/utils/cargo-bin:repo_root.marker",
    )
