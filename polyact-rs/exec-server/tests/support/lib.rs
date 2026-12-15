// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_exec_server::EnvironmentManager;
use polyact_http_client::HttpClientFactory;
use polyact_http_client::OutboundProxyPolicy;

pub mod relay;

/// Builds a manager without environments using the legacy outbound HTTP policy.
pub fn environment_manager_without_environments() -> EnvironmentManager {
    EnvironmentManager::without_environments(HttpClientFactory::new(
        OutboundProxyPolicy::ReqwestDefault,
    ))
}
