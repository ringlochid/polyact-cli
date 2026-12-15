// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
const PERSONAL_ACCESS_TOKEN_PREFIX: &str = "at-";

pub(super) enum PolyActAccessToken<'a> {
    PersonalAccessToken(&'a str),
    AgentIdentityJwt(&'a str),
}

pub(super) fn classify_polyact_access_token(access_token: &str) -> PolyActAccessToken<'_> {
    if access_token.starts_with(PERSONAL_ACCESS_TOKEN_PREFIX) {
        PolyActAccessToken::PersonalAccessToken(access_token)
    } else {
        PolyActAccessToken::AgentIdentityJwt(access_token)
    }
}

#[cfg(test)]
#[path = "access_token_tests.rs"]
mod tests;
