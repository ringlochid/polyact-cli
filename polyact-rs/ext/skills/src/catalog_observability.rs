// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Measures published skill catalogs, excluding cached reads.

use crate::catalog::SkillCatalog;
use polyact_extension_api::ExtensionMetrics;
use polyact_extension_api::record_catalog_entries;

pub(crate) fn record_catalog(
    metrics: Option<&dyn ExtensionMetrics>,
    stage: &'static str,
    catalog: &SkillCatalog,
) {
    record_catalog_entries(
        metrics,
        "polyact.skills.catalog.entries",
        stage,
        catalog.entries.len(),
        catalog.is_partial,
        catalog.warnings.len(),
    );
}
