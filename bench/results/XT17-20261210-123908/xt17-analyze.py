#!/usr/bin/env python3
"""XT17 vs XT14-static: post-merge re-baseline comparison (same payloads/params)."""
import json

WLS = ("long", "toolcall", "patch", "novel")

def stats(resp_path, rounds_path):
    row = {"decode": 0.0, "prompt_ms": 0.0, "n": 0, "prompt_n": 0}
    try:
        j = json.load(open(resp_path))
        t = j.get("timings", {})
        row["decode"] = t.get("predicted_per_second", 0) or 0
        row["prompt_ms"] = t.get("prompt_ms", 0) or 0
        row["n"] = t.get("predicted_n", 0) or 0
        u = j.get("usage", {})
        row["prompt_n"] = u.get("prompt_tokens", 0) or 0
    except Exception:
        pass
    acc = drafted = verified = misses = 0
    dma = round_ms = 0.0
    rounds = 0
    try:
        for l in open(rounds_path):
            try:
                r = json.loads(l)
            except json.JSONDecodeError:
                continue
            rounds += 1
            acc += r.get("accepted", 0); drafted += r.get("drafted", 0)
            verified += r.get("verified", 0)
            misses += r.get("moe_misses", 0); dma += r.get("moe_dma_ms", 0.0)
            round_ms += r.get("round_ms", 0.0)
            if r.get("prompt_n"):
                row["prompt_n"] = max(row["prompt_n"], r["prompt_n"])
    except OSError:
        pass
    row.update(acc=acc, drafted=drafted, verified=verified, misses=misses, dma=dma,
               round_ms=round_ms, rounds=rounds)
    row["rate"] = 100.0 * acc / drafted if drafted else 0
    row["tpr"] = verified / rounds if rounds else 0
    return row

def pct(old, new):
    return f"{100.0*(new-old)/old:+.1f}%" if old else "n/a"

print(f"{'wl':9s} {'metric':13s} {'XT14-static':>12s} {'XT17-merged':>12s} {'delta':>8s}")
for wl in WLS:
    o = stats(f"/tmp/xt14-resp-{wl}-static.json", f"/tmp/xt14-rounds-{wl}-static.jsonl")
    n = stats(f"/tmp/xt17-resp-{wl}.json", f"/tmp/xt17-roundlog-{wl}.jsonl")
    o_pf = o["prompt_n"] / (o["prompt_ms"] / 1000) if o["prompt_ms"] and o["prompt_n"] else 0
    n_pf = n["prompt_n"] / (n["prompt_ms"] / 1000) if n["prompt_ms"] and n["prompt_n"] else 0
    rows = [
        ("decode tok/s", o["decode"], n["decode"]),
        ("prefill tok/s", o_pf, n_pf),
        ("prompt_ms", o["prompt_ms"], n["prompt_ms"]),
        ("gen tokens", o["n"], n["n"]),
        ("acc %", o["rate"], n["rate"]),
        ("tok/round", o["tpr"], n["tpr"]),
        ("rounds", o["rounds"], n["rounds"]),
        ("misses", o["misses"], n["misses"]),
        ("dma_ms", o["dma"], n["dma"]),
    ]
    for label, ov, nv in rows:
        print(f"{wl:9s} {label:13s} {ov:12.1f} {nv:12.1f} {pct(ov, nv):>8s}")
    print()