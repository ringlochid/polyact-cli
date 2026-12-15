// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use clap::Parser;
use polyact_responses_api_proxy::Args as ResponsesApiProxyArgs;

#[ctor::ctor]
fn pre_main() {
    polyact_process_hardening::pre_main_hardening();
}

pub fn main() -> anyhow::Result<()> {
    let args = ResponsesApiProxyArgs::parse();
    polyact_responses_api_proxy::run_main(args)
}
