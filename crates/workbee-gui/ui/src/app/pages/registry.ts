// Danh mục trang/công cụ: một nguồn cho thanh điều hướng, ô tìm kiếm và trang chủ.
// Thêm trang: thêm một mục vào PAGES và component vào PAGE_COMPONENTS (src/app/pages/index.tsx).
import type { IconName } from "../icons";

export type Tone = "blue" | "green" | "red" | "yellow" | "purple" | "teal" | "gray";

export interface PageMeta {
  id: string;
  title: string;
  /** Mô tả ngắn hiện trên thẻ trang chủ và đầu trang. */
  description: string;
  icon: IconName;
  tone: Tone;
  group: string;
  /** Từ khoá tìm kiếm thêm (không dấu cũng được). */
  keywords: string;
}

export const GROUPS: readonly string[] = ["Trợ lý AI", "Văn bản", "Bảng tính", "PDF & ảnh", "Tiếng Việt", "Tệp", "Hệ thống"];

export const PAGES: readonly PageMeta[] = [
  {
    id: "ai-assistant",
    title: "Trợ lý văn bản",
    description: "Tóm tắt, hỏi đáp, trả lời công văn, soạn, viết lại, sửa lỗi, dịch — AI chạy ngay trên máy.",
    icon: "wand_stars",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai tri tue nhan tao tro ly tom tat hoi dap tra loi cong van soan van ban viet lai sua loi chinh ta dich giai thich",
  },
  {
    id: "ai-scan",
    title: "Đọc giấy tờ bằng AI",
    description: "Ảnh chụp, bản scan → Word giữ bảng; bảng → Excel; hoá đơn → bảng kê; danh thiếp → danh bạ.",
    icon: "document_search",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai doc giay to anh chup scan word excel bang hoa don bang ke danh thiep danh ba ocr chu viet tay",
  },
  {
    id: "ai-word",
    title: "Sửa & dịch tệp Word",
    description: "Sửa lỗi có theo dõi thay đổi, viết lại trang trọng, dịch nguyên tệp Word mà giữ định dạng.",
    icon: "spellcheck",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai sua loi chinh ta word theo doi thay doi track changes viet lai trang trong dich tep word giu dinh dang",
  },
  {
    id: "ai-images",
    title: "Ảnh bằng AI",
    description: "Mô tả ảnh, biểu đồ thành đoạn văn; đặt tên ảnh theo nội dung; tìm ảnh bằng lời mô tả.",
    icon: "image",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai anh mo ta bieu do chu thich doi ten anh theo noi dung tim anh bang mo ta",
  },
  {
    id: "ai-tasks",
    title: "Excel bằng AI",
    description: "Văn bản → bảng theo dõi việc cần làm, hạn chót; phân loại một cột Excel theo nhóm chuẩn.",
    icon: "checklist",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai viec can lam han chot bang theo doi cong viec excel cong van ke hoach phan loai cot nhom chuan hoa don vi",
  },
  {
    id: "ai-slides",
    title: "Trình chiếu bằng AI",
    description: "Báo cáo, kế hoạch, tài liệu tập huấn → tệp PowerPoint có dàn ý gọn, đúng số liệu.",
    icon: "slideshow",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai trinh chieu powerpoint pptx slide dan y bai thuyet trinh tap huan bao cao",
  },
  {
    id: "ai-meeting",
    title: "Ghi âm → biên bản",
    description: "Ghi âm, video cuộc họp → bản chép lời tiếng Việt, phụ đề và biên bản họp theo NĐ30.",
    icon: "speech_to_text",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ai ghi am chep loi bien ban hop cuoc hop video phu de srt giong noi",
  },
  {
    id: "ai-command",
    title: "Ra lệnh bằng lời",
    description: "Gõ việc như dặn đồng nghiệp: “chuyển Word sang PDF, gộp, đánh số trang” — xem các bước rồi bấm chạy.",
    icon: "keyboard_command_key",
    tone: "purple",
    group: "Trợ lý AI",
    keywords: "ra lenh bang loi tro ly lenh tu dong nhieu buoc gop chuyen pdf danh so trang nen chu chim tach xoay xoa trang",
  },
  {
    id: "word",
    title: "Định dạng Word",
    description: "Font, lề, số trang, xoay trang, mục lục, đề mục NĐ30, sửa lỗi, bảo mật.",
    icon: "description",
    tone: "blue",
    group: "Văn bản",
    keywords: "word docx font le kho giay so trang muc luc de muc heading ngat phan section xoay ngang bao mat khoa",
  },
  {
    id: "nd30",
    title: "Thể thức NĐ30",
    description: "Soát thể thức văn bản hành chính theo Nghị định 30 và tự sửa lỗi.",
    icon: "fact_check",
    tone: "green",
    group: "Văn bản",
    keywords: "nghi dinh 30 the thuc kiem tra quoc hieu tieu ngu",
  },
  {
    id: "templates",
    title: "Mẫu văn bản",
    description: "Quyết định, Công văn, Tờ trình, Báo cáo… đúng thể thức, điền sẵn thông tin.",
    icon: "library_books",
    tone: "purple",
    group: "Văn bản",
    keywords: "mau quyet dinh cong van to trinh bao cao ke hoach thong bao bien ban giay moi hop dong",
  },
  {
    id: "mail-merge",
    title: "Trộn thư",
    description: "Danh sách Excel + mẫu Word → giấy mời, giấy khen, phiếu lương hàng loạt.",
    icon: "mail",
    tone: "yellow",
    group: "Văn bản",
    keywords: "tron thu mail merge giay moi giay khen hang loat",
  },
  {
    id: "compare",
    title: "So sánh văn bản",
    description: "Tìm chỗ khác nhau giữa hai bản, xuất bản so sánh có theo dõi thay đổi, đếm từ.",
    icon: "difference",
    tone: "teal",
    group: "Văn bản",
    keywords: "so sanh khac nhau diff theo doi thay doi track changes dem tu",
  },
  {
    id: "excel",
    title: "Trang in Excel",
    description: "Số trang, vừa khổ giấy, lặp tiêu đề, ngày dd/mm/yyyy, dọn file, khoá.",
    icon: "table_chart",
    tone: "green",
    group: "Bảng tính",
    keywords: "excel xlsx trang in so trang ngay thang khoa sheet",
  },
  {
    id: "excel-check",
    title: "Soát & đối chiếu Excel",
    description: "Soát lỗi dữ liệu (SĐT, email, CCCD, ngày, số, trùng), đối chiếu hai bảng theo mã, tổng hợp báo cáo từ nhiều tệp.",
    icon: "fact_check",
    tone: "green",
    group: "Bảng tính",
    keywords: "soat loi kiem tra du lieu excel sdt email cccd trung doi chieu so sanh hai bang gia chenh lech tong hop bao cao nhom cong tong pivot",
  },
  {
    id: "excel-tools",
    title: "Excel nâng cao",
    description: "Tách họ tên, chuẩn hoá SĐT, tô trùng, gộp/tách file và sheet, nén ảnh.",
    icon: "dataset",
    tone: "green",
    group: "Bảng tính",
    keywords: "tach ho ten ghep cot so dien thoai trung cccd tuoi gop tach sheet an nen anh",
  },
  {
    id: "pdf",
    title: "PDF",
    description: "Sang PDF, gộp, tách, xoay, đánh số trang, nén, chữ chìm.",
    icon: "picture_as_pdf",
    tone: "red",
    group: "PDF & ảnh",
    keywords: "pdf gop tach nen chu chim watermark so trang xoay",
  },
  {
    id: "ocr",
    title: "Đọc chữ trong ảnh",
    description: "Ảnh chụp, bản scan → Word, TXT hoặc PDF tìm kiếm được.",
    icon: "document_scanner",
    tone: "red",
    group: "PDF & ảnh",
    keywords: "ocr doc chu trong anh scan anh chu nhan dang tesseract",
  },
  {
    id: "doc-clean",
    title: "Làm sạch ảnh chụp",
    description: "Ảnh chụp giấy tờ bằng điện thoại → bản như scan: tự cắt tờ giấy, nắn thẳng, khử bóng, xuất PDF.",
    icon: "scanner",
    tone: "red",
    group: "PDF & ảnh",
    keywords: "lam sach anh chup giay to scan camscanner cat net thang khu bong den trang pdf dien thoai",
  },
  {
    id: "id-photo",
    title: "Ảnh thẻ",
    description: "Ảnh chân dung → ảnh thẻ 3×4, 4×6 nền trắng hoặc xanh, đúng 300 DPI, kèm tờ in 10×15 cm.",
    icon: "account_box",
    tone: "red",
    group: "PDF & ảnh",
    keywords: "anh the 3x4 4x6 2x3 xoa nen tach nen doi nen xanh trang chan dung ho so in anh",
  },
  {
    id: "qr",
    title: "Tạo mã QR",
    description: "Mã QR chuyển khoản VietQR (mọi app ngân hàng quét được, có sẵn số tiền), Wi-Fi, đường link, danh thiếp.",
    icon: "qr_code_2",
    tone: "red",
    group: "PDF & ảnh",
    keywords: "ma qr vietqr chuyen khoan ngan hang thanh toan wifi link danh thiep vcard quet ma in quay",
  },
  {
    id: "encoding",
    title: "Đổi mã & dọn tệp",
    description: "TCVN3, VNI ↔ Unicode cho cả file, chữ hoa/thường, gỡ mã lệnh tự động chứa virus.",
    icon: "translate",
    tone: "blue",
    group: "Tiếng Việt",
    keywords: "doi ma tcvn3 vni unicode font chu hoa thuong don tep ma lenh tu dong macro virus",
  },
  {
    id: "text",
    title: "Chữ tiếng Việt",
    description: "Đổi bảng mã, đọc số thành chữ, tách họ tên, sắp xếp tên, bỏ dấu.",
    icon: "text_fields",
    tone: "blue",
    group: "Tiếng Việt",
    keywords: "doc so thanh chu bo dau sap xep ten ngay thang chu hoa",
  },
  {
    id: "convert",
    title: "Chuyển đổi tệp",
    description: "Ảnh, âm thanh, video, văn bản, file nén: đổi định dạng, nén, đổi cỡ.",
    icon: "swap_horiz",
    tone: "teal",
    group: "Tệp",
    keywords: "chuyen doi anh video am thanh nen zip giai nen webp mp4 mp3",
  },
  {
    id: "rename",
    title: "Đổi tên hàng loạt",
    description: "Đặt tên theo mẫu, số thứ tự, bỏ dấu, tìm/thay, hoàn tác được.",
    icon: "drive_file_rename",
    tone: "gray",
    group: "Tệp",
    keywords: "doi ten hang loat rename so thu tu",
  },
  {
    id: "system",
    title: "Office & hệ thống",
    description: "Font Tiểu học, từ điển chính tả, tiện ích gắn thêm, mẫu mặc định của Word, mã lệnh tự động, dọn virus.",
    icon: "build_circle",
    tone: "gray",
    group: "Hệ thống",
    keywords: "font tieu hoc tu dien chinh ta tien ich gan them add-in mau mac dinh normal ma lenh tu dong macro che do xem an toan protected view virus",
  },
  {
    id: "settings",
    title: "Cài đặt",
    description: "Gói AI, chất lượng, thư mục lưu, menu chuột phải, giao diện sáng/tối.",
    icon: "settings",
    tone: "gray",
    group: "Hệ thống",
    keywords: "cai dat goi ai tai chat luong thu muc menu chuot phai giao dien",
  },
];

export function pageById(id: string): PageMeta | undefined {
  return PAGES.find((p) => p.id === id);
}
