"""8 CV (Word) cho vị trí Kế toán tổng hợp, có đáp án: ai đạt đủ tiêu chí bắt buộc, ai thiếu gì."""
import os, subprocess, sys

d = sys.argv[1]
os.makedirs(d, exist_ok=True)
JD = """TUYỂN KẾ TOÁN TỔNG HỢP
Yêu cầu bắt buộc:
- Tối thiểu 3 năm kinh nghiệm kế toán tổng hợp.
- Thành thạo phần mềm kế toán MISA.
- Tốt nghiệp đại học chuyên ngành Kế toán, Kiểm toán hoặc Tài chính.
Ưu tiên:
- Có chứng chỉ kế toán trưởng.
- Sử dụng Excel nâng cao (Pivot Table, VLOOKUP).
- Đọc hiểu tài liệu tiếng Anh chuyên ngành.
Quyền lợi: lương 15-20 triệu, BHXH đầy đủ."""
open(f"{d}/tin-tuyen-dung.txt", "w").write(JD)
cvs = {
    "A-tran-thi-mai": ("Trần Thị Mai", "0912 345 671", "mai.tran@gmail.com", "HỌC VẤN\n2011–2015: Đại học Kinh tế Quốc dân, chuyên ngành Kế toán.\nKINH NGHIỆM\n2017–nay: Kế toán tổng hợp, Công ty CP Thép Việt. Lập báo cáo tài chính, quyết toán thuế, làm sổ sách trên phần mềm MISA SME.NET.\n2015–2017: Kế toán viên, Công ty TNHH Minh Long.\nCHỨNG CHỈ\nChứng chỉ kế toán trưởng (Bộ Tài chính cấp năm 2020). TOEIC 650.\nKỸ NĂNG\nExcel nâng cao: Pivot Table, VLOOKUP, Power Query. Đọc hiểu chuẩn mực IFRS bằng tiếng Anh."),
    "B-le-van-hung": ("Lê Văn Hùng", "0987 654 322", "hung.le@yahoo.com", "HỌC VẤN\n2013–2017: Học viện Tài chính, chuyên ngành Tài chính doanh nghiệp.\nKINH NGHIỆM\n2021–nay: Kế toán tổng hợp tại Công ty Cổ phần Nhựa An Phát, phụ trách sổ cái, báo cáo thuế trên MISA.\n2017–2021: Kế toán công nợ tại Công ty Bia Hà Nội.\nKỸ NĂNG\nThành thạo Excel (VLOOKUP, Pivot Table). Tiếng Anh giao tiếp cơ bản."),
    "C-pham-thu-ha": ("Phạm Thu Hà", "0905 111 223", "ha.pham@gmail.com", "HỌC VẤN\n2016–2020: Đại học Thương mại, chuyên ngành Kế toán.\nKINH NGHIỆM\n2022–nay: Kế toán tổng hợp, Công ty TNHH Hoa Sen Xanh (2 năm). Dùng phần mềm MISA để hạch toán.\n2020–2022: Nhân viên hành chính.\nKỸ NĂNG\nExcel cơ bản."),
    "D-nguyen-quoc-bao": ("Nguyễn Quốc Bảo", "0933 222 334", "bao.nq@outlook.com", "HỌC VẤN\n2006–2010: Đại học Kinh tế TP.HCM, chuyên ngành Kế toán – Kiểm toán.\nKINH NGHIỆM\n2012–nay: Kế toán tổng hợp rồi Kế toán trưởng tại Tập đoàn Đại Dương, hạch toán trên SAP Business One và Fast Accounting.\nCHỨNG CHỈ\nChứng chỉ kế toán trưởng, chứng chỉ ACCA F1–F4.\nKỸ NĂNG\nExcel nâng cao, Pivot Table. Tiếng Anh thành thạo."),
    "E-vo-minh-tuan": ("Võ Minh Tuấn", "0976 543 215", "tuan.vo@gmail.com", "HỌC VẤN\n2014–2018: Đại học Ngoại thương, chuyên ngành Quản trị kinh doanh.\nKINH NGHIỆM\n2018–nay: Chuyên viên kinh doanh (Sales Executive) tại Công ty Phần mềm FPT, quản lý 40 khách hàng doanh nghiệp, doanh số 12 tỷ/năm.\nKỸ NĂNG\nĐàm phán, thuyết trình, CRM Salesforce. IELTS 7.0."),
    "F-dang-thi-lan": ("Đặng Thị Lan", "0918 777 886", "lan.dang@gmail.com", "HỌC VẤN\n2015–2018: Cao đẳng Kinh tế Kỹ thuật Hà Nội, chuyên ngành Kế toán.\nKINH NGHIỆM\n2019–nay: Kế toán tổng hợp tại Công ty TNHH Gạch Men Á Châu (hơn 5 năm), làm toàn bộ sổ sách trên MISA.\nKỸ NĂNG\nExcel: VLOOKUP, SUMIF, Pivot Table."),
    "G-bui-anh-khoa": ("Bùi Anh Khoa", "0899 123 457", "khoa.bui@gmail.com", "HỌC VẤN\n2020–2024: Đại học Kinh tế – Luật, chuyên ngành Kế toán. Tốt nghiệp loại Giỏi.\nKINH NGHIỆM\n01/2024–06/2024: Thực tập sinh kế toán tại Công ty Kiểm toán Deloitte, nhập liệu trên MISA.\nKỸ NĂNG\nExcel, Word. TOEIC 800."),
    "H-hoang-ngoc-anh": ("Hoàng Ngọc Ánh", "0909 888 998", "anh.hoang@gmail.com", "HỌC VẤN\n2012–2016: Đại học Tài chính – Marketing, chuyên ngành Kế toán doanh nghiệp.\nKINH NGHIỆM\n2020–nay: Kế toán tổng hợp tại Công ty CP Dược Hậu Giang chi nhánh HCM. Sử dụng MISA AMIS.\n2016–2020: Kế toán thuế tại Công ty TNHH Thực phẩm Sài Gòn.\nKỸ NĂNG\nExcel nâng cao (Pivot Table, VLOOKUP, macro). IELTS 6.0, đọc tài liệu chuẩn mực kế toán quốc tế."),
}
for stem, (name, phone, email, body) in cvs.items():
    txt = f"{d}/{stem}.txt"
    open(txt, "w").write(f"{name.upper()}\nĐiện thoại: {phone} | Email: {email}\nVị trí ứng tuyển: Kế toán tổng hợp\n\n{body}\n")
    subprocess.run(["soffice", "--headless", "--convert-to", "docx", "--outdir", d, txt], capture_output=True)
    os.remove(txt)
print(sorted(os.listdir(d)))
