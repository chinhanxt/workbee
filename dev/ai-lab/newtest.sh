#!/usr/bin/env bash
# Chạy thật các tính năng AI mới. Kết quả: /tmp/newtest.log
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_DEV_DEBUG=0 WORKBEE_PDFIUM_DIR=$HOME/workbee/third_party/pdfium/lib
cd ~/workbee && cargo build -q -p workbee-ai --example ai_tool || exit 1
T=target/debug/examples/ai_tool; D=/tmp/aitest2; rm -rf $D; mkdir -p $D/anh; cp ~/ai-lab/samples2/* $D/; cp ~/ai-lab/samples/*.png ~/ai-lab/samples/*.jpg $D/anh/; cp $D/bieu-do.png $D/cccd-mau.jpg $D/anh/
run(){ echo "===== $1"; s=$(date +%s); $T "$1" "$2" > $D/out-$1.txt 2> $D/err-$1.txt; echo "rc=$? $(( $(date +%s)-s ))s"; cat $D/out-$1.txt | head -c 1500; echo; grep -E "LỖI" $D/err-$1.txt; }
run ai_word "{\"files\":[\"$D/thong-bao-loi.docx\"],\"task\":\"proofread\"}"
run ai_extract "{\"files\":[\"$D/cccd-mau.jpg\"],\"kind\":\"id_card\"}"
run ai_describe "{\"files\":[\"$D/bieu-do.png\"],\"style\":\"data\"}"
run ai_name_images "{\"files\":[\"$D/anh\"]}"
run ai_find_images "{\"files\":[\"$D/anh\"],\"query\":\"biểu đồ cột số liệu\"}"
run ai_draft "{\"kind\":\"cong-van\",\"points\":\"Phòng Tài chính đề nghị các phòng nộp dự toán ngân sách 2027 trước 10/12/2026; nộp bản giấy và file Excel qua email; liên hệ chị Lan 0912 345 678\",\"values\":{\"coQuanBanHanh\":\"Phòng Tài chính - Kế hoạch\"},\"outPath\":\"$D/cong-van-ai.docx\"}"
run ai_word "{\"files\":[\"$D/thong-bao-loi.docx\"],\"task\":\"translate\",\"language\":\"en\"}"
ls $D
echo XONG
