#!/usr/bin/env bash
cd ~/ai-lab
for cfg in "qwen4b 1 plain" "qwen4b 2 plain" "qwen4b 1 date" "qwen9b 1 plain" "qwen9b 2 plain"; do timeout 900 venv/bin/python formula_eval.py $cfg 2>&1 | tail -9; done
echo XONG
