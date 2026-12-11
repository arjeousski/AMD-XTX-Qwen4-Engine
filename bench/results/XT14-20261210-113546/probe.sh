#!/usr/bin/env bash
# XT14: spill-set performance matrix — 4 workload regimes x 3 configs, serving-default sampling.
set -u
cd "$HOME/AMD-XTX-Qwen4-Engine"
BIN=target/release/amd-engine-server
MMPROJ=/home/andrei/models/Qwen4-35B-A3B/mmproj-BF16.gguf
export PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1
export AMD_ENGINE_MODEL=/home/andrei/models/Qwen4-35B-A3B/UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf
export LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libjemalloc.so.2
export MALLOC_CONF="dirty_decay_ms:1000,muzzy_decay_ms:1000"

python3 - <<'PY'
import json
base = {"temperature": 0.6, "top_p": 0.95, "top_k": 40, "min_p": 0.05,
        "repeat_penalty": 1.05, "seed": 1,
        "chat_template_kwargs": {"enable_thinking": False}}
long_p = json.load(open("/tmp/xt6-payload.json"))
json.dump({"model": "amd-engine", "messages": long_p["messages"], "max_tokens": 1024, **base},
          open("/tmp/xt14-p-long.json", "w"))
for name, src in (("toolcall", "/tmp/xt11-qwen-toolcall.txt"),
                  ("patch", "/tmp/xt11-qwen-patch.txt"),
                  ("novel", "bench/workloads/novel.txt")):
    txt = open(src).read()
    json.dump({"model": "amd-engine", "messages": [{"role": "user", "content": txt}],
               "max_tokens": 512, **base}, open(f"/tmp/xt14-p-{name}.json", "w"))
print("payloads built (serving-default sampling: temp 0.6 / top_p 0.95 / top_k 40 / min_p 0.05 / rp 1.05 / seed 1)")
PY

run_case() {
  local name=$1 payload=$2; shift 2
  pkill -f "amd-engine-[s]erver" 2>/dev/null || true
  pkill -f "llama-[s]wap" 2>/dev/null || true
  sleep 5
  env "$@" "$BIN" --ctx 262144 --kv q8 --spec 2 --mmproj "$MMPROJ" \
      --host 127.0.0.1 --port 5805 --round-log "/tmp/xt14-rounds-$name.jsonl" \
      > "/tmp/xt14-server-$name.log" 2>&1 &
  local spid=$! up=0
  for i in $(seq 1 60); do
    if curl -s -m 2 -o /dev/null http://127.0.0.1:5805/health 2>/dev/null; then up=1; break; fi
    sleep 1
  done
  if [ "$up" != "1" ]; then echo "$name: NOT RESPONDING"; tail -3 "/tmp/xt14-server-$name.log"; kill $spid 2>/dev/null; return 1; fi
  curl -s -m 900 http://127.0.0.1:5805/v1/chat/completions -H 'Content-Type: application/json' \
      -d @"$payload" > "/tmp/xt14-resp-$name.json"
  python3 - "$name" <<'PY'
import json, sys
n = sys.argv[1]
try:
    t = json.load(open(f"/tmp/xt14-resp-{n}.json"))["timings"]
    print(f"{n}: decode={t.get('predicted_per_second', 0):.1f} tok/s "
          f"prompt_ms={t.get('prompt_ms', 0):.0f} n={t.get('predicted_n')}")
except Exception as e:
    print(f"{n}: RESP ERR {e}")
PY
  grep -m1 "moe_cache:" "/tmp/xt14-server-$name.log" | sed "s/^/$name| /"
  kill $spid 2>/dev/null; wait $spid 2>/dev/null
  sleep 3
}

for wl in long toolcall patch novel; do
  run_case "${wl}-static" "/tmp/xt14-p-${wl}.json"
  run_case "${wl}-alt1"    "/tmp/xt14-p-${wl}.json" MOE_SPILL_FORCE=6,19,20,24
  run_case "${wl}-alt2"    "/tmp/xt14-p-${wl}.json" MOE_SPILL_FORCE=4,5,6,17
done

unset MOE_SPILL_FORCE MOE_FOOTPRINT_LOG MOE_FOOTPRINT_EVERY MOE_SLOTS_MAX
nohup "$HOME/llama-swap/start-server.sh" >> /tmp/llama-swap-restart.log 2>&1 &
sleep 3
curl -s -m 300 http://127.0.0.1:8080/v1/chat/completions -H 'Content-Type: application/json' \
  -d '{"model":"amd-engine","messages":[{"role":"user","content":"Say ok"}],"max_tokens":16,"chat_template_kwargs":{"enable_thinking":false}}' | head -c 80
echo; curl -s -m 10 http://127.0.0.1:5805/health; echo