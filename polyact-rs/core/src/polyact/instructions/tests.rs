use super::apply;
use super::capture;
use super::mcp_summary;
use crate::agents_md::LoadedAgentsMd;
use crate::context::ContextualUserFragment;
use crate::context::DeveloperInstructions;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use polyact_mcp::McpServerKey;
use polyact_mcp::ToolInfo;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::protocol::SkillScope;
use polyact_skills::SkillMetadata;
use polyact_skills_extension::HostSkillsSnapshot;
use polyact_skills_extension::SkillLoadOutcome;
use polyact_utils_absolute_path::AbsolutePathBuf;
use polyact_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;
use rmcp::model::MetaObject;
use rmcp::model::Tool;
use serde_json::json;
use std::sync::Arc;

fn message(text: &str) -> ResponseItem {
    DeveloperInstructions::new(text).render_fragment().into()
}

fn text(item: &ResponseItem) -> &str {
    let ResponseItem::Message { content, .. } = item else {
        panic!("expected a message");
    };
    let ContentItem::InputText { text } = &content[0] else {
        panic!("expected input text");
    };
    text
}

#[test]
fn scheduler_images_are_bound_to_the_events_not_textual_mentions() {
    use crate::polyact::state::{Change, View};
    let mut view = View::default();
    let image = |id: &str| -> ContentItem {
        serde_json::from_value(json!({"type":"input_image", "image_url": id})).unwrap()
    };
    view.apply(Change::UserImages {
        text: "first".into(),
        images: vec![image("one"), image("two")],
    });
    view.apply(Change::UserImages {
        text: "second mentions u1-image-1".into(),
        images: vec![image("three")],
    });
    let events = view.wakeable();
    let all = super::wake_images(&view, &events, true);
    assert_eq!(all.len(), 6);
    assert_eq!(all[1], image("one"));
    assert_eq!(all[3], image("two"));
    assert_eq!(all[5], image("three"));
    assert_eq!(super::wake_images(&view, &events[1..], true), all[4..]);
    let fallback = super::wake_images(&view, &events, false);
    assert!(matches!(
        fallback.as_slice(),
        [ContentItem::InputText { .. }]
    ));
    assert!(super::wake_images(&view, &[], true).is_empty());
    let follow_up = view.user_event("u1-image-1".to_owned());
    assert!(super::wake_images(&view, &[follow_up], true).is_empty());
}

#[test]
fn scheduler_tail_keeps_roles_and_never_moves_an_assistant_or_a_tool() {
    use crate::polyact::context::user_text;
    let build = |tail: &str| {
        let mut input = vec![
            user_text("sealed\n"),
            user_text(tail),
            user_text("state"),
            message("later"),
        ];
        apply(
            &mut input,
            "project",
            "role",
            vec![message("permissions"), user_text("env")],
            2,
        );
        super::pack_scheduler_tail(&mut input, 6, 2, 2);
        assert_eq!(input.len(), 6);
        assert_eq!(input[2], user_text("sealed\n"));
        assert_eq!(input[3], message("permissions"));
        assert_eq!(input[5], message("later"));
        let mut opening = vec![user_text("sealed\n"), user_text("initial state")];
        apply(
            &mut opening,
            "project",
            "role",
            vec![message("permissions"), user_text("env")],
            1,
        );
        super::pack_scheduler_tail(&mut opening, 5, 2, 1);
        assert_eq!(opening.len(), 5);
        assert_eq!(input[..4], opening[..4]);
        let ResponseItem::Message { role, content, .. } = &input[4] else {
            panic!()
        };
        assert_eq!(role, "user");
        assert_eq!(content.len(), 3);
        for (item, expected) in content.iter().zip(["env", tail, "state"]) {
            let ContentItem::InputText { text } = item else {
                panic!()
            };
            assert_eq!(text, expected);
        }
        input
    };
    assert_eq!(build("new")[..4], build("old")[..4]);
    let mut tiny = vec![user_text("only state")];
    super::pack_scheduler_tail(&mut tiny, 0, 0, 0);
    assert_eq!(tiny, [user_text("only state")]);
}

#[test]
fn shared_log_precedes_local_policy_and_question() {
    let build = |policy| {
        let mut input = vec![message("shared log"), message("question")];
        apply(
            &mut input,
            "project",
            "capabilities",
            vec![message(policy)],
            1,
        );
        input
    };
    let first = build("read-only in A");
    let second = build("workspace-write in B");
    assert_eq!(&first[..3], &second[..3]);
    assert!(matches!(&first[0], ResponseItem::Message { role, .. } if role == "user"));
    assert!(text(&first[0]).contains("# AGENTS.md instructions\n"));
    assert_eq!(text(&first[1]), "capabilities");
    assert_eq!(text(&first[2]), "shared log");
    assert_eq!(text(&first[3]), "read-only in A");
    assert_eq!(text(&second[3]), "workspace-write in B");
    assert_eq!(text(&first[4]), "question");
}

#[test]
fn no_log_keeps_question_after_policy_without_blank_prefix_messages() {
    let mut input = vec![message("question")];
    apply(&mut input, "", "", vec![message("policy")], 0);
    assert_eq!(input, vec![message("policy"), message("question")]);
}

#[tokio::test]
async fn native_capture_keeps_authority_and_skips_unrequested_context() {
    let (session, mut turn) = make_session_and_context().await;
    let session = Arc::new(session);
    let config = Arc::make_mut(&mut turn.config);
    config.include_permissions_instructions = true;
    config.include_environment_context = true;
    turn.developer_instructions = Some("host instruction".to_owned());
    let mut step = StepContext::for_test(Arc::new(turn));
    Arc::get_mut(&mut step).expect("new step").loaded_agents_md = Some(Arc::new(
        LoadedAgentsMd::from_text_for_testing("project rules"),
    ));
    for scheduler in [true, false] {
        let context = capture(&session, &step, scheduler, "unrelated-private-input")
            .await
            .expect("render native context");
        assert_eq!(context.project, "project rules");
        assert!(context.role.contains("host instruction"));
        assert!(!context.role.contains("<permissions instructions>"));
        let dynamic = serde_json::to_string(&context.dynamic).expect("serialize dynamic");
        assert!(dynamic.contains("<permissions instructions>"));
        assert!(!dynamic.contains("unrelated-private-input"));
        assert!(!dynamic.contains("<subagents>"));
        assert!(!dynamic.contains("<current_date"));
        if scheduler {
            assert!(!dynamic.contains("<skills"));
        }
    }
}

#[test]
fn scheduler_sees_only_public_mcp_identifiers_in_stable_order() {
    let tool = |name: &str| ToolInfo {
        server_key: McpServerKey::unscoped("private-registration-id"),
        supports_parallel_tool_calls: false,
        server_origin: Some("private address".to_owned()),
        callable_name: name.to_owned(),
        callable_namespace: "files".to_owned(),
        namespace_description: Some("private annotation".to_owned()),
        tool: Tool::new(
            name.to_owned(),
            "private details".to_owned(),
            Arc::new(rmcp::model::object(json!({"type":"object"}))),
        ),
        openai_file_input_optional_fields: Default::default(),
        connector_id: None,
        connector_name: None,
        plugin_display_names: Vec::new(),
    };
    let mut hidden = tool("hidden");
    hidden.tool.meta = Some(MetaObject(rmcp::model::object(
        json!({"ui":{"visibility":["app"]}}),
    )));
    let summary = mcp_summary(&[tool("read"), hidden, tool("list"), tool("read")]);
    assert_eq!(
        summary.as_deref(),
        Some("MCP services available to threads:\n- files provides list, read.")
    );
    assert_eq!(mcp_summary(&[]), None);
}

#[tokio::test]
async fn only_workers_receive_the_selected_body_and_disabled_skills_do_not_survive_new_steps() {
    let dir = tempfile::tempdir().expect("create test skill");
    let path =
        AbsolutePathBuf::from_absolute_path(dir.path().join("SKILL.md")).expect("skill path");
    std::fs::write(path.as_path(), "selected-skill-body").expect("write test skill");
    let path = PathUri::from_abs_path(&path);
    let mut outcome = SkillLoadOutcome::default();
    outcome.skills.push(SkillMetadata {
        name: "demo".to_owned(),
        description: "test skill".to_owned(),
        short_description: None,
        interface: None,
        dependencies: None,
        policy: None,
        path_to_skills_md: path.clone(),
        scope: SkillScope::User,
        plugin_id: None,
        remote_plugin_id: None,
    });
    let (session, turn) = make_session_and_context().await;
    let session = Arc::new(session);
    let turn = Arc::new(turn);
    let step = StepContext::for_test(Arc::clone(&turn));
    step.extension_data
        .insert(HostSkillsSnapshot::new(Arc::new(outcome.clone())));
    for scheduler in [true, false] {
        let rendered = capture(&session, &step, scheduler, "$demo")
            .await
            .expect("selected skill");
        assert!(!rendered.role.contains("selected-skill-body"));
        let dynamic = serde_json::to_string(&rendered.dynamic).expect("serialize dynamic");
        assert_eq!(
            dynamic.matches("selected-skill-body").count(),
            usize::from(!scheduler)
        );
    }
    outcome.disabled_paths.insert(path);
    let step = StepContext::for_test(turn);
    step.extension_data
        .insert(HostSkillsSnapshot::new(Arc::new(outcome)));
    let rendered = capture(&session, &step, false, "$demo")
        .await
        .expect("disabled skill");
    let dynamic = serde_json::to_string(&rendered.dynamic).expect("serialize dynamic");
    assert!(!dynamic.contains("selected-skill-body"));
}
