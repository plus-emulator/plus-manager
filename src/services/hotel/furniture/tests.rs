use super::*;
use serde_json::json;

#[test]
fn rejects_missing_furniture_list() {
    assert!(Source::Feed.parse(&json!({}), "").is_err());
}
