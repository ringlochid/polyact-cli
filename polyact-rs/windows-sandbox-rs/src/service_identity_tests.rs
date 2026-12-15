// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::validate_service_family_hint;

#[test]
fn service_routing_accepts_package_families() {
    for family in [
        "OpenAI.PolyAct_3k8sg7r9htsxt",
        "OpenAI.PolyActBeta_jabp31b5fhs74",
    ] {
        assert!(validate_service_family_hint(family).is_ok());
    }
}

#[test]
fn service_routing_rejects_paths_and_malformed_families() {
    for family in [
        "",
        "_3k8sg7r9htsxt",
        "OpenAI.PolyAct_bad",
        "OpenAI.PolyAct_3k8sg7r9htsxt\\child",
        "..\\OpenAI.PolyAct_3k8sg7r9htsxt",
        "OpenAI.PolyAct_extra_3k8sg7r9htsxt",
        "OpenAI.PolyAct\0_3k8sg7r9htsxt",
    ] {
        assert!(validate_service_family_hint(family).is_err(), "{family:?}");
    }
}
