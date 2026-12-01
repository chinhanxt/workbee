//! Hợp đồng giao diện ↔ lõi: mọi JSON mà cửa sổ văn phòng gửi (fixture do test vitest
//! `ui/tests/office-contract.test.ts` giữ khớp với biểu mẫu) phải đọc được thành `OfficeTask`
//! và giữ đúng tham số người dùng chọn.

use workbee_office::{OfficeTask, ProtectMode, WordFormatOptions};

#[test]
fn every_ui_payload_deserializes_into_an_office_task() {
    let raw = include_str!("fixtures/ui-payloads.json");
    let items: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap();
    assert!(items.len() >= 24, "fixture thiếu nút: {}", items.len());
    for item in &items {
        let task = item["task"].clone();
        let parsed: Result<OfficeTask, _> = serde_json::from_value(task.clone());
        assert!(parsed.is_ok(), "nút {} gửi JSON lõi không đọc được: {task} ({:?})", item["label"], parsed.err());
    }
}

#[test]
fn ui_defaults_reach_the_core_unchanged() {
    let raw = include_str!("fixtures/ui-payloads.json");
    let items: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap();
    let find = |kind: &str| -> OfficeTask {
        let item = items.iter().find(|i| i["task"]["kind"] == kind).unwrap();
        serde_json::from_value(item["task"].clone()).unwrap()
    };
    match find("word_format") {
        OfficeTask::WordFormat(o) => assert_eq!(o, WordFormatOptions::default()),
        other => panic!("{other:?}"),
    }
    match find("word_security") {
        OfficeTask::WordSecurity(o) => {
            assert_eq!(o.protect, ProtectMode::ReadOnly);
            assert_eq!(o.password, "abc123");
        }
        other => panic!("{other:?}"),
    }
}

/// Mỗi `kind` của hệ thống mà giao diện dùng phải đọc được thành `SystemAction`.
#[test]
fn system_actions_used_by_the_ui_deserialize() {
    let payloads = [
        r#"{"kind":"install_fonts"}"#,
        r#"{"kind":"install_addins"}"#,
        r#"{"kind":"enable_macros"}"#,
        r#"{"kind":"office_tweaks","disableProtectedView":true,"disableStartScreen":true,"disableSpellCheck":false}"#,
        r#"{"kind":"list_addins","app":"word"}"#,
        r#"{"kind":"add_addin","app":"excel","path":"/tmp/a.xlam"}"#,
        r#"{"kind":"remove_addin","app":"word","name":"Tienichword.dotm"}"#,
        r#"{"kind":"set_normal_template","font":"Times New Roman","fontSize":14,"paper":"a4","margins":{"top":2,"bottom":2,"left":3,"right":2},"lineSpacing":1.15,"spaceBefore":0,"spaceAfter":6,"indent":"none","indentCm":1.27,"hideSpellingErrors":false}"#,
        r#"{"kind":"install_dictionary"}"#,
        r#"{"kind":"clean_macro_viruses","folders":["/tmp"]}"#,
    ];
    for p in payloads {
        let parsed: Result<workbee_office::system::SystemAction, _> = serde_json::from_str(p);
        assert!(parsed.is_ok(), "{p}: {:?}", parsed.err());
    }
    let tools = [
        r#"{"kind":"convert","from":"tcvn3","to":"unicode"}"#,
        r#"{"kind":"auto_to_unicode"}"#,
        r#"{"kind":"case","mode":"title"}"#,
        r#"{"kind":"number_to_words","currency":true,"chan":false}"#,
        r#"{"kind":"date_text"}"#,
        r#"{"kind":"split_names"}"#,
        r#"{"kind":"sort_names","descending":true}"#,
        r#"{"kind":"remove_diacritics"}"#,
        r#"{"kind":"clean_spaces"}"#,
    ];
    for t in tools {
        let parsed: Result<workbee_office::vn::TextTool, _> = serde_json::from_str(t);
        assert!(parsed.is_ok(), "{t}: {:?}", parsed.err());
    }
}
