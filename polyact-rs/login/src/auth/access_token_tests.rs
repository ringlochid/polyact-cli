// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::*;

#[test]
fn classifies_personal_access_tokens_by_prefix() {
    assert!(matches!(
        classify_polyact_access_token("at-example"),
        PolyActAccessToken::PersonalAccessToken("at-example")
    ));
    assert!(matches!(
        classify_polyact_access_token("header.payload.signature"),
        PolyActAccessToken::AgentIdentityJwt("header.payload.signature")
    ));
}
