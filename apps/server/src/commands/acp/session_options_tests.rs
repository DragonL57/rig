use serde_json::json;

use super::*;

#[test]
fn a_value_id_is_taken_and_a_boolean_left_out_as_a_type_no_option_takes() {
    let taken =
        initial_values(&json!({"configOptions":[{"configId":"mode","type":"id","value":"plan"}]}));
    assert_eq!(taken.ok(), Some(vec![("mode".into(), "plan".into())]));
    let boolean = json!({"configOptions":[{"configId":"fast","type":"boolean","value":true}]});
    assert_eq!(initial_values(&boolean).ok(), Some(vec![]));
}

#[test]
fn a_value_type_rig_lacks_or_an_option_given_twice_is_refused() {
    let other = json!({"configOptions":[{"configId":"x","type":"_range","value":3}]});
    assert!(initial_values(&other).is_err());
    let twice = json!({"configOptions":[
        {"configId":"mode","type":"id","value":"plan"},
        {"configId":"mode","type":"boolean","value":true}
    ]});
    assert!(initial_values(&twice).is_err());
}

#[test]
fn a_session_with_no_initial_values_takes_none() {
    assert_eq!(initial_values(&json!({"cwd":"/tmp"})).ok(), Some(vec![]));
}
