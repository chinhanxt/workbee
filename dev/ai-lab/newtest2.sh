#!/usr/bin/env bash
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_DEV_DEBUG=0 WORKBEE_PDFIUM_DIR=$HOME/workbee/third_party/pdfium/lib
cd ~/workbee && cargo build -q -p workbee-ai --example ai_tool || exit 1
T=target/debug/examples/ai_tool; D=/tmp/aitest3; rm -rf $D; mkdir -p $D
cp ~/ai-lab/samples/cong-van.png ~/ai-lab/samples/bang-luong.png $D/; cp /tmp/aitest2/thong-bao-loi.docx /tmp/aitest2/cong-van-ai.docx $D/ 2>/dev/null
run(){ echo "===== $1"; s=$(date +%s); $T "$1" "$2" > $D/out-$1.txt 2> $D/err-$1.txt; echo "rc=$? $(( $(date +%s)-s ))s"; head -c 1600 $D/out-$1.txt; echo; grep LỖI $D/err-$1.txt; }
$T ai_read "{\"files\":[\"$D/bang-luong.png\"],\"output\":\"xlsx\"}" >/dev/null 2>&1
run ai_formula "{\"request\":\"Tổng lương của những người có chức vụ Trưởng phòng hoặc Phó phòng\",\"file\":\"$D/bang-luong-ai.xlsx\"}"
run ai_formula "{\"request\":\"Đếm số người sinh trước năm 1995\",\"file\":\"$D/bang-luong-ai.xlsx\"}"
run ai_tasks "{\"files\":[\"$D/cong-van.png\",\"$D/thong-bao-loi.docx\",\"$D/cong-van-ai.docx\"]}"
run ai_slides "{\"files\":[\"$D/cong-van-ai.docx\",\"$D/cong-van.png\"],\"count\":5,\"audience\":\"họp giao ban\",\"outPath\":\"$D/trinh-chieu.pptx\"}"
cd $D && timeout 120 soffice --headless --convert-to pdf trinh-chieu.pptx >/dev/null 2>&1; ls -la $D | grep -E "pptx|pdf|xlsx"
echo XONG
