//! Kiểm thử chữ tiếng Việt: bảng mã, hoa/thường, đọc số, họ tên, ngày tháng.

use workbee_office::task::{CaseMode, VnEncoding};
use workbee_office::vn::{self, NumberWords, TextTool};

const ALL: [VnEncoding; 7] = [
    VnEncoding::Unicode,
    VnEncoding::Vni,
    VnEncoding::Tcvn3,
    VnEncoding::Viqr,
    VnEncoding::UnicodeComposite,
    VnEncoding::VietwareX,
    VnEncoding::BkHcm2,
];

#[test]
fn there_are_134_accented_letters() {
    let letters = vn::accented_letters();
    assert_eq!(letters.len(), 134);
    let unique: std::collections::HashSet<_> = letters.iter().collect();
    assert_eq!(unique.len(), 134);
}

#[test]
fn every_accented_letter_round_trips_through_every_encoding() {
    for enc in ALL {
        for c in vn::accented_letters() {
            // Chữ đứng giữa hai chữ thường để quy tắc dấu `.`/`?` của VIQR nhận đúng dấu thanh.
            let text = format!("x{c}x");
            let encoded = vn::from_unicode(&text, enc);
            let back = vn::to_unicode(&encoded, enc);
            // TCVN3 không có mã cho chữ hoa có dấu thanh: về Unicode thành chữ thường (như add-in gốc).
            let expected = if enc == VnEncoding::Tcvn3
                && encoded == vn::from_unicode(&text.to_lowercase(), enc)
            {
                text.to_lowercase()
            } else {
                text.clone()
            };
            assert_eq!(back, expected, "{enc:?}: {c} → {encoded:?}");
        }
    }
}

#[test]
fn tcvn3_keeps_capitals_that_have_own_codes() {
    for c in ['Ă', 'Â', 'Ê', 'Ô', 'Ơ', 'Ư', 'Đ'] {
        let s = c.to_string();
        assert_eq!(
            vn::to_unicode(&vn::from_unicode(&s, VnEncoding::Tcvn3), VnEncoding::Tcvn3),
            s
        );
    }
}

#[test]
fn whole_sentences_round_trip() {
    let text =
        "Cộng hòa xã hội chủ nghĩa Việt Nam - Độc lập, Tự do, Hạnh phúc! Đường ướt, giữa trưa.";
    for enc in ALL {
        let back = vn::convert(
            &vn::convert(text, VnEncoding::Unicode, enc),
            enc,
            VnEncoding::Unicode,
        );
        if enc == VnEncoding::Tcvn3 {
            assert_eq!(back.to_lowercase(), text.to_lowercase(), "{enc:?}");
        } else {
            assert_eq!(back, text, "{enc:?}");
        }
    }
}

#[test]
fn known_legacy_samples() {
    assert_eq!(
        vn::to_unicode("Céng hoµ x· héi chñ nghÜa ViÖt Nam", VnEncoding::Tcvn3),
        "Cộng hoà xã hội chủ nghĩa Việt Nam"
    );
    assert_eq!(vn::to_unicode("Coäng hoøa", VnEncoding::Vni), "Cộng hòa");
    assert_eq!(vn::to_unicode("Vieät Nam", VnEncoding::Vni), "Việt Nam");
    assert_eq!(vn::from_unicode("Đường", VnEncoding::Vni), "Ñöôøng");
    assert_eq!(vn::from_unicode("Việt Nam", VnEncoding::Viqr), "Vie^.t Nam");
    assert_eq!(
        vn::to_unicode("Vie^.t Nam dda^'t nu+o+'c", VnEncoding::Viqr),
        "Việt Nam đất nước"
    );
    assert_eq!(
        vn::from_unicode("Việt", VnEncoding::UnicodeComposite),
        "Viê\u{323}t"
    );
    // NFD đầy đủ (e + mũ + nặng) cũng dựng lại được.
    assert_eq!(
        vn::to_unicode("Vie\u{302}\u{323}t", VnEncoding::UnicodeComposite),
        "Việt"
    );
}

#[test]
fn viqr_keeps_sentence_punctuation_and_escapes() {
    assert_eq!(
        vn::to_unicode("To^i ddi ho.c. Ba.n ddi kho^ng?", VnEncoding::Viqr),
        "Tôi đi học. Bạn đi không?"
    );
    let tricky = "Hello? I'm a.b and dd\\ test";
    let encoded = vn::from_unicode(tricky, VnEncoding::Viqr);
    assert_eq!(vn::to_unicode(&encoded, VnEncoding::Viqr), tricky);
}

#[test]
fn detects_encodings() {
    assert_eq!(
        vn::detect("Céng hoµ x· héi chñ nghÜa ViÖt Nam"),
        Some(VnEncoding::Tcvn3)
    );
    assert_eq!(
        vn::detect("Coäng hoøa xaõ hoäi chuû nghóa Vieät Nam"),
        Some(VnEncoding::Vni)
    );
    assert_eq!(vn::detect("Coäng hoøa"), Some(VnEncoding::Vni));
    assert_eq!(vn::detect("Cộng hòa xã hội"), Some(VnEncoding::Unicode));
    assert_eq!(
        vn::detect("Cô\u{323}ng ho\u{300}a"),
        Some(VnEncoding::UnicodeComposite)
    );
    assert_eq!(
        vn::detect("Co^.ng ho`a xa~ ho^.i chu? nghi~a Vie^.t Nam"),
        Some(VnEncoding::Viqr)
    );
    assert_eq!(vn::detect("Hello world"), None);
    let vw = vn::from_unicode("Cộng hòa xã hội chủ nghĩa Việt Nam", VnEncoding::VietwareX);
    assert_eq!(vn::detect(&vw), Some(VnEncoding::VietwareX));
    let bk = vn::from_unicode("Cộng hòa xã hội chủ nghĩa Việt Nam", VnEncoding::BkHcm2);
    assert_eq!(vn::detect(&bk), Some(VnEncoding::BkHcm2));
}

#[test]
fn auto_to_unicode_tool() {
    let out = vn::run_text_tool(
        &TextTool::AutoToUnicode,
        "Céng hoµ x· héi chñ nghÜa ViÖt Nam",
    )
    .unwrap();
    assert_eq!(out, "Cộng hoà xã hội chủ nghĩa Việt Nam");
}

#[test]
fn case_modes() {
    let s = "cỘNG hòa xã HỘI. đất nước ơi! ưu tiên";
    assert_eq!(
        vn::change_case(s, CaseMode::Upper),
        "CỘNG HÒA XÃ HỘI. ĐẤT NƯỚC ƠI! ƯU TIÊN"
    );
    assert_eq!(
        vn::change_case(s, CaseMode::Lower),
        "cộng hòa xã hội. đất nước ơi! ưu tiên"
    );
    assert_eq!(
        vn::change_case(s, CaseMode::Sentence),
        "Cộng hòa xã hội. Đất nước ơi! Ưu tiên"
    );
    assert_eq!(
        vn::change_case(s, CaseMode::Title),
        "Cộng Hòa Xã Hội. Đất Nước Ơi! Ưu Tiên"
    );
    assert_eq!(vn::change_case("Ấy", CaseMode::Toggle), "ấY");
    for c in vn::accented_letters() {
        let s = c.to_string();
        let flipped = vn::change_case(&vn::change_case(&s, CaseMode::Toggle), CaseMode::Toggle);
        assert_eq!(flipped, s);
    }
}

#[test]
fn remove_diacritics() {
    assert_eq!(
        vn::remove_diacritics("Nguyễn Văn Đức, Phạm Thị Ước"),
        "Nguyen Van Duc, Pham Thi Uoc"
    );
}

fn words(n: &str) -> String {
    vn::number_to_words(n, NumberWords::default()).unwrap()
}

#[test]
fn reads_numbers_like_the_add_in() {
    assert_eq!(words("0"), "Không");
    assert_eq!(words("10"), "Mười");
    assert_eq!(words("15"), "Mười lăm");
    assert_eq!(words("21"), "Hai mươi mốt");
    assert_eq!(words("24"), "Hai mươi bốn");
    assert_eq!(words("105"), "Một trăm linh năm");
    assert_eq!(words("1001"), "Một nghìn, không trăm linh một");
    assert_eq!(words("1000000"), "Một triệu");
    assert_eq!(words("1000000000"), "Một tỷ");
    assert_eq!(
        words("1234567"),
        "Một triệu, hai trăm ba mươi bốn nghìn, năm trăm sáu mươi bảy"
    );
    assert_eq!(words("1.234.567"), words("1234567"));
    assert_eq!(words("2000000000000000000"), "Hai tỷ tỷ");
    assert_eq!(
        words("1000002000000000"),
        "Một triệu tỷ, không trăm linh hai tỷ"
    );
    assert_eq!(words("-45"), "Âm bốn mươi lăm");
    assert_eq!(words("12,5"), "Mười hai phẩy năm");
    assert_eq!(words("3,25"), "Ba phẩy hai mươi lăm");
    assert_eq!(words("0,075"), "Không phẩy không bảy năm");
    assert!(vn::number_to_words("12a", NumberWords::default()).is_err());
    let money = vn::number_to_words(
        "1500000",
        NumberWords {
            currency: true,
            chan: true,
        },
    )
    .unwrap();
    assert_eq!(money, "Một triệu, năm trăm nghìn đồng chẵn");
}

#[test]
fn names_split_and_sort() {
    assert_eq!(
        vn::split_name("  Nguyễn   Thị Minh  Khai "),
        ("Nguyễn".into(), "Thị Minh".into(), "Khai".into())
    );
    assert_eq!(
        vn::split_name("Lan"),
        (String::new(), String::new(), "Lan".into())
    );
    let out = vn::run_text_tool(&TextTool::SplitNames, "Trần Văn An\nLê Bình").unwrap();
    assert_eq!(out, "Trần\tVăn\tAn\nLê\t\tBình");
    let sorted = vn::sort_names(
        &[
            "Trần Văn Ân",
            "Lê Thị An",
            "Nguyễn Đức Ánh",
            "Phạm Bình",
            "Võ Văn Ăn",
            "Đỗ Đạt",
            "Hồ Dũng",
        ],
        false,
    );
    assert_eq!(
        sorted,
        [
            "Lê Thị An",
            "Nguyễn Đức Ánh",
            "Võ Văn Ăn",
            "Trần Văn Ân",
            "Phạm Bình",
            "Hồ Dũng",
            "Đỗ Đạt"
        ]
    );
}

#[test]
fn date_text_follows_nd30() {
    assert_eq!(
        vn::date_text("5/2/2026").unwrap(),
        "ngày 05 tháng 02 năm 2026"
    );
    assert_eq!(
        vn::date_text("30/11/2026").unwrap(),
        "ngày 30 tháng 11 năm 2026"
    );
    assert_eq!(
        vn::date_text("15-03-2026").unwrap(),
        "ngày 15 tháng 3 năm 2026"
    );
    assert!(vn::date_text("31/2/2026").is_err());
    assert!(vn::run_text_tool(&TextTool::DateText, "")
        .unwrap()
        .starts_with("ngày "));
}

#[test]
fn fonts_follow_target_encoding() {
    assert_eq!(
        vn::font_for(VnEncoding::Unicode, ".VnTime", "Times New Roman").as_deref(),
        Some("Times New Roman")
    );
    assert_eq!(
        vn::font_for(VnEncoding::Unicode, ".VnArialH", "Times New Roman").as_deref(),
        Some("Arial")
    );
    assert_eq!(
        vn::font_for(VnEncoding::Unicode, "VNI-Helve", "Times New Roman").as_deref(),
        Some("Arial")
    );
    assert_eq!(
        vn::font_for(VnEncoding::Unicode, "Arial", "Times New Roman"),
        None
    );
    assert_eq!(
        vn::font_for(VnEncoding::Tcvn3, "Times New Roman", "x").as_deref(),
        Some(".VnTime")
    );
    assert_eq!(
        vn::font_for(VnEncoding::Vni, "Arial", "x").as_deref(),
        Some("VNI-Helve")
    );
    assert_eq!(vn::font_for(VnEncoding::Vni, "VNI-Times", "x"), None);
    assert_eq!(vn::encoding_for_font("VnTimes2"), Some(VnEncoding::BkHcm2));
    assert_eq!(
        vn::encoding_for_font("VNarial"),
        Some(VnEncoding::VietwareX)
    );
    assert!(vn::is_tcvn3_upper_font(".VnTimeH"));
}

#[test]
fn cp1252_round_trip() {
    let bytes: Vec<u8> = (0u8..=255)
        .filter(|b| ![0x81, 0x8D, 0x8F, 0x90, 0x9D].contains(b))
        .collect();
    let text = vn::decode_cp1252(&bytes);
    assert_eq!(vn::encode_cp1252(&text).unwrap(), bytes);
    assert_eq!(vn::decode_cp1252(&[0x93, 0xAD]), "\u{201C}\u{AD}");
    assert_eq!(vn::encode_cp1252("ộ"), None);
}

#[test]
fn text_tool_json_contract() {
    let tool: TextTool =
        serde_json::from_str(r#"{"kind":"number_to_words","currency":true}"#).unwrap();
    assert_eq!(
        tool,
        TextTool::NumberToWords {
            currency: true,
            chan: false
        }
    );
    let tool: TextTool =
        serde_json::from_str(r#"{"kind":"convert","from":"tcvn3","to":"unicode"}"#).unwrap();
    assert_eq!(
        tool,
        TextTool::Convert {
            from: VnEncoding::Tcvn3,
            to: VnEncoding::Unicode
        }
    );
    let tool: TextTool = serde_json::from_str(r#"{"kind":"case","mode":"title"}"#).unwrap();
    assert_eq!(
        tool,
        TextTool::Case {
            mode: CaseMode::Title
        }
    );
    let tool: TextTool = serde_json::from_str(r#"{"kind":"sort_names"}"#).unwrap();
    assert_eq!(tool, TextTool::SortNames { descending: false });
    let out = vn::run_text_tool(&TextTool::CleanSpaces, "  a   b \r\n c  ").unwrap();
    assert_eq!(out, "a b\r\nc");
}
