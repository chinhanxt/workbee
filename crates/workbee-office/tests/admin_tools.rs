//! Trộn thư, kiểm thể thức NĐ30 và mẫu văn bản đi qua đúng đường `tools::run_tool` mà giao diện gọi.

use workbee_office::admin::templates::{build_package, nd30_sect_pr};
use workbee_office::admin::wx::{self, para_text_run, ParaStyle, RunStyle};
use workbee_office::package::Package;
use workbee_office::tools::{run_tool, ToolContext};
use serde_json::{json, Value};

fn call(name: &str, args: Value) -> Value {
    let mut progress = |_: usize, _: usize| {};
    let cancelled = || false;
    let mut ctx = ToolContext {
        log: None,
        item: None,
        progress: &mut progress,
        cancelled: &cancelled,
    };
    run_tool(name, args, &mut ctx).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn body_text(path: &std::path::Path) -> String {
    let pkg = Package::open(path).unwrap();
    let doc = pkg.xml("word/document.xml").unwrap();
    wx::paragraphs(&doc.root).iter().map(|p| wx::para_text(p)).collect::<Vec<_>>().join("\n")
}

#[test]
fn mail_merge_from_csv_in_both_modes() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("ds.csv");
    std::fs::write(&data, "STT;Họ tên;Số tiền\n1;Nguyễn Văn An;1250000\n2;\"Trần Thị; Bích\";15\n").unwrap();
    let template = dir.path().join("mau.docx");
    let body = vec![
        para_text_run("Kính gửi: {{Họ tên|hoa}}", ParaStyle::default(), RunStyle::size(14.0)),
        para_text_run("Số tiền: «Số tiền» ({{Số tiền|chu}})", ParaStyle::default(), RunStyle::size(14.0)),
        nd30_sect_pr(),
    ];
    build_package(body, "Mẫu").unwrap().save_to(&template).unwrap();

    let inspect = call("merge_inspect", json!({ "data": data }));
    assert_eq!(inspect["columns"], json!(["STT", "Họ tên", "Số tiền"]));
    assert_eq!(inspect["total"], 2);

    let fields = call("merge_fields", json!({ "template": template, "columns": ["STT", "Họ tên"] }));
    let missing: Vec<&Value> = fields["fields"].as_array().unwrap().iter().filter(|f| f["matched"] == false).collect();
    assert_eq!(missing.len(), 2, "{fields}");

    let files = call(
        "merge_run",
        json!({ "data": data, "template": template, "mode": "files", "outDir": dir.path().join("out"), "fileNamePattern": "{{STT}} - {{Họ tên}}" }),
    );
    let outputs: Vec<std::path::PathBuf> = serde_json::from_value(files["outputs"].clone()).unwrap();
    assert_eq!(outputs.len(), 2);
    assert!(outputs[1].file_name().unwrap().to_string_lossy().starts_with("2 - Trần Thị; Bích"));
    let first = body_text(&outputs[0]);
    assert!(first.contains("Kính gửi: NGUYỄN VĂN AN"), "{first}");
    assert!(first.contains("Số tiền: 1250000 (Một triệu, hai trăm năm mươi nghìn đồng)"), "{first}");

    let single = call(
        "merge_run",
        json!({ "data": data, "template": template, "mode": "single", "outDir": dir.path().join("gop"), "rows": "1-2" }),
    );
    let path: std::path::PathBuf = serde_json::from_value(single["outputs"][0].clone()).unwrap();
    let text = body_text(&path);
    assert!(text.contains("NGUYỄN VĂN AN") && text.contains("TRẦN THỊ; BÍCH"), "{text}");
    let pkg = Package::open(&path).unwrap();
    let doc = pkg.xml("word/document.xml").unwrap();
    // Một section mỗi bản ghi.
    assert_eq!(doc.root.descendants("sectPr").len(), 2);
}

#[test]
fn templates_pass_nd30_and_fix_repairs_a_broken_copy() {
    let dir = tempfile::tempdir().unwrap();
    let list = call("template_list", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 10);
    let path = dir.path().join("qd.docx");
    call(
        "template_create",
        json!({ "id": "quyet-dinh", "values": { "coQuanBanHanh": "Sở Tài chính", "vietTatCoQuan": "STC", "diaDanh": "Huế", "ngay": "5/2/2026" }, "outPath": path }),
    );
    let check = call("nd30_check", json!({ "path": path }));
    assert_eq!(check["summary"]["errors"], 0, "{check}");

    // Làm hỏng: lề trái 2 cm, ngày không số 0.
    let mut pkg = Package::open(&path).unwrap();
    pkg.edit_xml("word/document.xml", |doc| {
        doc.root.walk_mut(&mut |e| {
            if e.local() == "pgMar" {
                e.set_attr("w:left", "1134");
            }
            if e.local() == "t" && e.text().contains("ngày 05 tháng 02") {
                let t = e.text().replace("ngày 05 tháng 02", "ngày 5 tháng 2");
                e.set_text(t);
            }
        });
        Ok(())
    })
    .unwrap();
    pkg.save_to(&path).unwrap();
    let broken = call("nd30_check", json!({ "path": path }));
    let codes: Vec<&str> = broken["issues"].as_array().unwrap().iter().map(|i| i["code"].as_str().unwrap()).collect();
    assert!(codes.contains(&"MARGIN") && codes.contains(&"NGAY_SO_0"), "{codes:?}");

    let fixed = call("nd30_fix", json!({ "paths": [path], "output": "new_file" }));
    assert_eq!(fixed[0]["ok"], true, "{fixed}");
    let out: std::path::PathBuf = serde_json::from_value(fixed[0]["output"].clone()).unwrap();
    let after = call("nd30_check", json!({ "path": out }));
    assert_eq!(after["summary"]["errors"], 0, "{after}");
    assert!(body_text(&out).contains("Huế, ngày 05 tháng 02 năm 2026"));
}
