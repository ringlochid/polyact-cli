// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Measures published cloud and V2 executor plugin catalogs, excluding cached reads.

use polyact_core_plugins::PluginCatalog;
use polyact_extension_api::ExtensionMetrics;
use polyact_extension_api::record_catalog_entries;

pub(crate) fn record_catalog(
    metrics: Option<&dyn ExtensionMetrics>,
    stage: &'static str,
    catalog: &PluginCatalog,
) {
    record_catalog_entries(
        metrics,
        "polyact.plugins.catalog.entries",
        stage,
        catalog.entries.len(),
        catalog.is_partial,
        catalog.warnings.len(),
    );
}
