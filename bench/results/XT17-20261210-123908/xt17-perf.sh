#!/usr/bin/env bash
# XT17 (fixed): post-merge performance re-baseline, launch pattern copied from xt14-matrix.sh:
#   --ctx 262144 --kv q8 --spec 2 --mmproj (no --ngram flag — it does not exist; ngram is not a CLI arg)
#   health gate = port responds (NOT loaded:true — load happens on first request)
#   swap killed during probe, restored at the end with a serving verification request.
set -u
cd "$HOME/AMD-XTX-Qwen4-Engine"
BIN=target/release/amd-engine-server
MMPROJ=/home/andrei/models/Qwen4-35B-A3B/mmproj-BF16.gguf
export PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1
export AMD_ENGINE_MODEL=/home/andrei/models/Qwen4-35B-A3B/UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf
export LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libjemalloc.so.2
export MALLOC_CONF="dirty_decay_ms:1000,muzzy_decay_ms:1000"
unset MOE_SPILL_FORCE MOE_FOOTPRINT_LOG MOE_FOOTPRINT_EVERY MOE_SLOTS_MAX

: > /tmp/xt17-timings.txt

pkill -f "llama-[s]wap" 2>/dev/null || true
pkill -f "amd-engine-[s]erver" 2>/dev/null || true
sleep 5

run_case() {
  local name="$1" payload="$2"
  pkill -f "amd-engine-[s]erver" 2>/dev/null || true
  sleep 3
  nohup "$BIN" --ctx 262144 --kv q8 --spec 2 --mmproj "$MMPROJ" \
    --host 127.0.0.1 --port 5805 --round-log "/tmp/xt17-roundlog-$name.jsonl" \
    > "/tmp/xt17-server-$name.log" 2>&1 &
  local spid=$! up=0 i
  for i in $(seq 1 60); do
    if curl -s -m 2 -o /dev/null http://127.0.0.1:5805/health 2>/dev/null; then up=1; break; fi
    sleep 1
  done
  if [ "$up" != "1" ]; then echo "$name: NOT RESPONDING"; tail -3 "/tmp/xt17-server-$name.log"; kill $spid 2>/dev/null; return 1; fi
  local t0 t1
  t0=$(date +%s.%N)
  curl -s -m 900 http://127.0.0.1:5805/v1/chat/completions \
    -H "Content-Type: application/json" -d @"$payload" > /tmp/xt17-resp-$name.json
  t1=$(date +%s.%N)
  echo "$name $(echo "$t1 $t0" | awk '{printf "%.1f", $1-$2}')s" >> /tmp/xt17-timings.txt
}

run_case long     /tmp/xt14-p-long.json
run_case toolcall /tmp/xt14-p-toolcall.json
run_case patch    /tmp/xt14-p-patch.json
run_case novel    /tmp/xt14-p-novel.json

echo "=== probe done, restoring serving ==="
pkill -f "amd-engine-[s]erver" 2>/dev/null || true
sleep 2
nohup "$HOME/llama-swap/start-server.sh" >> /tmp/llama-swap-restart.log 2>&1 &
sleep 3
curl -s -m 300 http://127.0.0.1:8080/v1/chat/completions -H 'Content-Type: application/json' \
  -d '{"model":"amd-engine","messages":[{"role":"user","content":"Say ok"}],"max_tokens":16,"chat_template_kwargs":{"enable_thinking":false}}' | head -c 80
echo; curl -s -m 10 http://127.0.0.1:5805/health; echo
echo "=== XT17 timings ==="
cat /tmp/xt17-timings.txt