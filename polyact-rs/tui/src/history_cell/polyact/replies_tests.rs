use super::*;
use crate::history_cell::polyact::tests::update;
use pretty_assertions::assert_eq;

fn row(id: &str, worker: Option<&str>, text: &str) -> PolyActNodeCell {
    let mut n = update("owner", "merged");
    n.node.id = id.into();
    n.node.thread = worker.map(str::to_owned);
    if worker.is_none() {
        n.node.detail = text.into();
    } else {
        n.node.answer = Some(text.into());
    }
    PolyActNodeCell(n)
}

#[test]
fn explicit_attachment_ignores_unrelated_ids_in_prose() {
    let scheduler = row("S2", None, "Reply: [to user u2 #12] Fixes #1.");
    let a = row("#1", Some("A"), "earlier");
    let b = row("#12", Some("B"), "details");
    let rows = [&scheduler, &a, &b];
    let (_, parts) = identify("Fixes #1.\n\n#12:\ndetails", rows.into_iter()).expect("B");
    assert_eq!(parts[0].label, "B #12");
    assert!(identify("Fixes #1.\n\n#1:\nearlier", rows.into_iter()).is_none());
}

#[test]
fn only_an_exact_scheduler_body_with_a_fully_verified_tail_can_fold() {
    let scheduler = row(
        "S29",
        None,
        "Question S29: ask\nReply: [judgement] Ready.\n[to user u8] See #12 and #4.",
    );
    let a = row("#12", Some("A"), "摘要\n\n#99:\nexample");
    let b = row("#4", Some("B"), "ok");
    let body = "See #12 and #4.";
    let full = format!("{body}\n\n#12:\n摘要\n\n#99:\nexample\n\n#4:\nok");
    let rows = [&scheduler, &a, &b];
    let (end, parts) = identify(&full, rows.into_iter()).expect("verified pair");
    assert_eq!(&full[..end], body);
    assert_eq!(&full[parts[0].range.clone()], "摘要\n\n#99:\nexample");
    assert_eq!(parts[1].label, "B #4");
    assert!(identify(&full, [&a, &b].into_iter()).is_none());
    assert!(identify(&full, [&scheduler, &a].into_iter()).is_none());
    for text in [
        "#4:\nok",
        "See #4.\n\n#4:\nok",
        "See #12 and #4.\n\n#4:\nwrong",
        "See #12 and #4.\n\n#4:\nok\nmore",
        "See #12 and #4.\n\n#4:\nok\n\n#4:\nok",
        "See #12 and #4.\n\n#4:\nok\n\n#12:\n摘要\n\n#99:\nexample",
    ] {
        assert!(identify(text, rows.into_iter()).is_none(), "{text}");
    }
}

#[test]
fn ten_references_fold_once_per_worker_without_reformatting_the_primary_reply() {
    let mut original = String::from("## Findings\n\n");
    let mut rows = Vec::new();
    let mut tail = String::new();
    for i in 1..=10 {
        let id = format!("#{i}");
        let worker = char::from(b'A' + i - 1).to_string();
        let answer = format!("Result {i}\n{}", "evidence ".repeat(180));
        original.push_str(&format!("{id} {id} "));
        tail.push_str(&format!("\n\n{id}:\n{answer}"));
        rows.push(row(&id, Some(&worker), &answer));
    }
    original.push_str(&"文".repeat(7000));
    rows.push(row(
        "S29",
        None,
        &format!("Reply: [to user u8]\n{original}"),
    ));
    let source = format!("{original}{tail}");
    let (end, answers) = identify(&source, rows.iter()).expect("all ten worker answers");
    assert_eq!(&source[..end], original);
    assert_eq!(answers.len(), 10);
    assert!(!candidate("text\n\n## heading"));
}

#[test]
fn internal_endings_do_not_change_verified_attachments() {
    let worker = row("#1", Some("A"), "Evidence.");
    for tag in ["[internal]", "[answer]"] {
        let scheduler = row(
            "S2",
            None,
            &format!("Reply: [to user u1 #1] Ready.\n{tag} Waiting."),
        );
        assert!(
            identify(
                "Ready.\n\n#1:\nEvidence.",
                [&worker, &scheduler].into_iter()
            )
            .is_some()
        );
    }
}

#[test]
fn old_or_ambiguous_traces_leave_the_full_reply_visible() {
    let original = "Answer #1";
    let text = "Answer #1\n\n#1:\nresult";
    let worker = row("#1", Some("A"), "result");
    for ambiguous in [
        "Question S1: [to user] Answer #1",
        "Reply: [internal] Answer #1",
        "Reply: [answer] Answer #1",
        "Reply: [to user] Answer #1\n\n#1:\nresult",
        "Reply: [intent] Example\n~~~\n[to user] Answer #1\n~~~",
        "Output of exec (succeeded):\n[to user] Answer #1",
    ] {
        let scheduler = row("S1", None, ambiguous);
        assert!(
            identify(text, [&worker, &scheduler].into_iter()).is_none(),
            "{ambiguous}"
        );
    }
    let live = row(
        "S1",
        None,
        &format!("Reply: [to user] {original}\nS1 is still running."),
    );
    assert!(identify(text, [&worker, &live].into_iter()).is_some());
}
