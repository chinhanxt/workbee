//! Mẫu văn bản hành chính theo Nghị định 30/2020/NĐ-CP (Phụ lục I và III), dựng DOCX hoàn chỉnh
//! từ code: không cần file mẫu nhị phân. Khổ A4, lề NĐ30, Times New Roman, số trang giữa đầu trang
//! và ẩn ở trang đầu.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{OfficeError, Result};
use crate::package::Package;
use crate::task::{PagePosition, WordPageFormat, WordPageNumberOptions};
use crate::xml::{Document, Element, Node};

use super::wx::{self, para, para_text_run, run, Align, ParaStyle, RunStyle};

/// Một mẫu văn bản.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: &'static str,
    pub name: &'static str,
    /// Chữ viết tắt tên loại văn bản (Phụ lục III); rỗng với công văn.
    pub abbr: &'static str,
    /// Các trường người dùng điền (tên khoá trong `TemplateValues`).
    pub fields: Vec<&'static str>,
}

/// Thông tin điền vào mẫu. Trường rỗng thì để chỗ trống "..." cho người dùng điền sau.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateValues {
    pub co_quan_chu_quan: String,
    pub co_quan_ban_hanh: String,
    pub viet_tat_co_quan: String,
    pub so: String,
    pub dia_danh: String,
    /// dd/mm/yyyy; rỗng = hôm nay.
    pub ngay: String,
    pub trich_yeu: String,
    pub kinh_gui: String,
    pub nguoi_ky: String,
    pub chuc_vu: String,
    /// "TM." | "KT." | "Q." | "TL." | "TUQ." | "".
    pub quyen_han: String,
    /// Các đoạn nội dung (trợ lý AI soạn). Rỗng thì để dòng chấm chấm cho người dùng tự điền.
    pub noi_dung: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateArgs {
    pub id: String,
    #[serde(default)]
    pub values: TemplateValues,
    pub out_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub output: PathBuf,
}

const COMMON: &[&str] = &[
    "coQuanChuQuan",
    "coQuanBanHanh",
    "vietTatCoQuan",
    "so",
    "diaDanh",
    "ngay",
    "trichYeu",
    "nguoiKy",
    "chucVu",
    "quyenHan",
];

fn info(id: &'static str, name: &'static str, abbr: &'static str, kinh_gui: bool) -> TemplateInfo {
    let mut fields = COMMON.to_vec();
    if kinh_gui {
        fields.push("kinhGui");
    }
    TemplateInfo {
        id,
        name,
        abbr,
        fields,
    }
}

/// Danh sách mẫu.
pub fn list() -> Vec<TemplateInfo> {
    vec![
        info("quyet-dinh", "Quyết định", "QĐ", false),
        info("cong-van", "Công văn", "", true),
        info("to-trinh", "Tờ trình", "TTr", true),
        info("bao-cao", "Báo cáo", "BC", false),
        info("ke-hoach", "Kế hoạch", "KH", false),
        info("thong-bao", "Thông báo", "TB", false),
        info("bien-ban", "Biên bản", "BB", false),
        info("giay-moi", "Giấy mời", "GM", true),
        info("giay-gioi-thieu", "Giấy giới thiệu", "GGT", true),
        info("hop-dong", "Hợp đồng", "HĐ", false),
    ]
}

// ---------------------------------------------------------------- kiểu chữ

const BODY: f64 = 14.0;
/// Rộng vùng chữ: A4 21 cm − lề trái 3 cm − lề phải 2 cm = 16 cm.
const TEXT_WIDTH: i64 = 9072;

fn body_style() -> ParaStyle {
    ParaStyle::align(Align::Both).spacing(0.0, 6.0).line(1.15).first_line(1.27)
}

fn center() -> ParaStyle {
    ParaStyle::align(Align::Center)
}

fn body(text: &str) -> Element {
    para_text_run(text, body_style(), RunStyle::size(BODY))
}

/// Đoạn nội dung mở đầu bằng phần in đậm (ví dụ "Điều 1.").
fn body_lead(lead: &str, text: &str) -> Element {
    para(
        body_style(),
        vec![run(lead, RunStyle::size(BODY).bold()), run(text, RunStyle::size(BODY))],
    )
}

fn italic_body(text: &str) -> Element {
    para_text_run(text, body_style(), RunStyle::size(BODY).italic())
}

fn blank(size: f64) -> Element {
    // WHY có run rỗng mang cỡ chữ: đoạn trống lấy chiều cao theo cỡ của dấu đoạn.
    let mut p = para(ParaStyle::default(), Vec::new());
    let ppr = wx::ppr_mut(&mut p);
    ppr.children.push(Node::Element(wx::rpr(RunStyle::size(size))));
    p
}

fn dots(value: &str, placeholder: &str) -> String {
    let v = value.trim();
    if v.is_empty() {
        placeholder.to_string()
    } else {
        v.to_string()
    }
}

fn upper(text: &str) -> String {
    text.trim().to_uppercase()
}

/// Bảng không viền, độ rộng cột cố định (twip).
fn table(widths: &[i64], cells: Vec<Vec<Element>>) -> Element {
    let none = |side: &str| Element::new(format!("w:{side}")).with_attr("w:val", "nil");
    let mut borders = Element::new("w:tblBorders");
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        borders = borders.with_child(none(side));
    }
    let total: i64 = widths.iter().sum();
    let tbl_pr = Element::new("w:tblPr")
        .with_child(
            Element::new("w:tblW")
                .with_attr("w:w", total.to_string())
                .with_attr("w:type", "dxa"),
        )
        .with_child(Element::new("w:jc").with_attr("w:val", "center"))
        .with_child(borders)
        .with_child(Element::new("w:tblLayout").with_attr("w:type", "fixed"))
        .with_child(
            Element::new("w:tblCellMar")
                .with_child(Element::new("w:left").with_attr("w:w", "0").with_attr("w:type", "dxa"))
                .with_child(Element::new("w:right").with_attr("w:w", "0").with_attr("w:type", "dxa")),
        )
        .with_child(Element::new("w:tblLook").with_attr("w:val", "0000"));
    let mut grid = Element::new("w:tblGrid");
    for w in widths {
        grid = grid.with_child(Element::new("w:gridCol").with_attr("w:w", w.to_string()));
    }
    let mut row = Element::new("w:tr");
    for (w, content) in widths.iter().zip(cells) {
        let mut tc = Element::new("w:tc").with_child(
            Element::new("w:tcPr").with_child(
                Element::new("w:tcW")
                    .with_attr("w:w", w.to_string())
                    .with_attr("w:type", "dxa"),
            ),
        );
        let content = if content.is_empty() {
            vec![para(ParaStyle::default(), Vec::new())]
        } else {
            content
        };
        for p in content {
            tc.children.push(Node::Element(p));
        }
        row.children.push(Node::Element(tc));
    }
    Element::new("w:tbl")
        .with_child(tbl_pr)
        .with_child(grid)
        .with_child(row)
}

// ---------------------------------------------------------------- các khối NĐ30

/// "Số: 12/QĐ-UBND" — công văn: "Số: 12/UBND-VP".
fn number_line(info: &TemplateInfo, v: &TemplateValues) -> String {
    let so = if v.so.trim().is_empty() {
        "      ".to_string()
    } else {
        v.so.trim().to_string()
    };
    let agency = dots(&v.viet_tat_co_quan, "...");
    if info.abbr.is_empty() {
        format!("Số: {so}/{agency}")
    } else {
        format!("Số: {so}/{}-{agency}", info.abbr)
    }
}

/// Địa danh và ngày tháng: "Hà Nội, ngày 05 tháng 02 năm 2026".
fn place_date(v: &TemplateValues) -> Result<String> {
    let date = if v.ngay.trim().is_empty() {
        let (d, m, y) = crate::vn::today_vietnam();
        format!("{d}/{m}/{y}")
    } else {
        v.ngay.trim().to_string()
    };
    let text = crate::vn::date_text(&date)?;
    Ok(format!("{}, {text}", dots(&v.dia_danh, "...")))
}

/// Phần đầu: cơ quan ban hành + số ký hiệu (trái), Quốc hiệu + Tiêu ngữ + địa danh ngày tháng (phải).
fn heading_table(info: &TemplateInfo, v: &TemplateValues) -> Result<Element> {
    let mut left = Vec::new();
    if !v.co_quan_chu_quan.trim().is_empty() {
        left.push(para_text_run(&upper(&v.co_quan_chu_quan), center(), RunStyle::size(13.0)));
    }
    left.push(para_text_run(
        &upper(&dots(&v.co_quan_ban_hanh, "TÊN CƠ QUAN, TỔ CHỨC")),
        center(),
        RunStyle::size(13.0).bold().underline(),
    ));
    left.push(para_text_run(&number_line(info, v), center().spacing(6.0, 0.0), RunStyle::size(13.0)));
    if info.id == "cong-van" {
        left.push(para_text_run(
            &format!("V/v {}", dots(&v.trich_yeu, "trích yếu nội dung công văn")),
            center().spacing(6.0, 0.0),
            RunStyle::size(12.0),
        ));
    }
    let right = vec![
        para_text_run("CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM", center(), RunStyle::size(12.0).bold()),
        para_text_run("Độc lập - Tự do - Hạnh phúc", center(), RunStyle::size(13.0).bold().underline()),
        para_text_run(&place_date(v)?, center().spacing(12.0, 0.0), RunStyle::size(14.0).italic()),
    ];
    Ok(table(&[3600, TEXT_WIDTH - 3600], vec![left, right]))
}

/// Tên loại văn bản và trích yếu (in hoa đậm, giữa).
fn title_block(name: &str, summary: Option<String>) -> Vec<Element> {
    let mut out = vec![para_text_run(
        &name.to_uppercase(),
        center().spacing(18.0, 0.0),
        RunStyle::size(BODY).bold(),
    )];
    if let Some(summary) = summary {
        out.push(para_text_run(&summary, center().spacing(0.0, 12.0), RunStyle::size(BODY).bold()));
    }
    out
}

fn kinh_gui(v: &TemplateValues) -> Element {
    para_text_run(
        &format!("Kính gửi: {}", dots(&v.kinh_gui, "......................................")),
        center().spacing(12.0, 12.0),
        RunStyle::size(BODY),
    )
}

/// Hai dòng thẩm quyền ký: (dòng quyền hạn, dòng chức vụ).
fn authority_lines(v: &TemplateValues) -> Vec<String> {
    let title = upper(&dots(&v.chuc_vu, "CHỨC VỤ NGƯỜI KÝ"));
    let agency = upper(&dots(&v.co_quan_ban_hanh, "TÊN CƠ QUAN"));
    match v.quyen_han.trim() {
        "TM." => vec![format!("TM. {agency}"), title],
        "KT." => vec![format!("KT. {title}"), format!("PHÓ {title}")],
        "Q." => vec![format!("Q. {title}")],
        q @ ("TL." | "TUQ.") => vec![format!("{q} {title}"), "CHỨC VỤ NGƯỜI KÝ".into()],
        _ => vec![title],
    }
}

/// Khối "Nơi nhận" (trái) và chữ ký (phải).
fn signature_block(v: &TemplateValues, recipients: &[&str]) -> Element {
    let mut left = vec![para_text_run("Nơi nhận:", ParaStyle::default().spacing(12.0, 0.0), RunStyle::size(12.0).bold().italic())];
    for r in recipients {
        left.push(para_text_run(r, ParaStyle::default(), RunStyle::size(11.0)));
    }
    let mut right = Vec::new();
    for (i, line) in authority_lines(v).iter().enumerate() {
        let style = if i == 0 { center().spacing(12.0, 0.0) } else { center() };
        right.push(para_text_run(line, style, RunStyle::size(BODY).bold()));
    }
    for _ in 0..4 {
        right.push(blank(BODY));
    }
    right.push(para_text_run(&dots(&v.nguoi_ky, "Họ và tên"), center(), RunStyle::size(BODY).bold()));
    table(&[4300, TEXT_WIDTH - 4300], vec![left, right])
}

/// Hai bên ký ngang nhau (biên bản, hợp đồng).
fn dual_signature(left_title: &str, right_title: &str, left_name: &str, right_name: &str) -> Element {
    let side = |title: &str, name: &str| {
        let mut out = vec![para_text_run(title, center().spacing(12.0, 0.0), RunStyle::size(BODY).bold())];
        out.push(para_text_run("(Ký, ghi rõ họ tên)", center(), RunStyle::size(BODY).italic()));
        for _ in 0..3 {
            out.push(blank(BODY));
        }
        out.push(para_text_run(name, center(), RunStyle::size(BODY).bold()));
        out
    };
    let half = TEXT_WIDTH / 2;
    table(&[half, TEXT_WIDTH - half], vec![side(left_title, left_name), side(right_title, right_name)])
}

/// Đoạn đề mục La Mã ("I. KẾT QUẢ...") in đậm như khung mẫu; đoạn khác là đoạn thường.
fn section_or_body(text: &str) -> Element {
    let t = text.trim();
    let roman = t.split_once(". ").is_some_and(|(head, _)| !head.is_empty() && head.chars().all(|c| matches!(c, 'I' | 'V' | 'X' | 'L')));
    if roman {
        para_text_run(t, ParaStyle::align(Align::Both).spacing(6.0, 6.0).first_line(1.27), RunStyle::size(BODY).bold())
    } else {
        body(t)
    }
}

/// "Điều 1. Nội dung" → chữ "Điều 1." in đậm như khung mẫu Quyết định.
fn article_or_body(text: &str) -> Element {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("Điều ") {
        if let Some((num, content)) = rest.split_once(". ") {
            if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                return body_lead(&format!("Điều {num}. "), content);
            }
        }
    }
    body(t)
}

/// Nội dung riêng của từng loại văn bản.
fn content(info: &TemplateInfo, v: &TemplateValues) -> Vec<Element> {
    let trich_yeu = dots(&v.trich_yeu, "trích yếu nội dung");
    let agency = dots(&v.co_quan_ban_hanh, "Tên cơ quan, tổ chức");
    let mut out = Vec::new();
    match info.id {
        "quyet-dinh" => {
            out.extend(title_block("Quyết định", Some(format!("Về việc {trich_yeu}"))));
            out.push(para_text_run(
                &format!("{} {}", upper(&dots(&v.chuc_vu, "THẨM QUYỀN BAN HÀNH")), upper(&agency)),
                center().spacing(6.0, 12.0),
                RunStyle::size(BODY).bold(),
            ));
            out.push(italic_body("Căn cứ ..........................................................................................;"));
            out.push(italic_body("Căn cứ ..........................................................................................;"));
            out.push(italic_body("Theo đề nghị của ..............................................................................."));
            out.push(para_text_run("QUYẾT ĐỊNH:", center().spacing(12.0, 12.0), RunStyle::size(BODY).bold()));
            if v.noi_dung.is_empty() {
                out.push(body_lead("Điều 1. ", "........................................................................................................."));
                out.push(body_lead("Điều 2. ", "........................................................................................................."));
            } else {
                out.extend(v.noi_dung.iter().map(|p| article_or_body(p)));
            }
            out.push(body_lead(
                "Điều 3. ",
                "Chánh Văn phòng, Thủ trưởng các đơn vị và cá nhân có liên quan chịu trách nhiệm thi hành Quyết định này./.",
            ));
            out.push(signature_block(v, &["- Như Điều 3;", "- ...............;", "- Lưu: VT, ....."]));
        }
        "cong-van" => {
            out.push(kinh_gui(v));
            if v.noi_dung.is_empty() {
                out.push(body("Nội dung công văn ......................................................................................................................"));
                out.push(body("..................................................................................................................................................................."));
                out.push(body(&format!("{agency} trân trọng đề nghị Quý cơ quan quan tâm, phối hợp./.")));
            } else {
                out.extend(v.noi_dung.iter().map(|p| body(p)));
            }
            out.push(signature_block(v, &["- Như trên;", "- ...............;", "- Lưu: VT, ....."]));
        }
        "to-trinh" => {
            out.extend(title_block("Tờ trình", Some(format!("Về việc {trich_yeu}"))));
            out.push(kinh_gui(v));
            if v.noi_dung.is_empty() {
                out.push(body("Căn cứ ............................................................................................................."));
                out.push(body("1. Sự cần thiết: ........................................................................................................."));
                out.push(body("2. Nội dung đề xuất: ................................................................................................"));
                out.push(body(&format!("{agency} kính trình ............................ xem xét, quyết định./.")));
            } else {
                out.extend(v.noi_dung.iter().map(|p| body(p)));
            }
            out.push(signature_block(v, &["- Như trên;", "- ...............;", "- Lưu: VT, ....."]));
        }
        "bao-cao" | "ke-hoach" | "thong-bao" => {
            let (name, parts): (&str, &[&str]) = match info.id {
                "bao-cao" => ("Báo cáo", &["I. KẾT QUẢ THỰC HIỆN", "II. TỒN TẠI, HẠN CHẾ", "III. PHƯƠNG HƯỚNG, NHIỆM VỤ"]),
                "ke-hoach" => ("Kế hoạch", &["I. MỤC ĐÍCH, YÊU CẦU", "II. NỘI DUNG", "III. TỔ CHỨC THỰC HIỆN"]),
                _ => ("Thông báo", &[]),
            };
            out.extend(title_block(name, Some(trich_yeu.clone())));
            if !v.noi_dung.is_empty() {
                out.extend(v.noi_dung.iter().map(|p| section_or_body(p)));
                out.push(signature_block(v, &["- ...............;", "- ...............;", "- Lưu: VT, ....."]));
                return out;
            }
            out.push(body("Căn cứ ............................................................................................................."));
            for part in parts {
                out.push(para_text_run(part, ParaStyle::align(Align::Both).spacing(6.0, 6.0).first_line(1.27), RunStyle::size(BODY).bold()));
                out.push(body("..................................................................................................................................................................."));
            }
            if parts.is_empty() {
                out.push(body(&format!("{agency} thông báo: ...................................................................................")));
            }
            out.push(signature_block(v, &["- ...............;", "- ...............;", "- Lưu: VT, ....."]));
        }
        "bien-ban" => {
            out.extend(title_block("Biên bản", Some(trich_yeu.clone())));
            out.push(body("Thời gian bắt đầu: ........ giờ ........ ngày ........ tháng ........ năm ........"));
            out.push(body("Địa điểm: ..........................................................................................................."));
            out.push(body("Thành phần tham dự: .........................................................................................."));
            out.push(body("Chủ trì: ................................................ Thư ký (người ghi biên bản): .........................."));
            out.push(para_text_run("Nội dung (theo diễn biến cuộc họp/hội nghị/hội thảo):", body_style(), RunStyle::size(BODY).bold()));
            if v.noi_dung.is_empty() {
                out.push(body("..................................................................................................................................................................."));
            } else {
                out.extend(v.noi_dung.iter().map(|p| body(p)));
            }
            out.push(body("Cuộc họp kết thúc vào ........ giờ ........, ngày ........ tháng ........ năm ......../."));
            out.push(dual_signature("THƯ KÝ", "CHỦ TRÌ", "Họ và tên", &dots(&v.nguoi_ky, "Họ và tên")));
        }
        "giay-moi" => {
            out.extend(title_block("Giấy mời", Some(trich_yeu.clone())));
            out.push(body(&format!("{agency} trân trọng kính mời: {}", dots(&v.kinh_gui, "......................................"))));
            out.push(body("Tới dự: ............................................................................................................"));
            out.push(body("Thời gian: ........ giờ ........, ngày ........ tháng ........ năm ........"));
            out.push(body("Địa điểm: ..........................................................................................................."));
            out.push(body("Rất mong Quý vị đến dự đúng giờ./."));
            out.push(signature_block(v, &["- Như trên;", "- Lưu: VT, ....."]));
        }
        "giay-gioi-thieu" => {
            out.extend(title_block("Giấy giới thiệu", None));
            out.push(body(&format!("{agency} trân trọng giới thiệu:")));
            out.push(body("Ông (bà): ................................................................................................................"));
            out.push(body("Chức vụ: ................................................................................................................."));
            out.push(body(&format!("Được cử đến: {}", dots(&v.kinh_gui, "......................................................................................................."))));
            out.push(body(&format!("Về việc: {trich_yeu}")));
            out.push(body("Đề nghị Quý cơ quan tạo điều kiện để ông (bà) có tên ở trên hoàn thành nhiệm vụ./."));
            out.push(body("Giấy này có giá trị đến hết ngày ................................................"));
            out.push(signature_block(v, &["- Như trên;", "- Lưu: VT."]));
        }
        _ => {
            out.extend(title_block("Hợp đồng", Some(trich_yeu.clone())));
            out.push(italic_body("Căn cứ Bộ luật Dân sự ngày 24 tháng 11 năm 2015;"));
            out.push(italic_body("Căn cứ nhu cầu và khả năng của hai bên,"));
            out.push(body("Hôm nay, ngày ........ tháng ........ năm ........, tại ............................................., chúng tôi gồm:"));
            out.push(para_text_run(&format!("BÊN A: {}", upper(&agency)), body_style(), RunStyle::size(BODY).bold()));
            out.push(body("Địa chỉ: ........................................ Điện thoại: ........................................"));
            out.push(body(&format!("Đại diện: {} Chức vụ: {}", dots(&v.nguoi_ky, "........................................"), dots(&v.chuc_vu, ".................."))));
            out.push(para_text_run("BÊN B: ..........................................................................", body_style(), RunStyle::size(BODY).bold()));
            out.push(body("Địa chỉ: ........................................ Điện thoại: ........................................"));
            out.push(body("Hai bên thống nhất ký kết hợp đồng với các điều khoản sau:"));
            for (i, name) in ["Nội dung công việc", "Giá trị hợp đồng và phương thức thanh toán", "Quyền và nghĩa vụ của các bên", "Điều khoản chung"].iter().enumerate() {
                out.push(body_lead(&format!("Điều {}. {name}", i + 1), ""));
                out.push(body("..................................................................................................................................................................."));
            }
            out.push(body("Hợp đồng được lập thành 02 bản có giá trị pháp lý như nhau, mỗi bên giữ 01 bản./."));
            out.push(dual_signature("ĐẠI DIỆN BÊN A", "ĐẠI DIỆN BÊN B", &dots(&v.nguoi_ky, "Họ và tên"), "Họ và tên"));
        }
    }
    out
}

// ---------------------------------------------------------------- gói DOCX

fn styles_xml() -> Document {
    let rpr_default = Element::new("w:rPrDefault").with_child(
        Element::new("w:rPr")
            .with_child(
                Element::new("w:rFonts")
                    .with_attr("w:ascii", "Times New Roman")
                    .with_attr("w:eastAsia", "Times New Roman")
                    .with_attr("w:hAnsi", "Times New Roman")
                    .with_attr("w:cs", "Times New Roman"),
            )
            .with_child(wx::w_val("sz", "28"))
            .with_child(wx::w_val("szCs", "28"))
            .with_child(Element::new("w:lang").with_attr("w:val", "vi-VN").with_attr("w:eastAsia", "en-US")),
    );
    let ppr_default = Element::new("w:pPrDefault").with_child(
        Element::new("w:pPr").with_child(
            Element::new("w:spacing")
                .with_attr("w:after", "0")
                .with_attr("w:line", "240")
                .with_attr("w:lineRule", "auto"),
        ),
    );
    let normal = Element::new("w:style")
        .with_attr("w:type", "paragraph")
        .with_attr("w:default", "1")
        .with_attr("w:styleId", "Normal")
        .with_child(wx::w_val("name", "Normal"))
        .with_child(Element::new("w:qFormat"));
    let table_normal = Element::new("w:style")
        .with_attr("w:type", "table")
        .with_attr("w:default", "1")
        .with_attr("w:styleId", "TableNormal")
        .with_child(wx::w_val("name", "Normal Table"))
        .with_child(
            Element::new("w:tblPr").with_child(
                Element::new("w:tblCellMar")
                    .with_child(Element::new("w:left").with_attr("w:w", "108").with_attr("w:type", "dxa"))
                    .with_child(Element::new("w:right").with_attr("w:w", "108").with_attr("w:type", "dxa")),
            ),
        );
    Document {
        root: Element::new("w:styles")
            .with_attr("xmlns:w", wx::NS_W)
            .with_child(Element::new("w:docDefaults").with_child(rpr_default).with_child(ppr_default))
            .with_child(normal)
            .with_child(table_normal),
        prolog: Vec::new(),
    }
}

fn settings_xml() -> Document {
    Document {
        root: Element::new("w:settings")
            .with_attr("xmlns:w", wx::NS_W)
            .with_child(wx::w_val("defaultTabStop", "720"))
            .with_child(wx::w_val("characterSpacingControl", "doNotCompress"))
            .with_child(
                Element::new("w:compat").with_child(
                    Element::new("w:compatSetting")
                        .with_attr("w:name", "compatibilityMode")
                        .with_attr("w:uri", "http://schemas.microsoft.com/office/word")
                        .with_attr("w:val", "15"),
                ),
            ),
        prolog: Vec::new(),
    }
}

/// sectPr A4 dọc, lề NĐ30: trên 2, dưới 2, trái 3, phải 2 cm.
pub fn nd30_sect_pr() -> Element {
    Element::new("w:sectPr")
        .with_child(Element::new("w:pgSz").with_attr("w:w", "11906").with_attr("w:h", "16838"))
        .with_child(
            Element::new("w:pgMar")
                .with_attr("w:top", "1134")
                .with_attr("w:right", "1134")
                .with_attr("w:bottom", "1134")
                .with_attr("w:left", "1701")
                .with_attr("w:header", "567")
                .with_attr("w:footer", "567")
                .with_attr("w:gutter", "0"),
        )
        .with_child(Element::new("w:cols").with_attr("w:space", "720"))
}

/// Gói DOCX trống tối thiểu chứa `body` (đã có sectPr cuối).
pub fn build_package(body: Vec<Element>, title: &str) -> Result<Package> {
    let types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, data) in [
        ("[Content_Types].xml", types),
        ("_rels/.rels", root_rels),
        ("word/_rels/document.xml.rels", doc_rels),
    ] {
        zip.start_file(name, options)
            .map_err(|e| OfficeError::Invalid(format!("Không dựng được gói DOCX: {e}")))?;
        zip.write_all(data.as_bytes())
            .map_err(|e| OfficeError::Invalid(format!("Không dựng được gói DOCX: {e}")))?;
    }
    let bytes = zip
        .finish()
        .map_err(|e| OfficeError::Invalid(format!("Không dựng được gói DOCX: {e}")))?
        .into_inner();
    let mut pkg = Package::from_bytes(&bytes, Path::new("mau.docx"))?;
    let mut body_el = Element::new("w:body");
    for e in body {
        body_el.children.push(Node::Element(e));
    }
    let document = Document {
        root: Element::new("w:document")
            .with_attr("xmlns:w", wx::NS_W)
            .with_attr("xmlns:r", wx::NS_R)
            .with_child(body_el),
        prolog: Vec::new(),
    };
    pkg.set_xml("word/document.xml", &document);
    pkg.set_xml("word/styles.xml", &styles_xml());
    pkg.set_xml("word/settings.xml", &settings_xml());
    crate::props::set_author_title(&mut pkg, "", title)?;
    Ok(pkg)
}

/// Dựng gói DOCX cho mẫu `id` (chưa ghi ra đĩa).
pub fn build(id: &str, v: &TemplateValues) -> Result<Package> {
    let info = list()
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| OfficeError::Invalid(format!("Không có mẫu văn bản {id}.")))?;
    let mut body = vec![heading_table(&info, v)?];
    body.extend(content(&info, v));
    body.push(nd30_sect_pr());
    let mut pkg = build_package(body, info.name)?;
    // Số trang: giữa đầu trang, ẩn ở trang đầu (NĐ30, khoản 5 Điều 15... Phụ lục I).
    crate::word::page_numbers(
        &mut pkg,
        &WordPageNumberOptions {
            position: PagePosition::TopCenter,
            format: WordPageFormat::Arabic,
            start_number: 1,
            skip_pages: 0,
            font: "Times New Roman".into(),
            font_size: 14.0,
            distance_cm: 1.0,
            different_first: true,
            different_odd_even: false,
            link_previous: true,
        },
    )?;
    Ok(pkg)
}

pub fn create(a: CreateArgs) -> Result<CreateResult> {
    let mut out = a.out_path.clone();
    if out.extension().is_none_or(|e| !e.eq_ignore_ascii_case("docx")) {
        out.set_extension("docx");
    }
    let pkg = build(&a.id, &a.values)?;
    pkg.save_to(&out)?;
    Ok(CreateResult { output: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> TemplateValues {
        TemplateValues {
            co_quan_chu_quan: "UBND tỉnh Hà Giang".into(),
            co_quan_ban_hanh: "Sở Tài chính".into(),
            viet_tat_co_quan: "STC".into(),
            so: "15".into(),
            dia_danh: "Hà Giang".into(),
            ngay: "05/02/2026".into(),
            trich_yeu: "ban hành quy chế chi tiêu nội bộ".into(),
            kinh_gui: "Ủy ban nhân dân tỉnh".into(),
            nguoi_ky: "Nguyễn Văn An".into(),
            chuc_vu: "Giám đốc".into(),
            quyen_han: "KT.".into(),
            noi_dung: Vec::new(),
        }
    }

    #[test]
    fn ai_content_replaces_dotted_placeholders() {
        let mut v = sample();
        v.noi_dung = vec!["Phòng Tài chính đề nghị các phòng nộp dự toán năm 2027.".into(), "Hạn nộp trước ngày 10/12/2026.".into()];
        let pkg = build("cong-van", &v).unwrap();
        let xml = String::from_utf8(pkg.get("word/document.xml").unwrap().to_vec()).unwrap();
        assert!(xml.contains("nộp dự toán năm 2027") && xml.contains("Hạn nộp trước ngày 10/12/2026."));
        assert!(!xml.contains("Nội dung công văn ....."));
        let mut q = sample();
        q.noi_dung = vec!["Điều 1. Ban hành Quy chế chi tiêu nội bộ.".into()];
        let pkg = build("quyet-dinh", &q).unwrap();
        let xml = String::from_utf8(pkg.get("word/document.xml").unwrap().to_vec()).unwrap();
        assert!(xml.contains("Ban hành Quy chế chi tiêu nội bộ."));
    }

    #[test]
    fn every_template_builds_with_heading_and_page_numbers() {
        for t in list() {
            let pkg = build(t.id, &sample()).unwrap();
            let doc = pkg.xml("word/document.xml").unwrap();
            let text: String = wx::paragraphs(&doc.root).iter().map(|p| wx::para_text(p)).collect::<Vec<_>>().join("\n");
            assert!(text.contains("CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM"), "{}", t.id);
            assert!(text.contains("Hà Giang, ngày 05 tháng 02 năm 2026"), "{}", t.id);
            if t.abbr.is_empty() {
                assert!(text.contains("Số: 15/STC"), "{}", t.id);
                assert!(text.contains("V/v ban hành"), "{}", t.id);
            } else {
                assert!(text.contains(&format!("Số: 15/{}-STC", t.abbr)), "{}", t.id);
            }
            let sect = doc.root.descendants("sectPr");
            assert!(sect.last().unwrap().child("titlePg").is_some(), "{}", t.id);
            assert!(pkg.part_names().any(|n| n.starts_with("word/header")), "{}", t.id);
        }
    }

    #[test]
    fn authority_lines_follow_nd30() {
        let mut v = sample();
        assert_eq!(authority_lines(&v), ["KT. GIÁM ĐỐC", "PHÓ GIÁM ĐỐC"]);
        v.quyen_han = "TM.".into();
        assert_eq!(authority_lines(&v), ["TM. SỞ TÀI CHÍNH", "GIÁM ĐỐC"]);
    }
}
