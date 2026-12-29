use serde_json::json;

use super::*;

fn openai() -> Provider {
    Provider::named("openai").unwrap_or_else(|| panic!("openai is in the catalog"))
}

#[test]
fn an_answer_names_back_the_sign_in_it_was_asked_for_and_nothing_else() {
    assert_eq!(number(&json!(wire_id(7))), Some(7));
    for other in [
        json!("rig-question-7"),
        json!("rig-sign-in-07"),
        json!(7),
        json!(null),
    ] {
        assert_eq!(number(&other), None, "{other}");
    }
}

#[test]
fn the_key_form_asks_one_required_string_for_the_request_it_serves() {
    let form = key_form(&openai(), &json!("login-1")).unwrap_or_default();
    assert_eq!(form["mode"], "form");
    assert_eq!(form["requestId"], "login-1");
    assert_eq!(form["requestedSchema"]["required"], json!(["key"]));
    assert_eq!(
        form["requestedSchema"]["properties"]["key"]["type"],
        "string"
    );
    assert_eq!(
        key_form(&openai(), &json!(null)),
        None,
        "a request with no id has no scope"
    );
}

#[test]
fn a_link_carries_the_address_and_the_sign_in_its_completion_names() {
    let link = link(3, "https://auth.example.com/x", &openai(), &json!(12)).unwrap_or_default();
    assert_eq!(link["mode"], "url");
    assert_eq!(link["url"], "https://auth.example.com/x");
    assert_eq!(link["requestId"], 12);
    let complete = complete(3).unwrap_or_default();
    assert_eq!(link["elicitationId"], complete["elicitationId"]);
}

#[test]
fn only_an_accepted_string_key_is_a_key() {
    let cases = [
        (
            json!({"action": "accept", "content": {"key": " sk-1 "}}),
            Answer::Accepted(Some("sk-1".into())),
        ),
        (
            json!({"action": "accept", "content": {"key": "  "}}),
            Answer::Accepted(None),
        ),
        (
            json!({"action": "accept", "content": {"key": 5}}),
            Answer::Accepted(None),
        ),
        (json!({"action": "accept"}), Answer::Accepted(None)),
        (json!({"action": "decline"}), Answer::Refused),
        (json!({"action": "cancel"}), Answer::Refused),
        (json!(null), Answer::Refused),
    ];
    for (result, expected) in cases {
        assert_eq!(answer(&result), expected, "{result}");
    }
}
