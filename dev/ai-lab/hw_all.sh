#!/usr/bin/env bash
# Chạy lần lượt (một việc nặng một lúc). Kết quả: /tmp/hw_all.log
cd ~/ai-lab
until grep -q ALL-DONE /tmp/fetch2.log; do sleep 5; done
for m in qwen4b qwen2b paddle minicpm47 minicpm46; do echo "== chữ viết tay: $m"; timeout 1200 python3 hw_eval.py $m 2>&1 | tail -1; done
for m in minicpm47 minicpm46; do echo "== bộ thử chính: $m"; timeout 1200 python3 eval.py $m 2>&1 | tail -1; done
echo XONG
