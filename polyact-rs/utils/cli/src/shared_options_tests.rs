// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Tests shared command-line option inheritance.

use super::SharedCliOptions;
use clap::Parser;

#[test]
fn image_paths_leave_the_prompt_as_a_positional_argument() {
    #[derive(Parser)]
    struct Args {
        #[command(flatten)]
        shared: SharedCliOptions,
        prompt: String,
    }
    let args = Args::try_parse_from([
        "polyact",
        "-i",
        "one.png,two.png",
        "--image",
        "third image.png",
        "请看这三张图",
    ])
    .unwrap();
    assert_eq!(args.prompt, "请看这三张图");
    assert_eq!(
        args.shared.images,
        ["one.png", "two.png", "third image.png"].map(std::path::PathBuf::from)
    );
}

#[test]
fn inherits_worktree_from_root_without_clearing_subcommand_choice() {
    let mut options = SharedCliOptions::default();
    let root = SharedCliOptions {
        worktree: true,
        ..Default::default()
    };
    options.inherit_exec_root_options(&root);
    assert!(options.worktree);

    options.inherit_exec_root_options(&SharedCliOptions::default());
    assert!(options.worktree);
}

#[test]
fn applies_worktree_subcommand_override_without_clearing_root_choice() {
    let mut options = SharedCliOptions::default();
    options.apply_subcommand_overrides(SharedCliOptions {
        worktree: true,
        ..Default::default()
    });
    assert!(options.worktree);

    options.apply_subcommand_overrides(SharedCliOptions::default());
    assert!(options.worktree);
}
