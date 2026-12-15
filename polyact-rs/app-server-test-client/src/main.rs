// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use anyhow::Result;
use tokio::runtime::Builder;

fn main() -> Result<()> {
    let runtime = Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(polyact_app_server_test_client::run())
}
