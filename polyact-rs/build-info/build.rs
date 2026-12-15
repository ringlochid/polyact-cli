// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Embed the compilation target, including its architecture and ABI.

fn main() -> Result<(), std::env::VarError> {
    let target = std::env::var("TARGET")?;
    println!("cargo:rustc-env=POLYACT_BUILD_TARGET={target}");
    println!("cargo:rerun-if-changed=build.rs");
    Ok(())
}
