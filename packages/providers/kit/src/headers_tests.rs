use super::*;

#[test]
fn opencode_go_requests_carry_a_stable_session_header_and_other_hosts_do_not() {
    let go = "https://opencode.ai/inference/go/openai/v1/chat/completions";
    let first = with(ureq::post(go), go, &[("Authorization", "Bearer k")]);
    let headers = first.headers_ref().unwrap();
    let session = headers.get("x-opencode-session").unwrap();
    assert!(session.to_str().unwrap().starts_with("llx-"));
    assert_eq!(headers["Authorization"], "Bearer k");
    assert_eq!(headers.get_all("x-opencode-session").iter().count(), 1);

    let second = with(ureq::post(go), go, &[]);
    assert_eq!(
        second.headers_ref().unwrap()["x-opencode-session"],
        *session
    );

    let zen = "https://opencode.ai/zen/go/v1";
    assert_eq!(
        with(ureq::post(zen), zen, &[]).headers_ref().unwrap()["x-opencode-session"],
        *session
    );

    let chosen = with(
        ureq::post(go),
        go,
        &[("X-OpenCode-Session", "client-chosen")],
    );
    let chosen = chosen.headers_ref().unwrap();
    assert_eq!(chosen["x-opencode-session"], "client-chosen");
    assert_eq!(chosen.get_all("x-opencode-session").iter().count(), 1);

    let other = "https://openrouter.ai/api/v1/chat/completions";
    assert!(
        with(ureq::post(other), other, &[])
            .headers_ref()
            .unwrap()
            .get("x-opencode-session")
            .is_none()
    );

    let lookalike = "https://opencode.ai/inference/gopher/v1";
    assert!(
        with(ureq::post(lookalike), lookalike, &[])
            .headers_ref()
            .unwrap()
            .get("x-opencode-session")
            .is_none()
    );
}
