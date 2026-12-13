use super::*;
use serde_json::json;

#[test]
fn rejects_missing_furniture_list() {
    assert!(Source::Feed.parse(&json!({}), "").is_err());
}

#[test]
fn empty_filtered_feed_still_has_next_page() {
    let rows = vec![json!({"subject": "chair"}); 100];
    let page = Source::Feed.parse(&json!({"data": rows}), "table").unwrap();
    assert!(page.items.is_empty());
    assert!(page.more);
}

#[test]
fn last_feed_page_matches_labels_without_case() {
    let data = json!({"data": [{"subject": "seat", "data": {"name": "Chair"}}]});
    let page = Source::Feed.parse(&data, "CHAIR").unwrap();
    assert_eq!(page.items[0].name, "seat");
    assert!(!page.more);
}

#[test]
fn archive_keeps_description_matches_and_counts_unfiltered_rows() {
    let chair = json!({"classname": "chair", "description": "Comfortable"});
    let page = Source::Archive.parse(&json!({"data": [chair]}), "comfortable").unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(!page.more);
    let rows = vec![chair; 100];
    let page = Source::Archive.parse(&json!({"data": rows}), "comfortable").unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.more);
}

#[tokio::test]
async fn concurrent_import_reports_busy() {
    let hotel = Hotel {
        pool: None,
        imports: tokio::sync::Mutex::new(()),
    };
    let provider = HabboAssets::new(crate::config::hotel::ContentConfig {
        hotel_files: None,
        figure_xml: None,
        converter: None,
        token: None,
    });
    let _guard = hotel.imports.lock().await;
    let result = hotel.sync(&provider, vec!["chair".into()], false).await;
    assert!(matches!(result, Err(HotelError::Content(message)) if message.contains("import is in progress")));
}
