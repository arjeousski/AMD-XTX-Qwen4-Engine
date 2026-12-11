# 7900 XT TODOs — branch `7900xt-moe-cache-streaming`

Tracker for the XT adaptation's open items, kept separate from `TODO.md` (the XTX-era
plan, frozen here). Tags follow `TODO.md` conventions: `host` = no GPU needed ·
`card` = needs the free GPU. Numbers are measured on the 20 GiB RX 7900 XT box.

## Results at a glance

High-level log of every XT probe; detail and method notes live in the entries below.

- **XT1** expert-DMA cold-start storm: **confirmed** in serving config — rounds 1–25 carry ~317 misses / 515 MiB / 71 ms DMA ≈ the whole +2.4 ms/round excess; pre-warm fix parked (see XT2).
- **XT2** MoeCache pre-warm / ring-seed: **settled negative** — `MOE_RING_CACHE=1` reverted (misses 845→1,421, decode −3.6%); full-tensor residency structurally too coarse at this layout; the storm is ≈1.6% of a 1024-token gen, accepted.
- **XT3** `round_profile` fidelity: **fixed** — example mirrors serving `dyn_reserve`; spill layers match `[15,19,20,24]`.
- **XT4** depth-prefill mystery / Avalon's 6,258 tok/s claim: **refuted; closed as accepted** — larger chunks are zero-sum on a 20 GiB card.
- **XT5** expert-set misalignment after deep prefill: **checked, droppable**.
- **XT6** promoting spilled layer 15 (`MOE_SLOTS_MAX` cap): **negative** — capping the pool ~tripled misses (3,326 vs 845) and DMA (872 vs 207 ms); do not promote.
- **XT7** transfer batching / DMA ceiling: **dead end measured** — GTT→Device plateaus at ~8.4 GB/s regardless of copy size; perfect coalescing saves ~4% DMA (+0.1–0.2% decode); an `iommu=pt` reboot changed nothing → the ceiling is platform/driver-level (RADV/SDMA/GTT).
- **XT8** expert spatial-prefetch locality (`moe_miss_ids`): **negative** — no ID-space clustering (z = −0.9/−0.5/−1.3 vs permutation null).
- **XT9** concurrent requests / continuous batching: **OPEN** — the only remaining item (candidate, big).
- **XT10** spill-set recheck: `{15,19,20,24}` reproduces on technical content; casual/code/factual/creative prompts make early layers sparsest.
- **XT11** drift probe: **rankings invert between regimes** — qwen-toolcall/qwen-patch = static set exactly; novel/doc/copy prefer early layers. Live traffic (7 long-context requests) all landed on {15/16,19,20,24}; L19 sparsest in all 17 logged requests.
- **XT12** serving-path footprint log (`MOE_FOOTPRINT_LOG`): **built + validated** — deterministic per content; kept as a gated ops diagnostic (inert by default).
- **XT13** perf A/B: footprint instrumentation **effectively free** (−2.3%, noise); `MOE_SPILL_FORCE` knob built; alt2 `{4,5,6,17}` **dead** (1,712 misses, 389 ms DMA).
- **XT14** spill matrix under serving-default sampling: alt2 loses everywhere (misses 1.5–2×); acceptance identical per workload → unconfounded A/B.
- **XT15** variance resolution: static vs alt1 `{6,19,20,24}` **statistically identical** on long (206.8±0.9 vs 206.9±3.1 tok/s); single-run "wins" were noise. **Verdict: KEEP `{15,19,20,24}`; dynamic-spill phase 2 parked (headroom ≈0–2%).**
- **XT16** upstream merge `f3db0ee` → `246de67`: one README conflict (resolved keeping both sides); WIP stashed and popped clean.
- **XT17** post-merge re-baseline: **no regressions** (long decode 206.9±2.1 vs old 206.8±0.9); upstream's prefill/depth-3 claims don't materialize on this card/payloads; novel decode possibly +3% (old side n=1, parked).
- **XT18** README serving-table refresh: long128k decode 214 tok/s, long250k prefill 1,992 tok/s / TTFT 125.5 s; README restructured to lead with the XT derivative work + new `7900xt.md` (committed `20b5bf7`, `83c8ad5`).
- **XT23** post-merge re-runs: spill-set A/B still **TIE** at n=6 on the merged binary (long static 199.7±5.0 vs alt1 204.3±6.6 tok/s, p>0.2; misses/DMA/acceptance identical) → **KEEP {15,19,20,24} confirmed**. Depth-3 tool-call **verified positive**: a real tools request runs 221.7 vs 177.2 tok/s with `--no-call-margins` (+25%, same 52 tokens in 39 vs 48 call rounds) — the old prose "toolcall" payload never triggered Region::Call (no tools array), which is why the feature looked untestable.
- **XT25** post-merge verification at `0817716`: README bench re-run — long decode flat/+1.4%, short −5.8 % single-run (noise band), **no regressions**; GPU ignored tests (load, attn_score_mm, attn_sparse) pass; **first-ever CPU parity run on this box** — modes B/C pass on all 5 workloads (argmax identical to llama.cpp CPU), strict mode A fails chat/code/long with no possible upstream baseline (hybrid-layout model); `PARK_BUDGET` became a `PARK_BUDGET_GIB` env knob (default 4 = upstream, box yaml sets 10) and upstream's `room` test is budget-relative.
- **XT28** reclaim prefill scratch for MoE slots during decode (**parked — built as experiment; cold-block decode corrupts under the aliased arena**): a unified arena (pool 944 + scratch 419 MiB) is budget-neutral — `dyn_reserve` already reserves both — and would let decode span slots over the whole arena: ~581→~840 short ctx / ~465→~725 long (+45 %/+56 % capacity). Safe because prefill never reads slots and `reset_after_prefill` (run.rs:379) makes the cache cold at every decode start. Expected ~2–4 % decode — first candidate above the noise floor, unproven. **Incompatible with XT9 continuous batching** (interleaved prefill would clobber live slots → corruption, not misses). Feasibility probe **negative — no zero-surgery lever exists**: `PF_MAX_TOK=1024` shrank scratch 419→232 MiB, but the freed reservation was eaten by weights un-spilling layer 15; the pool *shrank* 944→585 MiB (581→360 slots) and the ring degraded 2→1. Only the unified-arena surgery can convert idle decode-time scratch into capacity. **Built as experiment (fork option a):** capacity gain confirmed (+41 %/+52 % slots, spill set unchanged), prefill and shallow decode healthy — but any decode whose prompt crossed the 64K hot ring corrupts on its first step under the aliased arena (deterministic GPUVM fault at an address inside no allocation / u32::MAX token). **Parked**; patches stay in tree gated behind `MOE_UNIFY_ARENA=1` (inert by default). **Superseded by XT29 v2 (`MOE_SCRATCH_POOL=1`)**: pure-cache extension over a separate scratch + plane relocation — built, verified, deep capacity +41 %; the alias topology itself remains dead (see XT29 v2 below).
- **XT29** swap-managed probe harness built + validated; `amd-engine-test` added to the `llm` group (auto mutual exclusion); the "Bug B" salad-fault scare resolved as a **swap-routing artifact** (payload `model` field → test entry, arena ON — main never saw those requests); **U0 cleared at every tested size** (≤42.3K tokens, cache default and false, natural/salad content); the arena fault is **broader than XT28 recorded**: U1 corrupts at ≥~5K tokens regardless of content (shallow regime, zero decode rounds, constant garbage-pointer VA 0x8585499ff000) → park strengthened; `cache_prompt` defaults true while bench sends false (default ckpt path now spot-checked clean); lessons in AGENTS.md. **v2 (`MOE_SCRATCH_POOL=1`) built + verified (2026-12-10)**: decode expert pool extended over the prefill scratch's leading window (no aliasing) + deep-KV planes relocated to the scratch tail — **645 slots in both modes vs U0's 574 shallow / 458 deep (+41 % deep capacity)**; shallow ladder, deep 79K-token run, and park/unpark resume all token-IDENTICAL to U0; perf A/B n=2 = tie (the gain is headroom, not speed on this workload); see XT29 v2. **Window B (+29 slots → 676) and C (`KV_HOT=32768` + `MOE_TARGET_MIB=1400` → 906 slots, spill set unchanged) measured on long250k: decode −3.8 % round / −17 % DMA, prefill +4 % wall, text IDENTICAL — see XT29 v2 window-B/C**. **Main serving switched to SP+A (2026-12-10): 677 slots, ring 2, text-identical; SPA 250K run attributes C's +4 % wall to KV_HOT, not SP invalidation.**
- **XT30** ring-keep (`MOE_RING_KEEP=1`, requires SP): prefill ring copies land in decode slot layout and the last `n_ring` spilled layers (20/24) stay registered as resident cache slots after prefill instead of being discarded — p-deep A/B: first-round misses 45→23, total 322→167 (−48 %), hit 89.9→94.8 % (L20/L24 = 100 %), DMA −48 %, first-round verify −13 %, text IDENTICAL; L15/L19 unchanged (irreducible cold uniques; the 165-slot window sufficed); mixed-topic A/B (multilingual + novel task prompts, 210/512-token decodes): misses −11 %/−28 %, DMA −11 %/−24 %, L20/L24 = 100 %, text IDENTICAL — see XT30.
- **XT31** profile-guided preload (`MOE_PRELOAD=1`, `MOE_PRELOAD_TOPK` default 64): harvest each spilled layer's route ids during chunked prefill into a BAR accumulator, fold into a per-request profile, bulk-DMA the top-64 experts of L15/L19 at decode start — **negative on all three payloads, parked**: harvest verified exact (profile total 633,288 = tokens × 8 hits) but top-64 by count covers only 27–34 % of decode's first-touch uniques (mass ≠ unique coverage), and the 128 freq-pinned slots shrink the on-demand bump window 164→36 → eviction thrashing doubles misses (p-deep 167→325, mix-multi +35 %, mix-novel +66 %; DMA +80–106 %), text IDENTICAL everywhere; main serving untouched (code inert without the gate); ceiling ≈ baseline DMA (38.5 ms) — a first-token-latency lever only; if revisited, go straight to XT35 item 2 (round-to-round prefetch); see XT31.
- **XT33+XT34** window-B round-up + pf_head exact reserve (2026-12-10): XT33 **kept** — B's start
  rounds UP to a slot multiple (latent res-tail overlap eliminated; behaviorally neutral, B stays
  29 slots, text IDENTICAL). XT34 **attempted → corrected twice → kept dynamic**: first pass
  under-reserved ~14 MiB (missed PLE/pstep → post-pool allocation died at load), corrected pass
  still flaky on the vision-tower tail (~2 MiB margin, two consecutive probe runs failed); final
  formula = plan + PLE/pstep + pstep + 88 MiB (+8 MiB tower margin) — robust and ctx-tracking, but
  net **−4 slots** at serving (672 vs 676): the original "+13 stranded" was incomplete actuals.
  Verified on a quiet box: p-deep text IDENTICAL, misses 168≈167, ring 2; two sessions sharing the
  test entry caused the 503 storms (harness lesson in the detail section).
- **XT38** upstream merge `fdb3d1f` + `92cf572` (2026-12-11): cold K/V staging per chunk, one-pass top-k to 131K, checkpoints+draft index kept for rewritten turns, session timings (`timings` response field), agent-session replayer, GPU fault guard (`Buffer::check`/`check_addr` on every recorded copy), DFlash2 research (not used). 7 textual conflicts resolved keeping both sides; one **semantic gap** — upstream's new `pf_attn` 8th arg (`ia = il/4`) missing at our XT30 `run_prefill_ring` call site, caught by the build. Merged as `06fece2`, build green. Smoke: p-deep (79K cold) text IDENTICAL, per-layer stats exactly the RK2 baseline (misses 167, DMA 37.85 ms), no fault-guard assertions; pool grew 569→580 slots (**683 total**, ring 2); prefill 2,769 tok/s (~28.6 s) vs ~33–34 s baseline → wall +~15 % at 79K (their claim: +28–30 % at cold 250K — not re-verified here). See XT38.
- **XT39** per-subsystem DMA ledger (2026-12-11): always-on `gpu/src/dma.rs` accounting splits host↔device copies into kv/prefill/moe/other (PCIe-only filter in `copy()`; `copy_raw` unconditional); engine_worker prints a per-request `dma ledger:` line. First numbers (SP+RK, ctx 262144): sanity moe 354.2 MiB == old stat exactly (validation); **p-deep 79K: moe 66.8 GiB vs the old 271 MiB stat — ring-ahead re-streams each spill layer's full 256-expert set per chunk (~250× the ensure-only metric)**; kv 900 MiB (host overflow); prefill 0 (all intra-card); p-250k: moe 200.6 GiB, kv 2.9 GiB. See XT39.
- **Level-matrix baseline** (`bench/bench_levels.py`, 2026-12-11): first full `ten`-profile run at the flagged XT39 build (control = SP+RK serving config, ctx 262144, 2 interleaved sessions, cold+warm × 5 workloads, 42 records; results `bench/results/levels-ten-20261211-084217.{md,jsonl}`, untracked). Cross-session drift ≤0.3 % (long250k cold prefill 2135..2142) — the respawn/interleave/warmup-discard method tames the ±5–8 % band from XT38. Ledger buckets cross-validate the XT39 probe (p-250k: moe 205,166 vs 205,418 MiB; kv 2,852 vs 2,857). Shallow regime (long40k): cold 2,705 prefill / 221.8 decode, warm decode 231.7 = fastest in matrix; ring re-streaming still moves 35.6 GiB there. See the baseline section.
- **XT40** ring re-stream skip (2026-12-11): **rejected — structurally blocked**. Code-verified: the `n_ring=2` ping-pong with 4 spill layers forces all 4 full-set copies every chunk (buf0 cycles L15→L20; the next chunk needs L15 first) — nothing is skippable as “already resident.” `n_ring=4` would fix it (~97% cut) but needs a 1.71 GiB pool vs ~1.1 GiB available (even C geometry falls short). Re-stream thread **fully closed** 2026-12-11 (XT41 dismissed; overlap efficiency measured sufficient — accept the cost, see the XT40 follow-up). See XT40.
- **XT36** device-side draft→verify chaining (2026-12-11): **measured — skip**. Live-serving per-round timeline: round 10.1–10.7 ms, GPU submit+wait **99.7%**, host-idle exposure **26–33 µs/round (0.3%)** = chaining's ceiling; rounds are verify-GPU-bound (trunk_wait ~9.1–9.6 ms). Also kills XT35 items 9/5 (same ceiling); item 4 was already refuted by the XT40 trace (chunk gap ≤1.9 ms, not ~23 ms). Live XT35 candidates left: items 6, 7 (item 7 closed same day — see XT35-7). See XT36.
- **XT35-7** `TOP_BLOCKS` sweep (2026-12-11): **measured — keep 512**. Paired patch of the const
  (`attn.rs`) + `USTRIDE = 2·TB+4` (`pair.rs`; dormant under WMMA but const-asserted), TB ∈ {512,
  384, 256}, protocol run on long128k (seeds 1–3): prefill +8.6 %/+20.1 %, TTFT −7.9 %/−16.6 %,
  decode flat — but the greedy quality gate **fails**: outputs diverge within ~57–540 chars and
  tb256 cites different symbols from the same header (similarity 0.12–0.58). Selection width is
  load-bearing for retrieval grounding; lower TB = TTFT-vs-quality trade, not free speed. Closes
  XT35 item 7 — **item 6 (GEMM form autotuning) is the only live grab-bag candidate left**. See XT35-7.
- **XT42** finer ring-copy semaphore gating (2026-12-11): **measured — positive; adopted 2026-12-11 as default-ON** (`MOE_SEM_FINE=0` opts out). Each spill layer's ring moe becomes its own compute chunk; the next copy into a
  reused slot starts as soon as the previous holder's moe reads it (was: whole-chunk signal). Same-window
  A/B, cold: p-deep chunk mean 739.5→698.7 ms (**−5.5 %**), p-250k 962.9→923.6 (**−4.1 %**); base
  reproduces XT40 within 0.1 %; **text IDENTICAL** both payloads. Captures most of the ≤7 % residual
  stall without touching spill sets or budgets. **XT43 not pursued** (its precondition — XT42 proving
  insufficient — fails). See XT42/XT43.
- **XT49** repo compliance pass + XT42 adoption (2026-12-11): fmt/clippy/lint-lines debt cleared —
  clippy workspace-clean via 9 fixes, lint-lines baseline frozen (15 entries), fmt pass on 11 files
  (`lib.rs` left: parallel WIP). `cargo test --workspace --release`: **111 passed, 3 failed** — all
  pre-existing env items (parity mode A open item; vs_ggml IQ4_NL coverage gap; real_model dump
  drift). XT42 fine gating is now the serving default: main reloaded on `4187a253`, cold p-deep
  TEXT IDENTICAL. See XT49.
- **XT37** residual window as extension C (2026-12-11): **measured — ADOPTED default-ON.** Level
  matrix (84 records, control vs extc): real-text cold misses −5…−27 % (long40k 434→315, DMA
  705→512 MiB), short/warm repeats → 0; speed-neutral, text + promotions intact. p-deep alone showed
  nothing (synthetic payload — no eviction pressure). `MOE_EXT_C=0` opts out. See XT37.
- **XT51** shrink hot KV ring / grow MoE pool (2026-12-11): **measured — REJECTED.** Pool
  720→950 slots cut misses at every depth ≥40k (warm repeats → 0) but decode stayed flat at
  250k while prefill fell −9.8…−12.5 % (TTFT +14 % at 250k, non-overlapping ranges). Serving
  unchanged (`KV_HOT` unset → 65536). See XT51.
- **XT52** async checkpoint drain + interval knob (2026-12-11): **measured — A positive, adopted
  as serving flag; B parked.** 3-arm matrix (126 records, `levels-ten-20261211-131840`): `CKPT_EVERY=4096`
  cuts ckpt_ms −40 % and TTFT −0.3…−0.6 s on session-path cells, misses neutral; `CKPT_ASYNC=1`
  (staging + dma_queue drain) cuts ckpt host time −42 % but wall TTFT flat, and costs the pool
  −38 slots (misses +5…+34 % at depth). Cold cells identical in all arms (`ckpt_every=0` there).
  Root-caused en route: `Commands::drop` frees in-flight command buffers → device lost; the fix
  holds the cb until the fence proves landing. See XT52.
- **Code review** (2026-12-11, branch @ `bd91fcb`): full XT surface reviewed (29 code files, ~5.5k
  added lines) — **3 findings fixed** (F1 ckpt submit-fail counter rollback; F2 final drain fence
  in `Decoder::destroy`; F4 startup-knob parse panics → graceful fallback), 4 documented no-action
  (F3 parked-slot trim timing invariant, F5 debug-only assert, F6 exit-time semaphore leak, F7
  parked-experiment code). Tests re-run: **111 passed / 3 pre-existing** reference-parity failures
  (unchanged vs XT49). New binary `60ff35a1` serving; canary TEXT IDENTICAL + fenced teardown clean.
  See the Code Review section.
- **Upstream merge** (2026-12-11, `28f0712`): TTFT work (header-mark checkpoints, 24-cell appends,
  opt-in `--preload`) + server API sync (Anthropic `/v1/messages`, JSON mode, reasoning budget).
  One conflict (`engine_worker.rs` restructure into submodules) resolved keep-both; the XT52
  `CKPT_EVERY` override re-homed into upstream’s `session_for`. Tests **144/3** (same pre-existing
  trio, +33 new upstream tests green); serving canary TEXT IDENTICAL on `0376f0ce`. See the merge
  section.
- **KV comparison re-measured + knobs/env reference** (2026-12-11): the 65536-context
  `--kv f16` vs `q8` table re-run under today's serving env — q8's KV saving buys back two
  spill layers ([19,20,24] vs [15,19,20,24,27]), the ring geometry flips with it (q8@64K runs
  ring 1), f16 prefill is ~18 % faster there, decode ties, hit rates ~95 % both (old era
  40.5/65 %). Full knobs/env reference added to `7900xt.md`. See the KV/knobs section.
- **XT48** GEMM form landscape sweep (2026-12-11, closes XT35 item 6): **measured — flat, no
  autotuning**. Zero-build env sweep of the F15 form space on cold p-deep (one config per load):
  all seven single-axis variants (wm2/4/8, ahead4/8, xrows1, expw1) are −0.3…−0.6 % vs default and
  text IDENTICAL everywhere — the default form is already optimal; a load-time autotuner's ceiling
  ≈ 0. **The XT35 grab-bag is fully closed.** See XT48.

- **XT50** 1M-context support (2026-12-11, **plan only**): the GGUF declares `context_length` 1048576 (verified by header scan); the only hard gate is the `--ctx` whitelist in `main.rs`. Arbitrary sizes are the design (round down to a multiple of 256 — the `cols.rs` assert — capped by the model's declared length): every size formula is already continuous in ctx. The one real cost at 1M is pooled indexer keys (+553 MiB reserve vs 262k), which squeezes pool/spill — measure at load before adopting. See XT50 (incl. arbitrary-ctx addendum).
- **XT53** harden `Commands::drop` vs in-flight async submission (2026-12-11, **done — built + verified**): `Drop` frees the command buffer to the pool unconditionally; dropping a still-executing `submit_async` buffer corrupts the next recording (device lost — found via XT52 route B's first build). Implemented: a `submitted` AtomicBool marked by `submit_async`; Drop does `device_wait_idle` before freeing when set (the awaited/unawaited distinction needs caller cooperation, and the signal-semaphore variant is unsafe — run.rs destroys the sems before dropping chunks). p-deep TEXT IDENTICAL; tests 144/3 unchanged. The same window's apparent crash loop was probe misrouting (test-entry payloads), not XT53. See XT53.
- **Settings-sensitivity sweep** (2026-12-11): the reported "slower" feeling after the day's changes (merge `28f0712`, `CKPT_EVERY=4096` adoption, XT53) was investigated with a 3-config ladder on long128k — current+4096 / current-default / pre-merge `60ff35a1` — cold first, then cold+warm+warm+tool-call per config. **No regression**: cold prefill/TTFT flat within ±0.6 %, warm TTFT 49 s -> 23-28 ms (full prefix hit), tool calls healthy on all three binaries; `CKPT_EVERY=4096` confirmed (cold ckpt work 887 -> 609 ms, n 64 -> 33). Cross-session decode variance (+-8-13 %) remains the likelier explanation for the impression. See the sweep section.

## Open

- [x] XT3 `host` **`round_profile` fidelity — fixed 2026-12-10 (uncommitted).** Align the example's reserve / MoeCache
  sizing with serving's `dyn_reserve` so expert numbers stop being pessimistic: example
  331 slots vs serving 580; the KV_SLOTS=0 run (B8-20261209-211951) showed how
  size-sensitive prefill is — 41.8 s vs 12.7 s at 20K depth when the cache shrank to
  218 slots.
  **Done (working tree, uncommitted):** `round_profile.rs` now mirrors serving's `dyn_reserve`
  formula exactly (hot-ring rule, `kv_slots`, slot head/planes ×11, `moe_target = max(900 MiB,
  planes + 840 MiB)`, 175 MiB, `DEVICE_KEEP`) and passes `hot` via `with_tier`. Verified on the
  box at ctx 262144: spill layers now match serving exactly ([15, 19, 20, 24]); pool 620 slots /
  1007 MiB (504 kv-shared) vs serving's 581/944 (465 shared) — residual gap is the example's
  missing mmproj/vision allocation. The old flat 2550 MiB reserve + `with_kv` hot-ring mismatch
  put the example at 331 slots, deep in the steep miss-vs-capacity zone XT6 measured.
- [x] XT4 `card` **Depth-prefill mystery — closed as accepted 2026-12-10** (carried, parked): XT prefill drops
  3,255 → 2,368 tok/s from short to 128K (−27 %, post-merge) while XTX stays flat; residency and
  tiering ruled out. No prefill profiler exists (`bench.rs`: "no prefill path yet").
  **attn_score ruled out (scout verification, 2026-12-09):** upstream F6b's split WMMA scoring
  (`pf_attn_score.comp`; `PF_ATTN_SCORE` unset → split) has been the default since `c6529f7`,
  which predates our branch point — present at merge-base `05c19f9`, no XT-side override, and the
  depth ratio is unchanged pre/post-merge. XTX's post-F6b depth curve is only −5 % (4,200 / 4,082 /
  3,976 at 6K/63K/123K; `long128k` endpoint 3,322 → 3,800); XT's −27 % is something else. Remaining
  suspects from F6c's own residual: `attn_sparse` (~38 ms/1024 tok at depth, F9) and `attn_prep`
  (~10 ms), the GDN chunk scan, or XT-specific PCIe / host-KV reads at depth.
  **Knob decomposition at depth (XT4b probe, serving env, long128k):** baseline 2,383.1 tok/s
  (reproduces the bench's 2,367.8); minus `PF_ATTN_WMMA` 2,353.9 (−1.2 %); `PF_ATTN_SCORE=0`
  (exact scoring) 2,135.8 (−10.4 %); `PF_MAX_TOK=1024` **749.5 (−68.6 %)**. Chunk size is the
  dominant prefill factor on XT and serving silently depends on llama-swap's env
  (`PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1`) — a bare start runs the 1024-chunk regime, 3.2×
  slower (the first XT4 probe missed the env and measured that regime; superseded).
  `PF_MAX_TOK=4096` is hard-capped (panic, prefill.rs:47). With knobs at serving-optimal the
  −27 % depth drop is inherent depth work, not misconfiguration — next step would be a prefill
  profiler (none exists) or accept.
  Biggest remaining TTFT item: 54.1 s at 128K (ctx 262144) vs 0.62 s short.
  External claim to verify before investing: "Avalon" reports 6,258 tok/s prefill on the
  same GPU (vs our 3,110–3,255 short / 2,286–2,383 at 128K; their cited 2,817 baseline
  matches no current measurement). If real, prefill has ~2× kernel-level headroom and the
  P-section's 5–8 % ceiling for compiler/hipBLASLt work is too pessimistic.
  **Claim checked against Avalon's own README (2026-12-10) — refuted as an equal-settings headroom:**
  their 6,258 t/s is `-ub 32768` ubatches on llama.cpp HIP/**ROCm 10.2**, a hybrid 5-bit quant (not
  UD-IQ4_XS), on PCIe 3.0/B450/Zen 2 — and their decode is *slower* than ours (136–150 t/s vs our
  ~196–205). XT4b's decomposition already showed chunk size dominates prefill here (1024 → −68.6 %);
  our 4096 hard cap (prefill.rs:47 panic) exists because the 2048-chunk scratch is already 419 MiB
  pushing dyn_reserve (XT6). So the gap is regime + stack (Vulkan vs mature HIP GEMMs), not ~2×
  kernel headroom at equal settings — the P-section ceiling stands. Remaining real levers: larger
  chunks if prefill scratch can shrink or be reused, or Vulkan kernel work with uncertain payoff.
  **Larger-chunk feasibility probed (2026-12-10, engine box):** scratch scales ~linearly with the
  chunk (`plan_for(262144, t)`: 232 MiB @1024, 419 @2048, 822 @4096, 1655 @8192; family max = MoE
  452 MiB @4096; GDN scales super-linearly ×2.4). `PF_MAX=4096` alone fails at the first request:
  reserve +390 MiB spills a 5th layer ([15, 19, 20, 24, **27**], host weights 1.62→2.03 GiB) and
  the greedy MoeCache pool eats the freed headroom (944→1360 MiB), leaving 0.57 GiB for the
  0.865 GiB scratch → 503 OutOfBudget. Holding the pool at baseline size (`MOE_SLOTS_MAX=581`)
  makes 4096 work: prefill 2,309.5→2,551.1 tok/s (+10.5 %), TTFT 55.4→50.2 s (−9.5 %), but decode
  216.7→196.2 tok/s (−9.5 %), misses 845→1,993 (2.36× — five layers share the same 465 kv-shared
  slots). The 20 GiB card makes it zero-sum: bigger chunks take VRAM from weights (spill cascade)
  or pool (misses); no free win. Only escape: shrink prefill scratch itself (tile the MoE family;
  GDN resists) — a kernel project with uncertain payoff. Suggestion: close XT4 accepted, or open
  "P3: prefill-scratch tiling" as its own item.
  **Closed as accepted (2026-12-10):** the −27 % depth drop is inherent depth work at
  serving-optimal knobs — Avalon's 6,258 t/s refuted as equal-settings headroom (ROCm + `-ub 32768`
  + different quant), and larger chunks measured zero-sum on 20 GiB (TTFT −9.5 % vs decode −9.5 %,
  misses 2.36×). Reopen only via a prefill-scratch-tiling project, or if prefill ever outranks
  decode on this box.
- [x] XT5 `host` **(droppable)** Why deep prefill leaves a less decode-aligned expert
  cache (LFU decay vs PCIe contention with cold KV reads) — moot now that XT2 settled
  negative (no pre-warm design needs it).
- [x] XT6 `card` **(candidate — resolved negative 2026-12-10)** Can we promote the spilled layer 15 while keeping
  2048-token prefill chunks? Serving spills [15, 19, 20, 24] because the 2048-chunk scratch
  (419 MiB) raises dyn_reserve; heap free is only 67 MiB, so ~416 MiB would have to come from
  the MoeCache pool (944 → ~530 MiB, 581 → ~325 slots at load). The bare-regime trade
  (3-layer spill, 588 MiB pool) costs 3.2× prefill — never repeat that; this item is only the
  pool-side slot loss vs the decode-side DMA savings for layer 15. Measure before investing.
  **Measured negative (2026-12-10, `MOE_SLOTS_MAX` cap probe, engine box):** baseline reproduces
  XT2 exactly (long128k + gen 1024, serving env: 404 rounds, 845 misses, 207 ms DMA; per-layer
  {15: 239, 19: 184, 20: 215, 24: 207}). Capping the pool to 325 slots (528 MiB, 209 kv-shared —
  the promotion's slot loss) collapses it: **3,326 misses (3.9×), 872 ms DMA (4.2×), hit 96.5% →
  86.4%**. Even zeroing L15's simulated misses (934 — a real promotion removes them entirely), the
  remaining three layers at reduced capacity (~2,392 simulated; realistically ~1–1.8k without L15
  competing) dwarf the 239 misses / ~62 ms DMA that promoting L15 would save. **Do not promote.**
  The miss-vs-capacity curve is steep in this regime — which retroactively validates XT3: the old
  331-slot example sizing sat in exactly this bad zone. Probe: `MOE_SLOTS_MAX` knob in
  moe_cache.rs (uncommitted WIP) + /tmp/xt6-{a,b}-rounds.jsonl on the engine box.

- [x] XT7 `card` **Transfer batching / DMA bandwidth ceiling** (Avalon claim attached).
  `ensure()` issues ~11 copies of ~0.5 MiB per miss run (3 planes × ~3.6 experts) from
  Heap::Host at a measured 5.3–7.3 GB/s; only 333 MiB is BAR, so expert host reads bounce
  through driver staging. Avalon reportedly uses higher batch sizes for transfers — a
  plausible chunk of its unverified 6,258 tok/s prefill claim (see XT4). Stage 1: `dma_probe`
  gpu example — size sweep × source type + coalescing simulation (engine down ~5 min).
  Stage 2 only if the curve shows headroom: switch-gated coalesce (sort misses by id, merge
  same-plane runs) or big-chunk staging in `ensure()`, A/B'd via round-log `moe_dma_ms`
  (xt2b pattern). If 5.8→15 GB/s: ~+2 % decode (~130 ms per 1024-token gen) + prefill
  expert streaming. **Stage 1 results (`bench/results/XT7-20261209-233629/dma_probe.txt`):**
  coalescing is dead — GTT→Device plateaus at ~8.4 GB/s regardless of copy size (single 32 MiB
  copy 8.44; 512×64 KiB 6.36), and perfect miss-run coalescing saves only ~4 % DMA time
  (+0.1–0.2 % decode). **Stage 1b (reboot test, `XT7-20261209-234547/`):** owner rebooted with
  `iommu=pt` (cmdline confirmed); re-ran dma_probe — GTT curve identical within noise (32 MiB
  single copy 8.41 vs 8.44). IOMMU translation refuted: every link in the path is PCIe 4.0 x16
  (root port, both bridges, GPU) yet effective host→device stays ~8.4 GB/s ≈ a quarter of
  theoretical — the ceiling is platform/driver-level (RADV/SDMA/GTT path), not a boot param.
  Bar→Device's 569 GB/s is VRAM→VRAM (Bar heap is device-local), not pinned host. Engine
  cross-check: XT2b's 1,373 MiB / 221.6 ms = 6.5 GB/s — already near the small-copy GTT ceiling.
  **XT7 closed as a measured negative**: coalescing dead, IOMMU dead, Avalon's "higher batch sizes
  for transfers" refuted as a bandwidth lever — their prefill edge, if real, is compute/layout.
  Last micro-variant on the list: copies on the dma_queue (prefill ring's queue) vs the compute queue
  `ensure()` uses — **tested (stage 1c, `XT7-20261209-234955/`): dma_queue is slower**
  (7.4–7.8 vs 8.2–8.5 GB/s at 0.5/4/32 MiB; the gap ≈ timeline-semaphore submit overhead), so
  ensure()'s compute-queue path is already the better one. The external review's four candidate
  causes are all measured out: link (Gen4 x16 end-to-end under load), PCIe DPM (all three
  `pp_dpm_pcie` states are 16 GT/s x16 — no low state exists to stick in), transfer size (single
  contiguous 32 MiB copy = 8.50 GB/s, past the >8 MB saturation criterion), measurement hygiene
  (fence-timed, no scatter). The ~8.4–8.5 GB/s ceiling stands as the platform/driver GTT limit;
  the expected 23–27 GB/s assumes cudaHostRegister-style contiguous pinned memory, which has no
  equivalent in this crate (Heap::Host = TTM/GTT scatter-gather). Only speculative path left:
  gpu-crate work for contiguous/hugepage-backed GTT allocations — uncertain payoff, engine-side
  benefit capped at ~+1.5–2 % decode. Not pursued.

- [x] XT8 `card` **(proposal — resolved negative 2026-12-10)** Expert spatial-prefetch locality measurement.
  Owner idea: on a miss for expert `i`, also DMA `i+1`. Never directly measured — the settled
  verdicts cover temporal prediction (round outcomes persist 0.55 vs 0.51 baseline) and
  mixer-weight prefetch (0.28 ms slower/step, TODO.md old 5.2), not ID-space adjacency. Design:
  extend the gated round-log with missed expert IDs (≤32/round, off by default → zero serving
  impact, ~30 lines), one long128k probe (~5 min engine down), then offline
  P(e±k used within next N rounds | e just used) vs the random baseline (~0.4 %). Prior: flat —
  the pool is capacity-bound (845 pairs vs 465 slots, so speculation evicts real workers), DMA
  is synchronous at 8.4 GB/s (wasted bytes = pure stall), and the storm prize is only ~70 ms per
  transition (~1.6 % of a 1024-token gen). Break-even needs P(i+1 reuse) ≫ random by a wide
  margin; steady-state churn would get worse, not better.
  **Resolved negative (2026-12-10, engine box):** instrumented `moe_miss_ids` into the gated
  round log (uncommitted WIP across moe_cache/experts/stats/generate/engine_worker, ~40 lines,
  inert without `--round-log`) and ran long128k+gen1024 at baseline knobs (404 rounds, 848 miss
  events). P((l, e±1) missed within the next N rounds | (l, e) just missed): observed
  1.89 / 3.89 / 6.49 % vs permutation null 2.37±0.55 / 4.25±0.70 / 7.71±0.92 % (N = 2/4/8) —
  z = −0.9 / −0.5 / −1.3. No ID-space clustering: prefetching i+1 on a miss for i would hit at
  the random rate, burning synchronous DMA and evicting real workers from a capacity-bound pool.
  Prior confirmed; closed.
- [ ] XT9 `card` **(candidate, big)** Concurrent request processing / continuous batching.
  Today: the HTTP layer accepts into an unbounded channel but the GPU worker serves jobs one at
  a time on one decoder + one Session (`engine_worker.rs`; prefix reuse / checkpoints / parked
  sequences live inside that single session). External data point from the owner: another engine
  on this box hit 620 tok/s aggregate @ 32 slots (~19.4 tok/s per slot, ~51.6 ms batched step)
  ≈ 3× our single stream — a throughput-vs-latency trade. What it would take: K-way session pool
  (GDN states, KV ring slots shared K-way, sampler/spec-2 draft state per seq), a batched GEMM
  path (weight reads amortized — decode is weight-bandwidth-bound at ~3.0–3.4 GB/round), MoE
  density handling (at K=32 the expert union saturates → near-dense reads; MoeCache thrashes K×
  harder), and a scheduler with chunked-prefill interleaving. Memory: 67 MiB heap free — all
  per-seq state must come from shared pools; a second engine instance is impossible. Realistic
  aggregate ~2–3× at K=4, capped by expert DMA + KV sharing. First step if pursued: synthetic
  K-seq interleave probe to measure the amortization curve before building anything.
  **Scoping note (2026-12-10):** the cheapest first measurement needs no engine changes — bench
  the existing GEMM kernels at M = 1..32 rows on expert/projection shapes (gpu crate) to get the
  weight-read amortization curve directly; only if that curve supports ~2–3× at K=4 is the
  synthetic K-seq interleave probe worth building.
- [x] XT10 `card` **(recheck 2026-12-10)** Is the spill set {15, 19, 20, 24} still the best four?
  Extended `expert_skew` (multi-prompt via `AMD_ENGINE_PROMPTS`, `AMD_ENGINE_TOKENS`; WIP) and
  ran 5 prompts × 512 tokens. The technical prompt reproduces the original rationale exactly:
  sparsest = L19 (90/256 unique), L24 (95), L20 (109), L15 (119) — the current top four, so the
  list was built for technical/document traffic (which is what the long128k benchmark measures).
  But sparsity is strongly traffic-dependent: casual/code/factual/creative prompts make the early
  layers overwhelmingly sparsest (L00–L07 at 34–80 unique, top-64 ≥ 99 %), pushing L15/L20 to
  aggregate ranks #15–18. Diverse-aggregate best four = {24, 6, 31, 7} (165–180 unique vs the
  current set's 165–199). Verdict: keep {15, 19, 20, 24} for technical/document traffic; under a
  mixed-chat mix an early-layer set should miss less. An A/B needs a spill-order override knob and
  a diverse-chat workload (long128k alone is biased toward the current set) — not pursued; depends
  on the real serving traffic mix.
- [x] XT11 `card` **(drift probe 2026-12-10)** Does the best spill set drift with traffic? **Yes —
  dramatically.** Ran `expert_skew` (extended: file prompts via `AMD_ENGINE_PROMPT_FILES`, ctx via
  `AMD_ENGINE_CTX`; WIP) over 7 repo sample workloads × 512 greedy tokens. Best-4 by unique
  footprint: qwen-toolcall and qwen-patch = {15, 19, 20, 24} exactly (static set, 4/4); doc =
  {6, 19, 20, 24} (3/4); but novel = {4, 5, 6, 17}, qwen-memory = {0, 1, 2, 5}, long = {3, 5, 6,
  10}, copy = {12, 17, 24, 37} — static overlap 0–1/4, with the static layers ranking #20–34 of
  40 (near-densest) in those jobs. Spearman ρ of footprint ordering: 0.80–0.93 within groups
  (toolcall/patch/doc; novel/memory/long), negative across (−0.18…−0.45) — the ranking inverts
  between regimes. Workload filenames don't match contents; the regime driver is the generated
  style (prompts are quiet, only gen tokens count), not the input topic — measure live rather
  than hardcode classes. Implication: a dynamic spill set (phase 1 = per-request footprint
  counters in the serving path as regime detector; phase 2 = request-boundary swap between
  {15, 19, 20, 24} and an early-layer set) is justified if serving mixes regimes; single-regime
  serving should just match the static set to its regime. Caveats: window path vs serving's
  split path (routing near-identical), gen-only counts, 512 tok/job. Not built yet.

## Settled on this branch — do not re-litigate

- Hot-ring trigger `> 65536` + `park_live()` + checkpoint cadence: committed `6087a8f` /
  `8adbda1`. ctx 131072 gets hot 65536 + 4,096 slots and the 4-layer spill budget holds;
  beats the ctx-262144 baseline at 128K (short +26 %, long128k +9.7 %, TTFT 57.7 →
  52.6 s). Warm→cold→warm resumes at 95.4 % hit.
- `--spec 3` rejected (`746ab85`): +1.7–2.5 % decode for 3.3× TTFT. Caveat: that probe ran
  without the serving env (bare-start regime), and its "depth steals slots/ring (580→361,
  ring 2→1)" mechanism note was an artifact — 361/ring-1 is the bare-regime baseline; depth
  would steal from serving's 581/2. Verdict stands as a within-regime A/B; re-run with env if
  spec 3 ever resurfaces. Spec 2 stays.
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
  Footnote: the probe ran without llama-swap's serving env (bare-start 1024-chunk regime).
  Re-measured under serving env in XT1b (`bench/results/XT1b-20261209-225637`): storm
  confirmed — first-25 rounds 15.29 ms vs ~12.5 steady (+2.8), first-100 delta +0.81 round /
  +0.83 verify ms, draft untouched (−0.03); moe_cache 96.5 % hit, 1,375 MiB DMA in 236 ms;
  gen 198.8 tok/s at 2.53 tok/round (bare regime: 189.9 at 2.37). Ceiling unchanged (~+70–85
  ms per deep transition), so XT2 sizing holds.
- Serving-regime layout confirmed post-merge (XT4b baseline memory report, llama-swap env):
  weights 17,558 MiB device + 1,664 host (= spilled [15, 19, 20, 24], 36/40 resident), KV ring
  840 MiB, prefill scratch 419 MiB (2048-chunk), MoE pool 944 MiB = 581 slots at load / 465
  kv-shared, prefill ring 2, vision tower fully host-streamed (0 of 850 MiB on card at 67 MiB
  heap free; 417 of the 419 MiB scratch). The earlier "3-layer spill / 361-slot / 232 MiB
  scratch / ring 1" readings were the bare-start 1024-chunk regime (no PF_* env), not a
  post-merge drift — README corrected back to serving numbers. **Every probe script must
  export `PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1` or it measures a config nobody serves.**

- XT2 settled negative (`bench/results/XT2b-20261209-231729/`): pre-warming MoeCache from
  intact prefill ring tensors does not pay at this layout. Storm anatomy first — per-round
  `moe_*` fields are now in the round log behind `--round-log` (gated, zero serving impact):
  rounds 1–25 carry 317 misses / 515 MiB / 71 ms DMA ≈ the whole +2.4 ms excess — bytes-bound
  at 5.3–7.3 GB/s effective, spread evenly over [15,19,20,24]; even "steady" rounds churn
  (rounds 101–404: 339 misses / 578 MiB / 98 ms; whole-gen unique demand 845 pairs ≈ 1.4 GiB
  > the 944 MiB pool). Ring-seed attempt (`MOE_RING_CACHE=1`, code reverted): deep prefill
  fits only **1** ring slot — layer_bytes ≈ 415 MiB (256 experts × ~1.62 MiB) vs 755 MiB
  kv-shared usable < 2×415 — so the seed covered L24 alone, and its 256-slot reservation cut
  L15/L19/L20 to 208 allocatable slots: misses 845→1,421, DMA 222→378 ms, decode
  202.2→195.0 tok/s (−3.6 %). Full-tensor residency is structurally too coarse here; no
  viable variant (short prompts fit 2 slots = 512 of 581 reserved). Side findings: the serving
  deep-prefill ring is **1**, not 2 ("prefill ring 2" is the load-time log, kv inactive then);
  completion text hashes empty because thinking mode spends tokens in `reasoning_content` —
  parity gates must hash both fields. Remaining levers if ever revisited: sort+coalesce miss
  DMAs into larger transfers (unproven), pinned host-visible expert buffers to raise the
  5.8–7.3 GB/s ceiling (gpu-crate work), or accept the storm (~1.6 % of a 1024-token gen).
  XT7 stage-1 update: coalescing measured dead (~4 % DMA) and the 5.3–7.3 GB/s band is the
  platform/driver-level GTT ceiling (IOMMU passthrough ruled out by a reboot test — see XT7).

- XT12 dynamic-spill phase 1 (gated serving-path footprint log) — built, validated, and the
  case for phase 2 just weakened. `MOE_FOOTPRINT_LOG=path` + `MOE_FOOTPRINT_EVERY=N` in
  `spec/generate.rs`: samples every Nth verify window per request, accumulates a per-layer
  256-bin expert histogram, appends one JSON line per request (t_ms, prompt_n, gen, per-layer
  acc/uniq/top64%/top128%). Inert when unset; sampled windows take the non-split path (skip
  MoeCache updates), which only perturbs probe runs. Mixed session over repo samples (10
  requests, greedy): rankings are deterministic per content (repeats identical) and do
  discriminate workloads — but **the XT11 regime inversion does not reproduce on the serving
  path**: novel/long/copy rank {19,20,24,…} (static-regime-like), not the early layers
  expert_skew's all-token raw-text measurement predicted. The divergence is methodological:
  chat template + sampled spec-verify windows + different generated content vs raw continuations.
  Bonus data: 7 live long-context requests (prompt 229K→237K, gen up to 3.9K) landed in the log
  while the env leaked into the restored service — all 7 best4 = {15/16, 19, 20, 24}, i.e. 3/4
  overlap with the static spill set every time, and L19 is the sparsest layer in all 17
  requests. The static set remains right for this deployment's actual traffic; dynamic swapping
  (phase 2) has no observed payoff unless real traffic drifts out of this regime. Watch item:
  L16 outranks L15 in 5/7 live long-context requests (swap candidate — but XT6's pool-shrink
  caveat applies). Phase-1 code stays in WIP as a gated ops diagnostic. Service was restarted
  clean after the env leak (backend environ verified free of MOE_FOOTPRINT_*).

- XT13 performance A/B — both questions answered by measurement (2026-12-10, 128K payload,
  seed-1, serving-faithful env incl. jemalloc):
  (1) Footprint-log overhead: r2 vs r1 = decode 213.9 vs 219.0 tok/s (−2.3%, single-run noise
  band), misses 781 vs 845, DMA 202.1 vs 200.7 ms → the XT12 instrumentation is effectively
  free; the small negative direction matches sampled windows skipping ensure() (probe-only).
  (2) Spill-set A/B via the new `MOE_SPILL_FORCE` knob (weights.rs, WIP): static {15,19,20,24}
  = 219.0 tok/s / 845 misses / 200.7 ms DMA; {6,19,20,24} = 209.0 / 881 / 244.9 (−4.6%);
  {4,5,6,17} = 211.0 / 1,712 / 388.9 (misses 2.0×, DMA +94%). **The static set wins on every
  metric** — footprint-optimal alternative sets are NOT faster in serving, and the XT11-style
  early-layer preference is a workload artifact. Dynamic-spill phase 2: parked for good.
  Ops findings (cost an afternoon): the engine lazy-loads on the FIRST request — /health polling
  never triggers loading (the worker waits on the job channel; the server sits silent after
  "listening" and looks deadlocked). Probe scripts must send the workload request to trigger
  load; health-gate-then-early-return patterns stall forever. Also: `pkill -f` patterns
  self-match when the same command line contains the unbracketed literal elsewhere (hit twice
  today, killed both SSH sessions) — always run kill+launch inside a script file, never inline.

- XT14/XT15 spill-set performance matrix under SERVING-DEFAULT sampling (temp 0.6 / top_p 0.95
  / top_k 40 / min_p 0.05 / repeat_penalty 1.05, seed 1, thinking off) — 4 regimes x {static
  {15,19,20,24}, alt1 {6,19,20,24}, alt2 {4,5,6,17}}, plus 3x interleaved variance repeats on
  the contested long-context case:
  * Acceptance identical across configs within each workload (same seed; spilling does not
    change the math) — A/B unconfounded. Regime spread is large: toolcall 39.4%, patch 51.8%,
    novel 67.4%, long 70.4% accepted/drafted.
  * alt2 {4,5,6,17} (the XT11 early-layer preference) loses everywhere: misses 1.5–2x on all
    four workloads, decode worst or tied-worst. Dead as a spill candidate under serving.
  * static vs alt1: XT14 single runs suggested +4.3% (long) / +6.6% (novel) for alt1 and
    −2–4% for static on toolcall/patch; XT15's 3x interleaved repeats on long showed the
    "win" was noise — decode means identical (static 206.8±0.9 vs alt1 206.9±3.1 tok/s),
    static with fewer misses (803 vs 825). XT13's opposite single-run result (alt1 −4.6%
    under temp-1.0 payload params) was noise too.
  * Verdict: KEEP {15,19,20,24} — never significantly worse on any regime, fewest misses on
    long-context; no alternative shows a real speedup. Dynamic spill stays parked (best case
    ≈0–2%, inside noise). Optional follow-up if prose traffic ever matters: 3x novel repeats
    (XT14's alt1 +6.6% there was mechanically consistent but unreplicated).
  * Method notes: XT13's A/B had used the payload's own sampling params (temp 1.0/top_k 20),
    not serving defaults — XT14+ uses the swap-filter defaults. Single-run decode noise is
    ±1.5–3%; differences under ~5% need repeats before believing them.

- [x] XT17 post-merge re-baseline (2026-12-10): merged 246de67 (upstream f3db0ee) vs XT14
  static, same payloads/params — no regressions. Long decode merged 206.9±2.1 (n=4) vs old
  206.8±0.9 (XT15); acc/rounds/misses bit-identical per workload. Upstream claims do not
  materialize on this card/payloads: pf_pair_union prefill −0.2% on 128K cold (claimed ~7% on
  XTX); depth-3 tool calls never engage (single-message payloads, no tool structure); wave64
  neutral. novel decode merged mean 217.0 {222.8,217.1,213.4,214.6} vs old single 209.6 —
  possible +3.5% but old side n=1, parked (proper A/B needs an old-binary worktree rebuild).
  Ops notes: "--ngram" is not a CLI flag (xt17 v1 died on it); model load ~5.5 s warm page cache.
  Results: bench/results/XT17-20261210-123908 + XT17b-20261210-123908 (uncommitted).

- [x] XT18 README serving-table re-baseline (2026-12-10): `bench/bench_7900xt.py` on merged
  246de67 (serving env, single runs): short 3,003.1 prefill / 186.2 decode (TTFT 0.7 s);
  long128k@131072 2,498.7 / 213.9 (51.3 s); long128k@262144 2,358.8 / 214.0 (54.3 s);
  long250k@262144 1,992.1 / 196.3 (125.5 s). Vs the old 58897be-era rows: decode +6–9% on
  all three long rows (consistent across runs — likely real), 250K prefill +14.9%, 128K
  prefill flat (+2.6%/−0.4%), short −7.7% (sub-second single run, jitter-prone). MoeCache
  labels refreshed from the run logs (131072: 523 shared of 639; 262144 long: 465 of 581;
  hit rates 94.8–95.0% on the long runs). Table B + method note updated in README
  (uncommitted); raw results in bench/results/7900xt-246de67-*.

- XT23 post-merge re-runs (2026-12-10, merged `246de67`; artifacts `/tmp/xt23*`, uncommitted):
  * A) Spill-set A/B on the merged binary — re-run because `8e79e2a` changed the matvec wave64
    default (the expert-walk path). novel (3x interleaved): static 207.6±14.5 vs alt1 {6,19,20,24}
    203.4±16.4 tok/s — tie inside huge noise; misses 1,707 vs 1,650, DMA 413 vs 428 ms, acceptance
    0.674 both. long: the first 3 pairs hinted alt1 +4.2% (197.0±4.9 vs 205.3±5.4); 3 more
    interleaved pairs → n=6: static 199.7±5.0 vs alt1 204.3±6.6 (+2.3%, t≈1.3) — the hint evaporated;
    misses 2,420 vs 2,501, DMA 648 vs 609 ms, acceptance 0.704 both. **Verdict: KEEP {15,19,20,24} —
    the merge did not flip XT15; the <5%-needs-repeats rule again.**
  * B) Depth-3 tool calls (upstream `8e79e2a`, `--call-margins` inside default `--suffix auto`) —
    first real test on this box. The old "toolcall" workload (and XT14's payload) has **no tools
    array**, so Region::Call never fired and the feature was untestable with it — that is why
    upstream's +1.6% endpoint number looked marginal/unverifiable here. With a real request (2
    functions, parsed `tool_calls`): default 221.7 tok/s (215.3/214.1/235.7) vs `--no-call-margins`
    177.2 (186.5/173.8/171.2) — **+25%, 3/3 separation, identical seeded n=52 text** (unconfounded).
    Round logs: default = 39 call rounds × exactly 3.0 drafts (111 accepted); nocm = 48 × 2.25
    (102 accepted) → the same tokens committed in **19% fewer rounds**; Z5's +9.8–9.9% tokens/ms in
    call rounds confirmed directionally, the endpoint effect amplified by the small n. Multi-turn
    echo (assistant tool-call turn + results sent back) works end-to-end: turn 2 answered normally
    (131.8 tok/s, n=120). **Verdict: positive — the serving default already enables it; real
    tool-call traffic gains ~+25% on this card.**

- XT25 post-merge verification (2026-12-10, `0817716`; artifacts `/tmp/xt25-*`,
  `bench/results/7900xt-0817716-*postmerge2*`):
  * README bench at the current tip: short 2,999.4 prefill / 175.4 decode (−5.8 % vs XT18,
    single run), long128k@262144 2,356.9/217.1 (+1.4 %), long250k 1,992.9/197.4 (+0.6 %),
    long128k@131072 2,493.8/208.4 (−2.6 %, noise band) → **no regressions from `1e000ac`**.
  * GPU ignored tests pass: `load`, `attn_score_mm`, `attn_sparse` (the latter two relevant to
    upstream's new `attn_score_win` beyond-shallow-limit default).
  * CPU parity (`reference_matches_llama_cpp_cpu`) run **for the first time on this box**: no
    reference build existed; `~/llama.cpp` lacks the qwen4 pre-tokenizer — `~/llama.cpp-mainline`
    has it → symlinked as `~/llama.cpp-qwen4/build-ref`, `tensor-dump` built with g++ (no clang++
    on the box). Result: **B (f32+forced) and C (f32 free-run) pass on all 5 workloads** (KL tiny;
    argmax identical to llama.cpp CPU, incl. the 182-token long). A (strict quant-emulation:
    topk==0, kl<1e-9) fails chat/code/long (eos/cjk pass); upstream **cannot run this test against
    this model at all** (hybrid BF16 n-gram layout; stock census expects 24 BF16 + 1 IQ4_NL, the
    model has 25 BF16), so there is no baseline — A's thresholds were likely calibrated against a
    different llama.cpp build. Open item, not a demonstrated XT regression.
  * Merge health: upstream's `spec::session::tests::room` failed — a **semantic conflict** with our
    PARK_BUDGET 4→10 GiB (XT tuning) vs the test's hardcoded 4 GiB eviction semantics. Fixed two
    ways: the test is now budget-relative, and the budget itself became a `PARK_BUDGET_GIB` env
    knob (`park_budget()`, OnceLock like `pf_max`, default 4 = upstream value; the box's
    llama-swap yaml sets 10, backup `/tmp/llama-swap.yaml.bak-xt25`). Tests pass at both budgets.
    **Serving fidelity: future probes must export `PARK_BUDGET_GIB=10`.**
  * `check.sh` on the committed state fails on **pre-existing XT-branch debt** (not from the
    merge): lint-lines 4 files over 400 (weights 510, engine_worker 477, exec 418, generate 406;
    upstream 358/365/228/400), fmt diffs in 9 files (upstream verified fmt-clean via worktree),
    clippy `type_complexity` at `step.rs:226` (XT code). Cleanup is entangled with the WIP-knob
    keep/drop decision (5 of the 9 fmt-dirty files carry WIP changes).
    **(2026-12-11: resolved by the XT49 pass — fmt on 11 committed files, clippy workspace-clean,
    lint-lines baseline frozen; remaining: `lib.rs:35` fmt blocked on parallel-session WIP, plus the
    3 pre-existing test failures listed under XT49.)**
  * Ops lesson: sharing `CARGO_TARGET_DIR` between the main tree and an `origin/master` worktree
    corrupted cargo's fingerprint state (phantom E0425 "cannot find function" errors for functions
    that exist in source, after the worktree build); fixed with a full `cargo clean` + rebuild.
    Worktrees get their own target dir.

- XT28 reclaim prefill scratch for MoE slots during decode (2026-12-10, **candidate — feasibility negative, decision fork open**; artifacts `/tmp/xt28-*`):
  * **Design**: one unified device arena at load = MoeCache pool (944 MiB) + prefill scratch (419 MiB) ≈ 1363 MiB.
    Budget-neutral: `dyn_reserve` (engine_worker.rs:172–176) already reserves `pf_bytes` and `moe_target` as separate
    line items, so unification is a topology-only change. Prefill unchanged — ring keeps the front 830 MiB (`n_ring`=2),
    scratch takes fixed sub-offsets (the `Addrs` bump map already works in offsets). Decode: slot cap spans the whole
    arena → ~840 slots short ctx / ~725 long (vs 581/465) = **+45 %/+56 % capacity**.
  * **Safety (verified in code)**: prefill never reads MoeCache slots (ring views replace them — `pf_moe`);
    `reset_after_prefill` runs after every prefill (run.rs:379) → the cache is cold at every decode start, so scratch
    writes clobbering decode-era slot bytes are harmless. The 581↔465 `kv_active` switch (moe_cache.rs:282–306) is
    already the evict-and-regrow mechanism this generalizes.
  * **Expected value**: +45 % capacity → cold-tail misses maybe −30–50 % → ~2–4 % decode wall. First candidate above
    the noise floor where XT13/14/15/23 landed (≤2 %); unproven — house rule: 3× interleaved A/B before believing it.
  * **XT9 incompatibility**: under continuous batching an interleaved prefill would clobber *live* slots mid-decode →
    corrupted expert reads (wrong output), not just misses; an evict-before-write protocol would churn the cache toward
    cold-start levels on mixed traffic. The idea bets that strict phase separation (single-stream serving) persists.
  * **Dynamic variants considered**: true buffer resize at request boundaries = zero extra bytes (total VRAM is fixed by
    `dyn_reserve` at load; nothing else can consume freed memory at runtime) + address-instability risk (`ids_bar`,
    `slot_of`, in-flight command buffers) → rejected. Runtime cap-switching inside a fixed arena = the free version,
    given `reset_after_prefill` already makes prefill-time eviction costless.
  * **Probe plan**: stage 1 feasibility — one launch at `PF_MAX_TOK=1024`, check whether the halved scratch
    reservation grows the pool; stage 2 (only if capacity grew ≥ ~+15 %): 4 interleaved A/B pairs on the long payload.
  * **Stage-1 result (`/tmp/xt28/feas-B.log`): lever counterproductive — stage 2 void.** `PF_MAX_TOK=1024` shrank
    prefill scratch 419.4→232.3 MiB as intended, but the freed reservation was eaten by the weights planner: budget
    17.41→17.59 GiB **un-spilled layer 15** (spill set → [19,20,24], host tensors 12→9 = 1.22 GiB, device 17.55 GiB),
    and the MoeCache pool *shrank* 944→585 MiB (**581→360 slots**, deep 465→244) with the prefill ring degrading 2→1.
    The `moe_target` floor protects weights *planning*, not post-load pool allocation. Net: less capacity, a different
    spill set, halved ring — nothing to measure a growth slope against (XT6 already covers the shrink direction: bad).
  * **Consequence**: the device budget is strictly zero-sum through the planner — any reservation freed gets eaten by
    un-spill/re-spill. The only VRAM truly idle during decode is the prefill scratch, and converting it into decode
    capacity requires the unified-arena topology change itself. **The capacity→misses slope is unmeasurable without
    surgery.**
  * **Decision**: user chose (a) — build the unified arena as an experiment. Built behind `MOE_UNIFY_ARENA=1`
    (+ sub-knob `MOE_UNIFY_ALIAS=0`; cap via the existing `MOE_SLOTS_MAX`): `Buffer::alias()` in gpu/memory.rs;
    `MoeCache::unify_arena()/pool_buf()/pool_size()`; `pf_head` 520→128 MiB under the gate; `Prefill::new(arena)`
    aliases the scratch at pool+layer_bytes past the single ring slot (n_ring forced ≤1), falls back to a fresh buffer
    with a warning; `destroy()` skips the free when aliased. Build clean; gated = inert by default.
  * **What worked**: startup geometry exactly as designed — pool 944→1335.8 MiB, **822 slots (+41 %)**, deep 465→706
    (+52 %), spill set unchanged [15,19,20,24] (no confound), ring 1, scratch aliased with no fallback warning.
    Prefill fully healthy: all 63 chunks of the 128K payload complete (as does 70K). Shallow decode fine ('OK.',
    85 tok/s). Forced deep-form attention *without* cold blocks (`KV_SHALLOW=0`, tiny prompt) fine (83 tok/s).
  * **The blocker**: any decode whose prompt crossed the 64K hot ring (cold blocks live in the KV planes) corrupts on
    its FIRST step: `--spec 2` → `ERROR_DEVICE_LOST`, GPUVM fault at 0x8585499ff000 — an address inside NO allocation
    (checked against a full `GPUALLOC` dump of every buffer); `--spec 0` → the step completes and the engine samples
    token u32::MAX (panic indexing the vocab at api.rs:151). Deterministic; identical fault address for 70K and 128K
    prompts → structural, position-independent. The U0 baseline is clean on all of the same payloads.
  * **Bisection** (`/tmp/xt28/srv-*.log`, `resp-*`, `rounds-*`): not pool size — case C (pool 1023.8 MiB, clean
    non-overlapping layout [ring 0–416 | scratch 416–835 | planes 837–1024], ~400 MiB free heap) faults identically;
    not the free-heap margin — the A′/D′ no-alias variants died earlier at tower load (pf_head=128 + separate scratch
    leaves <64 MiB free); not MTP/h0 — spec-0 corrupts without ever reading the hidden source; not ring count —
    prefill completes; not slot-DMA reach — the first round fills only ~32 slots ([0–52 MiB), far from the scratch
    zone). Remaining suspect: the promote/sparse cold-block machinery reading/writing the pool-tail planes under the
    aliased geometry. Root-causing it needs kernel-level argument dumps (sel/nsel/map/owner contents, plane bytes) at
    ~3 min per 70K-payload iteration — beyond this session's budget.
  * **Verdict: park** (fork option (b), now with evidence instead of extrapolation). The capacity gain is real and
    large, but the topology change collides with the cold-block attention path in a way that needs deep kernel
    debugging; and per XT15/XT23 the miss/DMA cost it would reduce is already small (static-vs-alt tie at n=6; DMA
    ~ms/round), so the ~2–4 % decode ceiling does not justify that surgery budget while XT9 remains open. Patches stay
    in the working tree, gated and inert (`MOE_UNIFY_ARENA` unset = upstream behavior); scripts saved for resumption
    (`/tmp/xt28-*.py|sh`, local `.tmp-xt28-*`). Fixed en route: `Buffer::alias()` keeps `ptr` null for device-only
    pools (`null.add(off)` would fabricate a bogus non-null host pointer).

### XT28 re-verification (2026-12-10 ~18:07, after the Buffer::alias() null-ptr fix)

Re-ran the U1 70K discriminating case against the current binary (includes the alias null-ptr
fix): **same fault** — GPUVM read fault at 0x8585499ff000 (TCP client, PERMISSION_FAULTS: 3),
zero MoE lookups, first decode step after two tiny tier_before calls. The blocker is real, not
the bogus-pointer bug. New clues: a 63.15 MiB HOST allocation (GPUALLOC log) lands between the
last prefill chunk and the first decode tier_before; the fault VA is deterministic across
payloads, runs and binaries -> computed or deterministically-uninitialized garbage, not random
corruption. Park stands; next diagnostic step would be host-side bounds/index tracing in the
promote/sparse path (needs another engine-down window).

## XT29 — swap-managed probe harness; the "Bug B" scare; U0 cleared; arena fault is broader than recorded

### Harness (built, validated, and used for real)
- Test entry `amd-engine-test/Qwen4-35B-A3B-GGUF:UD-IQ4_XS` in llama-swap.yaml (alias
  `amd-engine-test`, ttl 300, `${PORT}`, `--round-log /tmp/amd-engine-test-rounds.jsonl`, env =
  serving-faithful base + `MOE_UNIFY_ARENA=1`). Later **added to the `llm` group** so loading one
  engine auto-unloads the other (user request). Group semantics from the binary's embedded docs:
  `swap: true` = only one member runs at a time; `exclusive: true` = running a member unloads every
  other group; `persistent` = stays loaded.
- Scripts on the box: `/tmp/xt29-{setenv.py,variant.sh,bugb*.sh}` with copies in `~/xt-probes/`.
  `setenv.py "" arena0` drops the arena var → pure-U0 test backend. `variant.sh` v3+ retries the
  main reload (a "group is shutting down" race appears when reloading main right after unloading
  another llm member).

### The scare: "Bug B" — salad payloads faulted what I believed was main (U0)
- After the 20:49 reboot wiped `/tmp` (tmpfs!), I regenerated the 70K-class payload as a random
  common-word salad: 240K chars ≈ **42.3K tokens** (5.66 c/t — NOT the original's dense 3.46 c/t).
- "Faults on main": full-70k (42.3K) and slice100k (17.7K) → `ERROR_DEVICE_LOST`. Felt like a
  production bug in the DEFAULT serving path: `cache_prompt` defaults to **true** (chat.rs:96) while
  bench_7900xt.py sends false — i.e. bench never exercised the ckpt/park session path at scale.
- User-supplied dmesg: GPUVM fault at **0x8585499ff000 — the same VA as XT28 Bug A**; TCP (shader)
  client read; `ring comp_1.3.0 timeout, but soft recovered` ~60 s later (the 63 s response delay).
- **Resolution: swap routing.** The payload JSON carried `"model":"amd-engine-test"` (harness
  default), so those requests were routed to the TEST entry — whose env at the time was base =
  arena ON. Group-swap unloaded main when test loaded (pid/port dynamics + journal confirm). Main
  never saw them; there was never a U0 fault.

### U0 cleared (true U0: test backend with `arena0` env, explicit `cache_prompt:true`)
- natural prose 19.7K ✓ · salad 5.3K ✓ · salad 17.7K ✓ · **salad 42.3K ✓ (107 completion tokens,
  65 rounds logged)** — the exact payload that "faulted main" completes cleanly on U0.
- Plus historical: dense-original 69K ✓ (XT28 probe2) and bench 131K/262K ✓ (cache_prompt:false).
- **No production risk. U0 is clean at every tested size.**

### The arena fault (XT28 Bug A) is BROADER than recorded — addendum to the parked entry
- U1 (`MOE_UNIFY_ARENA=1`) faults at **≥~5.2K tokens regardless of content**: salad 5.2K ✗, natural
  prose 19.7K ✗, dense 69K ✗ (original Bug A). Fault at/before the first decode round (zero rounds
  logged), constant VA 0x8585499ff000 — a garbage-pointer dereference (the VA lies outside every
  GPUALLOC; all allocations live in the 0xffff800X_… space). `Gpu::buffer` does not zero-fill, so
  uninitialized VRAM read as a pointer is the leading theory.
- The earlier "cold-block promote/sparse corruption" framing is **too narrow**: the fault fires in
  the SHALLOW regime (5.2K « deep threshold ~65K). Threshold ∈ (~1.8K untested-on-U1, 5.2K].
- **Park status STRENGTHENED**: the arena topology breaks ordinary decode, not just a deep-form edge
  case; the +41 %/+52 % capacity gain is real but the fix surface is larger than recorded. Gated
  patches stay inert — verified main's `/proc/PID/environ` has no `MOE_UNIFY_ARENA`.

### Harness lessons (also added to AGENTS.md)
- The payload's `model` field determines swap routing; the response's `model` field cannot verify
  it (the engine always reports its own name). Set the field deliberately per probe.
- `/tmp` is tmpfs on the box — reboot wipes probe artifacts. Use `~/xt-probes/` (persistent).
- `dmesg`/`journalctl -k` need root here; swap's `/logs/stream/<model-id>` (curl -sN +
  `Accept: text/event-stream`) carries backend stderr — enough for GPUVM fault lines without sudo.
- Box rebooted 20:49 (the 18:27 shutdown was clean/intentional per journal; user-initiated).

### State after XT29
- llama-swap.yaml: test entry present, in `llm` group, env = base (arena ON); main healthy.
- Artifacts: `~/xt-probes/` (payloads, resp-*.json, bugb4-stream.log with the radv GPUVM lines).

### XT29 v2 — decode expert pool over prefill scratch (`MOE_SCRATCH_POOL=1`): built, verified, perf-neutral, deep capacity +41 % (2026-12-10)
- **Design (user's v2, adapted)**: no aliasing anywhere. The main pool keeps its full slot count
  (`MoeCache::new` receives `kv_planes_bytes=0` under the gate); two relocations into the prefill
  scratch (419.4 MiB @ PF_MAX_TOK=2048): (1) **expert extension** = leading window `[0, res_off)` —
  the xn/partials working regions are idle between prefills (the vision tower already treats the
  whole scratch as borrowable); (2) **deep-KV slot planes** (187 MiB) move to the scratch tail. The
  residual region stays reserved (`draft()` reads `HSrc::Chunk` rows during decode). **Correction to
  the v2 spec**: `res` is NOT at offset 0 — `plan()`'s `take()` order is xn, partials, res, …, so
  "[residual head][extension][planes]" became "[extension][working regions incl. residual][planes
  tail]". A build-time feasibility gate (`res_off + res_sz + planes_total <= scratch_bytes`)
  degrades to the default geometry when it does not fit.
- **Mechanism**: `MoeCache::attach()` (idempotent, ≥32 slots); `slot_dst()` two-case mapping
  (pool / extension) used by both `ensure()` write sites (BAR pointers + DMA copies);
  `invalidate_extra()` at `prefill_cells()` entry drops extension slots (host copies authoritative;
  `filled` rewinds to the pool boundary) and forces `slot_top=[u32::MAX;2]` → the next `tier_before`
  runs `slots_clear()` and maps refill via promote. Plane bases are reassigned at attach time +
  `rerecord_all()` (plane addresses are baked into attention recordings). `set_kv_active` is a
  no-op (planes=0) → **the shallow/deep tradeoff disappears**. Attach wired into `prefill_alloc()`
  (load time) and the lazy `prefill_cells` site.
- **Geometry (measured)**: pool 571 slots (927.9 MiB; today's U0 = 574 — run-to-run free-heap
  jitter) **+ 74 extension slots (120.2 MiB) = 645 total, ring 2** (unchanged). U0 deep mode
  shrinks to 458 ("KV slots active"); SP stays at **645 in both modes → +41 % deep capacity**. The
  v2 estimate (~595 @ PF_MAX_TOK=1024) was conservative; the leading window is larger at 2048.
- **Correctness (all green)**: sanity ✓; shallow ladder 2800/5700/10000/14000 chars — all pass,
  text IDENTICAL to the stored U0 baselines (U1-arena failed at 519 tokens!); **deep run 79,162
  prompt tokens** completes cleanly (no DEVICE_LOST/GPUVM/panic; no "KV slots active" line), hit
  rate identical to U0-deep (89.9 %, 2869/322); **park/unpark cycle**: resume hits the prompt cache
  (`cached_tokens: 79161`) with identical text; **token-identity gate: SP-deep ≡ SP-deep2 ≡ U0-deep**.
- **Perf A/B (n=2 each, fresh load per variant, 79K-token deep payload)**: wall 29/30 s vs 30/30 s;
  avg_round_ms 11.96/11.89 vs 11.81/12.52; misses 322 everywhere; DMA 73–84 ms → **tie within
  noise** (<5 % rule). The per-chunk `slot_top` invalidation overhead is negligible. Misses do not
  drop because this workload's expert working set fits U0's 458 deep slots — the gain is headroom
  (more diverse/longer workloads, or KV_SLOTS 8192 as v2 envisages).
- **Verdict**: the design works; correctness proven in both regimes including park/unpark;
  perf-neutral today. Gate stays `MOE_SCRATCH_POOL=1` (inert by default). Patched files:
  `moe_cache.rs`, `decode.rs`, `decode/build.rs`, `decode/prefill/run.rs` (backups
  `*.bak-scratchpool`).
- **Artifacts**: `~/xt-probes/{sp-stream.log,u0-stream.log,tt-{SP,U0}-*.json,p-deep.json}`; scripts
  `.tmp-xt29-{gendeep,sp-smoke,sp-perf,sp-rounds,sp-cmp}.{py,sh}` (local mirror + `/tmp` copies).

### XT29 v2 post-review fixes (2026-12-10, user code review)
- **Finding 1 — prefill reads the slot planes** (`pf_attn` passes `slot_args()` whenever slots exist
  and the form isn't shallow): already handled by the implemented design — invalidation sets
  `slot_top=MAX`, so `tier_before` runs `slots_clear()` before the chunk runs; `pf_attn` then reads
  an all-NONE map and cold blocks fall through to host (no `record_promote` exists in prefill, so
  maps stay empty for the whole prefill). Reviewer verdict: "equivalent safety, zero cost" vs the
  shallow-forcing proposal. Soft spot noted: the MTP group's clear rides its own `tier_before(MTP)`
  (prefill with mtp, or draft entry) — implicit but covered; comment added at
  `invalidate_scratch_caches`.
- **Finding 2 — no invalidation in `reset()`**: implemented — `Decoder::reset()` (decode/step.rs:454)
  now calls `invalidate_scratch_caches()` (visibility widened to `pub(in crate::decode)`), so a
  direct vit-encode→step path (benches) cannot carry stale extension pointers after the tower
  borrow.
- **Finding 3 — feasibility/attach mismatch (real bug)**: `build.rs` set `scratch_planes_per/total`
  unconditionally, so an infeasible run (gate on, layout doesn't fit) would still have
  `attach_scratch_pool` move plane bases to a scratch tail overlapping `res`. **Fixed**: both fields
  are now zero unless the gate is on AND feasible. Verified at the edge (PF_MAX_TOK=1024, scratch
  232.3 MiB): `layout infeasible (res_off=73 MiB, res_sz=32 MiB, planes=187 MiB)` fires, planes stay
  in the pool tail ("237 when KV shared"), the extension still attaches (+44 slots → 397 total), and
  sanity + 14000 text are IDENTICAL to the ungated control.
- **Finding 4 — `attach()` doesn't bump `n_slots_deep`**: correct in the feasible path (planes=0 ⇒
  deep==max, `set_kv_active` no-ops); in the infeasible path `set_kv_active` shrinks to
  `n_slots_deep`, which excludes the extension — "safe, just silently lossy" → documented in the
  `attach()` doc comment.
- **Alignment (review point 3)**: extension base = offset 0 of `pf.buf` (trivially a multiple of
  `slot_bytes`; keeps the pool-base alignment class the raw per-expert strides rely on); plane bases
  = `buf.addr + buf.size − total` with `total`/`per` 256-rounded from an aligned start ✓. No change
  needed.
- **PF_MAX_TOK=512 note**: cannot load with `--mmproj` — pre-existing `die()` in main.rs:158 when
  the scratch (146 MiB) can't hold `--image-max-tokens 1024` (room for 640). Unrelated to the gate;
  1024 is the smallest testable PF_MAX_TOK with mmproj.
- **Feasible re-check after fixes**: +74 extension slots, 646 total, ring 2; sanity ✓; 14000
  IDENTICAL to the U0 baseline ✓. All fixes stay behind `MOE_SCRATCH_POOL=1` (inert by default);
  backups `*.bak-fixes`. Patched files now also include `decode/step.rs`.

### XT30 candidate — keep prefill ring experts resident for decode (slot-layout ring copy) (2026-12-10, **to try**)

- **Idea**: during chunked prefill of spilled layers, the ring DMA already streams whole layers
  (256 experts ≈450 MiB) into the pool — but `reset_after_prefill()` then throws the cache away
  (owners cleared, ptrs back to host), and decode re-DMAs the hot experts as misses. Copy the ring
  **in decode slot layout** instead (expert `e` of ring slot `r` → pool slot `r·256+e`:
  gate@+0, up@+up_off, down@+down_off; 768 copies of ~0.55 MiB instead of 3 bulk copies, same bytes,
  same dma/comp semaphore overlap), give `ring_moe_w` `stride = slot_bytes` for all three matrices
  (per-matrix stride fields already exist), and at `reset_after_prefill` **register** the ring
  layers as ordinary cached slots (owner/slot_of/ptrs, `filled = 256·n_ring`, freq seeded nonzero)
  instead of nuking them. `ensure()` needs zero changes — hits/eviction/DMA work from the first
  decode step. Extension slots still invalidate at `prefill_cells` entry as in XT29; mid-prefill
  chunks re-copy and re-register before any decode runs.
- **Rejected variant**: registering ring-layout experts as pinned pseudo-slots without the layout
  change — decode slot bytes physically overlap the ring region, so ~450–900 MiB would have to be
  excluded from the slot space (≈369 effective slots at ring-1 vs XT29's 645). Capacity math kills it.
- **Scope limits**: only the last `n_ring` spilled layers (deepest, e.g. 20/24) can stay resident;
  layer 15's ring copy is overwritten by later layers. No extra VRAM; gate behind `MOE_RING_KEEP=1`
  (or under `MOE_SCRATCH_POOL`), inert by default.
- **Expected gain: small** — XT29's deep run had 322 misses / ~80 ms total DMA over 30 s; keeping
  2 layers resident saves perhaps 30–40 ms spread over the first rounds plus smoother first-token
  latency. Judge on miss-heavy payloads (salad / mixed-topic long), metrics = misses in first
  rounds + hit rate + first-token latency, not reason/copy wall (expect noise there, cf. XT29 v2 tie).
- **Files**: `crates/engine/src/moe_cache.rs` (`record_ring_copy`, `ring_moe_w`),
  `crates/engine/src/decode/prefill/run.rs` (`reset_after_prefill` preserve path).

### XT31 candidate — profile prefill routing, bulk-preload predicted decode experts at decode start (2026-12-10, **done — negative, parked**)

- **Idea**: `pf_moe`'s route kernel writes per-token expert IDs at `s.ids` ([t][8] u32) in the
  family region for every layer during prefill — harvest them as a per-request expert-frequency
  profile, then at decode start bulk-DMA the top-K experts per spilled layer into pool slots in
  one (or few) DMA batches, instead of paying `ensure()` misses spread over the first rounds.
  Mechanism: `fam` is reused per layer (only the last layer's IDs survive a chunk), so `pf_moe`
  appends one recorded copy of `ids` for spilled layers into a BAR accumulator ([spilled][t·8] u32,
  64 KiB/layer/chunk at 2048); the host folds it into `freq[spilled][256]` after each chunk (BAR is
  mapped; `gpu.run` already waited) — ~4M increments over a 128K prefill, negligible. After the
  last chunk: top-K per spilled layer by frequency → assign slots → one reusable DMA command
  (copies grouped by layer×matrix) → BAR ptrs + owner/slot_of, freq seeded ∝ count so LRU treats
  them as proven-hot (decay via the existing 4096-ensure halving). Progressive preload *during*
  prefill does not fit (ring occupies pool slots 0–511-equivalent, scratch extension is live
  working space); end-of-prefill is the point. Gate `MOE_PRELOAD=1`, inert by default.
- **Synergy with XT30**: ring-keep covers the last 2 spilled layers fully (512 slots); profile
  preload covers the *first* two (15, 19) with top-K into the remaining ~133 slots (59 pool + 74
  XT29 extension at the measured geometry) — all four spilled layers warm at decode start, which
  neither achieves alone. Without XT30: top-64×4 layers = 256 slots of 645.
- **Expected gain: small on wall-clock, real on early-round latency.** `ensure()` already batches
  ≤32 experts/layer/step; bulk preload saves submission/sync overhead and DMA latency exposed
  inline during step recording, not bandwidth. XT29 deep run: 322 misses / ~80 ms DMA total;
  preload costs ~20 ms upfront (top-64×4 ≈ 350 MiB) added to TTFT vs the same bytes paid lazily.
  Judge on first-50-rounds misses, DMA ms, TTFT and hit rate on miss-heavy payloads (salad;
  XT6's long128k+gen baseline: 845 misses / 207 ms DMA) — expect noise on reason/copy wall.
- **Risks**: prefill→decode routing drift (same prompt/topic usually; XT10: 90–119 unique/layer on
  the spilled set for technical prompts, top-64 ≥99% token coverage on early layers) — bounded by
  LRU eviction of mispredicted slots. Freq table persists per session → reuse at park/unpark
  resume instead of a cold-start storm; a global cross-request freq is a possible prior for
  short prompts.
- **Files**: `crates/engine/src/decode/prefill/moe.rs` (ids copy dispatch for spilled layers),
  `crates/engine/src/decode/{prefill/run.rs,experts.rs}` (accumulator fold + preload at decode
  start), `crates/engine/src/moe_cache.rs` (bulk-DMA preload entry point).

#### Ordering among the remaining improvement candidates (2026-12-10)

1. **Prefill profiler** — per-chunk/per-family timings (no prefill path in `bench.rs` yet);
   prerequisite measurement for any prefill kernel work (XT4 suspects: `attn_sparse`,
   `attn_prep`, GDN scan, host-KV PCIe reads at depth).
2. **XT30 + XT29 window-2** — mechanical, already queued above (ring-keep; +~29 slots from the
   unused middle between `res` end and the planes tail).
3. **GEMM amortization probe for XT9** — bench existing GEMMs at M=1..32 rows (one afternoon,
   no engine changes); gates the continuous-batching project.
4. **Dynamic spill counters** — XT11 phase 1; miss-ID data already flowing via XT8.

### XT32 — pin hot n-gram (PLE) rows on device (2026-12-10 approved; 2026-12-11 **parked**)

- **PARKED 2026-12-11** (user decision): the mlock regression fix restored `LimitMEMLOCK=infinity`
  (see ops note at the end) — the table is kernel-locked and the eviction tax cannot occur, so the
  premise is gone. Step-1 profiler patcher written locally (`.tmp-xt32-prof.py`), **not applied**.
  Revisit only if host-RAM pressure scenarios return, mlock becomes unavailable, or the
  host-RAM-freeing bonus matters; the XT35 async items' cold-PLE-page synergy notes remain valid
  context if it ever resumes.
- **Decisions recorded 2026-12-10**: prompt-lookup drafting and the cross-request prefix cache
  are **parked** (revisit only if chat TTFT or repetitive-workload decode becomes the bottleneck);
  n-gram row pinning is **approved**.
- **Problem**: the PLE n-gram table (11.5 GB, shard 2) stays host-resident (mmap) and is read by
  row on the host for every token; an evicted row costs 0.4–1.0 ms/token (TODO L7,
  `engine_worker.rs` lock thread; `weights.rs` keeps it in the page cache + mlock because warm
  reads are ~0.02 ms). Under host-RAM pressure (desktop + parked sessions + tiered host KV
  ~3.1 GiB at 262K) this is a per-token latency tax that device-side capacity planning ignores.
- **Design**: profile n-gram row frequency on the host gather path (same counter machinery as
  XT31's freq table); pin the top rows device-resident within a bounded budget (env knob,
  start ~512 MiB–1 GiB, sized from the measured frequency curve — expect a steep head);
  pinned rows gathered from the device buffer, the long tail stays host/BAR. Bonus: pinned rows
  no longer need mlock/page-cache residency, freeing host RAM in exactly the pressure conditions
  that cause evictions today.
- **Measure**: tok/s and per-token host time under induced memory pressure (evicting table pages)
  before/after; coverage = fraction of lookups hitting pinned rows (target ≥99% like the expert
  top-64); VRAM cost vs pool slots traded (report slots lost). Gate `PLE_PIN_MIB=n`, 0 = off.
- **Files**: `crates/engine/src/weights.rs` (table placement), `crates/server/src/engine_worker.rs`
  (lock thread), host PLE gather in `crates/engine/src/decode/` (step/window row writes),
  `crates/model/src/ple.rs` (row indices).

### XT29 v2 window-B + C A/B (2026-12-10)
- **Window B implemented** (same `MOE_SCRATCH_POOL=1` gate): second extension range
  `[res_end, planes_start)` — the dead fam head. `attach()` now takes both ranges and floors
  offsets to slot multiples; `slot_dst()` is three-case; `invalidate_extra()` needed no change
  (range-agnostic: it rewrites host pointers only). Measured: **A 74 slots/120.2 MiB + B
  29 slots/47.1 MiB = 676 total, ring 2**; 14000-char text IDENTICAL to the U0 baseline ✓.
  (B-rejection confirmed: relocating fam (~190 MiB) to the pool tail would cost ring-2 — only
  ~98 MiB is free there after the ring.)
- **`MOE_TARGET_MIB` knob added** (engine_worker.rs + round_profile.rs mirror; default 900, inert):
  feeds the existing `.max(slot_planes + 840)` floor. **Correction**: the effective serving value
  today is **1027 MiB**, not 900 (slots≠0 at ctx 262144 → floor = 187+840). C's "+373" therefore
  means base 1400; E's intent (+450) would mean base ~1477.
- **C geometry verified** (`KV_HOT=32768` + `MOE_TARGET_MIB=1400` + SP): hot ring 32768 ✓, slots
  stay 4096 ✓ (kv_slots is hot-independent), **pool 573→802 slots (931→1303 MiB, +229/+372 MiB —
  the freed-ring conversion exactly as predicted)**, **spill set unchanged [15,19,20,24]** (the
  target raise held the reserve; no layer-15 un-spill), **906 slots total**, ring still 2.
- **C A/B on long250k** (249,979 prompt tokens, 512 decode, temp 0, fresh load per variant):

  | metric | base (U0 serving) | C | Δ |
  |---|---|---|---|
  | wall | 126 s | 131 s | +4 % (prefill-dominated; decode ≈2.7 s both) |
  | avg_round_ms | 13.19 | 12.69 | −3.8 % |
  | misses / hit | 609 / 94.8 % | 569 / 95.1 % | −40 |
  | DMA ms | 162.9 | 135.2 | −17 % |
  | slots (deep) | 457/573 kv-shared | 906/906 | +98 % |
  | text | — | IDENTICAL ✓ | |

- **Interpretation**: C's wall cost is prefill-side — the deep regime starts at 32K instead of 65K,
  so ~218K tokens tier through host KV traffic (the predicted cost). Decode improves: the doubled
  pool cuts misses → −17 % DMA stall. Base fires "KV slots active -> shrinking to 457/573"; C never
  shrinks (planes in scratch). **Mid-context regression zone**: 32–65K-token prompts are deep under
  C but shallow under base — they would pay C's tiering cost where base does not.
- **E not measured**: long250k is single-topic (llama.cpp docs) — E's zero-sum reshuffle only pays
  on diverse/multi-topic sessions, which this workload cannot show. Needs a synthesized multi-domain
  payload; deferred pending decision.
- **Verdict**: C is wall-neutral-to-slightly-negative on very long single-topic prompts, positive on
  decode stats and deep capacity (+98 %). Adoption is a serving-config decision (it changes the
  regime threshold for every request); the knobs stay inert by default. Backups `*.bak-winB`.

### XT29 v2 main switch to SP+A (2026-12-10)
- **SPA-alone 250K run** (SP gate only, hot stays 65536) vs the recorded base: wall 116 s vs 126 s
  (cross-session, within run-to-run variance — not claimed as a real gain), avg_round_ms 13.03 vs
  13.19, **misses 569 vs 609**, **DMA 145.1 vs 162.9 ms (−11 %)**, slots **673/673** (no kv-shared
  shrink), text IDENTICAL ✓. Two conclusions: (1) C's +4 % wall is the KV_HOT=32K regime shift
  (host tiering from 32K), **not** SP per-chunk invalidation; (2) misses **saturate at ~569 by
  673 slots** — C's extra 233 slots bought zero miss reduction on this workload.
- **Decision**: main serving switched to **SP+A (`MOE_SCRATCH_POOL=1` only)** — the Pareto pick:
  U0's regime thresholds, +103 slots in both modes, −11 % DMA at 250K, identical text. C stays
  available as an env opt-in (`KV_HOT=32768` + `MOE_TARGET_MIB=1400`) if deep capacity ever matters
  more than mid-context latency; E remains unmeasured (needs a diverse multi-topic payload).
- **Switch mechanics**: yaml backup `~/llama-swap/llama-swap.yaml.bak-xt29sp`; main entry env gains
  `- "MOE_SCRATCH_POOL=1"`; the test entry's stale `MOE_UNIFY_ARENA=1` trap removed (setenv adds
  gates explicitly per probe). Fresh load verified: **pool 574 + 103 extension = 677 slots total,
  ring 2**, spill [15,19,20,24], hot 65536, slots 4096, sanity OK first try, `/proc/<pid>/environ`
  confirms the gate; :5806 serving, embed :5810 untouched.

### XT33 — XT29 window-B offset must round up, not down (latent res-tail overlap) (2026-12-10, **done — built + verified**)

- **Found in review of `ceb8435`**: `MoeCache::attach` floors window B's offset to a slot
  multiple (`off_b = (off_b / slot_bytes) * slot_bytes`, `moe_cache.rs`). If `res_end` is not
  itself a slot multiple, B slot 0 starts up to one slot (~1.6 MiB ≈ 46 rows) *before* `res_end` —
  inside the residual region's capacity tail. At the measured geometry `res_end` = 185 MiB exactly
  (xn 73 + partials 48 + res 64 MiB) vs `slot_bytes ≈ 1.62 MiB`, so the overlap is almost certainly
  nonzero. The top end does **not** overlap the planes (floored start + floored count ≤
  `planes_start`), only the bottom end into `res`.
- **Why gates missed it**: overlapped rows are the last of the 2048-row capacity; test prompts end
  in partial chunks (79,162 tok → last nr=1338) so `pf_last` sits far from the tail; corrupted
  `HSrc::Chunk` rows would only poison MTP draft proposals (verify rejects them, output tokens
  unchanged); and B slots are only reached after `filled` passes pool+A (571+74), long after
  `h_src` transitions to `Plain`. Exposure needs a prompt ending exactly at a chunk multiple
  (nr=2048) with B slots already filled — draft quality only, never output correctness.
- **Fix**: round B's offset **up** to the next slot multiple in `attach` (costs <1 slot; adjust
  `bytes_b` accordingly). Same audit for window A: it is safe today only because the sole caller
  passes `off_a=0` while `slot_dst`'s A branch does not add the floored `off_a` back to the DMA
  offset — either assert `off_a` is slot-aligned at the call site or make the branch symmetric.
- **Files**: `crates/engine/src/moe_cache.rs` (`attach`, `slot_dst`).

### XT30 ring-keep — built, verified, positive on p-deep (2026-12-10)
- **Design as specified**: `record_ring_copy` lands in decode slot layout (expert `e` of ring slot
  `r` → pool slot `r·256+e`, gate@+0/up@+up_off/down@+down_off; 768 small copies per layer instead
  of 3 bulk, same bytes, same dma/comp semaphore overlap); `ring_moe_w` gets `stride = slot_bytes`
  for all three matrices; `reset_after_prefill` **registers** the last `n_ring` spilled layers as
  ordinary cached slots (owner/slot_of/ptrs, `filled = 256·n_ring` so the bump allocator skips them,
  freq seeded 8 — hot enough to lose to nothing but still evictable via `decay_freqs`). Geometry
  fact that makes it exact: `layer_bytes = align256(256·sg)+align256(256·su)+align256(256·sd)` is
  exactly `256·(sg+su+sd)`, and the slot-layout region is `256·slot_bytes` (≤ one 256 B pad larger);
  `prefill_ring_info` returns that under the gate, ring stays 2 (931 ≥ 2×427 MiB).
- **Guards**: `ring_keep() = MOE_SCRATCH_POOL=1 && MOE_RING_KEEP=1`; registration additionally
  requires `kv_planes_bytes == 0` (feasible SP geometry) — the infeasible edge (planes in the pool
  tail, deep shrink to ~458 slots) would collide registered slots [458,512) with planes, so it falls
  back to the wipe. `invalidate_extra` is orthogonal (touches only `[ext_n_pool, n_slots_max)`).
- **p-deep A/B (79,162 prompt tokens, 128 decode, n=1, fresh load per variant)**:

  | metric | SP | SP+RK | Δ |
  |---|---|---|---|
  | first-round misses | 45 (L15:12 L19:11 L20:12 L24:10) | 23 (L20/L24 = 0) | −49 % |
  | total misses | 322 | 167 | −48 % |
  | hit rate | 89.9 % | 94.8 % | +4.9 pp |
  | L20/L24 hits | 90 %/90 % | 100 %/100 % | fully resident |
  | DMA ms | 71.9 | 37.3 | −48 % |
  | first-round verify/round ms | 21.9/23.5 | 19.0/20.5 | −13 % |
  | avg_round_ms / wall | 11.77 / 29 s | 11.23 / 29 s | −4.6 % / tie |
  | text | — | IDENTICAL ✓ | |

- **Interpretation**: the gain is not only cold-start — L20/L24 run at zero misses for the whole
  decode (their ~79/76 cold uniques are pre-resident), while L15/L19 keep exactly their irreducible
  cold-start uniques (94+73 = 167 = total). The 165-slot window (677−512) sufficed for the 15/19
  working set on this payload. Registration log line verified: `MOE_RING_KEEP: 512 resident slots
  registered (layers [20, 24], ring 2, freq seed 8)`.
- **Caveat**: on longer/more diverse sessions where the 15/19 working set exceeds ~165 slots they
  would evict more than under SP (which gave each layer ~338). XT31's top-K preload is the natural
  complement (ring-keep covers 20/24 fully; preload warms 15/19 in the remaining slots).
- **Status**: salad-payload judging criteria all met (first-round misses, hit rate, first-token
  latency). **Main switched to SP+RK (2026-12-10)**: yaml backup `llama-swap.yaml.bak-xt30rk`;
  fresh load verified — 676 slots, ring 2; the functional probe on main shows L20/L24 at 100 %
  (probe window 397/397 and 350/350, zero misses) and a cumulative real-traffic window at 99.1 %
  overall with L20/L24 = 100 %. Capture artifact noted: the switch script's stream missed the
  registration eprintln (SSE drop under the load burst, or replay-on-attach semantics); the probe
  capture shows the line and functionality is proven twice over, so not chased further. Mixed-topic confirmation: **done, positive** (next bullet). Backup `moe_cache.rs.bak-ringkeep`;
  uncommitted.

- **Review fixes (same day, post-switch)**: three review items on the ring-keep patch.
  (1) *PF_LAYERS mismatch* — fixed: `reset_after_prefill` now mirrors `run_prefill_ring`'s
  truncation and registers only kept spill layers (`il < PF_LAYERS`, default `N_LAYER`); an empty
  kept list (ring path fell back to `record_prefill`) falls through to the wipe. Verified on the
  test entry with the watcher allowed to settle first: `PF_LAYERS=20` + SP+RK registers exactly
  [15, 19] — request-window stats show L15/L19 = 100 % (49/49, 44/44) with L20/L24 back at normal
  miss rates (51 %/48 %) — and `PF_LAYERS=10` leaves the kept list empty → wipe fallback, no
  registration. Engine env confirmed via `/proc/<pid>/environ`. Note: the one-shot eprintln was
  again dropped by the SSE capture in the PF20 run; **per-layer stats lines are the reliable
  functional check, stderr one-shots are not** (third occurrence of this artifact). Also observed:
  truncated prefills degrade comprehension output (14k payload → garbage starting 'OK, I see you
  just said "' vs coherent baseline) while trivial "Say ok" prompts still survive — expected for a
  debug knob.
  (2) *Per-chunk re-registration* — reviewed, no action: re-registering the same ring slots each
  chunk is idempotent host work and correctness-preserving. (3) *Arena combination* — fixed:
  `ring_keep()` now requires `!unify_arena()`, so XT28's parked arena gate (which rewrites
  `layer_bytes`/`n_ring` semantics and aliases the scratch out of the pool) can never combine with
  ring-keep. Post-fix build clean; RK@14000 text remains IDENTICAL to the U0 baseline (the smoke
  script's initial DIFFER verdict was a `.json`-suffix bug in its comparison helper, not an engine
  difference). Backup `moe_cache.rs.bak-review`; uncommitted.

- **Mixed-topic confirmation (2026-12-10, closes XT30)**: SP vs SP+RK on two `bench/workloads/`
  task prompts — `multilingual.txt` (multi-language release-notes task, 992 chars → 210-token
  completion, finish=stop) and `novel.txt` (thread-safe LRU-cache code task, 614 chars → 512-token
  completion, finish=length), temp 0, run sequentially per variant so the second payload starts on a
  warm cache. Watcher settled 80 s before each load; `/proc/<pid>/environ` verified per variant
  (SP: pool only; RK: pool + ring-keep).

  | request window | SP misses / DMA ms | SP+RK misses / DMA ms | Δ |
  |---|---|---|---|
  | mix-multi (87 rounds) | 562 / 138.2 | 501 / 122.8 | −11 % / −11 % |
  | mix-novel (230 rounds) | 503 / 131.0 | 364 / 99.0 | −28 % / −24 % |

  - **Per-layer decomposition** (exact denominators from the stats lines): under RK, L20/L24 run at
    100 % (multi 1453/1453 + 1285/1285; novel 3171/3172 + 2943/2943) while SP spreads 90–97 %
    across all four layers. The ~165-slot window pressure on L15/L19 is real but modest — their
    misses rise +199 (multi) / +111 (novel) versus SP — and the L20/L24 savings (−260 / −250)
    dominate. A flip would need L15/L19 excess eviction beyond ~250 misses per layer-pair; nothing
    in the tested range approaches that, and XT31's top-K preload remains the designated complement
    for harsher sessions. (Net wins were larger on the longer-decode payload, though carryover and
    content confound strict length attribution.)
  - Text IDENTICAL on both payloads (786 / 2129 chars, same finish reasons); avg_round_ms tie /
    −2.5 %; lookup cost +0.2–0.4 ms per window under RK (owner-table growth, negligible).
  - Registration eprintln SSE-dropped again in **both** variants (4th occurrence) — functional proof
    is the per-layer stats lines with exact denominators; reinforces the rule: trust stats, not
    one-shot stderr. Main restored and healthy after the run.

### XT31 profile-guided preload — built, measured negative on all three payloads, parked (2026-12-10)

- **Built as designed** (`MOE_PRELOAD=1`, `MOE_PRELOAD_TOPK` default 64; inert by default): the harvest
  hook copies each spilled layer's route ids (`s.ids`, real tokens only) into a BAR accumulator right
  after `pf_moe` (barrier first, before fam reuse), `prefill_cells` folds it into `profile[spilled][256]`
  per chunk, and `preload()` bulk-DMAes the top-K non-resident experts of L15/L19 at decode start
  (ring-kept L20/L24 skipped). Compile fixes en route: fold moved to `prefill_cells`
  (`run_prefill_ring` takes `&self`), profile vec hoisted above the struct literal, order tuple fixed.
- **Smoke A/B (SP+RK vs +PL; p-deep / mix-multi / mix-novel): negative everywhere.** p-deep misses
  167→325 (+95 %), DMA 38.6→69.9 ms; mix-multi 491→661 (+35 %), 108.9→157.4 ms; mix-novel 351→582
  (+66 %), 84.9→135.5 ms; avg_round_ms +0.2–1.0; text IDENTICAL on all three. L20/L24 stayed ~100 %
  (ring-keep untouched); L15/L19 hit rates *dropped* (p-deep 89→77 % / 91→83 %; novel 94→91 / 95→92).
- **Root cause (diag run; round-log `moe_miss_ids` ground truth)**: harvest is exact — profile total
  633,288 ≈ 79,162 tokens × 8 hits, nz = 197/194 of 256, strong head concentration (top expert 52k).
  But top-64 by count covers only **25 of 94 (27 %) / 25 of 73 (34 %)** of decode's first-touch
  uniques on L15/L19: the head captures routing *mass*, not unique *coverage* (XT10's "≥99 %" was
  mass coverage). The 128 freq-pinned preload slots shrink the on-demand bump window 164→36, so the
  remaining ~117 uniques thrash — PL_uniq = 69/48 = exactly RK_uniq − overlap, and repeat evictions
  double total misses. The diag's RK baseline hit a transient `ERROR_DEVICE_LOST` (contention from a
  parallel script — user-identified; PL ran fine on the same binary); one clean re-run reproduced the
  RK baseline exactly (167 misses / 38.5 ms / 11.50 avg_round_ms).
- **Review findings addressed**: XT31DBG one-shot debug leftover removed; `ids_acc_stride()` now calls
  `pf_max()` directly (single source of truth, bounds asserts included). Freq-seed saturation (top
  expert ≈ 65535 — effectively pinned vs ring-keep's seed 8) and the session-prior profile (counts
  never decay across requests) are kept as deliberate choices; a retry should seed freq low so
  mispredictions age out, and/or pick K ≤ free-window/2. Structural limit: harvest only runs on the
  ring path (`n_ring ≥ 1`), so small-pool configs silently get no profile and preload no-ops.
- **Retry guidance (refined, user review 2026-12-10)**: the harmful parts are mechanical knob
  problems — (1) seed freq like ring-keep (8, or a scaled count capped low) instead of
  `min(cnt, 65535)` so mispredictions age out in ~1–2K ensures instead of squatting for the session
  (this alone removes the thrash regression); (2) cap K ≤ free/2 per target (or free/4) so the bump
  allocator keeps the majority of the window for true decode uniques. The harder cause — prompt
  profile ≠ decode unique set — is only partially fixable: smaller K on the stable head (top-16/32
  likeliest shared between prompt and generation regimes); fuse the prompt profile with a
  decode-history prior (XT8's machinery already collects miss/hit frequencies from previous requests'
  generation phases — preload experts hot in both); or skip prediction entirely → XT35 item 2's
  round-to-round prefetch, which uses decode's own data with one round of lag (no profile mismatch
  possible). **Ceiling**: baseline DMA was 38.5 ms total on the deep run — even a perfect preload
  saves at most that plus sync overhead; the knob fixes make XT31 harmless and mildly positive on
  first-token latency, not a wall-clock lever. If ever revisited, go straight to XT35.2 rather than
  repairing the prompt-profile approach.
- **Verdict: PARKED.** The design premise (top-K by prefill count ≈ decode working set) fails on
  unique coverage for these payload classes, and the squatting cost is real. Code stays in tree gated
  behind `MOE_PRELOAD=1` (inert; main serving untouched at SP+RK). XT30's ring-keep remains the
  positive mechanism for L20/L24; L15/L19's cold uniques stay irreducible under the current window.

### XT34 — tighten `pf_head` reserve to exact scratch + shortlist (2026-12-10, **done — kept dynamic formula with tower margin; net −4 slots at serving**)

- **Finding** (from the memory-layout review): VRAM address continuity does not matter in this
  engine (all kernels take `u64` device addresses; VA gaps are free, and every buffer that needs
  contiguity already is one allocation), and allocation-granularity waste is noise (tally vs
  listed rows differed by 1.5 MiB at load). The one measurable slack is a budget-formula constant:
  `pf_head = 520 MiB` (2048-chunk branch, `decode/build.rs`) reserves for prefill scratch +
  shortlist, but measured actuals are scratch 419.4 MiB + shortlist 78.8 MiB = 498.2 MiB —
  **~22 MiB (≈13 expert slots) stranded** in MoeCache pool sizing (`avail = free − pf_head −
  DEVICE_KEEP`). Fold it in next time that code is touched: `pf_head = prefill_plan_bytes(ctx) +
  shortlist_bytes`, with the shortlist term measured/configured rather than estimated.
- **Secondary audit (same area)**: `dyn_reserve`'s fixed 175 MiB for decoder buffers vs actuals
  (decode scratch 2.7 + GDN states 62.8 + window scratch 16.7 + step 0.1 ≈ 82 MiB; slot heads are
  counted separately in `kv_bytes`) — ~85 MiB over-reserve in *weights planning only*. No slot
  loss today because the pool sizes from actual free space, and the spill granularity is one
  450 MiB layer, but re-audit whenever tower/shortlist allocations change so the slack never
  silently crosses a spill threshold.
- **Files**: `crates/engine/src/decode/build.rs` (`pf_head`), `crates/server/src/engine_worker.rs`
  (`dyn_reserve` fixed term). Expected gain: ~13 slots; zero risk if the shortlist term stays
  conservative (it is allocated after the pool, at load, under the same check).
- **Update (2026-12-10, post-verification)**: the ~13-slot gain did not survive contact — the
  actuals missed PLE/pstep (~16 MiB) and the vision-tower tail needs margin; the kept formula
  reserves 524.4 MiB at serving geometry → net −4 slots (672 vs 676). See the XT33+XT34 detail
  section.

### XT33+XT34 — window-B round-up + pf_head exact reserve (2026-12-10, built + verified)

- **XT33 (kept)**: `attach()` now rounds window B's start **up** to the next slot multiple
  (`next_multiple_of`), shrinking `bytes_b` by the slack so the top end stays ≤ planes_start; a
  `debug_assert` documents that window A's offset must be slot-aligned (the sole caller passes 0 and
  `slot_dst`'s A branch ignores off_a). On measured geometry the round-up is behaviorally neutral —
  B stays 29 slots/47.1 MiB — and p-deep text is IDENTICAL to the pre-fix baseline. The latent
  res-tail overlap (B slot 0 up to ~1 slot inside the residual capacity tail; draft-poisoning only,
  never output correctness) is eliminated by construction.
- **XT34 (attempted → corrected twice → kept as a dynamic formula)**: this section's original finding
  ("~22 MiB ≈ 13 slots stranded") was measured against incomplete actuals. First pass
  (`plan + 80 MiB`) under-reserved by ~14 MiB — PLE rows (pf_max×2048×4 B) and pstep also draw on the
  device budget → a post-pool allocation died at load ("need 4.557 GiB, only 4.089 GiB free"). A
  parallel session root-caused that and added the PLE/pstep term, then hit a second edge: the
  corrected formula left ~2 MiB total margin and vision-tower tail allocations went flaky ("need
  0.064 GiB, only 0.063 GiB free" — two consecutive probe runs failed on it). Final form:
  `plan.bytes() + pf_max×2048×4 + 1 MiB (pstep) + 88 MiB` (shortlist measured 78.8 + **8 MiB tower
  margin**). At serving geometry that reserves 524.4 MiB vs the old 520 constant → pool 569 vs 573 →
  **672 slots total vs 676 (net −4)**: pf_head had ≈0–2 slots of real slack, not 13. The formula's
  value is robustness and ctx/pf_max tracking (the ≤1024 branch would reserve ~337 MiB vs the old
  460 — untested geometry, formula-driven). A revert to the constants was considered and dropped:
  the dynamic form with margin is the more defensible resolution.
- **Verification (quiet box, merged binary)**: sanity 'OK.'; p-deep text **IDENTICAL** to the pre-fix
  RK2 baseline (len 590); misses 168 ≈ 167 baseline; per-layer L15/L19/L20/L24 = 89/91/100/100 %
  unchanged; ring 2; registration + ring-keep one-shots both captured (no SSE drop this run);
  DMA 44.8 ms / avg_round 11.95 vs baseline 38.5/11.50 — single-run, within the noise band, no
  regression claimed. Main restored healthy (:5806).
- **Harness lesson**: two sessions sharing the `amd-engine-test` entry produced interleaved engine
  loads (two different pool sizes' registration lines in one stream log: 678 and 675) and 503 storms
  while both fought for VRAM. Before re-running a probe, confirm the box is quiet (`ps` for engines +
  recent files in `~/xt-probes/`); mixed-pool registration lines in one stream log are the tell.

### XT35 — async/overlap grab-bag from the GPU-idle review (2026-12-10; **fully closed 2026-12-11 — every item measured or rejected**)

Context: `Gpu::run()`/`run_reusable()` submit and spin-wait their fences, so every path built on
them serializes host and GPU. The async machinery exists (`submit_async`, separate `dma_queue`,
timeline semaphores — used by the prefill ring) but decode doesn't use it. Items, in suggested
order (item 5 from the original list — sustained-clock/power-cap check — **skipped by decision**):

1. **Async decode split pipeline** (`decode/step.rs` `run_split`): today per spilled layer =
   run chunk (wait) → `ensure()` DMA (wait) → run next chunk (wait), GPU idle during every DMA
   and host lookup. Submit chunks and ensure-DMAs via `submit_async` (DMA on `dma_queue`,
   timeline semaphores), fence only at round end. Constraint: routing IDs for layer L+1 are
   produced by chunk L, so the host still fences per chunk before reading `ids_bar` — gap shrinks
   to lookup+submit time; DMA bytes overlap prior compute on the queue timeline.
2. **Round-to-round expert prefetch**: after each round, async-DMA last round's per-layer experts
   (sticky routing) into LRU-chosen slots under current compute (distinct from XT31's one-shot
   prefill-profile preload). Needs pending-slot fencing in `ensure()` (read/evict a slot whose
   prefetch hasn't landed). Sibling: sticky KV-block promote prefetch (last step's selected cold
   blocks copied host→planes during compute instead of inline in `attn_promote`). XT31's parked verdict designates this item the successor expert-warmth approach: decode's own data with one round of lag — no profile mismatch possible.
3. **Async tier copies** (`decode/tier.rs` `tier_copy`/`slots_clear` via `gpu.once()` waits):
   refill submitted on the DMA queue ahead of dependent compute (semaphore-ordered, no host
   wait); mirror-to-host lags a chunk behind (nothing reads it immediately).
4. **Cross-chunk ring prefetch** (idea #6): issue chunk N+1's first `n_ring` layer DMAs at the
   end of chunk N (async, Decoder-owned timeline semaphore consumed by the next
   `run_prefill_ring`), hiding the per-chunk record + first-layer-DMA gap (~23 ms × 63 chunks at
   128K, ~3% TTFT — measure the gap via span timings before investing).
5. **CPU placement**: pin engine threads off the desktop's busy cores; first-touch host arenas
   from the DMA-serving thread's CCD/NUMA node; hugepages for the large host allocations (3 GiB
   KV history, expert arenas). Verify with existing `HostTimes` (`write_s`/`sync_s`).
6. **GEMM form autotuning at load**: F15 product forms / `exp_ahead` / `PF_HC_FUSE` variants are
   env-selected today; shapes are fixed at runtime, so bench the form space once at load and
   pick per-shape winners (accuracy-neutral, same kernels). **(2026-12-11 measured — flat
   landscape; no autotuning needed, see XT48.)**
7. **`TOP_BLOCKS` quality/speed curve**: attended blocks per query is a compile-time constant
   (128×64 cells). Sweep 96/64 on long payloads with a quality gate (token agreement vs 128),
   not tok/s alone. **(2026-12-11 measured — keep 512; quality gate failed, see XT35-7.)**
8. **Vision encode ∥ text prefill**: image embedding currently serial before prefill; text
   chunks before the first image token don't depend on it.
9. **Ping-pong step buffers**: two step (BAR) buffers alternate rounds so host writes for round
   N+1 overlap GPU execution of round N. Bound: next round's token IDs are only known after
   sampling (an unavoidable host readback in plain steps), so pre-writable parts are positions,
   sampler params, and PLE rows for already-known tokens (draft/verify cols, prompt tokens).
   Deep version: device-side draft→verify token chaining (draft sampler output buffer feeding
   verify inputs without host round-trip). Measure `write_s`+submit share of round wall first
   (`HostClock`); expected small except shortlist-sync and cold-PLE-page rounds (synergy XT32).

Files: `crates/engine/src/decode/{step.rs,mixer.rs (run_split callers),tier.rs,window.rs}`,
`crates/engine/src/moe_cache.rs` (async ensure/prefetch), `crates/gpu/src/exec.rs` (already has
`submit_async`/`dma_queue`), `crates/server/src/engine_worker.rs` (CPU pinning, autotune at load).

**Measurement impact (2026-12-11).** The XT36 per-round timeline (round 99.7% GPU submit+wait;
host exposure 26–33 µs/round) and the XT40 follow-up trace (inter-chunk gap ≤1.9 ms) close or
gut most items: **item 9** (ping-pong step buffers) ceiling = write+ple ≈ 0.2% — dead; **item 5**
(CPU placement, "verify with write_s/sync_s") ceiling ≈ 0.05–0.16% — dead, and its "desktop's busy
cores" premise is stale (shell-only box, no compositor — Correction 2); **item 4** (cross-chunk ring
prefetch) estimate refuted by measurement: the per-chunk record+first-DMA gap is ≤1.9 ms, not
~23 ms → exposure ≤ ~0.2% TTFT at 128K, not ~3%; **item 1** (async decode split pipeline): steady-state
exposure is small because decode misses are negligible post-warmup (XT39 ledger: p-deep moe bytes ≈
ring re-stream + ~0.5%; warm decode = levels-matrix max 231.7 tok/s) — structural fencing cost
remains but the idle it removes is mostly gone; **item 2** (round-to-round expert prefetch): residual
target is the L15/L19 non-ring miss sets, but warm decode already sits at the matrix max → low
expected value, and it carries the pending-slot fencing complexity. **Item 6** (GEMM form autotuning at load) was measured 2026-12-11 and closed (flat form
landscape, see XT48) — **the grab-bag is now fully closed**; **item 7**
(TOP_BLOCKS quality/speed curve) was measured 2026-12-11 and closed (keep 512; quality gate failed,
see XT35-7); item 3 (async tier copies) is small per the trace (tier ≤0.7% of prefill wall);
item 8 (vision ∥ text prefill) is moot for text-only serving.

### XT36 — device-side draft→verify token chaining (deep version of XT35 item 9) (2026-12-10; 2026-12-11 **measured — skip**)

- **Current flow**: draft step runs and waits → host reads draft tokens back → host gathers PLE
  rows per draft token from the host mmap table → writes the step buffer → verify submits. The
  draft→verify gap (readback + gather + write + submit) is pure GPU idle every round; ping-pong
  step buffers (XT35 item 9) only overlap the predictable parts (positions, sampler params, PLE
  rows for already-known tokens) because the next token isn't known until sampling reads back.
- **Deep version**: take the host out of the draft→verify loop entirely. Draft writes tokens into
  a device buffer; a small gather kernel pulls PLE rows device-side from the weights-arena PLE
  embedding (gather_rows machinery already exists); verify kernels read that buffer directly.
  Host reads back only the accepted count/token per round. Also subsumes the shortlist ring sync
  (`sync_s`): ring rows gathered device-side ahead of draft, no host wait in the round loop.
- **Measure first**: `HostTimes.write_s` + `sync_s` + submit share vs round wall (~11.9 ms at
  spec-2). Expectation: ping-pong alone <1% with warm PLE pages; chaining removes the whole
  draft→verify idle gap per round regardless. Cold-PLE-page rounds (0.4–1.0 ms/token gather
  stalls) make write_s spiky — XT32 (row pinning) attacks that at the source and synergizes.
- **Files**: `crates/engine/src/decode/{step.rs,window.rs,mtp.rs,shortlist.rs}` (draft token
  readback sites, window step-buffer writes), `crates/engine/src/ple.rs` (device gather),
  `crates/kernel` draft/sampler output buffers.

**Measured 2026-12-11 — SKIP; the premise is refuted.** Per-round timeline taken from the live
serving responses' `per_round_us` block (no build, no round-log needed; artifacts
`~/xt-probes/xt46-{short,salad}.{json,out}`): short (81-tok prompt, 512 generated, ~134 rounds)
round = **10,121.7 µs** with GPU submit+wait = **99.7%** → host-idle exposure **26.1 µs/round
(0.3%)**; salad (5,298-tok prompt, 256 generated) round = 10,717.0 µs, 99.7% GPU, exposure
**32.5 µs/round (0.3%)**. The host parts are tiny and stable: ple 6.1–6.7 µs, sync 4.0–11.5,
readback ~7.5, write 1.3–1.4, trunk_submit 28–30, draft_wait ~951–1,056, **trunk_wait
9,112–9,593 µs/round (the verify window's GPU execution — the round is verify-bound)**. The
"draft→verify gap is pure GPU idle every round" premise does not hold: the whole host loop costs
≤0.3% of a round, so device-side chaining (kernel + engine surgery across step.rs/window.rs/
mtp.rs/shortlist.rs/ple.rs) has a **≤0.3% ceiling** — not worth building. Side confirmations:
`ple` shows no cold-page spikes (mlock restored → pages pre-faulted; the XT32-era 0.4–1.0 ms/token
gather-stall concern is gone); draft acceptance 61% (short) / 68.5% (salad); decode 193.8/197.9
tok/s ≈ baseline. The decode lever, if ever wanted, is inside `trunk_wait` (verify GPU execution),
not the host loop.

### XT28 fault — interim root-cause analysis (2026-12-11, static review + existing logs, no new probes)

- **Localized**: the fault is in the first verify window's chunk 0 (layers 0–15 segment incl.
  layer 15's route+shared, before any `ensure()` — failing-request stats show 0 calls), cols=3,
  shallow form. Every log shows the same signature: draft `tier_before n=2` succeeds → window
  `tier_before n=3` → GPUVM read fault at `0x8585499ff000`. Spec=0 shows the same corruption as
  NaN logits → `u32::MAX` token, so it is trunk state/compute, not a draft-only cascade.
- **Alias is the trigger**: Phase B (`MOE_UNIFY_ALIAS=0`, capped pool, separate scratch) passes
  all sizes; alias-on fails regardless of zfill, pool size (1024/1321 MiB) or prompt content.
  Weights placement is identical in both (`pf_head` only affects pool sizing).
- **The fault VA is a loaded garbage pointer, not an offset overflow**: bit-identical across
  different pool bases and payloads, so it cannot be `base + index*stride`. Some kernel loads a
  `u64` from deterministic data (weights or stale scratch) and dereferences it, or indexes with a
  garbage-derived value from such data.
- **Threshold**: smallest failing tested prompt = 519 tokens (25 works; 128–512 untested — the
  interval contains the first pooled-block completions at 128-cell boundaries, block 4 at 512).
  Checkpoint cadence is 1024 and checkpoints execute fine in the sanity request.
- **Audit cleared**: `Buffer::alias` view pattern (same as Arena suballocations), all `pf.buf`
  address arithmetic (`Addrs` rebase, checkpoint/draft `HSrc::Chunk` row offsets, ring slot 0
  disjoint from the alias region), shallow slot-arg zeroing, `cell_at` bounds, checkpoint copies.
- **Ranked hypotheses**: (1) a prefill kernel writes wrong *contents* (not addresses) into some
  state buffer under alias — KV pooled keys, GDN state/stores, or ple_win — read as
  indices/pointers by chunk 0; (2) router/topk over NaN activations emitting garbage indices
  downstream of (1); (3) draft-token garbage → verify embed gather (demoted: spec=0 corrupts too).
- **Settling experiment** (when the box is free): prefill-only differential — same 519-token
  prefill alias on/off, dump GDN states + KV ring/pooled + ple_win + GDN stores after the last
  chunk, diff byte-for-byte. Whichever buffer differs is the corrupted state. Secondary:
  threshold sweep 128/256/384/512; `cache_prompt=false` to exclude the checkpoint copy.

### XT37 — activate the residual window as extension C after handoff (2026-12-11; **measured — ADOPTED default-ON**, `MOE_EXT_C=0` opts out)

- **Idea**: the prefill scratch's residual region (64 MiB at PF2048 ≈ 39 slots) is the only
  decode-dead bytes XT29 v2 doesn't use: live only until `pf_last`'s hidden row is consumed
  (first draft via `HSrc::Chunk`, or the checkpoint copy that flips `h_src` to `Plain`). Add it
  as extension window C `[res_off, res_off+res_sz)` in `MoeCache::attach` (slot_dst gains a
  fourth case; `invalidate_extra` already iterates the whole extension range, so prefill-entry
  and `reset()` invalidation cover C for free): 677 → ~716 slots in both modes.
- **Safety routes**: (a) fill-order reliance — C gets the highest slot indices, reached only
  after pool+A+B fill (~677 misses), long after handoff; free but implicit/fragile (any future
  early-assignment path breaks it silently). (b) explicit handoff copy — at attach/preload,
  copy the `pf_last` row (32 KiB) res→decode scratch exactly as `checkpoint()` does, flip
  `h_src` to `Plain`, then enable C. Robust; preferred if ever implemented.
- **Value**: marginal — measured working sets already fit 677 slots; +39 slots buys little
  outside slot-starved mixed traffic. Fold in only if `attach()` is touched for other reasons.
- **Files**: `crates/engine/src/moe_cache.rs` (`attach`/`slot_dst`),
  `crates/engine/src/decode/prefill/run.rs` (`attach_scratch_pool`, handoff copy site).
- **Recon update (2026-12-11)**: the "working sets already fit" premise only holds for L20/L24 —
  existing SSE logs show `slots 682/682` (pool saturated) with steady-state L15 89–92 % / L19 91–92 %
  hit = eviction misses on two of four spill layers (~460 misses/run, 757 MiB DMA in ~124 ms; decode is
  synchronous-submit so miss waits are exposed — the A/B measures the recoverable wall directly).
- **Built (2026-12-11)**: route (a) behind `MOE_EXT_C=1` (default off, structurally inert: gate false
  → nc=0). C derived inside `attach` as the A/B gap `[off_a+bytes_a, off_b)`; third `slot_dst` branch;
  `invalidate_extra` covers C for free. Fill-order safety verified in code: allocation is index-sequential
  (`filled` counter, moe_cache.rs:540/:692); the ring-keep registration jump (`filled = n_reg*N_EXP`,
  ~512) stays below C start (≥683). Binary `~/xt-probes/bin-extc` (sha `63909b8b…`); lint baseline
  refrozen. Smoke passed (`MOE_EXT_C` eprintln live, +37 slots).
- **p-deep A/B (2026-12-11, same window, cold): no change on that payload.** c1 arm 718/718 slots vs
  base 681/681; misses identical (167, 94.8 %; per-layer counts exactly equal — L15 735/829, L19
  731/804), DMA within noise (47.5 vs 48.1 ms), prompt wall unchanged (28.17 vs 28.25 s), **text
  IDENTICAL** (590 chars — route (a) fill-order safety confirmed); decode round median 11.19 vs
  11.31 ms (−1.1 %, noise). Mechanism on this payload: p-deep is synthetic repetitive text whose
  expert working set fits the pool — zero eviction pressure, so capacity changed nothing. Mixed
  traffic cannot create residency carry-over either: `invalidate_extra` clears the extension at
  every prefill entry.
- **Full level matrix (2026-12-11, `bench_levels.py ten --variants control,extc`, 84 records,
  results `bench/results/levels-ten-20261211-112955.{md,jsonl}`): real miss reduction on real text.**
  Identity proxies hold (predicted_n equal in every cell; slot_promotions within 0.03 % — seeds are
  fixed per rep). Cold: long40k misses 434→315 (−27 %, DMA 705→512 MiB), long80k 399→365 (−8.5 %),
  long128k 342→324 (−5.3 %), long250k 305→286 (−6.2 %); short/warm repeats 51→**0** (83→0 MiB).
  Warm cells identical except long250k/warm 172→164 (−4.7 %); short/cold identical (205=205).
  Speed: prefill identical everywhere; decode deltas scatter ±2–4 % inside the noise band (DMA
  savings are tens of ms against second-scale walls) — **speed-neutral, strictly fewer misses/DMA,
  no corruption in 84 records**. Mechanism correction: real document text routes to a more diverse
  expert set — at depth the prefill ring-keep registration overflows the pool and window C absorbs
  the overflow. The recon-update bullet's eviction-pressure reading was right for real text after
  all; the p-deep-only "first-touch" reading was payload-specific. (The `extc` variant line in
  `bench_levels.py` is now redundant — control equals it post-adoption.)
- **ADOPTED default-ON (2026-12-11, user decision).** Gate inverted in `moe_cache.rs`:
  `ext_c_on()` = `!std::env::var("MOE_EXT_C").is_ok_and(|x| x == "0")` — absence of the env means
  ON; `MOE_EXT_C=0` opts out. Doc comments updated (`moe_cache.rs`, `run.rs`). Rebuilt: binary sha
  `72377c4a80d2fab9…`, saved `~/xt-probes/bin-extc-default`. Main reloaded on it; `/proc/<pid>/exe`
  verified. Canary (p-deep cold, main entry): `MOE_EXT_C: +39 slots (63.4 MiB)` eprintln live
  **without env**, stats `slots 720/720`, misses 167 with per-layer counts identical to the gated-off
  baseline, **TEXT IDENTICAL** (590 chars / finish=length / rounds=62). No yaml change needed. Route
  (b) (explicit handoff copy) remains the documented hardening path if corruption ever appears at a
  depth not covered here. Artifacts: `~/xt-probes/xt37-{c1,base}.{log,out}`, `xt37-adopt-deep.out`,
  `bin-extc` (gated build, `63909b8b…`), yaml backup `.bak-xt37ab` restored (0 keys remain).

### XT38 — upstream merge fdb3d1f + 92cf572 (2026-12-11, **done — merged `06fece2`, build + smoke green**)

Upstream sync after the 0817716 merge. Two commits: `fdb3d1f` (DFlash2 re-measured and NOT used;
CPU drafter reference + measurement tools — additive, no engine risk) and `92cf572` (the big one:
prefill stages cold K/V once per chunk — their claim +28–30 % on a cold 250K prompt; one-pass top-k
to 131K; checkpoints and the draft index kept for rewritten turns; session timings; agent-session
replayer; GPU fault guard).

**Review (pre-merge).** Overlap with our modified files: `prefill/run.rs`, `decode/build.rs`,
`spec/generate.rs`. Key geometry question: their new `stage` region is NOT a bump allocation —
`pair::Stage::in_family` places it in the family region's unused tail beyond the attention scratch,
and `fam` sits after `res` in bump order, i.e. **inside our window-B range `[res_end, planes_start)`**.
Safe by invalidation ordering: extension slots are invalidated at prefill entry (before any staging
write of the new turn), and the fam region is decode-dead after handoff. Stage materialises only when
`fam_bytes > attn_used` and `slots >= STAGE_MIN`; `PF_STAGE=0` disables. `sel` grows when
`staged(ctx)` (true at our tiered-KV serving config) — plan-size shifts are absorbed by the XT34
pf_head formula + the build-time feasibility gate.

**Conflicts (7).** `gpu/memory.rs` (our XT28 `alias()` + their `check`/`check_addr` — both kept),
`gpu/record.rs` (their bounds checks go into `copy()`, which delegates to our `copy_raw()`),
`server/engine_worker.rs` ×2 (our moe_cache stats block + their session-timing/promoted blocks),
`decode.rs` + `decode/build.rs` (struct fields/initializers — both sides), `prefill/run.rs` ×2
(our XT29 invalidation + their trace anchor; and the ring dispatch wrapped in their `rec_s`/`clock`
timing as a tuple — clock stays before submit on the non-ring path, the ring path folds its internal
submit/wait into rec_s), `spec/generate.rs` (our footprint dump + their `sess.pin`/`keep_index`).

**Semantic merge gap (build caught it).** Upstream changed `pf_attn` to 8 args (`ia: usize` =
attention-layer index, passed `il / 4`); our XT30-added `run_prefill_ring` has its own copy of the
layer loop calling the 7-arg version. Git merged their change into the original call site but could
not know about ours. Fixed (`pos0, il / 4`) and amended into the merge commit → **`06fece2`**.

**Verification (test entry, SP+RK env re-added).** Sanity `OK.`; p-deep (79,162 prompt tokens, cold):
text **IDENTICAL** to the RK2 baseline (len 590); stats line exactly matches the baseline — misses
167 / hits 3024 (94.8 %), DMA 271.4 MiB in 37.85 ms, L15:89 %(735/829) L19:91 %(731/804)
L20/L24:100 % — zero perturbation of the cache behaviour by their staging path. No fault-guard
assertions ("out of bounds" absent), no panics, no DEVICE_LOST. Registration: `+103 extension slots
(A 74 / B 29); 683 slots total, ring 2` — the pool grew 569→**580** (+11 slots of headroom; upstream
buffer-accounting change, mechanism not chased). Ring-keep registration identical (512 resident,
layers [20, 24], freq seed 8).

**Perf observation.** The new `timings` response field (their session-timing work) gives a full
breakdown: p-deep prefill **2,769 tok/s** (prompt_ms 28,583) vs the ~33–34 s baseline → total wall
29.3 s vs ~35 s (**+~15 %** at 79K cold; scales with depth — their +28–30 % claim is for cold 250K,
not re-verified here; `p-250k.json` probe ready). Round median 11.13 ms (baseline avg 11.50, flat).
The field also exposes `round_ms` percentiles, a `host_us` breakdown, `slot_promotions` (trunk
16,368 / mtp 1,791 on p-deep) and ckpt/flip/tier ms — direct material for the XT35 async items.

**Status + re-baseline (2026-12-11).** Main serving switched to the merged build and verified
(registration `683 slots total, ring 2`, warm `OK.`; its own load jitters ±2 slots). README Table B
refreshed at `06fece2` under the SP+RK serving defaults (single-run; results
`bench/results/7900xt-06fece2-*postmerge92cf572-*`): prefill +4–12 % everywhere — short 3,212.6,
long128k 2,604.3 @ctx262144 / 2,601.6 @ctx131072, long250k 2,230.6 tok/s; TTFT −4–11 % (long250k
125.5→112.1 s). Decode mixed: short +2.7 %, long250k −1.3 % (≈ noise), long128k@ctx262144 −6.5 % —
above the ±2–5 % single-run band; candidate causes are upstream's one-pass top-k / staging on the
deep decode path or the SP geometry — **retracted** by the same-session control below (see the isolation matrix). Registration at bench: 681 slots
@ctx262144, 739 @ctx131072 (the smaller KV reservation frees pool VRAM), ring 2 both.

**Pre-merge A/B + isolation matrix (attribution RETRACTED).** Same suite + env on a worktree build
of `a2fdbe3` (our stack without upstream; results `7900xt-a2fdbe3-*premerge-*`, registration
682/739): long128k@ctx262144 decode 215.0 vs the re-bench session's 200.1 — at first read this
pointed at upstream `92cf572`. The same-session isolation matrix (results `7900xt-6fcf805-*-iso-*`)
retracted it: a **default control on the merged binary reproduced pre-merge decode (216.5 vs
215.0)**, and neither knob moved anything beyond noise — `TOPK_ONE=0` 212.8, `PF_STAGE=0` 212.8
(vs control 216.5; −1.7 % ≈ band). The re-bench session's 200.1 was a low draw from an outlier
session (its prefill 2,604 was a high draw; trunk_wait 11.6 ms vs 10.7 — internally consistent).
Suspect 3 (fault-guard extension) is moot; no env gate needed. Pre-merge short decode 148.0 remains
a contaminated run (ple_us 653 vs 65). **Meta-finding: identical binaries vary up to ~8 % decode /
~5 % prefill across sessions on this box** — far beyond the README's ±2–5 % single-run disclaimer;
the refreshed Table B's long128k@262144 row (200.1 / 2,604.3) is a mixed outlier draw. Staging's
prefill effect is not reproducible either (re-bench +3.3 % vs iso ~0 % on long128k; PF_STAGE=0
long250k 2,133 vs re-bench-post 2,231 is confounded by session). If table precision matters, re-run
the suite in one session. Merge commit + record committed (`06fece2`, `6fcf805`), not pushed.

### XT39 — per-subsystem DMA ledger (kv / prefill / moe / other) (2026-12-11, **done — built, verified, first numbers**)

**Question.** The only DMA number we had (`dma 271.4 MiB in 37.85 ms` on the `moe_cache:` stats line)
counts MoE `ensure()` misses alone. KV tiering, prefill streaming, PLE and step/checkpoint traffic all
move bytes unaccounted for. Can DMA be split into per-category buckets?

**Built (always-on, pure accounting, no gate).** New `crates/gpu/src/dma.rs`: `DmaCat`
{Kv, Prefill, Moe, Other} + a global atomic ledger (`[bytes, calls] × 4`) + `dma_snapshot()`,
re-exported from `gpu`. `Recorder` gains a `cat` field (default `Other`). `copy()` records **PCIe DMA
only** — exactly one side `Heap::Host` (Device↔Bar intra-card copy-engine traffic excluded by design);
`copy_raw()` records unconditionally (raw handles carry no heap info; every current user is a genuine
host→device expert-weight copy). Tags: `tier.rs` KV transfers → Kv; both `ensure()` copy paths
(per-miss and bulk-jobs) + the ring-ahead `dr` recorders → Moe; prefill chunk recorders (`run.rs` ×3)
→ Prefill. `engine_worker` snapshots before/after each request and prints
`dma ledger: kv X MiB/C | prefill … | moe … | other …` next to the moe stats. Caveat: CPU-driven BAR
writes (`copy_from_slice` into mapped memory) are PCIe traffic the ledger cannot see (no Recorder call).

**First numbers** (test entry, SP+RK, ctx 262144):

| Request | kv | prefill | moe | other |
|---|---|---|---|---|
| sanity (~25 tok) | 0 | 0 | 354.2 MiB / 654 | 63.1 MiB / 56 |
| p-deep (79,162 tok) | 899.9 MiB / 858 | 0 | **66,831 MiB / 123,381** | 2,526 MiB / 1,452 |
| p-250k (~250K tok) | 2,857 MiB / 2,728 | 0 | **205,418 MiB / 379,233** | 8,010 MiB / 4,509 |

Validation: on the small request the ledger's moe bucket equals the `moe_cache:` stat dma **exactly**
(354.2 == 354.2) — tagging correct, no double counting. Cross-binary arithmetic closes too: the
pre-fix run's `other 419.0 MiB/713` = post-fix `moe 354.2/654 + other 63.1/56` (+1.6 MiB ≈ the
one-miss difference between the two runs).

**Findings.**
1. **MoE ring-ahead re-streaming dominates long-prompt DMA by ~250×.** The old stat sees only decode's
   `ensure()` misses (271 MiB on p-deep); the ledger shows **66.5 GiB more moving during prefill**: each
   2048-token chunk re-copies each of the 4 spill layers' full 256-expert set host→pool
   (`record_ring_copy` = 768 small copies per layer; the ring-copy path executes once per prompt chunk —
   call/byte arithmetic confirms). 39 chunks × 4 × 768 ≈ 120K calls (observed 123K); 39 × 4 × ~428 MiB
   ≈ 66.7 GiB (observed 66.5). Scales linearly with prompt (p-250k: 200 GiB / 379K calls ≈ 122 chunks
   × 3.1K). Implies ~2.4 GB/s sustained under the dma/comp semaphore overlap — prefill is plausibly
   PCIe-DMA-bound at long context.
2. **KV host-overflow tiering is real but small**: 900 MiB on a 79K prompt (hot = 65536 → ~14K cells
   evicted to host), 2.9 GiB at 250K.
3. **prefill = 0 everywhere**: every prefill-phase copy (`pf.buf ↔ sc/states`, PLE, GDN, residual) is
   Device↔Device/Bar intra-card → filtered by design; PF_STAGE staging does not cross PCIe in SP
   geometry.
4. **other** (2.5 GiB on p-deep, ~1.7 MiB/call average — slot-sized): step-buffer/logits/checkpoint
   traffic plus untagged prefill-internal copies; ~4 % of the moe bucket, does not change the story.

**Runtime flag + overhead.** `DMA_LEDGER=0` disables accounting and the print (default on; resolved once
per process via `OnceLock`; when off, `dma_note` is one cached load + branch and nothing prints). Verified
both directions on the test entry — off: 0 ledger lines after the request's `moe_cache:` line; on: present
(`moe 352.6 MiB/651`) — using an adjacency check that defeats swap's per-model stderr replay. Overhead when
on: ~2 relaxed atomics per recorded copy, CPU-side at record time — p-deep worst case ~250K atomics ≈ 1–2.5 ms
across a ~30 s request (<0.01 %); zero GPU-side cost (no barriers/submissions added). Empirically the probe's
timings sit inside this box's ±5 %/±8 % cross-session band (p-deep prefill 2,642 vs 2,769 baseline; p-250k
decode 203.1 vs 193.8 — *higher*), and the ledger's cost ceiling is ~500× short of explaining any delta.
Caveat: all 8 counters share one cache line — fine for single-threaded recording; XT9 concurrent recording
would need padding or per-thread ledgers.

**Status.** Code in tree, **uncommitted** (backups `*.bak-xt39`, `moe_cache.rs.bak-xt39b`, yaml
`*.bak-xt39flag`). Main serving switched to the flagged build and verified warm. Follow-up candidate (**XT40?**): the per-chunk ring
re-stream is unconditional full-set even though the pool (~1.1 GiB) cannot hold all 4 spill layers'
experts (~1.7 GiB) — intra-prefill residency / skip-already-copied could cut long-prompt DMA
substantially; needs care with the `k % n_ring` rotation and RK registration semantics.

### XT41 — BAR-window expert tier / ring-copy staging (2026-12-11, **candidate**)

> **Status 2026-12-11: dismissed by user ('bar is also moot')** — not built, no number claimed. The stranded-window premise this candidate rested on is refuted by Correction 2 (BAR0 = 32 GiB, amdgpu visible == total VRAM, one merged device-local heap — full aperture effectively in effect; there is no stranded window). Under a unified heap, BAR staging buffers compete byte-for-byte with pool slots and hit the same on-card residency wall as XT40's `n_ring=4`. See the reconciliation note at the end of the XT40 section. Fragment disposition (user, 2026-12-11): the one surviving piece is the bookkeeping note — XT39's ledger filters out BAR-sourced copies, which would matter only if something host-visible ever became a copy source; a one-line ledger tweak whenever needed, **not a project**.

- **Observation**: without Resizable BAR this machine exposes two VRAM heaps
  (`crates/gpu/src/lib.rs` Heap docs): the GPU-only Device heap (pool/KV/scratch) and a
  **1 GiB host-visible BAR window**. Device-heap allocations cannot be placed in the
  window, so the ~650 MiB of it currently unused (weights 333.4 + prefill step/PLE 16.0 +
  step/shortlist/ptrs ~0.3 of 1,024 MiB) is **stranded capacity** — unreachable by the
  MoE pool budget, not zero-sum with it.
- **Idea**: stage spill-layer experts in the BAR window and copy window→ring/pool
  intra-card instead of host→ring over PCIe every chunk. XT7's `dma_probe` measured
  **Bar→Device at 569 GB/s** on this box vs ~8.4 GB/s GTT→Device ceiling (engine
  ring stream sustains only ~2.4 GB/s overlapped, XT39). Per-layer full set ≈ 415 MiB,
  so ~1.5 of the 4 spill layers fit the free window; staging cost is one host→BAR copy
  per layer per request (~50 ms), after which the 200 GiB @250k re-stream for staged
  layers drops from ~24 s of bus time to ~0.4 s on-card. Complements XT40
  (skip-already-resident): XT40 removes copies, this makes the remaining ones cheap.
- **Costs/caveats**: per-copy call overhead (379K calls @250k) becomes the bottleneck
  once bandwidth is free; **XT39 ledger blind spot** — BAR→Device copies have no Host
  side, so the heap filter drops them from the moe bucket entirely. Implementing this
  needs a ledger tweak (count BAR-sourced copies in their own bucket or as moe) or the
  bench will misreport "DMA eliminated" instead of "DMA moved on-card". Registration/
  RK semantics: ring slots still land in the Device pool; only the copy source changes.
- **Prerequisites/checks first**: (a) BIOS Resizable BAR toggle — if available and
  enabled, heaps merge and this whole item likely evaporates (pool gains the window);
  check before building anything. (b) `dma_probe`-style BAR→Device bandwidth re-check
  at ring copy sizes (~0.54 MiB) under load.
- **Rejected from the same pass**: cold-KV history slice in BAR (promotion already
  makes repeated access device-resident; first-touch saving ~0.3 s on a 112 s TTFT);
  PLE gather table (CPU random reads via BAR are slower than RAM); checkpoints
  (infrequent).
- **Files**: `crates/gpu/src/dma.rs` (ledger heap filter), `crates/gpu/src/record.rs`
  (`copy()`), `crates/engine/src/moe_cache.rs` (`record_ring_copy`, `ensure` source
  tiers), `crates/engine/src/decode/prefill/run.rs` (ring dispatch). Bench:
  `bench/bench_levels.py` already captures XT39 ledger columns (moe MiB will need the
  BAR sub-bucket to show the win honestly).

### Level-matrix baseline — `bench/bench_levels.py` first run (2026-12-11, **done**)

Parallel session's new benchmark (script + `long40k.txt` workload untracked; no XT number claimed —
XT40 stays reserved for the ring re-stream candidate from XT39). Ran the default **`ten` profile**:
control variant (= serving config, SP+RK, flagged XT39 build), ctx 262144, 2 interleaved sessions with
respawn, cold+warm over the full depth ladder — 42 records. Main serving was unloaded for the run
(the script refuses to spawn with >1 GiB VRAM in use) and reloaded + verified warm after.

Results: `bench/results/levels-ten-20261211-084217.{md,jsonl}` (untracked). Medians [range], cold:

| Workload | prompt tok | prefill tok/s | decode tok/s | TTFT s | misses | ledger moe GiB | ledger kv MiB |
|---|---|---|---|---|---|---|---|
| short | 1,923 | 3,077 [2,983..3,244] | 199.5 [193.9..205.9] | 0.65 | 205 | 2.0 | 23 |
| long40k (shallow) | 42,282 | 2,706 [2,686..2,725] | 221.8 [213.8..229.9] | 15.7 | 426 | 34.8 | 479 |
| long80k | 65,291 | 2,704 [2,691..2,716] | 212.3 [206.3..218.4] | 24.2 | 399 | 52.6 | 748 |
| long128k | 127,998 | 2,493 [2,483..2,502] | 220.3 [215.1..225.6] | 51.4 | 342 | 102.9 | 1,461 |
| long250k | 249,978 | 2,139 [2,135..2,142] | 201.5 [200.2..202.8] | 116.9 | 304 | 200.4 | 2,852 |

**Observations.**
1. **Method validates**: cross-session drift ≤0.3 % on long250k cold prefill (2,135..2,142) — the
   respawn + interleaving + warmup-discard design tames the ±5–8 % cross-session band that caused
   the XT38 false regression. Future A/Bs should prefer this harness over single cold runs.
2. **XT39 ledger cross-validates across processes**: p-250k moe 205,166 MiB here vs 205,418 in the
   probe; kv 2,852 vs 2,857 — the ledger is stable and its numbers are workload-invariant at 250K.
3. **Ring re-streaming is KV-regime-independent**: long40k (shallow/inline-KV regime) still moves
   34.8 GiB of MoE DMA cold (21 chunks × 4 layers × ~428 MiB ≈ 36 GiB ✓). The XT40 candidate
   (skip already-resident experts) applies at every depth, not just deep context.
4. **Shallow regime decodes fastest**: long40k warm decode 231.7 tok/s = matrix high; cold decode
   221.8 also beats long80k/128k/250k — the plain-kernel path has no slot/top-k overhead below 63,488.
5. long250k cold (2,139 / 201.5 / 116.9 s) vs Table B's 2,231 / 193.8 / 112.1 s: different session +
   harness; inside the documented band, not a regression signal.
6. `prefill` ledger bucket = 0 throughout ✓ (intra-card by design, as recorded in XT39). Warm-protocol
   medians mix resume rows (cache_prompt=true re-run) with full-cache-hit rows (~90–100 tok/s
   "prefill" = resume overhead dominated) — decode is the meaningful warm column, as designed.

**Status.** Script, workload and results are **untracked/uncommitted** (parallel-session artifact +
this baseline record). No code changes from this run; main serving back on the flagged build, warm.

**Post-adoption matrix (2026-12-11, `levels-ten-20261211-112955.{md,jsonl}`)** — first `ten` run on
the XT42-default-ON build, doubling as the XT37 control-vs-extc A/B (84 records). The **control arm is
the new reference control**: cold prefill +4.4…+6.3 % over the 084217 baseline across the ladder
(short 3,254; long40k 2,876; long80k 2,874; long128k 2,629; long250k 2,233 tok/s), decode flat —
the XT42 A/B signature confirmed in-matrix. XT37 was adopted default-ON right after (see XT37), so
future control runs equal the old extc arm's config; the 112955 extc numbers are the first baseline
of the new serving config (XT42-on + XT37-on).

- **Correction (2026-12-11, later)**: the "~500 MiB desktop visible" figure quoted in
  `memory.rs` comments (2026-12-06) does **not** describe the current box — verified
  via /dev/dri fd holders: no compositor/desktop process exists (shell-only, all
  sessions non-graphical); only amd-engine-server and the CPU embedding server hold
  the GPU. So the ~650 MiB unused BAR window above is genuinely free today (modulo
  the embedding server's small host-visible allocations). It would shrink if a
  graphical session were ever started; size any BAR tier from the BAR heap budget at
  load, not from a fixed 650 MiB assumption. Consequently the ReBAR/iGPU-migration
  options discussed alongside this entry are moot while the box stays headless —
  ReBAR's remaining value would be letting the Device pool allocate anywhere in
  VRAM (~+400 slots at current target if `MOE_TARGET_MIB` were raised; pool is
  target-capped regardless).

### Ops note — n-gram mlock regression and systemd handoff (2026-12-11, **resolved**)

**Finding.** During XT32 recon the probe logs showed the n-gram table lock state flip between
rounds: merge-round (~01:00) "locked in RAM after 1.3 s", today's test-entry probe (~08:40)
"not locked (Cannot allocate memory, os error 12)". The live backend's `/proc/<pid>/limits`
showed **Max locked memory = 8 MiB** — the 11.5 GB table was page-cache-resident and evictable
(the 0.4–1.0 ms/token eviction tax of TODO L7 was a live condition).

**Cause.** The box rebooted ~07:27; `llama-server.service` (enabled, unit has
`LimitMEMLOCK=infinity` since Sep 20) auto-started but exited **cleanly** at 07:44 —
`Restart=on-failure` does not re-fire on status 0. A manual llama-swap was then started at
08:06 from an SSH session (.161), inheriting the shell default 8 MiB memlock (hard limit 8 MiB;
no limits.conf memlock entry; unprivileged raise impossible).

**Fix (user-run, 09:05).** Graceful unload of main → kill manual swap + embed child →
`sudo systemctl start llama-server.service`. Verified: service active (main PID 14409), warm
reload OK, **"n-gram table locked in RAM after 3.9 s"**, backend limit **unlimited**.

**Consequences.** (1) If serving ever needs a manual swap restart, remember the memlock
handoff — a shell-started swap silently loses mlock. (2) **XT32 urgency drops**: its premise was
eviction under host-RAM pressure; with infinity memlock the table is kernel-locked and the tax
cannot occur. XT32 step 1 (row-frequency profiler, patcher written, NOT applied) remains useful
only for the host-RAM-freeing bonus / pressure-resilience scenarios — decide keep vs park.
(3) Why the service exited cleanly at 07:44 is unexplained (no journal access without sudo);
if it recurs, investigate before assuming reboot artifacts.

- **Correction 2 (2026-12-11, later still) — the "1 GiB window / stranded capacity"
  premise does not hold on this box today.** Verified: PCI BAR0 resource is
  0x800000000 (32 GiB); amdgpu `mem_info_vis_vram_total` == `mem_info_vram_total`
  (21,458,059,264 B — visible VRAM is the *full* VRAM); `vulkaninfo` shows a single
  19.98 GiB DEVICE_LOCAL heap (no split visible/invisible heaps), and the engine's
  memory report shows identical free (72 MiB) for Device and BAR because they are
  the same heap. So the Heap::Bar doc ("1 GiB BAR, no Resizable BAR") and the
  Dec 6 budget interpretation are **stale** — effectively ReBAR/full-aperture is
  already in effect. Consequences: (a) there is no stranded 650 MiB — BAR-tier
  experts would compete byte-for-byte with the pool, making XT41 strictly worse
  than just enlarging the pool (BAR→Device copy speed is real, XT7 569 GB/s, but
  it buys nothing over pool residency); (b) XT41 is therefore **moot as written**
  on this machine — its only surviving fragment is the ledger blind-spot note
  (BAR-sourced copies filtered from XT39 counts), relevant if anything host-visible
  ever becomes a copy source; (c) code comments in `gpu/src/lib.rs` (Heap::Bar)
  and `memory.rs` (budget correction rationale) should be updated when next touched.
  The budget correction itself is harmless (inert when heap indices coincide).

### XT40 — skip already-resident experts in the ring re-stream (2026-12-11, **rejected — structurally blocked**)

**Idea** (from the XT39 finding): ring-ahead re-streams each spill layer's full 256-expert set per
chunk (~250× the decode ensure metric; 66 GiB @79K, 200 GiB @250K). If the experts are already
resident in the ring buffers, skip the copy.

**Code-verified blocker.** `run_prefill_ring` runs once per prefill plan (chunk) — caller
`run.rs:413`, comment "rec_s then covers the whole chunk" — and each call re-records all 4
spill-layer copies (`record_ring_copy` × 4 into `dma_chunks`). With `n_ring = 2` (hard cap in
`prefill_ring_info`: "borrowing `self.pool` as a 1- or 2-slot prefill ring"), the 4 layers
ping-pong through 2 buffers: within one pass buf0 cycles L15→L20 and buf1 cycles L19→L24,
fenced by semaphores (`dma_chunks[k+1]` waits on `comp_sem(k+1−n_ring+2)` = the compute chunk
that read that buffer). At pass end buf0 holds L20 and buf1 holds L24 — but the next chunk needs
L15 in buf0 first. **All 4 full-set copies are mandatory per chunk; nothing is skippable.** The
re-stream is a consequence of the ring geometry, not accidental redundancy. The ledger arithmetic
confirms: 39 chunks × 4 × 768 ≈ 120K calls (observed 123K); ~428 MiB/layer/chunk (observed
65 GiB total).

**Why `n_ring=4` would fix it.** Ring buffers hold static weights; with one buffer per spill layer
every copy after chunk 0 becomes skippable (~97% cut of prefill MoE DMA). But 4 × 428 MiB =
1.71 GiB of usable pool vs ~1.1 GiB today (680 slots incl. ~168 decode-cache slots). Even the C
geometry (KV_HOT=32768 + MOE_TARGET_MIB=1400) reaches only ~906–931 slots ≈ 1.5 GiB — short of
1,024 ring slots plus a decode working set; shrinking the decode cache gives back the RK miss win
(−48%). `n_ring=3` (768 slots) fits only under C geometry and saves at most 2 of 4 layers
(~50%) — marginal, complex, sacrifice-laden.

**Considered-and-rejected variant.** Selective per-chunk copying (only routed experts) would need
a routing pre-pass plus decode-style indirect weight addressing in `pf_moe` (today it reads the
fixed ring_w layout); with top-8 × 2048-token chunks the unique-expert coverage is high enough
that savings cap at ≤20% — not worth the redesign versus XT41's clean bandwidth win.

**Verdict.** XT40 parked as designed; **no code written**. **Update 2026-12-11**: XT41 (BAR-window
staging) was also dismissed by the user — its stranded-window premise is refuted by Correction 2
(BAR0 = 32 GiB, one merged device-local heap); under a unified heap staging buffers compete
byte-for-byte with pool slots and hit the same on-card residency wall as `n_ring=4` (~400 slots for
1.5 layers — see the reconciliation note below). **The ring re-stream optimization thread is
closed**; the remaining honest levers (overlap efficiency, `n_ring=3` under C-geometry sacrifices,
or accepting the cost) are recorded in that note.

- **Reconciliation note (2026-12-11, parallel session)**: XT40's verdict above
  ("the realistic lever remains XT41, prerequisite: check the BIOS Resizable BAR
  toggle") was written without the measurements in Correction 2 above. That check
  is already answered: BAR0 is 32 GiB, amdgpu visible == total VRAM, one merged
  19.98 GiB device-local heap — ReBAR/full-aperture is effectively in effect today,
  so there is no stranded window for XT41 to exploit. Under the unified heap, BAR
  staging buffers compete byte-for-byte with pool slots, so BAR staging hits the
  **same 1.71 GiB on-card residency wall** as `n_ring=4` (staging 1.5 layers costs
  ~400 pool slots, on the steep part of the XT6 miss curve). XT41-as-written is
  therefore moot on this machine (see Correction 2); what survives is only its
  ledger blind-spot fragment. Remaining honest levers for the re-stream: overlap
  efficiency (2.4 GB/s sustained vs 8.4 GB/s ceiling — prefill profiler), `n_ring=3`
  under C-geometry sacrifices (~50%, marginal per XT40), or accepting the cost.
  Digest bullet for XT40 should be read with this note.

### XT40 follow-up — overlap efficiency: measured, **accept the cost** (2026-12-11)

The last open lever on the re-stream ("overlap efficiency: 2.4 GB/s sustained vs 8.4 ceiling") was
measured with existing tools — no engine build needed. Artifacts: `~/xt-probes/xt40-trace.log`
(334 pf_trace lines), `xt40-deep.out`, `xt40-p250k.out`, `xt40-run.log`.

**Method.** `PF_TRACE=1` added to the test entry env only (yaml backup `.bak-xt40trace`, restored
after; main entry verified untouched); main serving unloaded for the probe window, reloaded and
verified afterwards. SSE capture of the test model's stderr; cold runs of p-deep (79,162 tok) and
p-250k (249,978 tok). Captured: 163 chunk / 166 ckpt / 5 flip lines.

**Trace findings.**
- In the ring path `submit`/`wait` are structurally 0: `run_prefill_ring` records, submits and
  performs the final `wait_semaphore` internally, so the caller's HostClock delta sees nothing —
  `rec` carries the whole chunk monolith (≈ wall). A future decomposition would need a gated
  dma_sem observation (~15 lines); not built because the question closed without it.
- No host-side bubbles: inter-chunk `gap` mean 0.1 ms (deep) / 1.0 ms (250k), max 1.9 ms.
- wall/chunk grows with depth while DMA/chunk is constant: deep mean 739.6 ms (sum 28.85 s) →
  250k mean 961.6 ms (sum 117.31 s; within-run min 629 → max 1,400). Attention compute is the
  growing critical-path term.
- Implied bytes/wall: deep 39 × 1,712 MiB / 28.85 s = **2,315 MiB/s** — exactly the XT39
  "sustained ~2.4 GB/s", confirming that figure was a bytes/wall artifact, not a measured rate.
- KV tiering negligible: `tier` sums 197 ms (deep) / 513 ms (250k) ≤ 0.7% of wall; mirror cells
  155K/496K (~0.3–1 GiB) vs MoE 65/200 GiB; forms: shallow ×30 then ring (both runs).

**Rate cross-reference (XT7 `dma_probe`, committed results).** Host→Device at ring-copy
granularity: 512 KiB copies 8.05–8.20 GB/s, 1 MiB 8.21–8.23 — vs bulk 32 MiB 8.41–8.50
(ceiling). Coalescing sim: 6 MiB in 8×768 KiB = 8.28 vs single-copy 8.46–8.50 → **≤3%
coalescing win**. The `once()` per-call overhead table (0.25 MiB → 4.8 GB/s) does not apply:
ring copies are batched through Recorder / submit_async command buffers.

**Pipeline timeline estimate (deep chunk, wall ~0.74 s).** dma[0]/dma[1] ungated → both land by
~0.11 s at ~7.7 GB/s; comp[0] (layers 0–14) needs no ring data; gated copies (dma[2] after
comp[1], dma[3] after comp[2]) ride inside compute; residual host-observable stall ≤ ~0.05 s/chunk
(≤7%). Cross-checks: deep wall/chunk 0.74 s ⇒ 2,768 tok/s ≈ levels long40k/long80k
(2,704–2,706); 250k 0.96 s ⇒ 2,139 tok/s = baseline ✓.

**Verdict: accept the cost.** Copies already run at ~ceiling rate at their granularity, the
semaphore pipeline hides them by design, and host-side gaps are negligible. The theoretical
perfect-overlap bound (≤0.22 s/chunk ≤ ~30% deep / ~23% 250k) is not reachable because DMA is
not serialized — current exposure is single-digit percent. **The ring re-stream thread is fully
closed: geometry (XT40), staging (XT41) and overlap are all measured or proven dead ends. No
further prefill DMA work is justified.**
### XT35-7 — `TOP_BLOCKS` quality/speed sweep (2026-12-11, **measured — keep 512**)

**Design.** `TOP_BLOCKS` (`crates/engine/src/attn.rs:29`, = 512 blocks = 2048 cells/query) is the
indexer's per-query selection width; it feeds the live paths (`ScoreArgs.k` in `attn/record.rs`,
`SparseArgs.k` in `attn/sparse.rs`, `SLOTS_MIN = 4·TB`, scratch sizing). The only compile-time
coupling is `pair.rs:208`'s const-assert `N_CHUNKS·32 ≥ USTRIDE−2` with hardcoded
`USTRIDE = 1028 = 2·512+4` — the pair/union path is **dormant under `PF_ATTN_WMMA=1`** (our serving
config; `Pair::new` returns `None`) but the assert is const-evaluated regardless. Sweep = paired
patch of both constants (`USTRIDE = 2·TB+4` keeps the dormant path consistent): TB ∈ {512, 384, 256}
→ N_CHUNKS 33/25/17. Three binaries built from one tree; source restored via `git checkout` after
(`.bak-xt47` backups left untracked). GPU clocks pinned `high` for the whole campaign (PROTOCOL rule
2; the box was already high). Probing via the test entry with the variant binary copied over
`target/release/amd-engine-server` (rm-first: the running main keeps its own inode); main unloaded
for the windows, reloaded and verified after.

**Speed** (`bench-endpoint`, long128k = 127,998 tok, seeds 1–3, temp-1.0 protocol, warmup on;
within-variant spread <0.5 %; `bench/results/xt47-tb{512,384,256}.jsonl`):

| TB | prefill tok/s (med) | TTFT med | decode tok/s (med) | trunk_wait |
|----|--------------------|----------|--------------------|------------|
| 512 | 2,500 | 51.2 s | 214.3 | 10.66 ms |
| 384 | 2,715 (+8.6 %) | 47.2 s (−7.9 %) | 215.1 (noise) | 10.36 ms |
| 256 | 2,997 (+20.1 %) | 42.7 s (−16.6 %) | 211.1 (noise) | 10.45 ms |

Prefill scales with attended cells as expected; **decode is flat** (trunk_wait unchanged — the
per-round decode selection is not the bottleneck). Draft acceptance similar across variants.

**Quality gate — failed.** Temp-1.0 `text_hash` diverges for every seed across all variants
(expected chaotic amplification; all runs finish 512 tok, `finish=length`). The informative test is
greedy (temp 0) first-divergence on the same retrieval-heavy payload (a llama.cpp kv-cells developer
guide written from the 128K context; all 512 tokens go to reasoning):

| pair | common prefix | similarity | divergence point |
|------|--------------|------------|------------------|
| 512 vs 384 | 57 chars | 0.191 | immediate, phrasing-level |
| 512 vs 256 | 540 chars | 0.576 | **factual** — cites `llama_memory_status_combine` vs `llama_memory_bufs::emplace` from the same header |
| 384 vs 256 | 57 chars | 0.121 | immediate |

Reduced selection widths drop/misrank context blocks on a retrieval task — the indexer is
load-bearing for grounding, not just speed. The item's deeper points (96/64) were not run: both
measured reductions already degrade grounding.

**Verdict: keep `TOP_BLOCKS = 512`.** Lower values are a TTFT-vs-grounding trade (−17 % TTFT at 256
for measurable factual drift), not free prefill speed. Revisit only if deep-context TTFT becomes the
top priority **and** a retrieval-quality eval exists to gate it; any future sweep must patch
`TOP_BLOCKS` and `USTRIDE` together (pair.rs const-assert).

Artifacts: `~/xt-probes/bin-tb{512,384,256}` (baseline sha `61f5bea3…` restored into
`target/release/`), `~/xt-probes/xt47-*-t0.json`, `bench/results/xt47-*.jsonl`. Yaml untouched.

### XT42 — finer semaphore granularity for ring copies (2026-12-11; **measured — positive; adopted default-ON 2026-12-11**)

- **Observation**: the tightest cover window in the prefill ring pipeline is the
  adjacent spill pair L19/L20. L20's copy (`dma[2]`, 428 MiB ≈ 54 ms at ceiling rate)
  is gated on `comp_sem=2` = the whole comp[1] segment (L15–L18) finishing, then has
  only comp[2] (L19 alone, ~15 ms at 2048 tok) to hide in before comp[3] needs L20
  resident. But buf0's last actual read is L15's `pf_moe` — signalling after the L15
  segment alone (before L16–18) would start the L20 copy ~45 ms earlier, ~4x its
  cover window, capturing most of the ≤7%/chunk residual stall estimated in the
  XT40 follow-up without touching spill selection or budgets.
- **Shape**: split the comp[1] signal (or add an extra timeline value signalled after
  the L15 `pf_moe` dispatch group inside the segment) and gate `dma[2]` on it.
  Generalises: signal per spill-layer segment-end rather than per compute-chunk end
  where a buffer's last read precedes the segment end.
- **Caveat/measurement**: current stall figures are *estimates* (host wall + XT7 rates
  + segment arithmetic from `pf_trace`, whose ring-path submit/wait are structurally
  0 — see XT40 follow-up). No per-segment GPU-wait measurement exists yet; the gated
  `dma_sem` observation (~15 lines, noted in XT40 follow-up) or timed-run kernel
  stamps on the ring segments would provide it. Measure before/after: chunk wall at
  p-deep/p-250k via PF_TRACE + levels bench cold prefill.
- **Files**: `crates/engine/src/decode/prefill/run.rs` (`run_prefill_ring` semaphore
  wiring), `crates/engine/src/decode/trace.rs` (observation).

**Result (2026-12-11, built + A/B measured — positive).** Implementation: with `MOE_SEM_FINE=1`
each spill layer's ring moe (+ harvest) closes its own compute chunk (S+1 → 2S+1 chunks); `dma[k]`
waits on the previous holder's moe-chunk signal (`comp_sem = 2·prev+2`) instead of the whole coarse
chunk (`prev+2`); moe chunks wait their own copy (`dma_sem = j+1`); rest chunks carry no ring wait.
The two-queue design (dedicated `dma_queue`, `exec.rs:332`) makes the cross-queue gates
deadlock-free; an `assert!` guards the 2S+1 chunk count; the coarse path is unchanged when off.

Same-window A/B (base phase first, PF_TRACE=1 in both arms, cold p-deep + p-250k, test-entry env
swapped between phases via yaml with watcher settle, yaml restored, main reloaded + verified):

| run | chunks | base mean | fine mean | Δ | base sum | fine sum |
|-----|--------|-----------|-----------|---|----------|----------|
| p-deep (79,162 tok) | 39 | 739.5 ms | 698.7 ms | **−5.52 %** | 28.84 s | 27.25 s |
| p-250k (249,978 tok) | 122 | 962.9 ms | 923.6 ms | **−4.09 %** | 117.48 s | 112.67 s |

The base arm reproduces the XT40 follow-up numbers within 0.1 % (deep mean 739.5 vs 739.6; 250k
962.9 vs 961.6) — a genuine control at negligible cross-session drift. Min/max improved too (deep
max 858→824 ms; 250k max 1,398→1,369). **Text IDENTICAL** on both payloads (591/1,872 chars;
128/512 completion tokens; finish=length). The gain matches the item's premise: most of the ≤7 %
residual stall was gate lateness, not DMA rate.

**Verdict: positive — adopted 2026-12-11 as the serving default** (user decision): the gate is
inverted in `run.rs` — fine gating is ON unless `MOE_SEM_FINE=0`. Rebuilt (binary `4187a253…`,
saved `~/xt-probes/bin-finedefault`), main reloaded, cold p-deep on the main entry: **TEXT
IDENTICAL** to the A/B base arm (590 chars / 128 tok / finish=length), health OK. No yaml change
needed — no env set means default-on. n=1 A/B pair; the margin (−4…−5.5 % vs ≤0.3 % drift) plus
the XT40 cross-check made reversal unlikely. Artifacts: `~/xt-probes/xt42-{base,fine}.{log,out}`,
`bin-semfine` (sha `84b61966…`), `bin-finedefault`, `run.rs.bak-xt42`.

### XT43 — evaluate spreading the spill set (2026-12-11, **not pursued — XT42 precondition not met**)

- **Idea**: spill layers [15,19,20,24] contain one adjacent pair (19/20) whose short
  inter-spill compute segment (~1 layer) is the thinnest copy-cover window in the
  ring pipeline. Spreading spills evenly (~10 layers apart) would give every gated
  copy a full segment (~150 ms) vs its ~54 ms copy time, driving exposed stall to ~0.
- **Why likely negative**: spill membership is not free — promoting L20 costs
  +428 MiB resident weights (pool −264 slots on the steep XT6 curve) and demoting a
  currently-resident layer (e.g. L27) gives it an unmeasured decode working set.
  XT6 already measured promoting a spill layer net-negative on decode; the prefill
  gain is capped at the ≤7% residual stall (XT40 follow-up), most of which XT42
  captures without touching the spill set. Evaluate only if XT42's finer gating
  proves insufficient *and* a candidate demotion layer's working set is measured
  small (round-log per-layer stats).
- **Files**: weights placement / `dyn_reserve` (`crates/server/src/engine_worker.rs`,
  `crates/engine/src/decode/build.rs`), spill selection in weights load.

**Disposition (2026-12-11): not pursued.** The item's own gate — "evaluate only if XT42's finer
gating proves insufficient *and* a candidate demotion layer's working set is measured small" — fails
on the first condition: XT42 captured −4…−5.5 % of prefill wall without touching the spill set. The
second condition was already argued negative (XT6: promoting a spill layer is net-negative on decode;
pool −264 slots on the steep curve). Spill set {15,19,20,24} stays as is, consistent with the
XT15/XT23 KEEP-static decisions. Closed without probes.

### XT48 — GEMM form landscape sweep (XT35 item 6) (2026-12-11, **measured — flat; no autotuning**)

**Method — zero builds.** The whole F15 form space is reachable via env on the current binary
(`PF_GEMM_WM` ∈ {1,2,4,8}, `PF_GEMM_XROWS` ∈ {0,1}, `PF_GEMM_AHEAD` ∈ {0,2,4,8,16}, plus
`PF_EXP_WAHEAD`; the `gemm.rs` Form doc says "Every form gives the same bits"). One config per
process load (env is fixed at spawn), cold p-deep (79,162 tok) each, metric = response
`timings.prompt_ms` / `prompt_per_second`; test-entry env swapped per config via yaml with watcher
settle; yaml restored and main reloaded + verified after. GEMM shapes are depth-invariant (chunks
are PF_MAX_TOK = 2048 regardless of prompt length), so p-deep represents the 250K landscape too.

| config | prompt_ms | prompt_tps | Δ vs default | text |
|--------|-----------|------------|--------------|------|
| default (wm0/xrows0/ahead0, EXP_AHEAD=1) | 29,654 | 2,669.5 | — | control (591 chars) |
| wm2 | 29,756 | 2,660.4 | −0.34 % | IDENTICAL |
| wm4 | 29,754 | 2,660.6 | −0.34 % | IDENTICAL |
| wm8 | 29,837 | 2,653.2 | −0.62 % | IDENTICAL |
| ahead4 | 29,766 | 2,659.5 | −0.38 % | IDENTICAL |
| ahead8 | 29,807 | 2,655.8 | −0.52 % | IDENTICAL |
| xrows1 | 29,749 | 2,661.0 | −0.32 % | IDENTICAL |
| expw1 (`PF_EXP_WAHEAD=1`) | 29,751 | 2,660.8 | −0.33 % | IDENTICAL |

**Findings.** Every single-axis variant is slightly *slower* than the default (−0.3…−0.6 %,
consistent sign across all seven), and text is IDENTICAL everywhere (the "same bits" doc holds —
this sweep needed no quality gate). Decode flat as expected (forms are prefill-only). The default
form is already the local optimum for serving shapes; `PF_EXP_AHEAD=1`'s +8 % (build.rs comment)
remains the only form knob that ever moved the needle, and it is already the default.

**Verdict: item 6 closed — a load-time autotuner has a ceiling of ≈ 0 (it would just re-pick the
default).** Caveats: single-axis variants only (combinations are unlikely to invert a consistently
negative landscape); p-deep only (shapes are depth-invariant). **The XT35 grab-bag is now fully
closed** — every item measured, rejected, or gutted by measurement. Artifacts: `~/xt-probes/
xt48-*.out`; yaml backup `.bak-xt48sweep` restored (0 sweep keys remain in the yaml).

### XT49 — repo compliance pass + XT42 default-ON adoption (2026-12-11, **done**)

User decisions: XT42 fine gating becomes the serving **default** (`MOE_SEM_FINE=0` opts out); push
the backlog; run the compliance housekeeping. All three done in one window.

* **XT42 adoption**: gate inverted in `run.rs` (fine unless `MOE_SEM_FINE=0`), rebuilt, main reloaded
  on binary `4187a253…` (`~/xt-probes/bin-finedefault`; `/proc/<pid>/exe` identity confirmed). Cold
  p-deep on the **main** entry: **TEXT IDENTICAL** to the A/B base arm (590 chars / 128 tok /
  finish=length), health OK. No yaml change needed — absence of the env var means default-on.
* **fmt**: rustfmt pass over the committed files carrying diffs (run.rs, step.rs, moe_cache.rs,
  weights.rs, decode/build.rs, prefill/build.rs, prefill/moe.rs, engine_worker.rs, dma.rs, exec.rs,
  expert_skew.rs, dma_probe.rs). `crates/gpu/src/lib.rs:35` deliberately untouched — parallel-session
  WIP; `cargo fmt --all --check` fails on that line only until they land.
* **clippy**: `--workspace --all-targets -D warnings` now **clean**. 9 fixes across 5 files:
  `ptr_arg` (dma_probe `median_ms(&mut [f64])`), `needless_borrow` (run.rs preload fixit — the first
  patch dropped the `?`; clippy caught it, restored), `type_complexity` (the item recorded above at
  `step.rs:226` — new module-level `SplitOut` alias), 4x `unnecessary_cast` (moe_cache:
  `N_EXPERT` is already `u64`, expert id already `u16`), 2x `match_result_ok` (expert_skew env
  lookups match on `Ok` directly).
* **lint-lines**: baseline rewritten — 15 entries freezing the pre-existing over-length files at
  current sizes (run.rs 654 post-fmt, moe_cache 1109, window 643, step 578, ...). Check passes.
* **tests** (`cargo test --workspace --release --no-fail-fast`): **111 passed, 3 failed** — all three
  pre-existing environment items, none touching XT code paths or current WIP:
  - `reference/tests/parity.rs` `reference_matches_llama_cpp_cpu` — the documented **mode A** open
    item (topk-miss 167/177/836 on chat/code/long; B/C argmax match). Unchanged from the XT25 record.
  - `quant/tests/vs_ggml.rs` — panic `type IQ4_NL not covered`: the bit-exact reference comparison
    covers BF16/F16/F32/IQ4_XS/Q4_K/Q5_K/Q6_K/Q8_0 (all bit-exact), but the live UD-IQ4_XS model
    carries IQ4_NL tensors (PLE / n-gram tables) the upstream test never covered. Coverage gap, not
    a dequant regression.
  - `gguf/tests/real_model.rs` `tensors_match_dump` — expected `per_layer_token_embd.weight` is
    IQ4_NL per `research/gguf-header-*.txt`, live model reports BF16: dump-vs-model-revision drift.
    The test skips by design when the model is absent; on this box it runs and fails.
  Fixing any of these means editing upstream tests or research fixtures — left alone, reported.
* **Commits**: `session:` (XT42 default-ON + compliance code pass) and `docs:` (this record); pushed
  to the fork together with the earlier backlog.

### XT50 — support 1M context (`--ctx 1048576`) (2026-12-11, **candidate — plan only**)

Model metadata declares `context_length = 1048576` (GGUF, verified by header scan;
no rope-scaling keys in first 1 MiB). Engine audit (2026-12-11) found exactly one
hard gate and one real memory consequence; everything else is already sized by
formula and tested to 1M (`crates/engine/tests/memory.rs` covers `kv_hot` at
524288/1048576). Host RAM is 62 GiB — no pressure (GTT heap cap 31.28 GiB).

**Phase 0 — the gate (trivial).** `crates/server/src/main.rs:77-78`: the `--ctx`
parser whitelists {16384, 32768, 65536, 131072, 262144} and dies otherwise. Add
524288 and 1048576; update help text (`args.rs:20`) and the `engine_worker.rs:20`
doc comment. Nothing else asserts ctx magnitude (`cols.rs` needs ctx % 256 == 0;
positions are u32).

**Phase 1 — memory accounting audit (empirical, one load).** Two ctx-proportional
terms were found:
- *Prefill plan*: `attn_s` score buffer `round = max(rb·ctx, const)` grows
  33.8 → 67.1 MiB at 1M, but attention family (~199 MiB) stays under the MoE family
  (229.3 MiB), so `plan.bytes()` stays 419.4 MiB — pf_head unchanged. Verify from
  the load memory report.
- *Pooled indexer keys (the real cost)*: `bytes_hot` carries `(ctx/4)·128·2` pooled
  bytes per cache × 11 caches = 185 MiB @262k → **738 MiB @1M (+553 MiB dyn_reserve)**.
  A bigger reserve shrinks the weights device budget (`weights::load(plan_with_budget)`)
  — expect either a smaller pool (~−340 slots) or a 5th spill layer (cf. XT4's
  PF4096 probe). Load once on the test entry at `--ctx 1048576` and read the
  registration/memory lines before deciding: accept, rebudget via
  `MOE_TARGET_MIB`, or defer (bigger change) moving pooled keys to host.
- Host side fits: KV history 2·ctx·544·11 ≈ 11.4 GiB ≤ GTT 31.28 GiB; RAM 62 GiB
  alongside the 11.5 GiB locked n-gram table. Serving hot ring stays explicit
  65,536 (`engine_worker.rs:153-159`), so shallow-limit/tier behaviour is unchanged.

**Phase 2 — workloads.** Generate `long512k.txt` / `long1m.txt` by repeating
`long250k.txt` with separators, trimmed to exact token counts via server
`prompt_n` feedback (~3.65 MB text for 1M at the 449,725 B / 127,998 tok ratio).
Add needle probes: unique fact + query at ~100k / 500k / 900k offsets.

**Phase 3 — smoke ladder** (test entry, `bench/bench_levels.py` with `--ctx`):
40k@1M-ctx (reserve/spill sanity vs 262k baseline) → 250k@1M (same prompt,
isolates ctx-reserve effect) → 512k → 1M cold once (est. TTFT ~12–14 min;
prefill ~1,200–1,450 tok/s extrapolated, decode ~150–175 tok/s from the O(depth)
indexer-score term — the only unbounded per-token cost; everything else
(ring/slots/scratch/top-k width) is depth-fixed).

**Phase 4 — quality gate.** Needle retrieval at 100k/500k/900k depths + a
coherence sample generated at ~1M, compared against the same content at 250k.
Metadata claiming 1M is not proof of trained quality there; failure here stops
the project regardless of timings.

**Phase 5 — session ops at depth.** Warm-repeat resume, continuation, and
park/unpark at 1M (`PARK_BUDGET_GIB=10` vs park copies 12.7 KB/pos → a full-depth
park wants ~12.7 GB; expect eviction-to-checkpoint behaviour — verify it degrades
gracefully, raise budget if host RAM allows).

**Phase 6 — serving.** New swap entry at ctx 1048576 (safer than raising main in
place), bench Table B rows, README context claims. Rollback = config only.

**Files**: `crates/server/src/main.rs`, `args.rs`, `engine_worker.rs` (dyn_reserve
audit), `bench/workloads/long512k.txt`, `long1m.txt`, `bench/bench_levels.py`
(--ctx already threaded), `~/llama-swap/llama-swap.yaml`.

- **Addendum — arbitrary ctx values (512k and anything in between), design only:**
  replace the Phase 0 whitelist with a range rule, so every size on the curve is
  first-class instead of adding discrete rungs:
  - *Constraints found by audit*: `attn/record/cols.rs:49` asserts
    `cache.ctx % 256 == 0` (the binding alignment); block size 4 and the 1024-cell
    ring step divide 256-multiples; `kv_hot` asserts only on the *ring* (multiple of
    1024, ≥ HOT_MIN) — serving fixes the ring at 65,536 for ctx > 65,536
    (`engine_worker.rs:153-159`), which is alignment-safe at any ctx; `kv_slots`
    (4096 above 65,536) and all reserve/plan formulas are already continuous in ctx.
    Below/at 131,072 serving is tiered >65,536 and untiered ≤65,536 — both already
    work at arbitrary sizes once the gate lifts.
  - *Parser rule (`main.rs`)*: accept any integer N; effective ctx =
    N rounded **down** to a multiple of 256, with a loud log line when rounding
    changes the value (`--ctx 500000` → 499,712, reported n_ctx is the effective
    one). Reject below 16,384 (after rounding) and above a sanity cap.
  - *Cap*: the model config already parses the declared length
    (`model/config.rs:126 context_train`, currently unused by server/engine).
    Parser sanity cap 1,048,576 (this model's declared length, documented constant);
    authoritative check at load in `engine_worker` against `w.cfg.context_train`
    with a clear error — so a future model with a different declared length needs
    no whitelist edit.
  - *Load-time transparency*: when ctx > 262,144, log the pooled-key reserve delta
    (+553 MiB at 1M, linear in ctx) alongside the existing registration line, so a
    pool/spill change at an exotic ctx is attributable without a code read.
  - *Tests*: parser tests (arbitrary values, rounding, bounds) in `args.rs`;
    `memory.rs` formula cases at odd sizes (e.g. 400,128 / 777,216) — `kv_hot` and
    host-bytes formulas are already ctx-generic and tested at 524288/1048576.
  - *Validation*: one mid-curve point (e.g. 400,000 → 399,872) in the Phase 3
    ladder proves arbitrary values take the same paths; 512k and 1M are then points
    on a continuum, not separate code paths. No other engine change is needed for
    graceful in-between sizes.

### XT51 — shrink hot KV ring, grow MoE pool (2026-12-11; **measured — REJECTED**, serving unchanged)

- **Idea**: serving fixes the hot ring at 65,536 cells for ctx > 65,536
  (`engine_worker.rs:153-159`). The ring sits on the flat part of its value curve
  (selected cold blocks are covered by the fixed 4,096-block slot cache; the score
  scan reads pooled keys separately), while pool slots sit on the steep part of the
  XT6 miss curve. Trade ring cells for pool slots: `KV_HOT=32768` frees
  ~392 MiB (32,768 cells × 544 B × 2 planes × 11 caches), reallocated to the pool
  via `MOE_TARGET_MIB` (the XT29 C/E plumbing at `engine_worker.rs:178-186` already
  raises the target by the freed bytes, keeping reserve and spill set constant):
  ~680 → ~920 slots (the XT40 "C geometry" bound).
- **Expected gains**: decode misses/DMA down along the XT6 steep curve at all
  depths ≥64k; no change to spill set or load reserves.
- **Expected costs**: shallow limit falls 63,488 → 30,720 — prompts in the 31–63k
  band move from plain kernels to ring+slots+top-k forms (DC5 measured ~2% decode
  cost for ring forms at depth; long40k shallow decode 221.8 tok/s is the visible
  loss); more host-overflow in prefill → staging/promote first-touch traffic up
  (~392 MiB extra promote DMA per cold request, ledger kv bucket). 16,384 ring
  (another ~392 MiB / +240 slots) is the diminishing-returns limit — plain window
  below 16k, first-touch promotion dominant.
- **Test** (no code change): variant `KV_HOT=32768 MOE_TARGET_MIB=1400` in
  `bench/bench_levels.py` (`--variants` needs a new entry, or env-only A/B on the
  test entry), cold+warm at 40k/80k/128k/250k; compare decode tok/s, misses,
  ledger kv/moe buckets vs control. Decision rule: adopt if deep decode gains
  exceed the 31–63k band loss at serving-like prompt mix.
- **Independence from XT50**: applicable at today's 262k serving config unchanged.
  (Synergy if both land: at 1M the pooled-key reserve grows +553 MiB; a 32,768
  ring offsets 392 MiB of it.)
- **Files**: `crates/server/src/engine_worker.rs` (hot rule + `moe_target`),
  `crates/engine/src/attn.rs` (`kv_hot`), swap yaml env (serving defaults).
- **Measured (2026-12-11, `bench_levels.py ten --variants control,kvhalf`, 84 records, results
  `bench/results/levels-ten-20261211-121650.{md,jsonl}`): REJECTED — the prefill cost at depth
  outweighs a decode side that is flat-to-modest.** Geometry worked as designed: pool 578→808,
  total 720→950 slots (+32 %), spill set / KV slots 4096 / ring 2 unchanged, C window on in both
  arms. Misses fell at every depth ≥40k (cold 314→273, 365→295, 322→286, 283→272; warm-repeat
  misses → **0** at all depths, cell medians 85/59/41→0; long250k warm cell 164→136) but
  **decode stayed flat where it matters**: long250k cold 202.0→201.3 tok/s (per-record dig:
  med_ms, trunk_wait and acceptance identical — the −4 % misses were already mostly hidden);
  long40k/long128k cold +4–5 % at n=2 (weak evidence — see artifact note). The decisive cost is
  **prefill**: long80k −9.8 %, long128k −11.8 %, long250k −12.5 % (2,230→1,952 tok/s; TTFT
  112→128 s, +14 %) with **non-overlapping n=2 ranges** — 30–40× the harness drift band.
  Mechanism: the hot ring holds recent-KV residency for chunked prefill attention at depth;
  halving it moves those reads off the VRAM ring. The predicted promote-DMA cost did NOT
  materialize (ledger kv identical, 2,852=2,852 MiB) — the wall cost is the ring-read path, not
  staging traffic. Decision rule fails: flat deep decode gains cannot outweigh any loss, and the
  rule did not anticipate this prefill cost at all.
- **Artifact note (do not misread)**: short/cold decode appeared −6.9 % (median 209.4→194.9) but
  the per-record dig shows session-0 kvhalf slightly FASTER (+1.2 %) and session-1 kvhalf −11 %
  with clean within-phase trunk_wait (+11 %) — an environmental effect on one phase, not a
  geometry cost. Small-n cold decode deltas are suspect; trust warm cells (n=6) and prefill
  (drift ≤0.3 % by design).
- **Disposition**: serving unchanged (`KV_HOT` unset → 65536; the variant only ever ran in
  harness-spawned servers, main was unloaded for the window and reloaded after). The `kvhalf`
  variant line stays in bench_levels.py for reference/retest. If revisited: ring size couples
  prefill and decode residency — any retry must measure TTFT, not just decode, and a plausible
  shape is keeping the 64K ring while growing the pool from elsewhere (the zero-sum 20 GiB card
  has no free capacity; XT4 already established this).

### XT52 — async checkpoint drain via device staging (2026-12-11, **measured — A positive / adoption pending; B parked**)

- **Problem**: checkpoints are synchronous. `Decoder::checkpoint`
  (`crates/engine/src/decode/ckpt.rs:159`) copies the 66 MiB slot (GDN states +
  PLE window + residual + raw-key rings) via one `gpu.once()` — batched within the
  checkpoint, but the host spins on the fence until the device→host drain completes
  (~8 ms at PCIe rates), after a `flush()`. Taken every 1,024 tokens in prefill
  (`CKPT_EVERY`), that is ~2% of TTFT at 250k (~2 s of 112 s; p-deep `ckpt_ms`
  588 ms in the timings field) — small per checkpoint, real in aggregate, and pure
  host/GPU idle: nothing computes during the drain.
- **Why not batch/parallelise naively**: checkpoints cannot be batched across
  positions (live state mutates; each snapshot is taken at its moment), and
  splitting parts across streams cannot beat the PCIe link the 66 MiB crosses.
  The transfer is link-bound, not submission-bound.
- **Design — async drain through device staging**:
  1. Snapshot parts → a 66 MiB device staging buffer (intra-card copy, ~0.2 ms at
     VRAM→VRAM rates) — the only synchronous step, after the existing `flush()`.
  2. Drain staging → host slot buffer asynchronously on the dma_queue; prefill
     resumes immediately.
  3. Reuse rule: a fence/semaphore check before overwriting staging at the *next*
     checkpoint (interval ~370 ms of prefill ≫ ~8 ms drain, so a single staging
     buffer suffices; double-buffer only if lag is ever observed). Slot becomes
     visible to `checkpoint_at`/restore only after its drain signal — restore paths
     fence on the slot's signal.
  - VRAM cost: 66 MiB staging ≈ 40 pool slots if carved from the pool budget, or
    borrow prefill-scratch family space during prefill-phase checkpoints (dead
    then); generation-phase checkpoints need it resident — simplest correct
    version allocates it at load under the budget check.
- **Cheaper knob (same trade, no new machinery)**: raise `CKPT_EVERY` 1024 → 4096:
  4× fewer sync stalls (~1.5 s saved @250k) at the cost of up to +3,072 re-prefill
  tokens on a future restore landing mid-gap. Fine for rarely-resumed serving;
  wrong default for edit-heavy agent sessions — hence the staging design above.
- **Expected gain**: most of the ~2% TTFT sync stall at long prompts (levels bench
  cold prefill A/B; `ckpt_ms` per request in `timings` is the direct observable).
  Zero effect on decode rounds (generation checkpoints are rare) and on text
  (pure scheduling change; verify with the usual identical-text gate).
- **Files**: `crates/engine/src/decode/ckpt.rs` (checkpoint/restore staging +
  signal bookkeeping on `Slot`), `crates/gpu/src/exec.rs` (`submit_async`,
  timeline semaphores — reuse the XT42 pattern), `crates/engine/src/spec/generate.rs`
  (`CKPT_EVERY` knob if taken).
- **Verdict (2026-12-11, both routes built and measured)**: **Route A (`CKPT_EVERY` env knob) —
  positive, adoption candidate. Route B (`CKPT_ASYNC=1` staging drain) — parked: host time
  improves, wall time does not.** Evidence: 3-arm level matrix (126 records,
  `levels-ten-20261211-131840`, control vs ckpt4096 vs ckptasync) + p-deep canaries (both arms
  TEXT IDENTICAL incl. a resume request, vs old-binary controls). Identity proxies: 0 mismatches
  across every (workload, protocol, session) group. Two corrections to the design text above:
  checkpoints actually fire at prefill chunk boundaries (effective interval ≈ 2,048 tokens, not
  1,024; p-deep took 40 drains), and p-deep `ckpt_ms` measured 766 ms, not 588.
  - **Cold cells are identical across all three arms** (prefill ±0.2 %, TTFT ±0.1 %): cold
    requests run with `ckpt_every=0` (`engine_worker.rs` — no resumable checkpoints), so neither
    knob fires there. Both knobs only bite on session-path (`cache_prompt=true`) requests.
  - **A**: ckpt_ms sums 5,028→3,011 ms (−40 %; count halved 358→204). Session-path warm-top
    cells: ckpt_ms −47…−60 % **and TTFT −0.3…−0.6 s on all four deep workloads** (250k
    64.5→63.9 s, 128k 35.4→34.9, 80k 23.5→23.1, 40k 15.3→15.0) — magnitudes match the
    ckpt_ms deltas. Misses identical to control everywhere; no resume regression observed
    (cached_tokens unchanged, prefill rate +1 %). Mechanism: fewer 63 MiB D2H copies serialized
    on the compute queue — the host spin itself is pipeline-hidden at depth.
  - **B**: ckpt_ms sums −42 % at unchanged checkpoint count — but TTFT flat on every session-path
    cell (250k 64.5→64.6 s). Moving the D2H to dma_queue adds a D2D snapshot on the compute
    queue, so GPU-side serialization barely changes and the wall win A gets does not materialize.
    Costs: the 63.1 MiB staging is allocated before pool sizing → the pool permanently loses 38
    slots (720→682); misses +5…+34 % at depth (long40k cold 314→421; time-hidden in prefill
    via ring overlap, but short/warm repeats go 0→51 misses, +1 ms TTFT); decode flat. The canary
    −3.7 % prompt_ms was a slow-control artifact (both arms beat it equally).
  - **Root cause found en route (artifact for future async work)**: the first B build died with
    `device lost … WRITE_INVALID` on the very first drain. `Commands::drop` frees its command
    buffer back to the pool (`crates/gpu/src/record.rs:256`), and the drain’s `cmds` was dropped
    right after `submit_async` — while the GPU still read it. Fix: hold the submitted cb in
    `Decoder::ckpt_cmds`; the next checkpoint’s fence (`wait_semaphore` on the previous signal)
    proves it landed, and the `ckpt_cmds = Some(cmds)` assignment then drops it safely. XT42 was
    immune only by accident of holding chunks in a Vec until its waits complete.
  - **Disposition at measurement time**: both knobs default-off; main ran `132e8d3d` with gates
    off = identical behavior, health OK. B stays behind `CKPT_ASYNC=1` for reference.
  - **A adopted as a serving flag (2026-12-11)**: `CKPT_EVERY=4096` added to the main
    `amd-engine` yaml env (line ~977; backup `llama-swap.yaml.bak-xt52`; the code default stays
    1024 — flag-only, reversible without a rebuild). Verified live: watcher reload, pid environ
    shows the flag, p-deep canary through :8080 with cache_prompt=true gives ckpt_n 40→22 and
    ckpt_ms 766→353 (−54 %), prompt_ms 27.3 s ≈ the matrix A arm. The win is ~0.3–0.6 s TTFT
    on every session-path request; the documented risk stands: coarser resume granularity (up to
    +3,072 re-prefill tokens on a mid-gap divergence — not stressed by the matrix; canary resume
    clean). The quick-window findings above (2048 = no-op; combo ≈ A on wall with B’s cache
    cost) confirm A alone is the right serving shape. Note: `bench_levels.py` inherits the main
    yaml env for its spawned servers (`load_swap_serving`), so every future arm — control
    included — runs with `CKPT_EVERY=4096`; the pre-adoption matrices (131840, 140706) used
    the 1024 default and are not directly comparable as controls.

### Code review — XT branch @ `bd91fcb` (2026-12-11)

Full review of the XT code surface vs upstream: 29 files / ~5.5k added lines (moe_cache.rs +1150,
prefill/run.rs +372, step.rs +296, window.rs +273, weights.rs +234, kernels +364, exec.rs +186,
engine_worker.rs +160, decode/build.rs +145, …). Method: diff-guided hazard sweep (added
eprintln/println, added unwrap/expect, every `submit_async` user, every env-knob parse, both
teardown paths) plus targeted reads of the highest-risk regions.

**Fixed 2026-12-11 (binary `60ff35a1`, saved `~/xt-probes/bin-reviewfixes`)**:
- **F1** (`decode/ckpt.rs`): `ckpt_drain_val` was incremented before `submit_async` with no
  rollback on failure — a failed submit left the counter ahead of the signaled state and the next
  checkpoint’s fence would wait forever for a signal that never arrives. The Err branch now
  decrements.
- **F2** (`decode.rs` `Decoder::destroy`): teardown freed slot buffers and staging and dropped
  `ckpt_cmds` without proving in-flight drains landed — the XT52 `Commands::drop` hazard class on
  the shutdown/abort path. `destroy` now fences (`wait_semaphore(sem, ckpt_drain_val)`) first.
- **F4** (`spec/session.rs`, `moe_cache.rs`): `PARK_BUDGET_GIB` and `MOE_SLOTS_MAX` used
  `.parse().expect(...)` — malformed env values panicked at startup (llama-swap
  `Restart=on-failure` would crash-loop on a typo). Both now degrade gracefully like the other
  ~60 knobs; the deliberate `(1..=64)` range assert on PARK_BUDGET_GIB stays.

**Documented, no action**:
- **F3** (`decode/ckpt/park.rs` `trim_free_slots`): frees over-capacity parked host buffers with no
  drain fence — safe only via the timing invariant that parking/eviction happens at request
  boundaries while drains land in ~8 ms. Read paths (`restore*`) do fence; discard paths rely on
  the invariant.
- **F5** (`moe_cache.rs` `reset_after_prefill`): `debug_assert!(n_reg * N_EXP <= n_slots_max)` is
  debug-only; a release violation would panic on owner indexing instead of falling back to the wipe
  (unreachable at current geometry: n_reg ≤ ring 2 → 512 ≤ 720).
- **F6**: `ckpt_sem` has no Drop and is never destroyed (unlike run.rs’s explicit
  `destroy_semaphore`) — leaks until process exit, harmless.
- **F7**: parked-experiment code inventory (`MOE_UNIFY_ARENA/ALIAS` + its two gated eprintlns,
  `MOE_PRELOAD`, `MOE_ZFILL`, `MOE_SLOTS_MAX`) — all default-off; kept as parked artifacts.

**Clean**: no debug leftovers (every added print is gated or an intentional one-shot ops marker);
all three `submit_async` users hold command buffers until fence-proven landing (run.rs’s final
`comp_sem` wait transitively proves the DMA chunks via timeline monotonicity; its error path does
`wait_idle()` before destroying semaphores); knob hygiene (default-ON opt-outs use explicit
`=="0"`); `slot_dst`/`attach` bounded + idempotent with the ≥32-slot guard; staging alloc honest
(allocated before pool sizing) and graceful on failure; teardown order correct
(`sess.destroy` → `dec.destroy`).

**Verification**: rustfmt + clippy `--workspace --all-targets -D warnings` clean; lint-lines
re-frozen (decode.rs 453, moe_cache.rs 1153); `cargo test --workspace --no-fail-fast`: **111
passed / 3 failed — the same pre-existing reference-parity failures as XT49**
(`tensors_match_dump`, `every_tensor_type_bit_exact`, `reference_matches_llama_cpp_cpu`). Serving
canary on `60ff35a1`: p-deep TEXT IDENTICAL (79 chars, same head), ckpt_n 21 / ckpt_ms 376 ≈ the
adoption numbers; a second unload exercised the new F2 fence — clean teardown, VRAM freed, reload
+ health OK.

### Upstream merge — 2026-12-11 (`28f0712`: TTFT work + server API sync)

Merged `origin/master` @ `28f0712` (merge base `92cf572`, the XT38 point): 46 files,
+4,064/−404 — FoxesRCool1’s server API work (Anthropic `/v1/messages` + count_tokens, JSON mode,
reasoning budget/effort, `--alias`, sampling defaults, `thinking_budget_tokens`, `/slots`) and
`14d700a`'s TTFT work (checkpoints where a prompt’s system part ends via `header_marks`, small
appends through a chunk from 24 cells, opt-in `--preload`, needle retrieval suite + tools).

- **One conflict**: `engine_worker.rs` — upstream restructured it into `options.rs` / `request.rs` /
  `marks.rs` submodules. Resolved keep-both: Options/write_rounds → upstream’s modules
  (`options.rs` is a superset, adds `preload` + `system_role`; `write_rounds` moved to `rounds.rs`);
  their preload `waited` block kept alongside our ctx/ring/gdn stats eprintln; **the XT52
  `CKPT_EVERY` override re-homed into upstream’s `session_for`** (`request.rs`) so the serving
  flag keeps working; our `moe_cache: hits …` and `dma ledger:…` stats blocks kept after their
  `think_budget` run closure.
- Auto-merges verified by survival assertions (review fixes F1/F2/F4, XT37/XT39 markers, XT52
  fields all present). README auto-merged cleanly into the XT-first structure (their TTFT/needle
  numbers below the divider). No geometry change: `moe_cache.rs` untouched upstream → pool/slots
  unchanged, Table B stands.
- Verified: rustfmt + clippy `-D warnings` clean; lint-lines re-frozen (step.rs 585, generate.rs
  487, decode.rs 443, engine_worker.rs 474); `cargo test --workspace --no-fail-fast`: **144 passed
  / 3 failed** — the same pre-existing reference-parity trio; the +33 vs the XT52 count are
  upstream’s new tests (needle, session_edge, budget, http), all green.
- Serving smoke on merged binary `0376f0ce`: p-deep TEXT IDENTICAL (79 chars), ckpt_n 20 /
  ckpt_ms 305 (≈ pre-merge 21/376; header-mark checkpoints are live — `turn_start` is set
  unconditionally in main.rs), short request + health OK. A full level-matrix re-baseline is
  deferred (no geometry change; numbers within noise).
- **Measured prefill/decode (tok/s medians, `levels-ten-20261211-131840`)**:
  - Cold (n=6 short, n=2 depth) — identical across arms within noise (B’s extra misses hide
    under ring overlap):

    | workload | control p/d | A p/d | B p/d |
    |---|---|---|---|
    | short | 3,278 / 208.9 | 3,277 / 197.9 | 3,281 / 208.3 |
    | long40k | 2,902 / 224.3 | 2,896 / 228.6 | 2,908 / 225.1 |
    | long80k | 2,892 / 218.6 | 2,893 / 207.4 | 2,886 / 208.4 |
    | long128k | 2,651 / 220.8 | 2,656 / 225.4 | 2,651 / 217.6 |
    | long250k | 2,254 / 204.5 | 2,254 / 203.3 | 2,254 / 202.5 |

  - Warm medians (n=6; long250k n=4) — flat; medians are dominated by cache-hit repeats:

    | workload | control p/d | A p/d | B p/d |
    |---|---|---|---|
    | short | 106.5 / 209.1 | 106.4 / 209.6 | 106.5 / 202.9 |
    | long40k | 104.9 / 223.2 | 104.9 / 228.3 | 104.1 / 227.0 |
    | long80k | 104.1 / 216.0 | 104.1 / 213.4 | 103.8 / 212.8 |
    | long128k | 101.3 / 225.0 | 100.6 / 224.1 | 101.8 / 224.0 |
    | long250k | 1,002 / 204.9 | 1,009 / 209.9 | 1,002 / 210.2 |

  - Warm session-path top record (the cell the knobs bite) — prefill / ckpt_ms / TTFT:

    | workload | control | A (ckpt4096) | B (ckptasync) |
    |---|---|---|---|
    | short | 2,330 / 21 / 0.9 s | 2,372 / 21 / 0.8 s | 2,408 / 10 / 0.8 s |
    | long40k | 2,774 / 356 / 15.3 s | 2,825 / 189 / 15.0 s | 2,791 / 210 / 15.2 s |
    | long80k | 2,784 / 510 / 23.5 s | 2,824 / 271 / 23.1 s | 2,792 / 321 / 23.4 s |
    | long128k | 2,461 / 703 / 35.4 s | 2,498 / 362 / 34.9 s | 2,473 / 419 / 35.2 s |
    | long250k | 1,907 / 794 / 64.5 s | 1,927 / 319 / 63.9 s | 1,906 / 466 / 64.6 s |
- **Quick warm window (2026-12-11, `levels-ten-20261211-140706`, 110 records)** — A+B combo and
  interval 2048 probed warm-only on the deep ladder (5 arms × 4 workloads × 2 sessions):
  - **`CKPT_EVERY=2048` is a confirmed no-op**: ckpt_n sums identical to control (94/128/50/72),
    ckpt_ms and TTFT within noise. `plan.due()` is evaluated at prefill chunk boundaries
    (`PF_MAX_TOK=2048`), so 1024 and 2048 fire on the same chunks; the next real step is ~3072+
    (every second chunk) and 4096 is that step.
  - **combo (A+B)**: TTFT ≈ A on every cell (250k 63.7 s vs A 63.8 vs control 64.6) with the
    lowest ckpt_ms sums of all arms (250k: 337 vs A 694 vs control 1,676 ms) — but it inherits
    B’s pool cost (misses +8…+26 % at depth; warm repeats ~2× control). The wall-clock lever is
    the number of 63 MiB copies serialized on the compute queue, not host time: async alone
    recovers no wall time (re-confirmed here), fewer copies does. **A alone dominates combo for
    serving** — same TTFT win without B’s cache cost.
  - Identity proxies: 0 mismatches across all (workload, session) groups; decode flat in all arms.

### XT53 — harden `Commands::drop` against in-flight async submission (2026-12-11, **done — built + verified**)

- **Hazard** (found via XT52 Route B's first build, `device lost … WRITE_INVALID`):
  `impl Drop for Commands` (`crates/gpu/src/record.rs:256`) unconditionally returns
  the command buffer to the pool via `free_command_buffers`. If the buffer was
  submitted async (`submit_async`) and is still executing, the next recording can
  overwrite in-flight work → corrupted dispatch → device lost. XT52's locally-held
  `ckpt_cmds` avoids it by construction; XT42's ring path is immune only by accident
  (chunks held in a Vec until all semaphore waits complete). Every future async
  caller (XT35 grab-bag items are all async-shaped) re-rolls this dice.
- **Fix shape** (gpu crate, ~15 lines): track submitted state on `Commands`; drop
  waits for completion only when submitted-but-unawaited (slow on the misuse path,
  correct always), or debug-panics + release-leaks. Prefer wait-on-drop: converts a
  device-losing corruption class into an observable performance bug.
- **Audit scope**: all `submit_async` call sites — `decode/prefill/run.rs`
  (XT42 ring, currently safe), `decode/ckpt.rs` (Route B drain, locally fixed),
  `gpu/examples/dma_probe.rs` (example-only). After the fix, the `ckpt_cmds`
  hold-until-fence workaround can be simplified to a plain drop.
- **Files**: `crates/gpu/src/record.rs` (Drop + submitted flag),
  `crates/gpu/src/exec.rs` (`submit_async` marking), callers above.

### XT53 implementation record (2026-12-11, done)

- **Built** (uncommitted at time of writing; `crates/gpu/src/record.rs` 3 edits,
  `crates/gpu/src/exec.rs` 1 edit, lint baseline re-frozen exec.rs 414→419):
  `Commands` gains `submitted: AtomicBool`, set by `submit_async` after a successful
  fence-less `queue_submit`; `impl Drop` now does `device_wait_idle()` before
  `free_command_buffers` when the flag is set. A failed submit leaves the flag clear,
  so F1's rollback path still frees immediately.
- **Deviation from the suggested shape**: drop waits on *every* submitted buffer, not
  only submitted-but-unawaited. Telling the two apart needs caller cooperation (an
  `awaited` mark at every wait site), and storing the signal semaphore on `Commands`
  is unsafe — `run.rs` destroys `dma_sem`/`comp_sem` *before* the chunk Vecs drop, so
  a stored-handle wait would be use-after-free. The idle-sync on an already-landed
  buffer costs ~15 × <0.1 ms per prefill (negligible vs 27 s prompts); the true misuse
  path converts device-lost corruption into an observable stall, as intended.
- **Verified**: rustfmt + clippy `-D warnings` clean; `cargo test --workspace
  --no-fail-fast` 144 passed / 3 failed — the same pre-existing reference-parity trio.
  Binary `a379045591994ee3`. p-deep (79K) TEXT IDENTICAL to the post-merge baseline
  (`mrg-pdeep.out`, 590 chars) on both the swap-test entry and a standalone :5805
  server; standalone survived 180 s idle after the canary; main stable with
  `{"status":"ok","loaded":true}` on the new binary (pid 90109, `CKPT_EVERY=4096`
  intact, follow-up probe returned content='4' finish=stop). The ring `submit_async`
  path is exercised by every prefill (moe_cache + MOE_RING_KEEP stats in captures).
- **Ops finding — the "crash loop" was probe misrouting, not XT53**: during the first
  smoke window the swap-managed instance appeared to die seconds after each p-deep
  canary (4 restarts, silent, no stderr trace, `oom_kill=0`, no cgroup MemoryMax).
  Root cause: `p-deep.json` and `tt-p-sanity.json` carry `"model": "amd-engine-test"`
  — they route to the TEST entry (`ttl: 300`, dynamic `${PORT}`, no `CKPT_EVERY`,
  `--round-log`), while the smoke script unloaded *main*. Test and main cannot coexist
  (one ~20 GiB instance fills the device heap), so every probe cycled swap's
  load/evict/ttl logic and killed whichever instance held VRAM — including main when a
  parallel consumer had loaded it. XT53 was exonerated by the standalone repro + idle
  stability. **Lesson**: check a payload's `model` field before interpreting a restart
  as a crash; a script that unloads one entry must send payloads routed to that same
  entry (the XT29-era merge smoke got this right — it unloaded and probed test).
- Serving: main reloaded on the XT53 binary; test entry left unloaded.

### Result-file cleanup (2026-12-11, per user instruction)

Deleted untracked raw bench artifacts from `bench/results/`, keeping only summaries here:

- **rebA 3-pass re-baseline** (`7900xt-045bdbe-*-rebA*`, deleted): 3 passes of
  `bench/bench_7900xt.py` against the live serving instance after the `28f0712` merge (tip
  `045bdbe`, binary `0376f0ce`, serving defaults incl. `CKPT_EVERY=4096`). Medians — short:
  prefill 3,180.9 / decode 174.5 tok/s, TTFT 0.6 s (194 generated tokens, early EOS); long128k:
  2,647.2 / 192.6, TTFT 48.4 s; long250k: 2,246.3 / 199.4, TTFT 111.3 s. Decode sits below the
  README Table B levels-harness medians (208.9/220.8/204.5) — different harness and protocol
  (temp 0.6 short, single cold sessions vs interleaved levels sessions); long250k lands within
  2.5 % of the table → no sign of a merge decode regression. Live pool geometry at that tip:
  base 579 + A/B 142 = 721 slots (ring 2), +39 gated window C.
- **XT52 scanary/repro logs** (`levels-*scanary*`, `levels-*srepro*`, deleted): raw stderr
  captures from the XT52 device-lost root-cause and canary runs; their verdicts are already
  recorded in the XT52 sections above (the `Commands`-drop lifetime rule, Route A adoption).

### KV comparison re-measure + knobs/env reference (2026-12-11)

Re-measured the `7900xt.md` 65536-context KV-format comparison under today's serving env
(standalone `--ctx 65536 --spec 2 --mmproj` servers at tip `2314e93` / binary `0376f0ce`,
varying only `--kv`; short workload 1,923 tokens temp 0.6, 2 passes each; main unloaded for
the window and restored healthy afterwards):

- **f16**: KV 1,452 MiB (1,320 + 132 MTP), spill [15, 19, 20, 24, 27], 772 slots / 1,191 MiB,
  ring 2, 94.9 % hit; prefill 3,456.8 / 3,484.5 (median 3,470.7 tok/s), decode 196.5 / 203.2,
  round 10.20 ms.
- **q8**: KV 792 MiB (720 + 72 MTP), spill [19, 20, 24], 667 slots / 1,020 MiB, ring 1, 94.7 %
  hit; prefill 2,940.6 / 2,921.6 (median 2,931.1 tok/s), decode 193.8 / 210.6, round 10.38 /
  10.11 ms.
- Findings: the dynamic reserve turns q8's 600 MiB KV saving into two fewer spilled layers at
  this ctx; the ring flip (f16 ring 2 vs q8 ring 1 — serving's 262144 ctx runs q8 with ring 2)
  explains f16's ~18 % faster prefill despite its extra spills; decode is a tie (warm pass
  favours q8's smaller spill set); hit rates ~95 % both vs the 40.5 %/65 % pre-ring-keep era;
  KV totals identical to the old table (format code untouched by any merge); mmproj still
  streams with 0 of 850 MiB on card, using 417 of the scratch's 419 MiB. `DEVICE_KEEP` is a
  compile-time const (64 MiB), not an env knob — the old table listed it as one.
- Raw results: `bench/results/7900xt-2314e93-*-kv64k-*` (8 files, committed with this record).
- Also added the **knobs/env reference** to `7900xt.md`: serving-critical knobs (`PF_MAX_TOK`,
  `PF_F16`, `PF_ATTN_WMMA`, `PARK_BUDGET_GIB`, `MOE_SCRATCH_POOL`, `MOE_RING_KEEP`,
  `CKPT_EVERY`, `MOE_TARGET_MIB`), default-ON paths (`MOE_EXT_C`, `MOE_SEM_FINE`,
  `DMA_LEDGER`), parked experiments (`MOE_PRELOAD*`, `CKPT_ASYNC`, `MOE_UNIFY_*`) and
  rejected/diagnostic knobs (`KV_HOT`, `KV_SLOTS`, `MOE_SLOTS_MAX`, `MOE_SPILL_FORCE`,
  `PF_TRACE`), each with default, semantics and measured verdict, plus the serving CLI flags.
  The README technical-detail pointer was updated to match.

### Settings-sensitivity sweep (2026-12-11) — did the day's changes slow the server?

- **Motivation**: user impression that serving got slower after the day's changes (upstream
  merge `28f0712`, `CKPT_EVERY=4096` adoption, XT53 drop hardening). Two standalone-server
  windows at tip `8abfcc9`, main unloaded for each, identical serving env (`PF_MAX_TOK=2048`,
  `PF_F16=1`, `PF_ATTN_WMMA=1`, `PARK_BUDGET_GIB=10`, `MOE_SCRATCH_POOL=1`, `MOE_RING_KEEP=1`,
  jemalloc preload), long128k (127,998 prompt tokens):
  - **Sweep 1** (cold, `cache_prompt:false`, `bench_7900xt.py`, one pass per config):
    R1 current+4096 — 2,650.7 prefill / 220.3 decode / TTFT 48.32 s; R2 current default-1024 —
    2,659.1 / 219.6 / 48.17 s; R3 pre-merge `60ff35a1`+4096 — 2,643.4 / 217.9 / 48.45 s.
    All within noise -> no regression.
  - **Sweep 2** (cold+warm+warm+tool per config, `cache_prompt` default-on): cold prefill
    R1 2,603.1 / R2 2,586.9 / R3 2,615.4 tok/s, TTFT 49.2 / 49.5 / 49.0 s — flat. **Warm
    resends: TTFT 49 s -> 22.6-28.5 ms** (`cache_n` 127,997, full prefix hit), warm decode
    211-231 tok/s on all configs. **Tool call** (forced system+tools, `get_weather`, temp 0):
    correct `tool_calls` on all three binaries; cold TTFT 0.6-1.1 s dominated by a park/swap
    cycle (`swap_ms` 317-771), warm 19 ms / 270-294 tok/s.
- **`CKPT_EVERY=4096` confirmed on cold deep prefill**: R2 (default) writes ckpt_n 64 /
  ckpt_ms 887 vs R1's 33 / 609 (-31 %) — consistent with the XT52 matrix; wall impact at
  128K is ~0.3-0.6 s (noise-adjacent here, clearer at 250K in the XT52 windows).
- **Merge #3 + XT53 (R3 vs R1)**: flat on every axis; cosmetic diffs only — R3's prompt is
  13 tokens shorter (template/header handling) and it lacks the `prefix_n` timing field.
- **Verdict**: no regression from the day's settings or code. The "slower" impression is most
  likely cross-session decode variance — the same binary lineage measured 192.6 and 220.3
  tok/s on long128k in different sessions the same day.
- **Probe-method note**: a standalone `amd-engine-server` binds HTTP early but **defers the
  model load until the first request** — `/health` `"loaded":true` never matches while idle
  (a 300 s readiness wait burned all three configs on the first sweep2 attempt). Readiness =
  `"status"` grep + a tiny warmup request; the load then completes in ~5 s on warm page cache.
- **Files**: `bench/results/7900xt-8abfcc9-*-sweep-*` (sweep 1) and
  `bench/results/7900xt-8abfcc9-*-sweep2-*.json` (sweep 2 probe dumps, copied from
  `~/xt-probes`) — committed; server logs `~/xt-probes/sweep2-*.log`.

### N-gram (PLE) BF16 facts + lookup-cost measurement (2026-12-11)

- User question "where does the BF16 n-gram get converted to Q4" — **nowhere, it never is**:
  the serving model's part-2 is a symlink to `~/models/Qwen4-35B-A3B-GSQ-RCO-IQ3_S/ngram/
  Qwen4-35B-A3B-ngram-BF16.gguf`; loaded as-is (`load.rs:146`), HOST_ONLY (`weights.rs:17`),
  mlock-locked; the only conversion is at lookup time, row-wise BF16->f32 (`ple.rs:63/68` ->
  type-dispatched `quant::dequantize_rows_into`). IQ4_NL is the *stock* UD-IQ4_XS layout for
  this tensor and **no stock part-2 exists on this box**; the only future Q4 entry point would
  be XT32 (parked, never built).
- **Footprint**: `VmLck` of the live server = 40,000,900 kB ~ **38.1 GiB locked** — file
  arithmetic matches exactly (160,003,584 rows x 128 dims x 2 B = 40.96 GB). A stock IQ4_NL
  table would be ~11.5 GiB, so the hybrid costs ~26.6 GiB more host RAM (server RSS ~40 GB is
  nearly all table; ~14 GiB available on the 62 GiB host). **The `7900xt.md` memory diagram's
  "PLE n-gram table 11.5 GiB mlock-locked" is the IQ4_NL size — wrong for the current BF16
  file** (flagged to the user; that section belongs to the parallel session).
- **Lookup cost, zero-build**: live `timings.host_us` on main: **ple = 6.3 us/round out of
  12,400 us (0.05 %)**; rounds are ~99.6 % GPU-bound. A BF16-vs-IQ4_NL perf A/B is not
  warranted (and impossible on-box without a stock file) — even a 10x slower IQ4_NL decode
  would add ~0.5 % to a round. The real trade-off is host-RAM headroom (park budget, any
  future XT9 concurrency work).

### XT54 — split plan: upstream PRs by theme (2026-12-11, **plan only, nothing submitted**)

Inventory: 90 fork-only commits vs upstream tip `28f0712` (none of the XT commits
are in upstream; PR#1/#3 landed in our fork / took only the cache-prompts fix).
Upstream gates on `check.sh` (fmt/clippy/lint-lines; dfab150 already paid most of
that debt on our side). Order below = suggested submission order: independent
small wins first (build goodwill, validate process), foundation next, dependent
optimizations last. Per-PR mechanics: branch from upstream tip at submission
time, cherry-pick theme commits (keep authorship, no squash), resolve conflicts
in the hot files (`moe_cache.rs`, `prefill/run.rs`, `decode/build.rs`,
`engine_worker.rs`), `check.sh` + workspace tests green, identical-text gate
where the change touches numerics, bench numbers from this 7900 XT box labelled
as such in the PR body.

**Wave 0 — independent small wins (submit first, minimal conflict surface):**
- **PR-1 Commands::drop hardening** (XT53, `a9ffae7`): gpu-crate safety fix,
  ~15 lines + test. Easiest accept; protects all future async callers upstream too.
- **PR-2 PARK_BUDGET_GIB knob** (`7ade7bc`): one const → env override + test
  adaptation in `session.rs`. Tiny.
- **PR-3 CKPT_EVERY env knob** (XT52 route A part of `7d651fc`): serving-side
  interval override in `request.rs`. Tiny; exclude the route-B async drain hunks
  from this PR (separate, parked — see below).
- **PR-4 pf_head exact reserve** (XT34 part of `24412a8`): replace magic constants
  with the computed reserve (plan + PLE/pstep + shortlist + tower margin).
  Bugfix-shaped; benefits the 24 GiB card too. Conflicts confined to `build.rs`.
- **PR-5 PLE parallel prefetch** (`d72febd`): isolated perf fix (4-thread prefetch
  of the 11.5 GB table, allocation-free gather).
- **PR-6 Hybrid n-gram census** (`0f52208` on `b990b29`): loader accepts the BF16
  n-gram layout alongside stock. Frame as loader robustness.
- **PR-7 DMA ledger** (XT39, `91e78b5`): pure instrumentation, `DMA_LEDGER=0`
  opt-out already present. (May be maintainer-no if they don't want counters;
  cheap to propose.)

**Wave 1 — foundation (the 20 GiB support core; expect discussion):**
- **PR-8 Dynamic VRAM budgeting + sparsest-layer spill + dyn_reserve**
  (`1d54926`, `45b4ba4`, `df3023c`, `5bb5af3`): frame generically — fit MoE layers
  to *measured* free VRAM with a target knob, works on 24 GiB too. Largest
  conflict surface (`weights.rs`, `engine_worker.rs`); submit with XT measurements
  and note the XTX effect (fewer/no spilled layers there).
- **PR-9 Aged-LFU MoE cache** (`01c34d7` + kernels): depends on PR-8's spill set.
- **PR-10 Shared KV-slot/MoE pool sizing** (`40337f4`): depends PR-8/9.

**Wave 2 — optimizations on the foundation:**
- **PR-11 Prefill ring on the MoE pool + fine gating** (`0fe18be`, XT42
  `5206df2`/`dfab150` hunks): ring borrows pool slots; per-layer semaphore
  signalling. Depends PR-9/10.
- **PR-12 Scratch-pool extension + window B + window C** (`ceb8435`, XT33 part,
  `11776e9`): env-gated (`MOE_SCRATCH_POOL`, `MOE_EXT_C`) so upstream defaults
  stay safe; depends PR-9/11.
- **PR-13 Ring-keep** (XT30 part of `24412a8`): depends PR-12.
- **PR-14 WMMA GDN opt-in kernels** (`148a3ea`): env-gated (`PF_GDN_WMMA`),
  mostly additive files; independent of the above, can go in Wave 0/1 by appetite.

**Wave 3 — tooling and docs (after the code they reference lands):**
- **PR-15 Bench harness** (`bench_7900xt.py`, `bench_levels.py`): scripts +
  protocol note aligned to upstream `bench/PROTOCOL.md`; no result-file dumps
  (or one baseline table) to keep the PR reviewable.
- **PR-16 Docs**: README 7900 XT section + `7900xt.md` technical doc, numbers
  re-verified against the PR-merged tip.

**Keep fork-only (do not PR):**
- `7900xt_todo.md` (2,294-line internal tracker), `*.bak-*` files, probe scripts
  in `~/xt-probes` (box-local by design).
- XT28 unified-arena experiment code (gated `MOE_UNIFY_ARENA`, corrupts ≥519 tok —
  never presentable upstream; strip hunks if a theme branch touches the same lines).
- XT31 preload (parked negative; gated code present in `24412a8` — exclude hunks).
- XT52 route-B async drain (`CKPT_ASYNC=1`): parked on measurements (slot tax,
  wall-flat); exclude initially, revisit only if requested.
- Benchmark result JSON/MD sprawl: include at most the baseline tables attached
  to their feature PRs; the archive stays fork-side.
- The compliance fmt pass (`dfab150` minus the XT42 flip): fold `cargo fmt` into
  each PR branch instead of a standalone formatting PR upstream will not want.

**Risks / expectations**: single-maintainer repo with sync-style commits; PR#3
(cache-prompts-fix) is the precedent that branch PRs are taken. Wave 1 may be
rejected as out of scope for the 24 GiB XTX focus — fallback is Waves 0+2 generic
wins (XT53, XT34, XT39, PLE, census, ring-keep/scratch-pool) landing upstream
while the 20 GiB budgeting stays fork-side. Defaults audit per PR: most XT
features are env-gated in code already (swap yaml enables them), which maps
cleanly onto upstream's opt-in pattern; the default-ON trio (XT37 window C,
XT42 fine gating, XT53 drop guard) needs explicit justification in PR text
(window C and XT42 are measured-positive with identical text; XT53 is a safety
fix with no behaviour change on correct callers).

### XT55 — `--vram-cap-mib`: simulate a smaller card (2026-12-11, **candidate**)

- **Idea**: cap the VRAM the engine believes exists, so a 24 GiB card can
  reproduce the 20 GiB XT geometry (spill set, pool slots, reserves) for testing
  our code — and a 16 GiB card (7800 XT, cap 16384) can test beyond it. This is
  also the enabler that makes XT54's PRs benchmark-reproducible by upstream on
  their XTX with one flag.
- **Design** (single choke point): `--vram-cap-mib N` server arg (+ env
  `AMD_ENGINE_VRAM_CAP_MIB` fallback), stored via a `OnceLock` setter like
  `select_device` (`gpu/src/pick.rs`). In `Gpu::budget()` (`gpu/src/memory.rs`),
  per heap: `size_capped = min(size, cap)`, `budget -= (size - size_capped)`
  (floor 0). Every sizing decision already flows through `budget()`:
  `weights.rs:326` placement free, `moe_cache.rs:268` pool sizing,
  `memory.rs:88` `check_budget` allocation gate, `tower.rs:56` vision check.
  `dyn_reserve` needs no change (it is a reserve amount checked against the
  capped free). Host/GTT heap untouched. Cap ≥ card size is a no-op; cap below
  other processes' usage floors free at 0 → clean `OutOfBudget` load failure.
  One log line at load (`VRAM cap N MiB (card M): simulating smaller card`);
  the memory report prints capped numbers automatically.
- **Verify**: on this box cap to 18 GiB → spill set grows / pool shrinks exactly
  as the XT6/XT4 geometry predicts; cap 20480 on a 24 GiB card reproduces the
  `[15,19,20,24]` + ~720-slot registration (cannot test here — needs an XTX;
  note as upstream-side validation in the PR). Unit test: budget arithmetic with
  a fake cap vs uncapped.
- **Files**: `crates/gpu/src/memory.rs` (budget cap), `crates/gpu/src/pick.rs`
  (setter pattern), `crates/server/src/main.rs` + `args.rs` (flag + help),
  `crates/server/src/engine_worker.rs` (log line at load).
- **Placement in XT54**: Wave 0 (generic, small, de-risks every later PR's
  benchmarking story).

- **Delivery plan** (XT55, added 2026-12-11):
  1. *Branch*: `pr/vram-cap` off upstream tip (`28f0712` or newer at start time)
     on the fork; cherry-pick-free (fresh implementation against upstream code —
     `budget()` there is pre-merge with ours, so port the arithmetic, don't replay
     XT-delta commits; keep the `bi == hi` correction behaviour intact).
  2. *Implement* (2 commits, upstream sync style):
     - `gpu: simulate a smaller card via --vram-cap-mib budget cap` —
       `OnceLock` cap setter in `pick.rs` (mirroring `select_device`), cap
       arithmetic in `budget()` (`memory.rs`), unit test with a fake cap
       (budget/size/free arithmetic both branches: cap > size no-op, cap < size
       phantom-subtracts, floor at 0).
     - `server: --vram-cap-mib flag` — `main.rs` parse + `args.rs` help text,
       load-time log line in `engine_worker.rs`; env fallback
       `AMD_ENGINE_VRAM_CAP_MIB` consistent with existing knobs.
  3. *Verify here* (XT box, test entry): cap 18432 → registration shows the
     predicted extra spill / smaller pool vs uncapped; cap 20480 on this 20 GiB
     card → byte-identical registration to uncapped (no-op path); cap 8192 →
     clean `OutOfBudget` load failure (no panic/hang); `cargo test` workspace +
     `check.sh` green on the PR branch.
  4. *PR body*: motivation (reproduce 20 GiB geometry on 24 GiB cards; test
     16 GiB cards), semantics table (cap vs card size), edge cases (others'
     usage → floor 0 → existing error path; Host/GTT untouched; `DEVICE_KEEP`
     still stacks), XT-box evidence from step 3, and reproduction commands for
     XTX verification (`--vram-cap-mib 20480` → expect `[15,19,20,24]` + ~720
     slots at ctx 262144 q8). Link XT54 wave placement.
  5. *Rollout*: flag defaults off (`None`) → zero behaviour change when unset;
     no swap-yaml change required on this box (opt-in per profile). Rollback =
     don't merge / drop branch; no state migration involved.
  6. *Sequencing*: land before XT54 PR-8 (budgeting) so upstream can reproduce
     XT geometry when reviewing it; independent of all other waves.

### XT56 — delivery plan: upstream-ing the branch (XT54 waves + XT55) (2026-12-11, **plan**)

Goal: land the fork's work on upstream `master` (`Maggus407/AMD-XTX-Qwen4-Engine`)
in reviewable waves, shrinking the fork-only delta to the irreducible XT-specific
remainder (7900xt_todo.md, probe artifacts, any Wave-1 pieces upstream declines).
End state: every Wave 0/2 item merged upstream; fork branch = thin XT config/docs
layer rebased on upstream, or empty if everything lands.

**Sequencing** (XT55 first — it is the verification tool for everything after):
```
XT55 vram-cap ──▶ Wave 0 independent wins ──▶ Wave 1 foundation ──▶ Wave 2 opts
   (PR-0)            PR-1..PR-7                 PR-8/9/10            PR-11..14
                                                              │
                                          Wave 3 tooling/docs (PR-15/16) after code lands
```
- **PR-0 (XT55)** `--vram-cap-mib`: lands first; from then on upstream-side
  verification of XT geometry is one flag (`--vram-cap-mib 20480`).
- **Wave 0** (XT54 PR-1..7 minus budgeting): drop-hardening, park-budget knob,
  CKPT_EVERY knob, pf_head exact reserve, PLE prefetch, hybrid census, DMA
  ledger. Independent of each other; submit in the listed order, one PR open
  per theme at a time if the maintainer prefers small queues.
- **Wave 1** (PR-8 budgeting/spill → PR-9 aged-LFU cache → PR-10 shared pool):
  strictly sequential; each needs the previous merged (or a stacked PR branch
  based on the previous *fork* PR branch if the maintainer stacks reviews).
- **Wave 2** (PR-11 ring-on-pool + fine gating → PR-12 scratch-pool/windows →
  PR-13 ring-keep; PR-14 WMMA GDN anytime after Wave 1 starts): sequential
  stack on Wave 1.
- **Wave 3** (PR-15 bench harness, PR-16 docs): after the code they reference
  is upstream, so numbers/docs match the merged tip.

**Mechanics (per PR):**
1. Branch `pr/<theme>` from upstream tip at submission time on the fork;
   implement by cherry-pick/port of the theme's fork commits (authorship kept;
   rebase rather than merge where history is linear). Hot conflict files:
   `moe_cache.rs`, `decode/prefill/run.rs`, `decode/build.rs`,
   `server/engine_worker.rs` — resolve against upstream's newer versions,
   preserving both semantics (upstream TTFT/API work in `28f0712` and later
   touches the same files; do not regress it).
2. Gates before opening: `check.sh` green, workspace tests pass (3 known
   pre-existing env failures documented), identical-text check for numeric
   changes, XT-box bench numbers in the PR body (labelled 7900 XT, 20 GiB),
   XTX reproduction via `--vram-cap-mib` where geometry matters (Wave 1+).
3. Defaults audit at port time: features stay env-gated as today (swap yaml
   enables); the three default-ON items (XT37 window C, XT42 fine gating,
   XT53 drop guard) carry their measured justification in the PR text.
4. After merge: pull upstream into the fork branch within one session, re-run
   the levels `ten` profile, record deltas in the todo digest; delete the PR
   branch. Fork branch is rebased onto upstream **weekly** (or before each PR)
   so the delta never again reaches 90 commits of divergence.

**Per-wave exit criteria:**
- Wave 0: each PR merged or explicitly declined (declined → stays fork-only,
  noted in its XT entry; no re-rolls without maintainer signal).
- Wave 1: XT geometry reproducible on XTX via PR-0 flag (spill set + slot count
  match XT box registration within jitter); if PR-8 is declined as out of scope
  for the 24 GiB focus, Waves 2's pool-dependent items are re-scoped to
  "generic wins only" (ring-keep/scratch-pool need the cache from PR-9 — if
  PR-9 lands without PR-8, they can still proceed against upstream's own
  spill/budgeting behaviour).
- Wave 2: each item merged with its bench evidence; XT31/XT28/XT52-B code stays
  fork-only permanently (parked/rejected — never PR'd).
- Wave 3: docs PR merged last, numbers re-verified at the then-current tip.

**Risks & mitigations:**
- *Divergence growth*: upstream syncs land daily; mitigate by landing PR-0 +
  Wave 0 immediately and keeping the weekly rebase cadence above.
- *Maintainer bandwidth / sync-style preference*: small PRs, sync-style commit
  subjects, one theme per PR; if queueing hurts, offer squashed single commits
  per PR (maintainer's existing sync format does this natively).
- *XTX-side unknowns*: defaults tuned on 20 GiB (pool target 900 MiB, spill
  choices) may be wrong-sized at 24 GiB — PR descriptions state XT measurements
  and let the flag (`--vram-cap-mib`) carry the reproduction; maintainer's XTX
  numbers supersede ours where they differ.
- *Rejection handling*: any declined theme stays on the fork branch with its
  XT entry marked fork-only; the fork remains buildable from upstream tip +
  that delta (worst case = today's situation, no loss).

**Fork-only forever** (not in any wave): `7900xt_todo.md`, probe scripts,
`*.bak-*`, XT28 arena code, XT31 preload code, XT52 route-B drain code,
benchmark result archives beyond per-PR baseline tables.
