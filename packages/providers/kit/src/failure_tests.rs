use serde_json::json;

use super::*;

#[test]
fn a_rate_limit_and_the_statuses_every_host_means_so_may_be_mended_by_a_wait() {
    assert!(transient(429) && transient(503) && transient(529));
    assert!(!transient(400) && !transient(401) && !transient(402));
}

#[test]
fn an_account_with_nothing_left_is_told_from_a_limit_of_a_minute() {
    let openai = "You exceeded your current quota, please check your plan and billing details. For \
        more information on this error, read the docs.";
    assert!(spent(openai) && spent("Insufficient Balance"));
    // Gemini's limit of requests a minute begins with the same words, and names its wait.
    let gemini = "You exceeded your current quota, please check your plan and billing details. \
        \n* Quota exceeded for metric: generate_content_free_tier_requests, limit: 10\n\
        Please retry in 33.4s.";
    assert!(!spent(gemini));
}

#[test]
fn an_error_sent_in_a_list_is_read_as_one_sent_alone() {
    // Gemini's endpoint of chat completions wraps its refusals so.
    let failed = json!([{"error": {"code": 429, "message": "slow down"}}]);
    assert_eq!(reported(&failed).map(message_of), Some("slow down".into()));
    assert_eq!(reported(&json!([])), None);
}

#[test]
fn a_routers_error_says_what_the_host_behind_it_said() {
    // OpenRouter's own words say nothing of why: the host's are beside them.
    let behind = |raw: Value| {
        json!({"code": 400, "message": "Provider returned error",
            "metadata": {"provider_name": "Anthropic", "raw": raw}})
    };
    let inner = json!({"type": "error", "error": {"type": "invalid_request_error",
        "message": "prompt is too long: 210000 tokens > 200000 maximum"}});
    let said = "Provider returned error: prompt is too long: 210000 tokens > 200000 maximum";
    for raw in [json!(inner.to_string()), inner] {
        let message = message_of(&behind(raw));
        assert_eq!(message, said);
        assert!(ApiError::Http(400, message).too_long());
    }
    let plain = message_of(&behind(json!("upstream refused it")));
    assert_eq!(plain, "Provider returned error: upstream refused it");
    // Its own word for a conversation too long, where the host's is not given.
    let typed = json!({"code": 400, "message": "Provider returned error",
        "metadata": {"error_type": "context_length_exceeded"}});
    assert!(ApiError::Http(400, message_of(&typed)).too_long());
    let other = json!({"message": "Rate limit exceeded",
        "metadata": {"error_type": "rate_limit_exceeded"}});
    assert_eq!(message_of(&other), "Rate limit exceeded");
}
