#!/usr/bin/env bash
# XT13 v2: footprint-log A/B (r1 vs r2) + spill-set A/B (r1 vs r3 vs r4).
# Lazy-load aware: the engine loads on the FIRST request, so we wait only for the port
# to answer HTTP, then send the workload (which triggers the load) with a generous timeout.
set -u
cd "$HOME/AMD-XTX-Qwen4-Engine"
BIN=target/release/amd-engine-server
MMPROJ=/home/andrei/models/Qwen4-35B-A3B/mmproj-BF16.gguf
export PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1
export AMD_ENGINE_MODEL=/home/andrei/models/Qwen4-35B-A3B/UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf
export LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libjemalloc.so.2
export MALLOC_CONF="dirty_decay_ms:1000,muzzy_decay_ms:1000"

run_case() {
  local name=$1; shift
  pkill -f "amd-engine-[s]erver" 2>/dev/null || true
  pkill -f "llama-[s]wap" 2>/dev/null || true
  sleep 5
  env "$@" "$BIN" --ctx 262144 --kv q8 --spec 2 --mmproj "$MMPROJ" \
      --host 127.0.0.1 --port 5805 --round-log "/tmp/xt13-rounds-$name.jsonl" \
      > "/tmp/xt13-server-$name.log" 2>&1 &
  local spid=$!
  local up=0
  for i in $(seq 1 60); do
    if curl -s -m 2 -o /dev/null http://127.0.0.1:5805/health 2>/dev/null; then up=1; break; fi
    sleep 1
  done
  if [ "$up" != "1" ]; then echo "$name: SERVER NOT RESPONDING"; tail -3 "/tmp/xt13-server-$name.log"; kill $spid 2>/dev/null; return 1; fi
  # first request triggers the lazy load; timeout covers load + 128K prefill + 1024 gen
  curl -s -m 900 http://127.0.0.1:5805/v1/chat/completions -H 'Content-Type: application/json' \
      -d @/tmp/xt6-payload.json > "/tmp/xt13-resp-$name.json"
  python3 - "$name" <<'PY'
import json, sys
n = sys.argv[1]
try:
    t = json.load(open(f"/tmp/xt13-resp-{n}.json"))["timings"]
    print(f"{n}: decode={t.get('predicted_per_second', 0):.1f} tok/s "
          f"prompt_ms={t.get('prompt_ms', 0):.0f} n={t.get('predicted_n')}")
except Exception as e:
    print(f"{n}: RESP ERR {e}")
PY
  grep -m1 "moe_cache:" "/tmp/xt13-server-$name.log" | sed "s/^/$name| /"
  kill $spid 2>/dev/null; wait $spid 2>/dev/null
  sleep 3
}

run_case r1
run_case r2 MOE_FOOTPRINT_LOG=/tmp/xt13-fp.jsonl MOE_FOOTPRINT_EVERY=8
run_case r3 MOE_SPILL_FORCE=6,19,20,24
run_case r4 MOE_SPILL_FORCE=4,5,6,17

# restore the service with a clean env (no MOE_* leakage)
unset MOE_FOOTPRINT_LOG MOE_FOOTPRINT_EVERY MOE_SPILL_FORCE MOE_SLOTS_MAX
nohup "$HOME/llama-swap/start-server.sh" >> /tmp/llama-swap-restart.log 2>&1 &
sleep 3
curl -s -m 300 http://127.0.0.1:8080/v1/chat/completions -H 'Content-Type: application/json' \
  -d '{"model":"amd-engine","messages":[{"role":"user","content":"Say ok"}],"max_tokens":16,"chat_template_kwargs":{"enable_thinking":false}}' | head -c 80
echo; curl -s -m 10 http://127.0.0.1:5805/health; echo