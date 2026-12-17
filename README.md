# AMD-XTX-Qwen4-Engine — Qwen4-35B-A3B on Radeon RX 7900 XT (20 GiB)

> **RX 7900 XT derivative of [Maggus407/Crimson](https://github.com/Maggus407/Crimson)** (MIT) —
> dynamic MoE VRAM budgeting, a GPU expert cache for the spilled layers, shared KV/MoE pools,
> ring-ahead prefill streaming and prefill ring-keep fit the 24 GB-XTX engine on a 20 GiB card;
> the adaptations also draw on `Theblackcat98/rdna3-qwen4-opt` and `Avalon`. Clone:
> `git clone https://github.com/arjeousski/AMD-XTX-Qwen4-Engine.git`. **Everything after the
> horizontal rule is the upstream README, verbatim** — its XTX numbers and instructions included.

## Performance — RX 7900 XT (20 GiB)

RX 7900 XT · text only · serving config (`--ctx 262144 --kv q8 --spec 2 --park-budget 10` + the serving env) · medians over repeats · binary `a8ce9b44`, 2026-12-14 · [protocol](bench/PROTOCOL.md) · raw measurement records on the `dev-records` branch

| Workload | Cold prefill¹ | Cold decode¹ | Cold first token¹ | Warm resend² | Warm decode² | Misses cold→warm² |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| short (1,923) | 3,559 tok/s | 206.1 tok/s | 0.56 s | 19 ms | 204.4 tok/s | 168 → 17 |
| long40k (~42K) | 3,015 tok/s | 222.1 tok/s | 14.0 s | 21 ms | 220.1 tok/s | 318 → 42 |
| long80k (65,291) | 3,001 tok/s | 212.0 tok/s | 21.8 s | 21 ms | 207.1 tok/s | 311 → 31 |
| long128k (127,998) | 2,866 tok/s | 212.6 tok/s | 44.7 s | 21 ms | 213.6 tok/s | 278 → 20 |
| long250k (249,978) | 2,670 tok/s | 202.6 tok/s | 93.6 s | 25.0 s³ | 205.1 tok/s | 253 → 128 |

¹ Current stack at the serving config — full methodology, the older December-12 bench-endpoint table and the per-feature breakdowns: [7900xt.md](7900xt.md) → Benchmark detail.
² Warm = same-run resend; at ≤128K it hits the full prefix (19–21 ms). ³ 250K warm resends are bimodal in this harness (interleaved eviction); back-to-back resends hit the full prefix at every depth.

Sparse decode — opt-in `engine/xtx-sparse` build + `SPARSE_ALLOW_XT=1`, adopted live — measures a small positive on this card (+1–4 % decode at short/mid depths, −1 % at 250K, text-identical); breakdown in [7900xt.md](7900xt.md).

## Recommended run settings

The numbers above come from this fork's serving configuration — the same one the engine box runs
(every knob explained in [7900xt.md](7900xt.md) → Knobs; the box adds `--mmproj`,
`--host-cache-budget 12` and a `--round-log` path on top):

```sh
cargo build --release --locked -p server --features engine/xtx-sparse

PF_MAX_TOK=2048 PF_F16=1 PF_ATTN_WMMA=1 MOE_SCRATCH_POOL=1 MOE_RING_KEEP=1 CKPT_EVERY=4096 \
  SPARSE_ALLOW_XT=1 AMD_ENGINE_DEVICE_KEEP_MIB=64 MOE_STATIC_PIN=1 MOE_DEVICE_CHECK=1 \
  MOE_PACK_HOST=1 MOE_PIN_EXT=2 MOE_DYNAMIC_PIN=1 MOE_PARK_HAND_MIN=131072 MOE_PARK_VICTIM_RETRY=1 \
  target/release/amd-engine-server --ctx 262144 --kv q8 --spec 2 --park-budget 10 --kv-hot 65536
```

`MOE_SEM_FINE` / `MOE_EXT_C` are default-ON and stay unset.

## Fork documentation

- [7900xt.md](7900xt.md) — XT technical detail: file-level changes, VRAM/host layout, the MoE how-it-works section, benchmark methodology and breakdowns, serving setup, every knob and env setting
- [docs/parked-storage.md](docs/parked-storage.md) — parked-session host storage as it works today: paged prefix-shared shelf, budgets, age-based eviction, refusal retry, plus the tried-and-rejected record
- [docs/layer-and-expert-selection.md](docs/layer-and-expert-selection.md) — expert pin and layer-selection research, and where we landed
- Measurement records (XT cards, bench results, dev todos): the `dev-records` branch · harnesses: `bench/bench_levels.py` (interleaved A/B), `bench/bench_7900xt.py`, window protocol in `bench/WINDOWS.md`

---

<!-- Everything below this line is the upstream README (Maggus407/Crimson, master),
     reproduced verbatim and unmodified — not this fork's numbers or instructions. -->

<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/crimson-dark.svg">
    <img src="docs/brand/crimson-light.svg" alt="Crimson" width="420">
  </picture>
</h1>

<p align="center">
  <strong>Run Qwen4-35B-A3B locally on AMD Radeon GPUs.</strong>
</p>

<p align="center">
  Up to 262,144 tokens of context on a single RX 7900 XTX (24 GB).<br>
  Support for other Radeon GPUs is experimental. See <a href="research/2026-12-12-prefill-r9700.md">R9700 results</a> and <a href="docs/setup.md#smaller-rdna3-cards">RDNA 3 setup</a>.<br>
  Built in Rust with Vulkan on Linux. Supports OpenAI and Anthropic chat APIs.
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <strong><a href="#quick-start">Quick start</a></strong> ·
  <a href="docs/setup.md">Hardware &amp; setup</a> ·
  <a href="docs/server.md">API</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#guides">Guides</a>
</p>

## Performance

RX 7900 XTX · F16 prefill with 2,048-token chunks · December 12, 2026 · [Benchmark settings and results](docs/benchmarks.md)

The server selects 2,048 tokens on this card when F16 prefill fits in memory.
Otherwise it uses 1,024 unless you set `PF_MAX_TOK`.

| Text prompt | Cold prefill | First token | Default decode | Sparse decode¹ |
| --- | ---: | ---: | ---: | ---: |
| Copy · 1,307 tokens | 5,244 tok/s | 257 ms | 298.6 tok/s | **306.4 tok/s** |
| Long · 19,505 tokens | 5,155 tok/s | 3.79 s | 331.9 tok/s | **338.5 tok/s** |
| Reasoning · 407 tokens | 3,574 tok/s | 121 ms | 311.5 tok/s | **319.7 tok/s** |
| 250K · 249,978 tokens | 4,651 tok/s | 53.76 s | 267.6 tok/s | **271.3 tok/s** |

Medians, except for one cold 250K request. Cold timings use the default build. Decode includes cache hits.

¹ [Sparse decode](docs/benchmarks.md#how-to-read-the-results) is opt-in because it slowed cold prefill with vision enabled.

- **[Vision](docs/benchmarks.md#vision)** · With `--mmproj FILE`, the engine took **377 ms** to produce the first token for a 768 × 768 image, including **152 ms** to encode it. A cached repeat took **10 ms**.
- **[Subagents](docs/benchmarks.md#subagents)** · Experimental `--seqs 2` lets two cached text requests run together. In a 262K-context test, a 250K-token parent and a 180K-token subagent each resumed with **one prompt token** left to process. Image requests run alone.

## Download

1. Clone the engine.

   ```sh
   git clone https://github.com/Maggus407/Crimson.git
   cd Crimson
   ```

2. Download **both** Unsloth `UD-IQ4_XS` files. Keep them together with their original filenames.
   You can leave them in `~/Downloads/` or create a `models/` directory in the checkout.
   **Already have both files?** You can skip the download and keep them where they are.

   [Part 1 · 20.5 GB][part1] · [Part 2 · 11.5 GB][part2] · [Terminal download and SHA-256 checks](docs/setup.md#get-the-model)

### Where the engine looks

The server and CLI use the first matching **Part 1** file in this order and look for **Part 2** beside it.

1. `./models/` in the directory where you run the command
2. `models/` in the checkout used to build the binary
3. `$XDG_DATA_HOME/amd-engine/` (usually `~/.local/share/amd-engine/`)
4. `~/Downloads/`

For any other folder, or to choose between multiple copies, set `AMD_ENGINE_MODEL` to the **Part 1 file**
before running the quick start. Replace `/path/to` with your directory.

```sh
export AMD_ENGINE_MODEL="/path/to/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf"
```

For one command, `--model FILE` takes priority over `AMD_ENGINE_MODEL`. Either setting skips the automatic search.

## Quick start

Use Linux with Mesa RADV, the Vulkan loader, `rustup` and `glslangValidator` 16.6 or newer.
[Check the requirements](docs/setup.md#requirements) before building.

```sh
cargo build --release --locked -p server -p cli
target/release/amd-engine info
```

> [!WARNING]
> Save your work and free about 21.7 GiB of VRAM before the first request. A GPU reset can close your desktop session.
> Keep the server on localhost. It has no authentication and shares caches across clients.

```sh
target/release/amd-engine-server --ctx 131072
```

Send a request from another terminal. The first request loads the model.

```sh
curl http://127.0.0.1:8090/v1/chat/completions -H 'Content-Type: application/json' -d '{
  "model": "amd-engine",
  "messages": [{"role": "user", "content": "Write a haiku about VRAM."}],
  "chat_template_kwargs": {"enable_thinking": false},
  "max_tokens": 128
}'
```

## Guides

- [Setup and troubleshooting](docs/setup.md) · [Smaller RDNA3 cards](docs/setup.md#smaller-rdna3-cards)
- [Server options and APIs](docs/server.md) · [Multi-agent cache](docs/server.md#sizing-the-multi-agent-cache) · [Qwen Code](docs/server.md#qwen-code)
- [Benchmarks and tests](docs/benchmarks.md) · [250K retrieval](docs/benchmarks.md#long-context-retrieval) · [Contributing](CONTRIBUTING.md)

[MIT licence](LICENSE) · [Third-party notices and credits](THIRD-PARTY-NOTICES.md)

[part1]: https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF/resolve/3260a77d6f04ad2a5b227b1915b6a1d148140fad/UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf?download=true
[part2]: https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF/resolve/3260a77d6f04ad2a5b227b1915b6a1d148140fad/UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00002-of-00002.gguf?download=true
