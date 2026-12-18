#!/usr/bin/env bash
# So card tích hợp (Vulkan1) với CPU cho trợ lý và bộ nghe. Kết quả: /tmp/igpu.log
cd ~/ai-lab
sed -i "s/\"--jinja\", \"--no-webui\"\]/\"--jinja\", \"--no-webui\"] + ([\"--device\", os.environ[\"DEV\"]] if os.environ.get(\"DEV\") else [])/" eval.py
cp eval.py eval-dev.py; sed -i "s#results\" / f\"{name}.json\"#results\" / f\"{name}-{os.environ.get(chr(68)+chr(69)+chr(86),chr(120))}.json\"#" eval-dev.py
echo "== trợ lý 4B trên card tích hợp"; DEV=Vulkan1 timeout 1800 python3 eval-dev.py qwen4b | tail -1
echo "== trợ lý 4B CPU (ngl 0)"; NGL=0 DEV=none timeout 2400 python3 eval-dev.py qwen4b | tail -1
W=~/.local/share/workbee/ai/engine/whisper/whisper
for mode in "-dev 1" "-ng"; do s=$(date +%s); LD_LIBRARY_PATH=$W $W/whisper-cli $mode -nt -t 8 -m ~/.local/share/workbee/ai/models/nghe.bin -l vi -np -f /tmp/raw.wav >/dev/null 2>&1; echo "== bộ nghe $mode: $(( $(date +%s)-s )) s"; done
echo XONG
