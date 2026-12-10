# 7900 XT TODOs — branch `7900xt-moe-cache-streaming`

Tracker for the XT adaptation's open items, kept separate from `TODO.md` (the XTX-era
plan, frozen here). Tags follow `TODO.md` conventions: `host` = no GPU needed ·
`card` = needs the free GPU. Numbers are measured on the 20 GiB RX 7900 XT box.

## Open

- [ ] XT2 `card` **Pre-warm MoeCache across the prefill→decode transition** — XT1
  confirmed the storm in serving config (rounds 1–25 at 15.12 ms vs ~12.2 steady,
  +0.72 ms first-100 mean; `bench/results/XT1-20261209-221815/`). Seed the cache from
  prefill's ring-ahead expert streaming or run dummy `ensure`s at decode start; measure
  per `bench/PROTOCOL.md`. Ceiling ≈ +72 ms spike per deep transition (~2 % of a
  1024-token generation, ~8–9 % of a 200-token one). Serving cache is 245 kv-shared
  slots — smaller than the example's 331, so example numbers understate the miss cost.
  Every risky change gets a switch and keeps the plain path (TODO.md rules).
- [ ] XT3 `host` **`round_profile` fidelity.** Align the example's reserve / MoeCache
  sizing with serving's `dyn_reserve` so expert numbers stop being pessimistic: example
  331 slots vs serving 580; the KV_SLOTS=0 run (B8-20261209-211951) showed how
  size-sensitive prefill is — 41.8 s vs 12.7 s at 20K depth when the cache shrank to
  218 slots.
- [ ] XT4 `card` **Depth-prefill mystery** (carried, parked): XT prefill drops
  3,255 → 2,368 tok/s from short to 128K (−27 %, post-merge) while XTX stays flat; residency and
  tiering ruled out. No prefill profiler exists (`bench.rs`: "no prefill path yet").
  **attn_score ruled out (scout verification, 2026-12-09):** upstream F6b's split WMMA scoring
  (`pf_attn_score.comp`; `PF_ATTN_SCORE` unset → split) has been the default since `c6529f7`,
  which predates our branch point — present at merge-base `05c19f9`, no XT-side override, and the
  depth ratio is unchanged pre/post-merge. XTX's post-F6b depth curve is only −5 % (4,200 / 4,082 /
  3,976 at 6K/63K/123K; `long128k` endpoint 3,322 → 3,800); XT's −27 % is something else. Remaining
  suspects from F6c's own residual: `attn_sparse` (~38 ms/1024 tok at depth, F9) and `attn_prep`
  (~10 ms), the GDN chunk scan, or XT-specific PCIe / host-KV reads at depth. Zero-code probes, one
  cycle: `PF_ATTN_SCORE=0` A/B (quantifies the score kernel's residual cost on XT),
  `PF_MAX_TOK=4096` at depth (chunk-size hypothesis; F21: `pf_gdn_delta` slows per token with the
  chunk), `PF_ATTN_WMMA=1` (WMMA sparse path, `pf_attn_q8`).
  Biggest remaining TTFT item: 54.1 s at 128K (ctx 262144) vs 0.62 s short.
  External claim to verify before investing: "Avalon" reports 6,258 tok/s prefill on the
  same GPU (vs our 3,110–3,255 short / 2,286–2,368 at 128K; their cited 2,817 baseline
  matches no current measurement). If real, prefill has ~2× kernel-level headroom and the
  P-section's 5–8 % ceiling for compiler/hipBLASLt work is too pessimistic; the
  chunk-size hypothesis tests with the PF_MAX_TOK probe above.
- [ ] XT5 `host` **(droppable)** Why deep prefill leaves a less decode-aligned expert
  cache (LFU decay vs PCIe contention with cold KV reads) — only matters if XT2's design
  needs it.

## Settled on this branch — do not re-litigate

- Hot-ring trigger `> 65536` + `park_live()` + checkpoint cadence: committed `6087a8f` /
  `8adbda1`. ctx 131072 gets hot 65536 + 4,096 slots and the 4-layer spill budget holds;
  beats the ctx-262144 baseline at 128K (short +26 %, long128k +9.7 %, TTFT 57.7 →
  52.6 s). Warm→cold→warm resumes at 95.4 % hit.
- `--spec 3` rejected (`746ab85`): +1.7–2.5 % decode for 3.3× TTFT — depth steals MoeCache
  slots (580→361) and prefill ring (2→1). Spec 2 stays.
- KV-side VRAM tuning is dead in both directions: more slots ≤ 1 % gain / −6 % decode;
  smaller ring −14/−15 % prefill / +16–18 % TTFT. 64K hot ring / 4,096 slots correctly
  sized.
- Depth-decode first-touch attributed to the `ensure()` expert-DMA cold-start storm;
  slot/promote warmth ruled out by the KV_SLOTS=0 probe; `tier_before` ≈ 0 even at depth.
  Instrumentation committed `954603b` / `61693de`; details in
  `bench/results/B8-20261209-{211951,212817}/NOTES.md`.
- 300 tok/s is unreachable on the 20 GB card (XT ceiling ~95 TFLOPS vs XTX 122.9;
  realistic all-resident ceiling ~230 tok/s). RGP tracing is banned on this machine (it
  locked the GPU; required a reboot).
- Upstream sync: merged `26bdcce` (2026-12-10 — fused prefill kernels F13–F15, vision/video) as
  `58897be`, after LF-normalising the scp'd decode sources (`168c1df`) and passing the new
  `handed` flag to `Session::make_room` from `park_live()`. Post-merge bench: short +4.6 %
  prefill / +4.7 % decode (3,254.6 / 181.2), long128k better across the board (2,367.8 /
  199.2 / TTFT 54.1 s), long250k −2 % (noise). Results:
  `bench/results/7900xt-58897be-20261209-215412-postmerge.*`.
- Legacy GPU parity gates (`prefill_vs_steps`, `window_vs_steps`, spec `slots` / `two_turns`)
  never fit the 20 GiB box — XTX-era harness constants: the 1 GiB load reserve leaves 156 MiB
  free against 196 MiB needed, and single buffers of 3.99 / 5.74 GB exceed `ARENA_MAX` (2 GiB).
  Dropped per owner; do not re-litigate. The new upstream kernel gates `hc_upmix` + `i8_gemm`
  pass on XT. Fixtures provisioned: `~/Tiel/prompts/{long,reason,doc}.txt` copied from
  `bench/workloads/long128k.txt`.
- XT1 confirmed (`bench/results/XT1-20261209-221815/`): fresh instance, serving cmdline +
  `--round-log`, one long128k request (1024 tokens, 432 rounds). Rounds 1–25 mean
  15.118 ms (verify 13.634) vs ~12.2 steady (201–432); first-100 vs rest +0.716 round /
  +0.640 verify / +0.073 draft — the window/ensure path carries it, matching B8. Whole-gen
  moe_cache: 93.9 % hit, 1,779 MiB DMA in 299 ms (610 miss runs / 1,296 calls).
- Post-merge serving layout drift (XT1 memory report): prefill scratch shrank ~400 → 232 MiB
  (fused kernels), freeing VRAM that promoted layer 15 to the device — spill set is now
  [19, 20, 24] (37/40 resident), MoeCache pool 586.6 MiB = 361 slots at load, 245 when KV
  slots are shared (deep prompts), prefill ring 1, vision tower fully host-streamed (0 of
  850 MiB on card, 229 of the 232 MiB scratch). README cells corrected. The spec-3 entry's
  "depth steals slots/ring" attribution is superseded: spec 2 shows the same 361 slots /
  ring 1 — config-driven, not depth-driven; the spec-3 verdict stands on its measurements.