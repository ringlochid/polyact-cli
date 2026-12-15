> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# polyact_file_search

Fast fuzzy file search tool for PolyAct.

Uses <https://crates.io/crates/ignore> under the hood (which is what `ripgrep` uses) to traverse a directory (while honoring `.gitignore`, etc.) to produce the list of files to search and then uses <https://crates.io/crates/nucleo-matcher> to fuzzy-match the user supplied `PATTERN` against the corpus.
