#!/usr/bin/env python3
"""XT13: round-log miss/DMA totals per run (defensive field discovery)."""
import json

for name in ("r1", "r2", "r3", "r4"):
    path = f"/tmp/xt13-rounds-{name}.jsonl"
    try:
        lines = open(path).read().splitlines()
    except OSError:
        print(f"{name}: no round log")
        continue
    tot, n = {}, 0
    for l in lines:
        try:
            r = json.loads(l)
        except json.JSONDecodeError:
            continue
        n += 1
        for k, v in r.items():
            if isinstance(v, (int, float)) and any(s in k for s in ("miss", "dma", "moe")):
                tot[k] = tot.get(k, 0.0) + v
    print(f"{name}: rounds={n}")
    for k in sorted(tot):
        print(f"   {k}: {tot[k]:,.1f}")