//! Generated with the pinned pi-ai package. Native requests never launch Node
//! or initialize this directory. Only trusted entries can select key names.
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Provider {
    keys: Vec<String>,
    windows: HashMap<String, i64>,
    #[serde(rename = "textOnly")]
    text_only: HashSet<String>,
}

static CATALOG: LazyLock<HashMap<String, Provider>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../pi-models.json")).expect("generated Pi model catalog")
});

pub struct Route<'a> {
    pub provider: &'a str,
    pub model: &'a str,
    pub keys: &'static [String],
    pub window: i64,
    pub accepts_images: bool,
    pub catalogued: bool,
}

pub fn route(slug: &str) -> Option<Route<'_>> {
    let (provider, model) = slug.strip_prefix("pi/")?.split_once('/')?;
    if model.is_empty() || model.chars().any(char::is_whitespace) {
        return None;
    }
    if provider == "chat" {
        static CHAT: LazyLock<[String; 1]> = LazyLock::new(|| ["POLYACT_PI_CHAT_API_KEY".into()]);
        return Some(Route {
            provider,
            model,
            keys: &*CHAT,
            window: 128_000,
            accepts_images: true,
            catalogued: false,
        });
    }
    let entry = CATALOG.get(provider)?;
    let custom = matches!(provider, "google" | "anthropic");
    let window = entry
        .windows
        .get(model)
        .copied()
        .or(custom.then_some(128_000))?;
    Some(Route {
        provider,
        model,
        keys: &entry.keys,
        window,
        accepts_images: !entry.text_only.contains(model),
        catalogued: entry.windows.contains_key(model),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pi_catalog_matches_routes_and_never_requests_native_secrets() {
        assert_eq!(CATALOG.len(), 41);
        assert_eq!(
            CATALOG.values().map(|p| p.windows.len()).sum::<usize>(),
            1678
        );
        assert_eq!(
            CATALOG.values().map(|p| p.text_only.len()).sum::<usize>(),
            366
        );
        for (provider, entry) in CATALOG.iter() {
            assert!(
                entry
                    .text_only
                    .iter()
                    .all(|id| entry.windows.contains_key(id))
            );
            assert!(!entry.keys.is_empty());
            for key in &entry.keys {
                assert!(
                    polyact_protocol::shell_environment::is_pi_credential_env_var(key),
                    "Pi provider {provider} needs a shell credential filter for {key}"
                );
            }
            assert!(entry.keys.iter().all(|k| !matches!(
                k.as_str(),
                "OPENAI_API_KEY" | "POLYACT_API_KEY" | "ANTHROPIC_OAUTH_TOKEN"
            )));
            for (model, window) in &entry.windows {
                let slug = format!("pi/{provider}/{model}");
                let matched = route(&slug).unwrap();
                assert!(matched.catalogued);
                assert_eq!(matched.window, *window);
                assert_eq!(matched.accepts_images, !entry.text_only.contains(model));
            }
        }
        assert!(route("pi/google-ai-ultra/gemini").is_none());
        assert!(route("pi/openai-codex/gpt-5").is_none());
        assert!(route("pi/deepseek/unknown").is_none());
        assert_eq!(
            route("pi/openrouter/deepseek/deepseek-chat").unwrap().model,
            "deepseek/deepseek-chat"
        );
    }
}
