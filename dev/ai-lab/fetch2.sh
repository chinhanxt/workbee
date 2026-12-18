#!/usr/bin/env bash
cd ~/ai-lab/models
get(){ [ -s "$2" ] || { curl -fL --retry 5 -sS -o "$2.part" "https://huggingface.co/$1/resolve/main/$3" && mv "$2.part" "$2" && echo "ok $2"; }; }
get openbmb/MiniCPM-V-4.7-1B-gguf minicpm47.gguf MiniCPM-V-4_7-1B-Q8_0.gguf
get openbmb/MiniCPM-V-4.7-1B-gguf minicpm47-mmproj.gguf mmproj-model-f16.gguf
get openbmb/MiniCPM-V-4.6-gguf minicpm46.gguf MiniCPM-V-4_6-Q8_0.gguf
get openbmb/MiniCPM-V-4.6-gguf minicpm46-mmproj.gguf mmproj-model-f16.gguf
echo ALL-DONE
