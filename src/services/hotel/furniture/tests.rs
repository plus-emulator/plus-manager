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

#[test]
fn source_pagination_takes_precedence_over_row_count() {
    let short = json!({"data": [], "meta": {"page": 2, "last_page": 3}});
    assert!(Source::Feed.parse(&short, "chair").unwrap().more);

    let rows = vec![json!({"classname": "chair"}); 100];
    let full = json!({"data": rows, "meta": {"page": 3, "last_page": 3}});
    assert!(!Source::Archive.parse(&full, "chair").unwrap().more);
}

#[test]
fn preview_feed_uses_the_inventory_icon_from_the_trusted_source() {
    let icon = "https://cdn.habboassets.com/images.habbo.com/dcr/hof_furni/76342/crystal_r26_vase_icon.png";
    let rows = json!({"data": [
        {"subject": "crystal_r26_vase", "image": icon},
        {"subject": "chair", "image": "https://cdn.habboassets.com.example.org/chair.png"},
        {"subject": "table"}
    ]});
    let result = serde_json::to_value(Source::Feed.parse(&rows, "").unwrap()).unwrap();
    assert_eq!(result["items"][0]["icon"], icon);
    assert!(result["items"][1]["icon"].is_null());
    assert!(result["items"][2]["icon"].is_null());
}
