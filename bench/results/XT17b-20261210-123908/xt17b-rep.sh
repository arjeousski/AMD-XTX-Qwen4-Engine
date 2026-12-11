#!/usr/bin/env bash
# XT17b: 3x interleaved repeats of novel+long on the merged binary (variance pin-down for
# the single-run signals: novel decode +6.3%, long dma -7.2%). Launch pattern = xt14/xt17.
set -u
cd "$HOME/AMD-XTX-Qwen4-Engine"
BIN=target/release/amd-engine-server
MMPROJ=/home/andrei/models/Qwen4-35B-A3B/mmproj-BF16.gguf
export PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1
export AMD_ENGINE_MODEL=/home/andrei/models/Qwen4-35B-A3B/UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf
export LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libjemalloc.so.2
export MALLOC_CONF="dirty_decay_ms:1000,muzzy_decay_ms:1000"
unset MOE_SPILL_FORCE MOE_FOOTPRINT_LOG MOE_FOOTPRINT_EVERY MOE_SLOTS_MAX

: > /tmp/xt17b-timings.txt

pkill -f "llama-[s]wap" 2>/dev/null || true
pkill -f "amd-engine-[s]erver" 2>/dev/null || true
sleep 5

run_case() {
  local name="$1" payload="$2"
  pkill -f "amd-engine-[s]erver" 2>/dev/null || true
  sleep 3
  nohup "$BIN" --ctx 262144 --kv q8 --spec 2 --mmproj "$MMPROJ" \
    --host 127.0.0.1 --port 5805 --round-log "/tmp/xt17b-roundlog-$name.jsonl" \
    > "/tmp/xt17b-server-$name.log" 2>&1 &
  local spid=$! up=0 i
  for i in $(seq 1 60); do
    if curl -s -m 2 -o /dev/null http://127.0.0.1:5805/health 2>/dev/null; then up=1; break; fi
    sleep 1
  done
  if [ "$up" != "1" ]; then echo "$name: NOT RESPONDING"; tail -3 "/tmp/xt17b-server-$name.log"; kill $spid 2>/dev/null; return 1; fi
  curl -s -m 900 http://127.0.0.1:5805/v1/chat/completions \
    -H "Content-Type: application/json" -d @"$payload" > /tmp/xt17b-resp-$name.json
  echo "$name done" >> /tmp/xt17b-timings.txt
}

for r in 1 2 3; do
  run_case "novel-r$r" /tmp/xt14-p-novel.json
  run_case "long-r$r"  /tmp/xt14-p-long.json
done

echo "=== repeats done, restoring serving ==="
pkill -f "amd-engine-[s]erver" 2>/dev/null || true
sleep 2
nohup "$HOME/llama-swap/start-server.sh" >> /tmp/llama-swap-restart.log 2>&1 &
sleep 3
curl -s -m 300 http://127.0.0.1:8080/v1/chat/completions -H 'Content-Type: application/json' \
  -d '{"model":"amd-engine","messages":[{"role":"user","content":"Say ok"}],"max_tokens":16,"chat_template_kwargs":{"enable_thinking":false}}' | head -c 80
echo; curl -s -m 10 http://127.0.0.1:5805/health; echo
cat /tmp/xt17b-timings.txt