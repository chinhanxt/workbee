#!/usr/bin/env bash
# Tải bộ máy llama.cpp (Vulkan) + model ứng viên để thử AI cho Workbee.
set -u
cd ~/ai-lab
B=b12893
[ -x bin/llama-server ] || { curl -fL -o /tmp/llama.tgz https://github.com/ggml-org/llama.cpp/releases/download/$B/llama-$B-bin-ubuntu-vulkan-x64.tar.gz && tar -xzf /tmp/llama.tgz -C bin --strip-components=1 && echo "engine ok"; }
get(){ [ -s "models/$2" ] || curl -fL --retry 5 -C - -o "models/$2.part" "https://huggingface.co/$1/resolve/main/$3" && mv "models/$2.part" "models/$2" && echo "ok $2"; }
get PaddlePaddle/PaddleOCR-VL-1.6-GGUF paddleocr-vl.gguf PaddleOCR-VL-1.6-GGUF.gguf
get PaddlePaddle/PaddleOCR-VL-1.6-GGUF paddleocr-vl-mmproj.gguf PaddleOCR-VL-1.6-GGUF-mmproj.gguf
get hataphu/PaddleOCR-VL-1.6-vi-gguf paddleocr-vl-vi.gguf paddleocr-vl-1.6-vi-v5.bf16.gguf
get hataphu/PaddleOCR-VL-1.6-vi-gguf paddleocr-vl-vi-mmproj.gguf mmproj-paddleocr-vl-1.6-vi-v5.bf16.gguf
get unsloth/Qwen3.5-4B-GGUF qwen35-4b.gguf Qwen3.5-4B-Q4_K_M.gguf
get unsloth/Qwen3.5-4B-GGUF qwen35-4b-mmproj.gguf mmproj-F16.gguf
get unsloth/Qwen3.5-9B-GGUF qwen35-9b.gguf Qwen3.5-9B-Q4_K_M.gguf
get unsloth/Qwen3.5-9B-GGUF qwen35-9b-mmproj.gguf mmproj-F16.gguf
echo ALL-DONE
