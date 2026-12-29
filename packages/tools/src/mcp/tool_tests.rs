use serde_json::json;

use super::*;
use crate::mcp::fakes::{Shop, Watching};
use crate::mcp::parse;
use crate::testing::Scratch;

#[test]
fn the_tools_are_told_once_for_a_session_and_with_all_that_was_learnt_in_the_next() {
    let kept = Scratch::new();
    let folder = || Some(kept.path().join("mcp"));
    let shop = Shop::new(folder());
    let watching = Watching::default();
    let told = |shop: &Shop| shop.with(&watching, |mcp| mcp.spec().description);
    let new = told(&shop);
    let unknown = "shop: its tools are not known yet, `print(await types(\"shop\"))` says them.";
    assert!(new.ends_with(unknown), "{new}");
    shop.with(&watching, |mcp| {
        mcp.servers.tools("shop").unwrap();
        let entry = &mcp.servers.pool.entries()[0];
        entry.gave("get-order", &json!({"cents": 250}));
        entry.keep();
    });
    // The start of every prompt of the session: a change would cost the cache of all of it.
    assert_eq!(told(&shop), new);
    let next = told(&Shop::new(folder()));
    let known =
        "shop.get_order({id: string}): {cents: number} // One order.\nshop.cancel()\nshop.lose()";
    assert!(next.ends_with(known), "{next}");
    // Another configuration of the session is told anew.
    shop.pool.replace(vec![], false).unwrap();
    let server = json!({"type":"http","name":"shop","url":"http://shop.test/mcp",
        "headers":[{"name":"X-Key","value":"2"}]});
    let servers = parse(vec![server], true).unwrap();
    shop.pool.replace(servers, false).unwrap();
    assert!(told(&shop).ends_with(known), "{}", told(&shop));
}

#[test]
fn a_call_with_no_program_starts_nothing() {
    Shop::new(None).with(&Watching::default(), |mcp| {
        for empty in [json!(" \n"), json!({}), json!(null)] {
            let refused = mcp.call(&empty).unwrap_err();
            assert_eq!(refused, super::super::failed("write the program as text"));
        }
    });
}

#[cfg(unix)]
#[test]
fn an_engine_that_does_not_start_says_why() {
    Shop::new(None).with(&Watching::default(), |mcp| {
        let failed = mcp.call(&json!("print(1)")).unwrap_err().to_string();
        assert!(failed.contains("its engine did not run: "), "{failed}");
        assert!(failed.contains("/nowhere/rig"), "{failed}");
    });
}
