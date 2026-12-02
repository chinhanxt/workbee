//! Tài liệu → bài trình chiếu PowerPoint: AI rút dàn ý (tiêu đề + ý chính từng trang), Workbee dựng tệp .pptx
//! gọn gàng kiểu văn phòng (nền trắng, tiêu đề xanh đậm, gạch nhấn, số trang). Không cần thư viện ngoài.

use std::io::{Cursor, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use workbee_office::error::{OfficeError, Result};
use workbee_office::output::atomic_write;
use workbee_office::tools::ToolContext;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::engine::{self, Ask};
use crate::text::{gather, split_parts, SYSTEM};

/// Một trang nội dung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slide {
    pub title: String,
    pub bullets: Vec<String>,
}

/// Cả bài: trang bìa + các trang nội dung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    pub title: String,
    pub subtitle: String,
    pub slides: Vec<Slide>,
}

const W: i64 = 12_192_000; // 16:9
const H: i64 = 6_858_000;
const EMU_CM: i64 = 360_000;
const BLUE: &str = "0B3D91";
const ACCENT: &str = "1A73E8";
const TEXT: &str = "1F1F1F";
const MUTED: &str = "5F6368";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;

/// Khung chữ ở vị trí (x, y, rộng, cao) EMU, các đoạn đã dựng sẵn.
fn text_box(id: u32, name: &str, frame: (i64, i64, i64, i64), paras: &str, anchor: &str) -> String {
    let (x, y, w, h) = frame;
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" rIns="0" tIns="0" bIns="0" anchor="{anchor}"><a:normAutofit/></a:bodyPr><a:lstStyle/>{paras}</p:txBody></p:sp>"#
    )
}

fn run_para(text: &str, size: u32, color: &str, bold: bool, align: &str, space_after: u32) -> String {
    format!(
        r#"<a:p><a:pPr algn="{align}"><a:spcAft><a:spcPts val="{space_after}"/></a:spcAft></a:pPr><a:r><a:rPr lang="vi-VN" sz="{size}" b="{b}" dirty="0"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="Arial"/><a:cs typeface="Arial"/></a:rPr><a:t>{t}</a:t></a:r></a:p>"#,
        b = u8::from(bold),
        t = esc(text)
    )
}

fn bullet_para(text: &str, size: u32) -> String {
    format!(
        r#"<a:p><a:pPr marL="342900" indent="-342900"><a:spcAft><a:spcPts val="1800"/></a:spcAft><a:buClr><a:srgbClr val="{ACCENT}"/></a:buClr><a:buFont typeface="Arial"/><a:buChar char="•"/></a:pPr><a:r><a:rPr lang="vi-VN" sz="{size}" dirty="0"><a:solidFill><a:srgbClr val="{TEXT}"/></a:solidFill><a:latin typeface="Arial"/><a:cs typeface="Arial"/></a:rPr><a:t>{t}</a:t></a:r></a:p>"#,
        t = esc(text)
    )
}

fn rect(id: u32, x: i64, y: i64, w: i64, h: i64, color: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Nhấn {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#
    )
}

fn slide_xml(shapes: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sld {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
    )
}

fn cover_slide(deck: &Deck) -> String {
    let mut shapes = rect(2, 0, 0, W, 18 * EMU_CM / 10, BLUE);
    shapes += &rect(3, 2 * EMU_CM, H / 2 + EMU_CM / 2, 4 * EMU_CM, EMU_CM / 8, ACCENT);
    shapes += &text_box(4, "Tiêu đề", (2 * EMU_CM, H / 2 - 4 * EMU_CM, W - 4 * EMU_CM, 4 * EMU_CM), &run_para(&deck.title, 4000, BLUE, true, "l", 0), "b");
    if !deck.subtitle.is_empty() {
        shapes += &text_box(5, "Phụ đề", (2 * EMU_CM, H / 2 + EMU_CM, W - 4 * EMU_CM, 3 * EMU_CM), &run_para(&deck.subtitle, 2000, MUTED, false, "l", 0), "t");
    }
    slide_xml(&shapes)
}

fn content_slide(slide: &Slide, number: usize) -> String {
    // Cỡ chữ ý chính co theo số ý để không tràn trang.
    let size = match slide.bullets.len() {
        0..=4 => 2800,
        5 => 2600,
        _ => 2400,
    };
    let mut shapes = rect(2, 0, 0, EMU_CM / 4, H, BLUE);
    shapes += &text_box(3, "Tiêu đề", (15 * EMU_CM / 10, 12 * EMU_CM / 10, W - 3 * EMU_CM, 22 * EMU_CM / 10), &run_para(&slide.title, 3200, BLUE, true, "l", 0), "b");
    shapes += &rect(4, 15 * EMU_CM / 10, 37 * EMU_CM / 10, 3 * EMU_CM, EMU_CM / 10, ACCENT);
    let body: String = slide.bullets.iter().map(|b| bullet_para(b, size)).collect();
    shapes += &text_box(5, "Nội dung", (15 * EMU_CM / 10, 47 * EMU_CM / 10, W - 3 * EMU_CM, H - 65 * EMU_CM / 10), &body, "t");
    shapes += &text_box(6, "Số trang", (W - 4 * EMU_CM, H - 14 * EMU_CM / 10, 3 * EMU_CM, 8 * EMU_CM / 10), &run_para(&number.to_string(), 1200, MUTED, false, "r", 0), "ctr");
    slide_xml(&shapes)
}

const THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Workbee"><a:themeElements><a:clrScheme name="Workbee"><a:dk1><a:srgbClr val="1F1F1F"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="0B3D91"/></a:dk2><a:lt2><a:srgbClr val="F1F3F4"/></a:lt2><a:accent1><a:srgbClr val="1A73E8"/></a:accent1><a:accent2><a:srgbClr val="188038"/></a:accent2><a:accent3><a:srgbClr val="F9AB00"/></a:accent3><a:accent4><a:srgbClr val="D93025"/></a:accent4><a:accent5><a:srgbClr val="9334E6"/></a:accent5><a:accent6><a:srgbClr val="12B5CB"/></a:accent6><a:hlink><a:srgbClr val="1A73E8"/></a:hlink><a:folHlink><a:srgbClr val="9334E6"/></a:folHlink></a:clrScheme><a:fontScheme name="Workbee"><a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Workbee"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#;

/// Dựng tệp .pptx từ dàn ý.
pub fn build_pptx(deck: &Deck) -> Result<Vec<u8>> {
    let zipped = |e: zip::result::ZipError| OfficeError::Invalid(format!("Không dựng được tệp trình chiếu: {e}"));
    let io = |e: std::io::Error| OfficeError::Invalid(format!("Không dựng được tệp trình chiếu: {e}"));
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let count = deck.slides.len() + 1;
    let mut put = |name: &str, body: &str| -> Result<()> {
        zip.start_file(name, opt).map_err(zipped)?;
        zip.write_all(body.as_bytes()).map_err(io)
    };
    let slide_overrides: String = (1..=count)
        .map(|i| format!(r#"<Override PartName="/ppt/slides/slide{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#))
        .collect();
    put(
        "[Content_Types].xml",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>{slide_overrides}<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
        ),
    )?;
    put(
        "_rels/.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#,
    )?;
    put(
        "docProps/core.xml",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>Workbee</dc:creator></cp:coreProperties>"#,
            esc(&deck.title)
        ),
    )?;
    let slide_ids: String = (1..=count).map(|i| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 255 + i, i + 1)).collect();
    put(
        "ppt/presentation.xml",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentation {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{slide_ids}</p:sldIdLst><p:sldSz cx="{W}" cy="{H}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
        ),
    )?;
    let mut pres_rels = String::from(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#);
    for i in 1..=count {
        pres_rels += &format!(r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{i}.xml"/>"#, i + 1);
    }
    pres_rels += &format!(r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#, count + 2);
    put(
        "ppt/_rels/presentation.xml.rels",
        &format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{pres_rels}</Relationships>"#),
    )?;
    let empty_tree = r#"<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree>"#;
    put(
        "ppt/slideMasters/slideMaster1.xml",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>{empty_tree}</p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
        ),
    )?;
    put(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/></Relationships>"#,
    )?;
    put(
        "ppt/slideLayouts/slideLayout1.xml",
        &format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldLayout {NS} type="blank" preserve="1"><p:cSld name="Trống">{empty_tree}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#),
    )?;
    put(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#,
    )?;
    put("ppt/theme/theme1.xml", THEME)?;
    let slide_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#;
    put("ppt/slides/slide1.xml", &cover_slide(deck))?;
    put("ppt/slides/_rels/slide1.xml.rels", slide_rels)?;
    for (i, slide) in deck.slides.iter().enumerate() {
        put(&format!("ppt/slides/slide{}.xml", i + 2), &content_slide(slide, i + 2))?;
        put(&format!("ppt/slides/_rels/slide{}.xml.rels", i + 2), slide_rels)?;
    }
    let cursor = zip.finish().map_err(zipped)?;
    Ok(cursor.into_inner())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlidesArgs {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<PathBuf>,
    /// Số trang nội dung mong muốn (không tính bìa).
    #[serde(default = "default_count")]
    pub count: usize,
    /// Đối tượng / mục đích (vd. "báo cáo lãnh đạo", "tập huấn nhân viên").
    #[serde(default)]
    pub audience: String,
    pub out_path: PathBuf,
}

fn default_count() -> usize {
    8
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlidesReply {
    pub output: PathBuf,
    pub slides: usize,
}

/// Bỏ số thứ tự AI tự thêm vào tiêu đề ("1. Mục tiêu", "II. Kết quả", "Trang 3: ..."); số trang đã có ở góc.
pub fn strip_numbering(title: &str) -> String {
    let t = title.trim();
    let t = t
        .strip_prefix("Trang ")
        .map_or(t, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches([':', '.', ' ']));
    let head: String = t.chars().take_while(|c| c.is_ascii_digit() || matches!(c, 'I' | 'V' | 'X')).collect();
    if !head.is_empty() {
        let rest = &t[head.len()..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return r.trim().to_string();
        }
    }
    t.to_string()
}

/// Dàn ý từ JSON AI trả: bỏ trang rỗng, mỗi trang tối đa 6 ý, mỗi ý tối đa ~160 ký tự.
pub fn deck_from_json(v: &Json) -> Deck {
    let s = |x: &Json| x.as_str().unwrap_or_default().trim().to_string();
    let slides = v["trang"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|t| Slide {
                    title: strip_numbering(&s(&t["tieu_de"])),
                    bullets: t["y"]
                        .as_array()
                        .map(|b| b.iter().map(s).filter(|x| !x.is_empty()).map(|x| x.chars().take(160).collect()).take(6).collect())
                        .unwrap_or_default(),
                })
                .filter(|sl| !sl.title.is_empty() && !sl.bullets.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Deck { title: s(&v["tieu_de"]), subtitle: s(&v["phu_de"]), slides }
}

pub fn run(args: SlidesArgs, ctx: &mut ToolContext<'_>, token: &mut dyn FnMut(&str)) -> Result<SlidesReply> {
    if args.text.trim().is_empty() && args.files.is_empty() {
        return Err(OfficeError::Invalid("Dán chữ hoặc chọn tài liệu trước.".into()));
    }
    let lease = engine::acquire(engine::require_assistant()?, ctx.cancelled)?;
    let (mut source, _) = gather(&args.text, &args.files, &lease, ctx)?;
    if source.chars().count() > 45_000 {
        // Tài liệu dài: ghi ý từng phần rồi làm dàn ý từ ghi chú.
        let mut notes = String::new();
        for part in split_parts(&source, 20_000) {
            let ask = Ask {
                system: Some(SYSTEM),
                prompt: &format!("<tai_lieu>\n{part}\n</tai_lieu>\n\nGhi lại các ý chính, số liệu, kết luận của phần trên, gạch đầu dòng ngắn."),
                images: &[],
                max_tokens: 1500,
                json: false,
            };
            notes.push_str(&engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?);
            notes.push('\n');
        }
        source = notes;
    }
    ctx.log_line("Đang lập dàn ý trình chiếu…");
    let count = args.count.clamp(3, 20);
    let audience = if args.audience.trim().is_empty() { String::new() } else { format!(" Người xem: {}.", args.audience.trim()) };
    let prompt = format!(
        "<tai_lieu>\n{source}\n</tai_lieu>\n\nLập dàn ý bài trình chiếu khoảng {count} trang nội dung từ tài liệu trên.{audience} \
Mỗi trang 3–5 ý ngắn (dưới 20 từ), giữ đúng số liệu, mốc thời gian; trang cuối là kết luận/đề xuất. Không bịa. \
Trả JSON {{\"tieu_de\": \"tiêu đề bài\", \"phu_de\": \"đơn vị/ngày nếu tài liệu có, không thì rỗng\", \"trang\": [{{\"tieu_de\": \"...\", \"y\": [\"...\"]}}]}}."
    );
    let ask = Ask { system: Some(SYSTEM), prompt: &prompt, images: &[], max_tokens: 4000, json: true };
    let reply = engine::ask(&lease, &ask, ctx.cancelled, &mut |_| {})?;
    let v: Json = serde_json::from_str(&reply).map_err(|_| OfficeError::Invalid("Trợ lý trả dàn ý sai định dạng, bấm Làm lại.".into()))?;
    let mut deck = deck_from_json(&v);
    if deck.slides.is_empty() {
        return Err(OfficeError::Invalid("Trợ lý chưa lập được dàn ý, bấm Làm lại.".into()));
    }
    if deck.title.is_empty() {
        deck.title = "Bài trình chiếu".into();
    }
    token(&format!("# {}\n\n", deck.title));
    for (i, sl) in deck.slides.iter().enumerate() {
        token(&format!("## {}. {}\n\n", i + 2, sl.title));
        for b in &sl.bullets {
            token(&format!("- {b}\n"));
        }
        token("\n");
    }
    let mut out = args.out_path.clone();
    if out.extension().is_none_or(|e| !e.eq_ignore_ascii_case("pptx")) {
        out.set_extension("pptx");
    }
    atomic_write(&out, &build_pptx(&deck)?)?;
    Ok(SlidesReply { output: out, slides: deck.slides.len() + 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_titles_lose_ai_numbering() {
        assert_eq!(strip_numbering("1. Yêu cầu nộp dự toán"), "Yêu cầu nộp dự toán");
        assert_eq!(strip_numbering("II. Kết quả"), "Kết quả");
        assert_eq!(strip_numbering("Trang 3: Kết luận"), "Kết luận");
        assert_eq!(strip_numbering("2027 là năm bản lề"), "2027 là năm bản lề");
        assert_eq!(strip_numbering("Ít ví dụ"), "Ít ví dụ");
    }

    #[test]
    fn deck_skips_empty_and_caps_bullets() {
        let v: Json = serde_json::json!({"tieu_de": "Báo cáo", "phu_de": "", "trang": [
            {"tieu_de": "Kết quả", "y": ["a", "b", "c", "d", "e", "f", "g", ""]},
            {"tieu_de": "", "y": ["x"]},
            {"tieu_de": "Trống", "y": []}
        ]});
        let deck = deck_from_json(&v);
        assert_eq!(deck.slides.len(), 1);
        assert_eq!(deck.slides[0].bullets.len(), 6);
    }

    #[test]
    fn pptx_has_every_part_and_escapes_text() {
        let deck = Deck {
            title: "Kế hoạch <2027> & mục tiêu".into(),
            subtitle: "Phòng Tài chính".into(),
            slides: vec![Slide { title: "Mục tiêu".into(), bullets: vec!["Số hoá 100% hồ sơ".into()] }],
        };
        let bytes = build_pptx(&deck).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        for part in ["[Content_Types].xml", "ppt/presentation.xml", "ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/theme/theme1.xml", "ppt/slideMasters/slideMaster1.xml"] {
            assert!(zip.by_name(part).is_ok(), "thiếu {part}");
        }
        let mut cover = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("ppt/slides/slide1.xml").unwrap(), &mut cover).unwrap();
        assert!(cover.contains("Kế hoạch &lt;2027&gt; &amp; mục tiêu"));
    }
}
