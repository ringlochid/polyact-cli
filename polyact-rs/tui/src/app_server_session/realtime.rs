// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! App-server signaling for TUI-owned realtime WebRTC sessions.

use super::AppServerSession;
use polyact_app_server_protocol::ClientRequest;
use polyact_app_server_protocol::ThreadRealtimeAppendSpeechParams;
use polyact_app_server_protocol::ThreadRealtimeAppendSpeechResponse;
use polyact_app_server_protocol::ThreadRealtimeStartParams;
use polyact_app_server_protocol::ThreadRealtimeStartResponse;
use polyact_app_server_protocol::ThreadRealtimeStartTransport;
use polyact_app_server_protocol::ThreadRealtimeStopParams;
use polyact_app_server_protocol::ThreadRealtimeStopResponse;
use polyact_protocol::ThreadId;
use polyact_protocol::protocol::RealtimeConversationVersion;
use polyact_protocol::protocol::RealtimeOutputModality;
use color_eyre::eyre::Result;
use color_eyre::eyre::WrapErr;
use uuid::Uuid;

impl AppServerSession {
    pub(crate) async fn thread_realtime_start(
        &mut self,
        thread_id: ThreadId,
        call_id: String,
        voice_session_id: Uuid,
    ) -> Result<()> {
        let request_id = self.next_request_id();
        let _: ThreadRealtimeStartResponse = self
            .request_handle
            .request_typed(ClientRequest::ThreadRealtimeStart {
                request_id,
                params: ThreadRealtimeStartParams {
                    thread_id: thread_id.to_string(),
                    client_managed_handoffs: Some(true),
                    delegation_ack_filler: None,
                    flush_transcript_tail_on_session_end: None,
                    polyact_responses_as_items: None,
                    polyact_response_item_prefix: None,
                    polyact_response_handoff_mode: None,
                    backend_reasoning_status: false,
                    polyact_response_handoff_channel_prefixes: None,
                    model: None,
                    output_modality: RealtimeOutputModality::Audio,
                    include_startup_context: Some(false),
                    initial_items: None,
                    realtime_start_instructions: None,
                    realtime_end_instructions: None,
                    prompt: None,
                    realtime_session_id: Some(call_id.clone()),
                    voice_session_id: Some(voice_session_id.to_string()),
                    transport: Some(ThreadRealtimeStartTransport::ExistingCall {
                        // The TUI owns the peer connection and has already negotiated this call.
                        call_id,
                    }),
                    version: Some(RealtimeConversationVersion::V3),
                },
            })
            .await
            .wrap_err("thread/realtime/start failed in TUI")?;
        Ok(())
    }

    pub(crate) async fn thread_realtime_stop(&mut self, thread_id: ThreadId) -> Result<()> {
        let request_id = self.next_request_id();
        let _: ThreadRealtimeStopResponse = self
            .request_handle
            .request_typed(ClientRequest::ThreadRealtimeStop {
                request_id,
                params: ThreadRealtimeStopParams {
                    thread_id: thread_id.to_string(),
                },
            })
            .await
            .wrap_err("thread/realtime/stop failed in TUI")?;
        Ok(())
    }

    pub(crate) async fn thread_realtime_append_speech(
        &mut self,
        thread_id: ThreadId,
        text: String,
    ) -> Result<()> {
        let request_id = self.next_request_id();
        let _: ThreadRealtimeAppendSpeechResponse = self
            .request_handle
            .request_typed(ClientRequest::ThreadRealtimeAppendSpeech {
                request_id,
                params: ThreadRealtimeAppendSpeechParams {
                    thread_id: thread_id.to_string(),
                    text,
                },
            })
            .await
            .wrap_err("thread/realtime/appendSpeech failed in TUI")?;
        Ok(())
    }
}
