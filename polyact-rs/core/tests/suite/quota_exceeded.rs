// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use anyhow::Result;
use polyact_core::TurnInputRequest;
use polyact_protocol::protocol::PolyActErrorInfo;
use polyact_protocol::protocol::EventMsg;
use polyact_protocol::user_input::UserInput;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::mount_sse_once;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_polyact::test_polyact;
use core_test_support::wait_for_event;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test_case::test_case("insufficient_quota", PolyActErrorInfo::UsageLimitExceeded, "Quota exceeded. Check your plan and billing details."; "quota")]
#[test_case::test_case("credit_balance_exhausted", PolyActErrorInfo::UsageLimitExceeded, "Quota exceeded. Check your plan and billing details."; "credit_balance")]
#[test_case::test_case("api_key_spend_limit_exceeded", PolyActErrorInfo::ApiKeySpendLimitExceeded, "Your API key has reached its spend limit."; "api_key_spend_limit")]
#[test_case::test_case("organization_spend_limit_exceeded", PolyActErrorInfo::OrganizationSpendLimitExceeded, "Your API organization has reached its spend limit."; "organization_spend_limit")]
#[test_case::test_case("project_spend_limit_exceeded", PolyActErrorInfo::ProjectSpendLimitExceeded, "Your API project has reached its spend limit."; "project_spend_limit")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quota_exceeded_emits_single_error_event(
    code: &str,
    expected: PolyActErrorInfo,
    expected_message: &str,
) -> Result<()> {
    skip_if_no_network!(Ok(()));

    let server = start_mock_server().await;
    let mut builder = test_polyact();

    mount_sse_once(
        &server,
        sse(vec![
            ev_response_created("resp-1"),
            json!({
                "type": "response.failed",
                "response": {
                    "id": "resp-1",
                    "error": {
                        "code": code,
                        "message": "You exceeded your current quota, please check your plan and billing details."
                    }
                }
            }),
        ]),
    )
    .await;

    let test = builder.build_with_auto_env(&server).await?;

    test.polyact
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "quota?".into(),
            text_elements: Vec::new(),
        }]))
        .await?;

    let mut error_events = 0;

    loop {
        let event = wait_for_event(&test.polyact, |_| true).await;

        match event {
            EventMsg::Error(err) => {
                error_events += 1;
                assert_eq!(err.message, expected_message);
                assert_eq!(err.polyact_error_info, Some(expected.clone()));
            }
            EventMsg::TurnComplete(_) => break,
            _ => {}
        }
    }

    assert_eq!(error_events, 1, "expected exactly one PolyAct:Error event");
    let requests = server.received_requests().await.expect("recorded requests");
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.url.path().ends_with("/responses"))
            .count(),
        1
    );

    Ok(())
}
