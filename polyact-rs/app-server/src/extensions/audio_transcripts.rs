// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Local threads transcribe fresh inline recordings at admission. The backend
//! client and credentials are scoped to one item and never retained for replay.

use std::sync::Arc;
use std::time::Duration;

use polyact_backend_client::Client;
use polyact_core::config::Config;
use polyact_core::context::AudioTranscriber;
use polyact_core::context::AudioTranscriptContext;
use polyact_core::context::AudioTranscriptProvider;
use polyact_extension_api::ExtensionFuture;
use polyact_extension_api::ThreadLifecycleContributor;
use polyact_extension_api::ThreadStartInput;
use polyact_features::Feature;
use polyact_login::PolyActAuth;
use polyact_model_provider::provider_uses_first_party_auth_path;
use polyact_utils_audio::PreparedAudio;
use tokio::time::Instant;
use tokio::time::timeout_at;

pub(super) struct LocalAudioTranscripts;

const TRANSCRIPTION_TIMEOUT: Duration = Duration::from_secs(30);

impl ThreadLifecycleContributor<Config> for LocalAudioTranscripts {
    fn on_thread_start<'a>(
        &'a self,
        input: ThreadStartInput<'a, Config>,
    ) -> ExtensionFuture<'a, ()> {
        Box::pin(async move {
            if !input
                .config
                .features
                .enabled(Feature::GuardianAudioTranscription)
            {
                return;
            }
            input.thread_store.get_or_init(|| {
                AudioTranscriptProvider::with_transcriber(|context| Box::pin(prepare(context)))
            });
        })
    }
}

async fn prepare(context: AudioTranscriptContext<'_>) -> Option<AudioTranscriber> {
    // Per-app, link and tool overrides can still invoke Guardian on a manual turn.
    if !context.config.features.enabled(Feature::GuardianApproval)
        || !context
            .config
            .features
            .enabled(Feature::GuardianAudioTranscription)
        || !provider_uses_first_party_auth_path(context.provider.info())
    {
        return None;
    }
    // One deadline covers authorization and all clips. A timeout is a failure,
    // while a backend without ChatGPT credentials is ineligible for capture.
    let deadline = Instant::now() + TRANSCRIPTION_TIMEOUT;
    let connect = async {
        let auth = context
            .provider
            .auth()
            .await
            .filter(PolyActAuth::is_chatgpt_auth)?;
        Some(
            Client::from_auth_with_runtime_without_redirects(
                context.config.chatgpt_backend_url().resolve(&auth),
                &auth,
                context.config.http_client_factory(),
                context.provider.runtime_auth(),
                &Default::default(),
            )
            .await,
        )
    };
    let client = match timeout_at(deadline, connect).await {
        Ok(None) => return None,
        Ok(Some(Ok(client))) => client,
        Ok(Some(Err(_))) | Err(_) => {
            return Some(Box::new(|_, _| Box::pin(std::future::ready(()))));
        }
    };

    Some(Box::new(move |recordings, transcripts| {
        Box::pin(async move {
            for (PreparedAudio { mime, bytes }, slot) in recordings.into_iter().zip(transcripts) {
                if Instant::now() >= deadline {
                    break;
                }
                // Do not log backend errors. They can contain audio or speech.
                let Ok(result) = timeout_at(deadline, client.transcribe_audio(mime, &bytes)).await
                else {
                    break;
                };
                *slot = result.ok().map(Arc::from);
            }
        })
    }))
}
