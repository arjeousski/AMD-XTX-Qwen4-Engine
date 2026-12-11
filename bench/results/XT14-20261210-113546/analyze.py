#!/usr/bin/env python3
"""XT14: per-workload x per-config table with decode, misses, DMA, acceptance."""
import json

CASES = [(wl, cfg) for wl in ("long", "toolcall", "patch", "novel")
         for cfg in ("static", "alt1", "alt2")]
SETS = {"static": "{15,19,20,24}", "alt1": "{6,19,20,24}", "alt2": "{4,5,6,17}"}

for wl, cfg in CASES:
    name = f"{wl}-{cfg}"
    row = {}
    try:
        t = json.load(open(f"/tmp/xt14-resp-{name}.json"))["timings"]
        row["decode"] = t.get("predicted_per_second", 0)
        row["prompt_ms"] = t.get("prompt_ms", 0)
        row["n"] = t.get("predicted_n")
    except Exception:
        row["decode"] = None
    acc = drafted = verified = n = 0
    misses = dma = round_ms = 0.0
    try:
        for l in open(f"/tmp/xt14-rounds-{name}.jsonl"):
            try:
                r = json.loads(l)
            except json.JSONDecodeError:
                continue
            n += 1
            acc += r.get("accepted", 0); drafted += r.get("drafted", 0)
            verified += r.get("verified", 0)
            misses += r.get("moe_misses", 0); dma += r.get("moe_dma_ms", 0.0)
            round_ms += r.get("round_ms", 0.0)
    except OSError:
        pass
    rate = 100.0 * acc / drafted if drafted else 0
    tpr = verified / n if n else 0
    rms = round_ms / n if n else 0
    print(f"{name:16s} set={SETS[cfg]:14s} decode={row.get('decode') or 0:6.1f} "
          f"prompt_ms={row.get('prompt_ms') or 0:7.0f} n={row.get('n')} "
          f"acc={rate:5.1f}% tok/rd={tpr:.2f} rounds={n} misses={misses:6.0f} "
          f"dma_ms={dma:6.1f} round_ms={rms:5.2f}")