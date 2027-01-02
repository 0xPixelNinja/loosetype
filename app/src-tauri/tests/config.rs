#![allow(clippy::unwrap_used)]

use serde_json::Value;

/// The bar starts hidden, and a frozen hidden page never reports where it belongs.
#[test]
fn only_the_bar_is_never_throttled() {
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let unthrottled: Vec<_> = config["app"]["windows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|window| window["backgroundThrottling"] == "disabled")
        .map(|window| &window["label"])
        .collect();
    assert_eq!(unthrottled, ["bar"]);
}
