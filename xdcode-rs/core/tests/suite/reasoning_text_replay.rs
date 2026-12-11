//! Plaintext reasoning replay for providers whose thinking mode requires it.
//!
//! Content that carries a `reasoning_text` entry is always replayed. Content without
//! one stays output-only unless the provider opts in through
//! `capabilities.reasoning_text_replay`, in which case every later request must carry
//! it back, including after a tool call and after resuming persisted history.

use anyhow::Result;
use core_test_support::responses;
use core_test_support::responses::ev_assistant_message;
use core_test_support::responses::ev_completed;
use core_test_support::responses::ev_function_call;
use core_test_support::responses::ev_reasoning_item;
use core_test_support::responses::mount_sse_sequence;
use core_test_support::responses::sse;
use core_test_support::responses::start_mock_server;
use core_test_support::skip_if_no_network;
use core_test_support::test_xdcode::test_xdcode;
use pretty_assertions::assert_eq;
use serde_json::json;
use xdcode_model_provider_info::ModelProviderCapabilities;

const REASONING_TEXT: &str = "look up the answer before replying";

fn replay_provider_capabilities() -> ModelProviderCapabilities {
    ModelProviderCapabilities {
        reasoning_text_replay: Some(true),
        ..Default::default()
    }
}

/// A reasoning output item shaped like a provider that sends neither a summary nor
/// encrypted content, with a configurable content entry type.
fn bare_reasoning_item(id: &str, content_type: &str, text: &str) -> serde_json::Value {
    json!({
        "type": "response.output_item.done",
        "item": {
            "type": "reasoning",
            "id": id,
            "content": [{"type": content_type, "text": text}],
        }
    })
}

/// A reasoning output item that carries an empty summary, so only the content entry
/// type differs from the standard shape.
fn summary_reasoning_item(id: &str, content_type: &str, text: &str) -> serde_json::Value {
    json!({
        "type": "response.output_item.done",
        "item": {
            "type": "reasoning",
            "id": id,
            "summary": [],
            "encrypted_content": null,
            "content": [{"type": content_type, "text": text}],
        }
    })
}

fn turn_with_reasoning(item: serde_json::Value) -> Vec<serde_json::Value> {
    vec![
        responses::ev_response_created("resp-reasoning"),
        item,
        ev_function_call(
            "call-plan",
            "update_plan",
            &json!({"plan": [{"step": "inspect inputs", "status": "completed"}]}).to_string(),
        ),
        ev_completed("resp-reasoning"),
    ]
}

fn reasoning_turn() -> Vec<serde_json::Value> {
    turn_with_reasoning(ev_reasoning_item("rs-1", &["plan"], &[REASONING_TEXT]))
}

fn answer_turn(id: &str, text: &str) -> Vec<serde_json::Value> {
    vec![
        responses::ev_response_created(id),
        ev_assistant_message(&format!("msg-{id}"), text),
        ev_completed(id),
    ]
}

fn replayed_reasoning_content(request: &responses::ResponsesRequest) -> Vec<serde_json::Value> {
    request
        .inputs_of_type("reasoning")
        .into_iter()
        .filter_map(|item| item.get("content").cloned())
        .filter(|content| !content.is_null())
        .collect()
}

fn expected_content(content_type: &str, text: &str) -> serde_json::Value {
    json!([{"type": content_type, "text": text}])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replays_reasoning_text_after_tool_call_and_on_next_turn() -> Result<()> {
    skip_if_no_network!(Ok(()));
    let server = start_mock_server().await;
    let requests = mount_sse_sequence(
        &server,
        vec![
            // Turn one: reasoning, a tool call, then the follow-up answer.
            sse(reasoning_turn()),
            sse(answer_turn("resp-answer", "tool finished")),
            // Turn two reuses the same conversation.
            sse(answer_turn("resp-next", "next reply")),
        ],
    )
    .await;

    let test = test_xdcode()
        .with_config(|config| {
            config.update_plan_enabled = true;
            config.model_provider.capabilities = Some(replay_provider_capabilities());
        })
        .build_with_auto_env(&server)
        .await?;

    test.submit_text_turn("first turn").await?;
    test.submit_text_turn("second turn").await?;

    let requests = requests.requests();
    assert_eq!(
        requests.len(),
        3,
        "expected tool follow-up and a second turn"
    );
    for request in &requests[1..] {
        assert_eq!(
            replayed_reasoning_content(request),
            vec![expected_content("reasoning_text", REASONING_TEXT)],
            "reasoning_text must be replayed after the tool call and on later turns"
        );
    }

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replays_text_typed_reasoning_content() -> Result<()> {
    skip_if_no_network!(Ok(()));
    let server = start_mock_server().await;
    let requests = mount_sse_sequence(
        &server,
        vec![
            sse(turn_with_reasoning(summary_reasoning_item(
                "rs-text",
                "text",
                REASONING_TEXT,
            ))),
            sse(answer_turn("resp-answer", "tool finished")),
        ],
    )
    .await;

    let test = test_xdcode()
        .with_config(|config| {
            config.update_plan_enabled = true;
            config.model_provider.capabilities = Some(replay_provider_capabilities());
        })
        .build_with_auto_env(&server)
        .await?;

    test.submit_text_turn("first turn").await?;

    let requests = requests.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        replayed_reasoning_content(&requests[1]),
        vec![expected_content("text", REASONING_TEXT)],
        "content without a reasoning_text entry must still be replayed"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replays_reasoning_items_that_omit_summary() -> Result<()> {
    skip_if_no_network!(Ok(()));
    let server = start_mock_server().await;
    let requests = mount_sse_sequence(
        &server,
        vec![
            sse(turn_with_reasoning(bare_reasoning_item(
                "rs-bare",
                "reasoning_text",
                REASONING_TEXT,
            ))),
            sse(answer_turn("resp-answer", "tool finished")),
        ],
    )
    .await;

    let test = test_xdcode()
        .with_config(|config| {
            config.update_plan_enabled = true;
            config.model_provider.capabilities = Some(replay_provider_capabilities());
        })
        .build_with_auto_env(&server)
        .await?;

    test.submit_text_turn("first turn").await?;

    let requests = requests.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].inputs_of_type("reasoning").len(),
        1,
        "a reasoning item without a summary must survive response parsing"
    );
    assert_eq!(
        replayed_reasoning_content(&requests[1]),
        vec![expected_content("reasoning_text", REASONING_TEXT)]
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replays_reasoning_text_after_resume() -> Result<()> {
    skip_if_no_network!(Ok(()));
    let server = start_mock_server().await;
    let requests = mount_sse_sequence(
        &server,
        vec![
            // Turn one records a reasoning item into the rollout.
            sse(vec![
                responses::ev_response_created("resp-seed"),
                ev_reasoning_item("rs-seed", &["plan"], &[REASONING_TEXT]),
                ev_assistant_message("msg-seed", "seeded"),
                ev_completed("resp-seed"),
            ]),
            // The resumed thread reuses the persisted reasoning item.
            sse(answer_turn("resp-resumed", "resumed reply")),
        ],
    )
    .await;

    let builder = || {
        test_xdcode().with_config(|config| {
            config.update_plan_enabled = true;
            config.model_provider.capabilities = Some(replay_provider_capabilities());
        })
    };
    let mut test = builder().build_with_auto_env(&server).await?;
    test.submit_text_turn("first turn").await?;

    test = builder().restart_with_auto_env(&server, &test).await?;
    test.submit_text_turn("after resume").await?;

    let requests = requests.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        replayed_reasoning_content(requests.last().expect("resumed request")),
        vec![expected_content("reasoning_text", REASONING_TEXT)],
        "resumed history must still replay reasoning_text"
    );

    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn default_provider_keeps_reasoning_text_but_drops_text_typed_content() -> Result<()> {
    skip_if_no_network!(Ok(()));
    let server = start_mock_server().await;
    let first_turn = {
        let mut events = vec![responses::ev_response_created("resp-reasoning")];
        events.push(ev_reasoning_item("rs-1", &["plan"], &[REASONING_TEXT]));
        events.push(summary_reasoning_item("rs-text", "text", REASONING_TEXT));
        events.push(ev_function_call(
            "call-plan",
            "update_plan",
            &json!({"plan": [{"step": "inspect inputs", "status": "completed"}]}).to_string(),
        ));
        events.push(ev_completed("resp-reasoning"));
        events
    };
    let requests = mount_sse_sequence(
        &server,
        vec![
            sse(first_turn),
            sse(answer_turn("resp-answer", "tool finished")),
            sse(answer_turn("resp-next", "next reply")),
        ],
    )
    .await;

    let test = test_xdcode()
        .with_config(|config| {
            config.update_plan_enabled = true;
        })
        .build_with_auto_env(&server)
        .await?;

    test.submit_text_turn("first turn").await?;
    test.submit_text_turn("second turn").await?;

    let requests = requests.requests();
    assert_eq!(requests.len(), 3);
    for request in &requests[1..] {
        let items = request.inputs_of_type("reasoning");
        assert_eq!(items.len(), 2, "both reasoning items reach the request");
        assert_eq!(
            replayed_reasoning_content(request),
            vec![expected_content("reasoning_text", REASONING_TEXT)],
            "content with a reasoning_text entry is replayed by default"
        );
        let dropped = items
            .iter()
            .filter(|item| item.get("content") == Some(&serde_json::Value::Null))
            .count();
        assert_eq!(
            dropped, 1,
            "content without a reasoning_text entry stays output-only"
        );
    }

    Ok(())
}
