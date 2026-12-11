#!/usr/bin/env bash
# XT15: variance resolution — long workload, static vs alt1, 3x each interleaved, serving params.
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
      --host 127.0.0.1 --port 5805 --round-log "/tmp/xt15-rounds-$name.jsonl" \
      > "/tmp/xt15-server-$name.log" 2>&1 &
  local spid=$! up=0
  for i in $(seq 1 60); do
    if curl -s -m 2 -o /dev/null http://127.0.0.1:5805/health 2>/dev/null; then up=1; break; fi
    sleep 1
  done
  if [ "$up" != "1" ]; then echo "$name: NOT RESPONDING"; tail -3 "/tmp/xt15-server-$name.log"; kill $spid 2>/dev/null; return 1; fi
  curl -s -m 900 http://127.0.0.1:5805/v1/chat/completions -H 'Content-Type: application/json' \
      -d @/tmp/xt14-p-long.json > "/tmp/xt15-resp-$name.json"
  python3 - "$name" <<'PY'
import json, sys
n = sys.argv[1]
try:
    t = json.load(open(f"/tmp/xt15-resp-{n}.json"))["timings"]
    print(f"{n}: decode={t.get('predicted_per_second', 0):.1f} tok/s n={t.get('predicted_n')}")
except Exception as e:
    print(f"{n}: RESP ERR {e}")
PY
  kill $spid 2>/dev/null; wait $spid 2>/dev/null
  sleep 3
}

for rep in 1 2 3; do
  run_case "s$rep"
  run_case "a$rep" MOE_SPILL_FORCE=6,19,20,24
done

unset MOE_SPILL_FORCE MOE_FOOTPRINT_LOG MOE_FOOTPRINT_EVERY MOE_SLOTS_MAX
nohup "$HOME/llama-swap/start-server.sh" >> /tmp/llama-swap-restart.log 2>&1 &
sleep 3
curl -s -m 300 http://127.0.0.1:8080/v1/chat/completions -H 'Content-Type: application/json' \
  -d '{"model":"amd-engine","messages":[{"role":"user","content":"Say ok"}],"max_tokens":16,"chat_template_kwargs":{"enable_thinking":false}}' | head -c 60
echo; curl -s -m 10 http://127.0.0.1:5805/health; echo
echo "=== summary:"
python3 - <<'PY'
import json
for n in ("s1","a1","s2","a2","s3","a3"):
    dec = misses = dma = 0.0; acc = drafted = 0
    try:
        t = json.load(open(f"/tmp/xt15-resp-{n}.json"))["timings"]
        dec = t.get("predicted_per_second", 0)
    except Exception: pass
    try:
        for l in open(f"/tmp/xt15-rounds-{n}.jsonl"):
            r = json.loads(l)
            misses += r.get("moe_misses", 0); dma += r.get("moe_dma_ms", 0.0)
            acc += r.get("accepted", 0); drafted += r.get("drafted", 0)
    except OSError: pass
    print(f"{n}: decode={dec:.1f} misses={misses:.0f} dma_ms={dma:.1f} acc={100.0*acc/max(drafted,1):.1f}%")
PY