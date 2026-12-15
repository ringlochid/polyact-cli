// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::*;
use polyact_protocol::error::PolyActErrorDetails;

pub(super) fn environment_selection_error(err: PolyActErr) -> JSONRPCErrorError {
    match err.details() {
        PolyActErrorDetails::InvalidRequest(message) => invalid_request(message.clone()),
        _ => internal_error(format!("failed to validate environment selections: {err}")),
    }
}
