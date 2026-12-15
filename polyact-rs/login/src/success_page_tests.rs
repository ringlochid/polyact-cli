// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use base64::Engine;
use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

#[test]
fn compose_success_url_uses_local_page_by_default() {
    let LoginSuccessRedirect::Local(url) = compose_success_url(
        /*port*/ 1455,
        DEFAULT_ISSUER,
        "e30.eyJodHRwczovL2FwaS5vcGVuYWkuY29tL2F1dGgiOnt9fQ.sig",
        /*codex_streamlined_login*/ false,
        &LoginSuccessPage::default(),
    ) else {
        panic!("expected local success redirect");
    };
    let url = Url::parse(&url).expect("success URL should parse");

    assert_eq!(url.as_str(), "http://127.0.0.1:1455/success");
    assert_eq!(url.path(), "/success");
    assert_eq!(
        url.query_pairs()
            .find(|(key, _)| key == "codex_streamlined_login"),
        None
    );
}

#[test]
fn compose_success_url_uses_streamlined_local_page_when_requested() {
    let LoginSuccessRedirect::Local(url) = compose_success_url(
        /*port*/ 1455,
        DEFAULT_ISSUER,
        "e30.eyJodHRwczovL2FwaS5vcGVuYWkuY29tL2F1dGgiOnt9fQ.sig",
        /*codex_streamlined_login*/ true,
        &LoginSuccessPage::default(),
    ) else {
        panic!("expected local success redirect");
    };
    let url = Url::parse(&url).expect("success URL should parse");
    assert_eq!(url.query(), Some("codex_streamlined_login=true"));

    assert_eq!(
        url.query_pairs()
            .find(|(key, _)| key == "codex_streamlined_login")
            .map(|(_, value)| value.into_owned()),
        Some("true".to_string())
    );
}

#[test]
fn compose_success_url_uses_hosted_page_when_requested() {
    assert_eq!(
        compose_success_url(
            /*port*/ 1455,
            DEFAULT_ISSUER,
            "e30.eyJodHRwczovL2FwaS5vcGVuYWkuY29tL2F1dGgiOnt9fQ.sig",
            /*codex_streamlined_login*/ false,
            &LoginSuccessPage::Hosted {
                url: Url::parse(POLYACT_OPEN_APP_URL).expect("open app URL should parse"),
                app_brand: LoginSuccessPageBrand::Chatgpt,
            },
        ),
        LoginSuccessRedirect::Hosted(
            "https://chatgpt.com/codex/open-app?source=login&app_brand=chatgpt".to_string()
        )
    );
}

#[test]
fn compose_success_url_keeps_setup_on_local_page() {
    let encode = |bytes: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let payload = encode(
        serde_json::to_string(&json!({
            "https://api.openai.com/auth": {
                "completed_platform_onboarding": false,
                "is_org_owner": true,
                "organization_id": "org_123",
                "project_id": "proj_123",
            }
        }))
        .expect("payload should serialize")
        .as_bytes(),
    );
    let id_token = format!("e30.{payload}.sig");
    let LoginSuccessRedirect::Local(url) = compose_success_url(
        /*port*/ 1455,
        DEFAULT_ISSUER,
        &id_token,
        /*codex_streamlined_login*/ true,
        &LoginSuccessPage::Hosted {
            url: Url::parse(POLYACT_OPEN_APP_URL).expect("open app URL should parse"),
            app_brand: LoginSuccessPageBrand::PolyAct,
        },
    ) else {
        panic!("expected local success redirect");
    };
    let url = Url::parse(&url).expect("success URL should parse");

    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert_eq!(url.query_pairs().map(|(key, _)| key.into_owned()).collect::<Vec<_>>(),
        ["needs_setup", "platform_url", "codex_streamlined_login"]);
    for private in [&id_token[..], "org_123", "proj_123"] {
        assert!(!url.as_str().contains(private));
    }
    assert_eq!(url.path(), "/success");
    assert_eq!(
        url.query_pairs()
            .find(|(key, _)| key == "needs_setup")
            .map(|(_, value)| value.into_owned()),
        Some("true".to_string())
    );
}

#[test]
fn local_pages_leave_credentials_out_of_organization_setup() {
    for page in [include_str!("assets/success.html"), include_str!("assets/success_legacy.html")] {
        assert!(page.contains("window.history.replaceState"));
        assert!(page.contains("https://platform.openai.com/org-setup"));
        assert!(page.contains("https://platform.api.openai.org/org-setup"));
        assert!(page.contains("rel=\"noreferrer\""));
        for sensitive in ["id_token", "access_token", "refresh_token", "org_id", "project_id", "plan_type"] {
            assert!(!page.contains(sensitive), "{sensitive}");
        }
    }
}
