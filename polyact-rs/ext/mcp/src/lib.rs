// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_core::config::Config;
use polyact_extension_api::ExtensionFuture;
use polyact_extension_api::ExtensionRegistryBuilder;
use polyact_extension_api::McpServerContribution;
use polyact_extension_api::McpServerContributionContext;
use polyact_extension_api::McpServerContributor;
use polyact_mcp::POLYACT_APPS_MCP_SERVER_NAME;
use polyact_mcp::hosted_plugin_runtime_mcp_server_config;

mod catalog_observability;
mod cloud_plugin;
mod plugin;
mod plugin_contributor;
mod plugin_contributor_state;
mod plugin_providers;
mod stream_manager;

pub use polyact_core_plugins::PluginListQuery;
pub use polyact_core_plugins::PluginProvider;
pub use polyact_core_plugins::PluginProviderError;
pub use polyact_core_plugins::PluginProviderFuture;
pub use polyact_core_plugins::PluginProviderResult;
pub use plugin_contributor::install_plugin_providers;
pub use plugin_contributor::install_plugins;
pub use plugin_contributor_state::PluginsThreadState;
pub use plugin_providers::PluginProviders;
pub use stream_manager::McpEventStreamManager;
pub use stream_manager::McpEventStreamUpdate;

struct HostedPluginRuntimeExtension;

impl McpServerContributor<Config> for HostedPluginRuntimeExtension {
    fn id(&self) -> &'static str {
        "hosted_plugin_runtime"
    }

    fn contribute<'a>(
        &'a self,
        context: McpServerContributionContext<'a, Config>,
    ) -> ExtensionFuture<'a, Vec<McpServerContribution>> {
        Box::pin(async move {
            let config = context.config();
            let name = POLYACT_APPS_MCP_SERVER_NAME.to_string();
            if !config.features.enabled(polyact_features::Feature::Apps) {
                return vec![McpServerContribution::Remove { name }];
            }

            vec![McpServerContribution::HostedApps {
                config: Box::new(hosted_plugin_runtime_mcp_server_config(
                    &config.chatgpt_base_url,
                    config.apps_mcp_product_sku.as_deref(),
                    context.originator(),
                )),
                protocol_mode: None,
                request_hook: None,
                auth_provider: None,
            }]
        })
    }
}

pub fn install(builder: &mut ExtensionRegistryBuilder<Config>) {
    builder.mcp_server_contributor(std::sync::Arc::new(HostedPluginRuntimeExtension));
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
