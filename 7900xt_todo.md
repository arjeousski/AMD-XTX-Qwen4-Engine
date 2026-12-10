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
  * Ops lesson: sharing `CARGO_TARGET_DIR` between the main tree and an `origin/master` worktree
    corrupted cargo's fingerprint state (phantom E0425 "cannot find function" errors for functions
    that exist in source, after the worktree build); fixed with a full `cargo clean` + rebuild.
    Worktrees get their own target dir.
