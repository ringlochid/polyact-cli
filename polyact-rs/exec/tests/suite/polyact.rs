//! Exercise the real exec process and both native sessions. Only Responses
//! traffic is scripted: the worker must read the temporary file itself.

use core_test_support::responses;
use core_test_support::responses::ResponsesRequest;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_function_call;
use core_test_support::responses::ev_response_created;
use core_test_support::responses::sse;
use core_test_support::test_polyact_exec::TestPolyActExecBuilder;
use core_test_support::test_polyact_exec::test_polyact_exec;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;
use std::fs;
use std::time::Duration;
use wiremock::MockServer;

const USER: &str = "Inspect the temporary fixture and report when done.";
const QUESTION: &str = "Read the content of probe.txt.";
const INTENT: &str = "PRIVATE_DISPATCH_INTENT";
const ANSWER: &str = "PRIVATE_WORKER_ANSWER";
const TOOL_OUTPUT: &str = "ONLY_IN_THE_LOCAL_PROBE";
const FINAL: &str = "The fixture was checked.";

fn exec(
    test: &TestPolyActExecBuilder,
    server: &MockServer,
    scheduler: bool,
) -> assert_cmd::Command {
    let mut command = test.cmd_with_server(server);
    // The standalone exec binary accepts the product switch in config.toml.
    // The public --scheduler flags belong to the outer product CLI.
    fs::write(
        test.home_path().join("config.toml"),
        format!("scheduler = {scheduler}\n"),
    )
    .expect("write fixture configuration");
    // This catalog model uses Responses function calls, not the Code Mode
    // wrapper. Pin the feature choices so the fixture speaks that wire format.
    command.timeout(Duration::from_secs(60)).args([
        "--skip-git-repo-check",
        "--color",
        "never",
        "--model",
        "gpt-5.5",
        "-c",
        "features.code_mode=false",
        "-c",
        "features.code_mode_only=false",
        "-c",
        "features.unified_exec=true",
        "-c",
        "features.hooks=false",
        "-c",
        "features.shell_snapshot=false",
        "-c",
        "features.shell_snapshot_v2=false",
    ]);
    command
}

fn dispatch() -> Value {
    ev_function_call(
        "dispatch",
        "send",
        &json!({
            "questions": [{
                "to": "new",
                "text": QUESTION,
                "title": "Inspect fixture",
                "workspace": "main"
            }]
        })
        .to_string(),
    )
}

fn reply(id: &str, text: &str) -> String {
    sse(vec![
        ev_response_created(id),
        ev_assistant_message(&format!("message-{id}"), text),
        ev_completed(id),
    ])
}

fn names(body: &Value) -> Vec<&str> {
    body["tools"]
        .as_array()
        .expect("top-level Responses tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect()
}

fn check_scheduler(request: &ResponsesRequest) {
    assert!(
        request
            .instructions_text()
            .contains("You are the scheduler of PolyAct")
    );
    let body = request.body_json();
    let tools = body["tools"].as_array().expect("scheduler tools");
    let mut advertised = names(&body);
    advertised.sort_unstable();
    assert_eq!(
        advertised,
        ["goals", "mark", "mount", "read", "send", "update_plan"]
    );
    let send = tools
        .iter()
        .find(|tool| tool["name"] == "send")
        .expect("send");
    assert_eq!(send["type"], "function");
    assert_eq!(send["parameters"]["required"], json!(["questions"]));
    assert_eq!(
        send["parameters"]["properties"]["questions"]["items"]["required"],
        json!(["to", "text", "title"])
    );
    assert_eq!(body["parallel_tool_calls"], false);
}

#[cfg(unix)]
async fn round_trip(json_output: bool) -> anyhow::Result<()> {
    let test = test_polyact_exec();
    fs::write(test.cwd_path().join("probe.txt"), TOOL_OUTPUT)?;
    fs::write(test.cwd_path().join("AGENTS.md"), "POLYACT_FIXTURE_RULE")?;
    let server = responses::start_sse_server().await;
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("dispatch-response"),
                ev_assistant_message("intent", &format!("[intent] {INTENT}")),
                dispatch(),
                ev_completed("dispatch-response"),
            ]),
            reply("commit", "[answer] PRIVATE_DISPATCH_END"),
            sse(vec![
                ev_response_created("work"),
                responses::ev_exec_command_call_with_args(
                    "inspect",
                    &json!({
                        "cmd": concat!(
                            "test -z \"${ANTHROPIC_API_KEY+x}${POLYACT_PI_CHAT_API_KEY+x}\" && ",
                            "test -z \"${AWS_SECRET_ACCESS_KEY+x}${HF_TOKEN+x}\" && ",
                            "test \"$FIXTURE_BUILD_TOKEN\" = kept && cat probe.txt"
                        ),
                        "shell": "/bin/sh",
                        "login": false,
                        "yield_time_ms": 10_000
                    }),
                ),
                ev_completed("work"),
            ]),
            reply("report", ANSWER),
            reply(
                "finish",
                &format!("[judgement] PRIVATE_JUDGEMENT\n[to user] {FINAL}"),
            ),
        ],
    )
    .await;

    let last = test.cwd_path().join("last-message.txt");
    let mut command = exec(&test, &server, true);
    command
        .env("ANTHROPIC_API_KEY", "synthetic-provider")
        .env("POLYACT_PI_CHAT_API_KEY", "synthetic-chat")
        .env("AWS_SECRET_ACCESS_KEY", "synthetic-aws")
        .env("HF_TOKEN", "synthetic-hf")
        .env("FIXTURE_BUILD_TOKEN", "kept");
    if json_output {
        command.arg("--json");
    }
    let result = command
        .args(["--sandbox", "danger-full-access"])
        .arg("-o")
        .arg(&last)
        .arg(USER)
        .assert()
        .code(0);
    assert_eq!(fs::read_to_string(&last)?.trim_end(), FINAL);
    let stdout = std::str::from_utf8(&result.get_output().stdout)?;
    let stderr = std::str::from_utf8(&result.get_output().stderr)?;
    let mut root = stderr.to_owned();
    if json_output {
        let events = stdout
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        let mut messages = Vec::new();
        let mut completed = 0;
        let mut worker_state = None;
        for event in &events {
            if event["type"] == "polyact.node.updated" {
                // Details are intentionally inspectable on the node stream.
                let node = &event["node"];
                if node["id"] == "#1" {
                    assert_eq!(node["thread"], "A");
                    worker_state = Some(node);
                }
                continue;
            }
            root.push_str(&event.to_string());
            if event["type"] == "item.completed" && event["item"]["type"] == "agent_message" {
                messages.push(event["item"]["text"].as_str().expect("root agent text"));
            }
            if event["type"] == "turn.completed" {
                completed += 1;
            }
        }
        assert_eq!(messages, [FINAL]);
        assert_eq!(completed, 1);
        let worker = worker_state.expect("worker node");
        assert_eq!(worker["status"], "merged");
        assert_eq!(worker["answer"], ANSWER);
    } else {
        assert_eq!(stdout, format!("{FINAL}\n"));
    }
    for private in [
        INTENT,
        ANSWER,
        QUESTION,
        TOOL_OUTPUT,
        "PRIVATE_DISPATCH_END",
        "PRIVATE_JUDGEMENT",
    ] {
        assert!(
            !root.contains(private),
            "private content appeared in root output: {private}"
        );
    }

    let requests = mock.requests();
    let [dispatch, commit, work, report, finish] = requests.as_slice() else {
        panic!(
            "expected two scheduler wakes and one worker, got {} requests",
            requests.len()
        );
    };
    for request in &requests {
        assert!(request.body_contains_text("POLYACT_FIXTURE_RULE"));
    }
    for request in [dispatch, commit, finish] {
        check_scheduler(request);
        assert!(!request.body_contains_text(TOOL_OUTPUT));
    }
    assert!(dispatch.body_contains_text(USER));
    assert!(!dispatch.body_contains_text(QUESTION));
    assert!(commit.body_contains_text(INTENT));
    assert!(
        commit
            .function_call_output("dispatch")
            .to_string()
            .contains("Question #1 goes to the new thread A")
    );
    for worker in [work, report] {
        assert!(
            worker
                .instructions_text()
                .contains("You are the thread addressed by the question")
        );
        assert!(worker.body_contains_text(QUESTION));
        assert!(!worker.has_function_call("dispatch"));
        let body = worker.body_json();
        let tools = names(&body);
        assert!(
            tools.contains(&"exec_command") && tools.contains(&"mount"),
            "{tools:?}"
        );
        for forbidden in [
            "send",
            "read",
            "mark",
            "goals",
            "spawn_agent",
            "request_user_input",
        ] {
            assert!(!tools.contains(&forbidden), "worker exposed {forbidden}");
        }
    }
    assert!(!work.body_contains_text(TOOL_OUTPUT));
    assert!(
        report
            .function_call_output("inspect")
            .to_string()
            .contains(TOOL_OUTPUT)
    );
    assert!(finish.body_contains_text(ANSWER));
    assert!(!finish.has_function_call("dispatch"));
    assert!(!finish.has_function_call("inspect"));
    let scheduler_key = &dispatch.body_json()["prompt_cache_key"];
    assert!(scheduler_key.is_string());
    assert_eq!(*scheduler_key, finish.body_json()["prompt_cache_key"]);
    assert_ne!(*scheduler_key, work.body_json()["prompt_cache_key"]);
    Ok(())
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worker_reads_fixture_and_only_to_user_reaches_human_output() -> anyhow::Result<()> {
    round_trip(false).await
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worker_completes_inside_a_single_json_root_turn() -> anyhow::Result<()> {
    round_trip(true).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn textless_first_send_is_refused_without_starting_a_worker() -> anyhow::Result<()> {
    let test = test_polyact_exec();
    let server = responses::start_sse_server().await;
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("first"),
                dispatch(),
                ev_completed("first"),
            ]),
            reply("second", "[to user] Please clarify."),
        ],
    )
    .await;
    exec(&test, &server, true)
        .arg(USER)
        .assert()
        .code(0)
        .stdout("Please clarify.\n");
    let requests = mock.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        check_scheduler(request);
    }
    let refusal = requests[1].function_call_output("dispatch").to_string();
    assert!(
        refusal.contains("Nothing was sent. First write your [intent]"),
        "{refusal}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scheduler_rejects_unsatisfied_output_contract_before_sampling() -> anyhow::Result<()> {
    let test = test_polyact_exec();
    let server = responses::start_sse_server().await;
    let path = test.home_path().join("schema.json");
    fs::write(
        &path,
        r#"{"type":"object","properties":{},"additionalProperties":false}"#,
    )?;
    let output = exec(&test, &server, true)
        .arg("--output-schema")
        .arg(&path)
        .arg(USER)
        .output()?;
    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("--no-scheduler"), "{err}");
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| !r.url.path().ends_with("/responses"))
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn single_agent_mode_keeps_plain_text_and_native_tools() -> anyhow::Result<()> {
    let test = test_polyact_exec();
    let server = responses::start_sse_server().await;
    let mock = responses::mount_sse_once(&server, reply("single", "[intent] Plain text.")).await;
    exec(&test, &server, false)
        .arg(USER)
        .assert()
        .code(0)
        .stdout("[intent] Plain text.\n");
    let request = mock.single_request();
    let body = request.body_json();
    let tools = names(&body);
    assert!(tools.contains(&"exec_command"));
    assert!(!tools.contains(&"send") && !tools.contains(&"mount"));
    assert!(
        !request
            .instructions_text()
            .contains("You are the scheduler of PolyAct")
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_image_reaches_scheduler_and_selected_worker_but_not_later_wakes()
-> anyhow::Result<()> {
    let test = test_polyact_exec();
    let image = test.cwd_path().join("sample.png");
    let image_bytes: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    fs::write(&image, image_bytes)?;
    let server = responses::start_sse_server().await;
    let mock = responses::mount_sse_sequence(&server, vec![
        sse(vec![
            ev_response_created("dispatch"),
            ev_assistant_message("intent", "[intent] Check the picture."),
            ev_function_call("ask", "send", &json!({
                "questions":[{"to":"new","text":"Read the picture.","title":"Read picture","images":["u1-image-1"]}]
            }).to_string()),
            ev_completed("dispatch"),
        ]),
        reply("sent", "[answer] Waiting."),
        reply("worker", "Checked."),
        reply("done", "[judgement] Checked.\n[to user u1] Complete."),
    ]).await;
    exec(&test, &server, true)
        .arg("--image")
        .arg(&image)
        .arg(USER)
        .assert()
        .success();
    let requests = mock.requests();
    assert_eq!(requests.len(), 4);
    let images = requests[0].message_input_image_urls("user");
    assert_eq!(images.len(), 1);
    assert!(requests[0].body_contains_text(USER));
    assert_eq!(requests[1].message_input_image_urls("user"), images);
    assert_eq!(requests[2].message_input_image_urls("user"), images);
    assert!(requests[3].message_input_image_urls("user").is_empty());
    assert!(requests[3].body_contains_text("u1-image-1"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worker_reassembles_escaped_pages_from_model_visible_history() -> anyhow::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let test = test_polyact_exec();
    let first = responses::start_sse_server().await;
    let answer = format!("start {} end", "中🙂\t\"\\\n".repeat(4200));
    let _first = responses::mount_sse_sequence(
        &first,
        vec![reply("source", &format!("[to user u1] {answer}"))],
    )
    .await;
    exec(&test, &first, true)
        .arg("Source question.")
        .assert()
        .success();
    let process = fs::read_dir(test.home_path().join("processes"))?
        .next()
        .expect("saved process")?
        .path();
    let id = process.file_name().unwrap().to_str().unwrap().to_owned();
    let before = fs::read(process.join("journal.jsonl"))?;
    let server = responses::start_sse_server().await;
    let calls = AtomicUsize::new(0);
    let page = |req: &ResponsesRequest, i: usize| -> Value {
        let output = req.function_call_output(&format!("page-{i}"));
        let raw = output["output"]
            .as_str()
            .or_else(|| output["output"][0]["text"].as_str())
            .unwrap();
        serde_json::from_str(raw).expect("complete page at the model boundary")
    };
    let mock = responses::mount_response_handler(&server, move |req| {
        let i = calls.fetch_add(1, Ordering::SeqCst);
        let result = match i {
            0 => sse(vec![
                ev_response_created("dispatch"),
                ev_assistant_message("intent", "[intent] Check earlier work."),
                dispatch(),
                ev_completed("dispatch"),
            ]),
            1 => reply("sent", "[internal] Waiting."),
            _ if req
                .instructions_text()
                .contains("You are the scheduler of PolyAct") =>
            {
                reply("done", "[judgement] Checked.\n[to user u1] Complete.")
            }
            _ => {
                let mut args = json!({"process":id});
                if i > 2 {
                    let prior = page(&req, i - 1);
                    if prior["next_cursor"].is_null() || i > 20 {
                        return responses::sse_response(reply("worker", "Checked."));
                    }
                    args["cursor"] = prior["next_cursor"].clone();
                }
                let call = format!("page-{i}");
                sse(vec![
                    ev_response_created(&call),
                    ev_function_call(&call, "read_log", &args.to_string()),
                    ev_completed(&call),
                ])
            }
        };
        responses::sse_response(result)
    })
    .await;
    exec(&test, &server, true).arg(USER).assert().success();
    let requests = mock.requests();
    let mut joined = String::new();
    assert!(requests.len() >= 6);
    for i in 3..requests.len() - 1 {
        let current = page(&requests[i], i - 1);
        joined.push_str(current["text"].as_str().unwrap());
        assert_eq!(current["next_cursor"].is_null(), i == requests.len() - 2);
    }
    assert_eq!(
        joined,
        format!("[S1 · scheduler]\nThe user wrote (u1): Source question.\n[to user u1] {answer}")
    );
    assert_eq!(before, fs::read(process.join("journal.jsonl"))?);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn worker_reads_another_process_without_mutating_its_journal() -> anyhow::Result<()> {
    let test = test_polyact_exec();
    let first = responses::start_sse_server().await;
    let _first =
        responses::mount_sse_sequence(&first, vec![reply("source", "[to user] Source result.")])
            .await;
    exec(&test, &first, true)
        .arg("Source question.")
        .assert()
        .success();
    let process = fs::read_dir(test.home_path().join("processes"))?
        .next()
        .expect("saved process")?
        .path();
    let id = process.file_name().unwrap().to_str().unwrap();
    let before = fs::read(process.join("journal.jsonl"))?;

    let server = responses::start_sse_server().await;
    let call = |name: &str, args: Value| {
        sse(vec![
            ev_response_created(name),
            ev_function_call(name, name, &args.to_string()),
            ev_completed(name),
        ])
    };
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("dispatch"),
                ev_assistant_message("intent", "[intent] Check earlier work."),
                dispatch(),
                ev_completed("dispatch"),
            ]),
            reply("sent", "[answer] Waiting."),
            call("list_processes", json!({})),
            call("read_log", json!({"process":id})),
            call("read_node", json!({"process":id,"nodes":["S1"],"level":3})),
            reply("worker", "Checked."),
            reply("done", "[judgement] Checked.\n[to user u1] Complete."),
        ],
    )
    .await;
    exec(&test, &server, true).arg(USER).assert().success();
    let requests = mock.requests();
    assert_eq!(requests.len(), 7);
    check_scheduler(&requests[0]);
    check_scheduler(&requests[6]);
    for (i, tool, expected) in [
        (3, "list_processes", id),
        (4, "read_log", "Source question."),
        (5, "read_node", "Source result."),
    ] {
        assert!(names(&requests[i - 1].body_json()).contains(&tool));
        let result = requests[i].function_call_output(tool).to_string();
        assert!(result.contains(expected), "{tool}: {result}");
    }
    assert_eq!(before, fs::read(process.join("journal.jsonl"))?);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn scheduler_repairs_unmarked_dispatch_and_multi_item_result_before_publication()
-> anyhow::Result<()> {
    let test = test_polyact_exec();
    let server = responses::start_sse_server().await;
    let mut review = ev_assistant_message("check", "[judgement] PRIVATE_CHECK");
    review["item"]["phase"] = json!("commentary");
    let mut final_answer = ev_assistant_message("draft", "I started the fixture check.");
    final_answer["item"]["phase"] = json!("final_answer");
    let mut parts = ev_assistant_message("multi", "[to user u1] Partial.");
    parts["item"]["content"] = json!([
        {"type":"output_text","text":"[to user u1] Partial."},
        {"type":"output_text","text":"PRIVATE_UNMARKED_AFTER_PUBLIC"}
    ]);
    let mock = responses::mount_sse_sequence(
        &server,
        vec![
            sse(vec![
                ev_response_created("dispatch-response"),
                ev_assistant_message("intent", "[intent] PRIVATE_LAUNCH"),
                dispatch(),
                ev_completed("dispatch-response"),
            ]),
            sse(vec![
                ev_response_created("review-and-draft"),
                review,
                final_answer,
                ev_completed("review-and-draft"),
            ]),
            reply("confirm", "[to user u1] USE_PREVIOUS_DRAFT"),
            reply("worker", "PRIVATE_WORKER"),
            sse(vec![
                ev_response_created("multi-response"),
                ev_assistant_message("review", "[judgement] PRIVATE_REVIEW"),
                parts,
                ev_completed("multi-response"),
            ]),
            reply(
                "revised",
                "[to user u1] The fixture was checked.\n[internal] PRIVATE_END",
            ),
        ],
    )
    .await;
    let last = test.cwd_path().join("last.txt");
    let result = exec(&test, &server, true)
        .arg("--json")
        .arg("-o")
        .arg(&last)
        .arg(USER)
        .assert()
        .code(0);
    assert_eq!(fs::read_to_string(last)?.trim_end(), FINAL);
    let events = std::str::from_utf8(&result.get_output().stdout)?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let messages = events
        .iter()
        .filter(|event| {
            event["type"] == "item.completed" && event["item"]["type"] == "agent_message"
        })
        .map(|event| event["item"]["text"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(messages, ["I started the fixture check.", FINAL]);
    for event in &events {
        if event["type"] != "polyact.node.updated" {
            let text = event.to_string();
            assert!(
                !text.contains("PRIVATE_")
                    && !text.contains("USE_PREVIOUS_DRAFT")
                    && !text.contains("Partial.")
            );
        }
    }
    let requests = mock.requests();
    assert_eq!(requests.len(), 6);
    assert!(requests[2].body_contains_text("USE_PREVIOUS_DRAFT"));
    assert!(requests[5].body_contains_text("withheld"));
    Ok(())
}
