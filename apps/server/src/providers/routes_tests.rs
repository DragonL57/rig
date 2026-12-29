use super::*;

#[test]
fn a_provider_speaks_messages_where_rig_has_that_wire_and_openais_elsewhere() {
    assert_eq!(Provider("anthropic".into()).supported(), Api::Anthropic);
    assert_eq!(Provider("openrouter".into()).supported(), Api::OpenAi);
    assert_eq!(Provider("deepseek".into()).supported(), Api::OpenAi);
    assert_eq!(Api::named("anthropic"), Some(Api::Anthropic));
    assert_eq!(Api::named("bedrock"), None);
}

#[test]
fn a_route_stands_over_the_providers_own_address_until_it_is_turned_off() {
    // A provider no other test routes: the routes are the process's.
    let provider = Provider("mistral".into());
    let own = provider.current().unwrap();
    assert_eq!(own.0, Api::OpenAi);
    assert!(own.1.starts_with("https://"), "{own:?}");
    let route = Route {
        api: Api::OpenAi,
        base: "http://gateway.test/v1".into(),
        headers: vec![("Authorization".into(), "Bearer k".into())],
    };
    provider.route(Routing::To(route));
    assert_eq!(
        provider.current(),
        Some((Api::OpenAi, "http://gateway.test/v1".into()))
    );
    assert!(
        provider
            .signed_in()
            .is_some_and(|how| !how.contains("Bearer"))
    );
    provider.route(Routing::Off);
    assert_eq!(provider.current(), None);
    assert_eq!(provider.signed_in(), None);
}
