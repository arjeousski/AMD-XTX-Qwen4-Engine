//! GPU MoE LRU cache for spilled (host-resident) routed-expert layers.
//!
//! Each spilled layer keeps its 256 experts in `Heap::Host` and exposes 3 `u64[256]` pointer
//! tables in `Heap::Bar` (`w_stride == 0` mode in `mvr_iq4_xs` / `mvr_q4_k`). Hot experts are
//! cached in a contiguous `Heap::Device` pool and addressed via the pointer tables with zero
//! command-buffer re-recording.

use crate::decode::{Layer, N_LAYER};
use crate::moe::{MoeW, N_EXPERT};
use crate::weights::DeviceWeights;
use gpu::{Buffer, Gpu, Heap, Recorder, Result, ReusableCmd, vk};
use std::time::Instant;

const NONE: u16 = u16::MAX;
const N_EXP: usize = N_EXPERT as usize;

#[derive(Clone, Copy, Debug)]
pub struct MoeCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub ensure_calls: u64,
    pub miss_runs: u64,
    pub dma_bytes: u64,
    pub dma_s: f64,
    pub lookup_s: f64,
    pub layer_hits: [u64; 40],
    pub layer_misses: [u64; 40],
}

impl Default for MoeCacheStats {
    fn default() -> Self {
        Self {
            hits: 0,
            misses: 0,
            ensure_calls: 0,
            miss_runs: 0,
            dma_bytes: 0,
            dma_s: 0.0,
            lookup_s: 0.0,
            layer_hits: [0; 40],
            layer_misses: [0; 40],
        }
    }
}

impl MoeCacheStats {
    pub fn hit_rate(&self) -> f64 {
        let total = self.hits + self.misses;
        if total == 0 {
            1.0
        } else {
            self.hits as f64 / total as f64
        }
    }

    pub fn delta(&self, earlier: &MoeCacheStats) -> MoeCacheStats {
        let mut lh = [0u64; 40];
        let mut lm = [0u64; 40];
        for i in 0..40 {
            lh[i] = self.layer_hits[i] - earlier.layer_hits[i];
            lm[i] = self.layer_misses[i] - earlier.layer_misses[i];
        }
        MoeCacheStats {
            hits: self.hits - earlier.hits,
            misses: self.misses - earlier.misses,
            ensure_calls: self.ensure_calls - earlier.ensure_calls,
            miss_runs: self.miss_runs - earlier.miss_runs,
            dma_bytes: self.dma_bytes - earlier.dma_bytes,
            dma_s: self.dma_s - earlier.dma_s,
            lookup_s: self.lookup_s - earlier.lookup_s,
            layer_hits: lh,
            layer_misses: lm,
        }
    }
}

struct CachedLayer {
    ptrs_bar: Buffer,
    host_buf: [vk::Buffer; 3],
    host_off: [u64; 3],
    host_addr: [u64; 3],
    stride: [u64; 3],
}

/// XT28 experiment gate (`MOE_UNIFY_ARENA=1`): the MoeCache pool doubles as the prefill-scratch
/// arena. The load-time head reservation shrinks to a margin, decode slot capacity spans the whole
/// pool, and the prefill scratch is aliased at a fixed offset past the single ring slot.
pub(crate) fn unify_arena() -> bool {
    std::env::var("MOE_UNIFY_ARENA").is_ok_and(|v| v == "1")
}

/// XT28 bisect sub-knob: `MOE_UNIFY_ALIAS=0` keeps the grown pool but allocates the prefill
/// scratch as a separate buffer (tests pool growth without aliasing).
pub(crate) fn unify_alias() -> bool {
    !std::env::var("MOE_UNIFY_ALIAS").is_ok_and(|v| v == "0")
}

/// XT29 experiment: extend the decode expert pool over the prefill scratch (and move the deep-KV
/// slot planes there too). Inert by default; see `MoeCache::attach`.
pub(crate) fn scratch_pool() -> bool {
    std::env::var("MOE_SCRATCH_POOL").ok().as_deref() == Some("1")
}

/// XT30 experiment (`MOE_RING_KEEP=1`): prefill ring copies land in decode slot layout and the
/// last `n_ring` spilled layers stay registered as resident cache slots after prefill instead of
/// being discarded by `reset_after_prefill`. Requires `MOE_SCRATCH_POOL=1` (feasible geometry: no
/// KV planes in the pool tail to collide with the registered slots). Inert by default.
pub(crate) fn ring_keep() -> bool {
    // XT28's arena gate rewrites layer_bytes/n_ring semantics and aliases the scratch out of the
    // pool; it is parked/dead, so the two gates must never combine.
    scratch_pool() && !unify_arena() && std::env::var("MOE_RING_KEEP").ok().as_deref() == Some("1")
}

/// XT30: LRU freq seed for ring-kept slots (decay_freqs halves it every 4096 ensures).
const RING_KEEP_FREQ: u16 = 8;

/// XT31 experiment (`MOE_PRELOAD=1`): harvest prefill routing ids per spilled layer into an
/// accumulator and bulk-preload the top-K profiled experts at decode start. Independent of SP/RK:
/// under ring-keep only the non-resident spilled layers are targeted, and experts that already
/// hold a slot are skipped. Inert by default.
pub(crate) fn preload_on() -> bool {
    std::env::var("MOE_PRELOAD").ok().as_deref() == Some("1")
}

/// XT31: top-K experts per layer to preload (`MOE_PRELOAD_TOPK`, default 64).
fn preload_topk() -> usize {
    std::env::var("MOE_PRELOAD_TOPK")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64)
}

/// XT31: per-spilled-layer stride of the ids accumulator in bytes — `pf_max()` × N_USED(8) × 4 B.
/// Calls `pf_max()` directly (same env, default, and bounds asserts) so the stride can never
/// diverge from the chunk size the harvest copies were sized with.
fn ids_acc_stride() -> u64 {
    static S: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *S.get_or_init(|| crate::decode::pf_max() as u64 * 8 * 4)
}

pub struct MoeCache {
    pool: Buffer,
    pub ids_bar: Buffer,
    copy_cmd: ReusableCmd,
    /// Missed `(layer, expert)` IDs since the last [`take_miss_ids`]; XT8 locality probe, capped.
    miss_ids: std::cell::RefCell<Vec<(u8, u16)>>,
    slot_bytes: u64,
    up_off: u64,
    down_off: u64,
    layers: Vec<Option<CachedLayer>>,
    pub spilled: Vec<usize>,
    n_slots: usize,
    n_slots_max: usize,
    n_slots_deep: usize,
    kv_planes_bytes: u64,
    kv_active: bool,
    filled: usize,
    tick: u64,
    last_used: Vec<u64>,
    owner: Vec<(u16, u16)>,
    /// XT29 (`MOE_SCRATCH_POOL=1`): slots `[ext_n_pool, n_slots_max)` live in a foreign buffer
    /// (the prefill scratch) instead of `pool`; `None` = no extension.
    ext_buf: Option<vk::Buffer>,
    ext_base: u64,
    ext_n_pool: usize,
    /// XT29 v2 window B: the second extension range `[res_end, planes_start)` (dead fam head).
    ext_a_n: usize,
    ext_b_off: u64,
    ext_b_base: u64,
    ext_b_n: usize,
    /// XT37 (default ON): window C — the residual region `[res_off, res_off+res_sz)`, dead
    /// after the round-1 `HSrc::Chunk` handoff. Highest slot indices; see `attach`.
    ext_c_off: u64,
    ext_c_base: u64,
    ext_c_n: usize,
    /// XT30: one-shot guard for the ring-keep registration log line.
    ring_keep_logged: bool,
    /// XT31 (`MOE_PRELOAD=1`): accumulator of harvested prefill routing ids — one `pf_max()*8`
    /// u32 row per spilled layer; `None` when the gate is off. Read by the prefill harvest hook.
    pub(crate) ids_acc: Option<Buffer>,
    pub(crate) ids_acc_stride: u64,
    /// XT31: per-spilled-layer expert-frequency profile folded from the harvested ids. Persists
    /// across requests by design (session prior; see `preload`).
    profile: Vec<[u32; N_EXP]>,
    /// XT31: one-shot guard for the preload log line.
    preload_logged: bool,
    slot_of: Vec<[u16; N_EXP]>,
    freq: Vec<[u16; N_EXP]>,
    pub stats: MoeCacheStats,
}

impl MoeCache {
    /// Builds a GPU MoE LRU cache if any trunk layer (`0..layers.len()`) has its routed experts
    /// in `Heap::Host`. Leaves `head_reserve + DEVICE_KEEP` bytes free in `Heap::Device`.
    /// When `kv_planes_bytes > 0`, reserves that many bytes at the tail of `pool` for KV slot
    /// planes whenever `set_kv_active(true)` is enabled.
    pub(crate) fn new(
        gpu: &Gpu,
        dw: &DeviceWeights,
        layers: &mut [Layer],
        head_reserve: u64,
        kv_planes_bytes: u64,
    ) -> Result<Option<MoeCache>> {
        let mut spilled = Vec::new();
        let mut slot_bytes = 0u64;
        let mut up_off = 0u64;
        let mut down_off = 0u64;

        let mut layer_entries: Vec<Option<CachedLayer>> = (0..layers.len()).map(|_| None).collect();

        for il in 0..layers.len() {
            let Some(tg) = dw.get(&format!("blk.{il}.ffn_gate_exps.weight")) else {
                continue;
            };
            if tg.heap != Heap::Host {
                continue;
            }
            let tu = dw
                .get(&format!("blk.{il}.ffn_up_exps.weight"))
                .expect("ffn_up_exps");
            let td = dw
                .get(&format!("blk.{il}.ffn_down_exps.weight"))
                .expect("ffn_down_exps");

            let sg = tg.bytes / N_EXPERT;
            let su = tu.bytes / N_EXPERT;
            let sd = td.bytes / N_EXPERT;
            let sb = (sg + su + sd).next_multiple_of(256);
            if slot_bytes == 0 {
                slot_bytes = sb;
                up_off = sg;
                down_off = sg + su;
            } else {
                assert_eq!(slot_bytes, sb, "uniform MoE expert slot size");
            }

            let ptrs_bar = gpu.buffer(Heap::Bar, 3 * N_EXPERT * 8)?;
            let mut cl = CachedLayer {
                ptrs_bar,
                host_buf: [
                    dw.arenas[tg.arena].buffer.buf,
                    dw.arenas[tu.arena].buffer.buf,
                    dw.arenas[td.arena].buffer.buf,
                ],
                host_off: [tg.offset, tu.offset, td.offset],
                host_addr: [tg.addr, tu.addr, td.addr],
                stride: [sg, su, sd],
            };
            Self::init_ptrs(&mut cl);

            // Point the layer's routed expert matrices at the BAR pointer tables (`stride = 0`).
            let paddr = cl.ptrs_bar.addr;
            layers[il].moe.gate.addr = paddr;
            layers[il].moe.gate.stride = 0;
            layers[il].moe.up.addr = paddr + (N_EXPERT * 8);
            layers[il].moe.up.stride = 0;
            layers[il].moe.down.addr = paddr + 2 * (N_EXPERT * 8);
            layers[il].moe.down.stride = 0;

            layer_entries[il] = Some(cl);
            spilled.push(il);
        }

        if spilled.is_empty() {
            return Ok(None);
        }

        let free_dev = gpu.budget(Heap::Device)?.free();
        let avail = free_dev.saturating_sub(head_reserve + gpu::DEVICE_KEEP);
        let max_experts = (spilled.len() * N_EXP) as u64;
        let kv_planes_bytes = kv_planes_bytes.next_multiple_of(256);
        let mut n_slots_max = (avail / slot_bytes)
            .min(max_experts)
            .min(u16::MAX as u64 - 1) as usize;
        // XT6 measurement knob (WIP, uncommitted): cap the pool to simulate a promotion's slot loss.
        if let Ok(cap) = std::env::var("MOE_SLOTS_MAX") {
            // Review F4: an unparseable cap is ignored (like the other knobs), not a panic.
            if let Ok(c) = cap.parse::<usize>() {
                n_slots_max = n_slots_max.min(c);
            }
        }
        let pool_bytes = (n_slots_max as u64 * slot_bytes).max(kv_planes_bytes);
        let n_slots_deep = ((pool_bytes.saturating_sub(kv_planes_bytes)) / slot_bytes)
            .min(n_slots_max as u64) as usize;
        if n_slots_max < 32 || avail < kv_planes_bytes || n_slots_deep < 32 {
            for cl in layer_entries.into_iter().flatten() {
                gpu.free(cl.ptrs_bar);
            }
            return Ok(None);
        }

        let pool = gpu.buffer(Heap::Device, pool_bytes)?;
        let ids_bar = gpu.buffer(Heap::Host, 128)?;
        let copy_cmd = gpu.reusable()?;
        // XT31: ids accumulator for the prefill-routing harvest (gate read once at load). Bar is
        // preferred (device-local writes); a Host/GTT fallback keeps an exotic heap setup a no-op
        // instead of failing the load.
        let ids_acc = if preload_on() && !spilled.is_empty() {
            let bytes = spilled.len() as u64 * ids_acc_stride();
            match gpu.buffer(Heap::Bar, bytes) {
                Ok(b) => Some(b),
                Err(_) => gpu.buffer(Heap::Host, bytes).ok(),
            }
        } else {
            None
        };
        let profile = vec![[0u32; N_EXP]; spilled.len()];

        eprintln!(
            "moe_cache: {} spilled layers ({:?}), {} slots ({:.1} MiB in VRAM, aged LFU{})",
            spilled.len(),
            spilled,
            n_slots_max,
            pool_bytes as f64 / (1024.0 * 1024.0),
            if kv_planes_bytes > 0 {
                format!(
                    ", {} slots when KV shared ({:.1} MiB)",
                    n_slots_deep,
                    kv_planes_bytes as f64 / (1024.0 * 1024.0)
                )
            } else {
                String::new()
            }
        );

        if unify_arena() {
            eprintln!(
                "MOE_UNIFY_ARENA: pool @ 0x{:x} {:.1} MiB; kv planes base = pool+{:.1} MiB; deep slot end = pool+{:.1} MiB",
                pool.addr,
                pool_bytes as f64 / (1024.0 * 1024.0),
                (pool_bytes - kv_planes_bytes) as f64 / (1024.0 * 1024.0),
                (n_slots_deep as u64 * slot_bytes) as f64 / (1024.0 * 1024.0),
            );
        }
        Ok(Some(MoeCache {
            pool,
            ids_bar,
            copy_cmd,
            slot_bytes,
            up_off,
            down_off,
            layers: layer_entries,
            spilled,
            n_slots: n_slots_max,
            n_slots_max,
            n_slots_deep,
            kv_planes_bytes,
            kv_active: false,
            filled: 0,
            tick: 0,
            last_used: vec![0u64; n_slots_max],
            owner: vec![(NONE, NONE); n_slots_max],
            ext_buf: None,
            ext_base: 0,
            ext_n_pool: n_slots_max,
            ext_a_n: 0,
            ext_b_off: 0,
            ext_b_base: 0,
            ext_b_n: 0,
            ext_c_off: 0,
            ext_c_base: 0,
            ext_c_n: 0,
            ring_keep_logged: false,
            ids_acc,
            ids_acc_stride: ids_acc_stride(),
            profile,
            preload_logged: false,
            slot_of: vec![[NONE; N_EXP]; layers.len()],
            freq: vec![[0u16; N_EXP]; layers.len()],
            stats: MoeCacheStats::default(),
            miss_ids: std::cell::RefCell::new(Vec::new()),
        }))
    }

    pub(crate) fn kv_planes_base(&self) -> u64 {
        self.pool.addr + self.pool.size - self.kv_planes_bytes
    }

    pub(crate) fn kv_active(&self) -> bool {
        self.kv_active
    }

    pub(crate) fn active_slots(&self) -> (usize, usize) {
        (self.n_slots, self.n_slots_max)
    }

    pub(crate) fn memory_bytes(&self) -> (u64, u64, u64) {
        let ptrs_bar: u64 = self
            .layers
            .iter()
            .flatten()
            .map(|cl| cl.ptrs_bar.size)
            .sum();
        (self.pool.size, ptrs_bar, self.ids_bar.size)
    }

    pub(crate) fn set_kv_active(&mut self, active: bool) {
        if self.kv_planes_bytes == 0 || self.kv_active == active {
            return;
        }
        self.kv_active = active;
        if active {
            let mut evicted = 0usize;
            for s in self.n_slots_deep..self.n_slots_max {
                let (old_l, old_e) = self.owner[s];
                if old_l != NONE {
                    self.slot_of[old_l as usize][old_e as usize] = NONE;
                    let old_cl = self.layers[old_l as usize].as_mut().unwrap();
                    let oe = old_e as u64;
                    Self::write_expert_ptrs(
                        old_cl,
                        old_e as usize,
                        [
                            old_cl.host_addr[0] + oe * old_cl.stride[0],
                            old_cl.host_addr[1] + oe * old_cl.stride[1],
                            old_cl.host_addr[2] + oe * old_cl.stride[2],
                        ],
                    );
                    self.owner[s] = (NONE, NONE);
                    self.last_used[s] = 0;
                    evicted += 1;
                }
            }
            self.n_slots = self.n_slots_deep;
            self.filled = self.filled.min(self.n_slots_deep);
            eprintln!(
                "moe_cache: KV slots active -> shrinking to {}/{} slots ({} experts evicted)",
                self.n_slots_deep, self.n_slots_max, evicted
            );
        } else {
            self.n_slots = self.n_slots_max;
            eprintln!(
                "moe_cache: KV slots cleared -> expanding to {}/{} slots",
                self.n_slots_max, self.n_slots_max
            );
        }
    }

    fn init_ptrs(cl: &mut CachedLayer) {
        let ptr = unsafe { cl.ptrs_bar.bytes_mut().as_mut_ptr() as *mut u64 };
        unsafe {
            for k in 0..3 {
                let base = cl.host_addr[k];
                let st = cl.stride[k];
                let off = k * N_EXP;
                for e in 0..N_EXP {
                    ptr.add(off + e).write_volatile(base + (e as u64) * st);
                }
            }
        }
    }

    #[inline]
    fn write_expert_ptrs(cl: &mut CachedLayer, e: usize, addrs: [u64; 3]) {
        let ptr = unsafe { cl.ptrs_bar.bytes_mut().as_mut_ptr() as *mut u64 };
        unsafe {
            ptr.add(e).write_volatile(addrs[0]);
            ptr.add(N_EXP + e).write_volatile(addrs[1]);
            ptr.add(2 * N_EXP + e).write_volatile(addrs[2]);
        }
    }

    fn pick_victim(&self, tick_start: u64) -> u16 {
        let mut best_slot = 0u16;
        let mut best_key = (u16::MAX, u64::MAX);
        for (i, &(ol, oe)) in self.owner[..self.n_slots].iter().enumerate() {
            if self.last_used[i] > tick_start {
                continue;
            }
            let f = if ol == NONE {
                0
            } else {
                self.freq[ol as usize][oe as usize]
            };
            let key = (f, self.last_used[i]);
            if key < best_key {
                best_key = key;
                best_slot = i as u16;
            }
        }
        best_slot
    }

    fn decay_freqs(&mut self) {
        for &il in &self.spilled {
            for f in &mut self.freq[il] {
                *f >>= 1;
            }
        }
    }

    /// Reads `n_ids` u32 expert indices from `ids_bar` and ensures every unique expert for
    /// `layer_idx` is cached in `pool`, DMA-ing any misses from `Heap::Host` and updating `ptrs_bar`.
    pub fn ensure(&mut self, gpu: &Gpu, layer_idx: usize, n_ids: usize) -> Result<()> {
        let t_lk = Instant::now();
        self.stats.ensure_calls += 1;
        if self.stats.ensure_calls.is_multiple_of(4096) {
            self.decay_freqs();
        }
        let mut seen = [0u64; 4];
        let mut uniq = [0u16; 32];
        let mut n_uniq = 0usize;
        let ids_ptr = unsafe { self.ids_bar.bytes_mut().as_ptr() as *const u32 };
        for i in 0..n_ids {
            let e = unsafe { ids_ptr.add(i).read_volatile() } as usize;
            if e < N_EXP {
                let w = e >> 6;
                let bit = 1u64 << (e & 63);
                if (seen[w] & bit) == 0 {
                    seen[w] |= bit;
                    uniq[n_uniq] = e as u16;
                    n_uniq += 1;
                }
            }
        }

        let tick_start = self.tick;
        let mut miss_experts = [0u16; 32];
        let mut n_miss_exp = 0usize;
        // Pass 1: process all hits first so active experts cannot be evicted in this round.
        for &e in &uniq[..n_uniq] {
            self.tick += 1;
            let t = self.tick;
            self.freq[layer_idx][e as usize] = self.freq[layer_idx][e as usize].saturating_add(1);
            let s = self.slot_of[layer_idx][e as usize];
            if s != NONE {
                self.stats.hits += 1;
                if layer_idx < 40 {
                    self.stats.layer_hits[layer_idx] += 1;
                }
                self.last_used[s as usize] = t;
            } else {
                self.stats.misses += 1;
                if layer_idx < 40 {
                    self.stats.layer_misses[layer_idx] += 1;
                }
                miss_experts[n_miss_exp] = e;
                n_miss_exp += 1;
                let mut log = self.miss_ids.borrow_mut();
                if log.len() < 512 {
                    log.push((layer_idx as u8, e));
                }
            }
        }

        // Pass 2: allocate or evict victims (skipping slots touched >= tick_start).
        let mut misses = [(0u16, 0u16); 32];
        for (idx, &e) in miss_experts[..n_miss_exp].iter().enumerate() {
            self.tick += 1;
            let t = self.tick;
            let slot = if self.filled < self.n_slots {
                let s = self.filled as u16;
                self.filled += 1;
                s
            } else {
                self.pick_victim(tick_start)
            };
            let (old_l, old_e) = self.owner[slot as usize];
            if old_l != NONE {
                self.slot_of[old_l as usize][old_e as usize] = NONE;
                let old_cl = self.layers[old_l as usize].as_mut().unwrap();
                let oe = old_e as u64;
                Self::write_expert_ptrs(
                    old_cl,
                    old_e as usize,
                    [
                        old_cl.host_addr[0] + oe * old_cl.stride[0],
                        old_cl.host_addr[1] + oe * old_cl.stride[1],
                        old_cl.host_addr[2] + oe * old_cl.stride[2],
                    ],
                );
            }
            self.owner[slot as usize] = (layer_idx as u16, e);
            self.slot_of[layer_idx][e as usize] = slot;
            self.last_used[slot as usize] = t;

            let (_, _, dst_base) = self.slot_dst(slot as u64);
            let cl = self.layers[layer_idx].as_mut().unwrap();
            Self::write_expert_ptrs(
                cl,
                e as usize,
                [dst_base, dst_base + self.up_off, dst_base + self.down_off],
            );
            misses[idx] = (e, slot);
        }
        let n_miss = n_miss_exp;
        self.stats.lookup_s += t_lk.elapsed().as_secs_f64();

        if n_miss > 0 {
            let t_dma = Instant::now();
            self.stats.miss_runs += 1;
            let cl = self.layers[layer_idx].as_ref().unwrap();
            let offs = [0u64, self.up_off, self.down_off];
            // XT29: a miss may live in the pool or in the scratch extension.
            let dsts: Vec<(vk::Buffer, u64)> = misses[..n_miss]
                .iter()
                .map(|&(_, slot)| {
                    let (b, off, _) = self.slot_dst(slot as u64);
                    (b, off)
                })
                .collect();
            let exp_bytes = cl.stride[0] + cl.stride[1] + cl.stride[2];
            self.stats.dma_bytes += (n_miss as u64) * exp_bytes;
            gpu.run_reusable(&self.copy_cmd, |r| {
                r.cat = gpu::DmaCat::Moe; // XT39 ledger (per-miss path)
                for (i, &(e, _)) in misses[..n_miss].iter().enumerate() {
                    let (buf, dst_base) = dsts[i];
                    let eu = e as u64;
                    for k in 0..3 {
                        let sz = cl.stride[k];
                        r.copy_raw(
                            cl.host_buf[k],
                            cl.host_off[k] + eu * sz,
                            buf,
                            dst_base + offs[k],
                            sz,
                        );
                    }
                }
                r.barrier();
            })?;
            self.stats.dma_s += t_dma.elapsed().as_secs_f64();
        }
        Ok(())
    }
    /// XT31 (`MOE_PRELOAD=1`): fold one prefill chunk's harvested routing ids into the profile.
    /// `n_real` = real tokens in the chunk (padding rows are not copied), `n_rows` = accumulator
    /// rows written this chunk (the PF_LAYERS-filtered spilled count). Called after the chunk's
    /// compute wait, so the GPU is done writing the accumulator (Bar/Host heaps are coherent).
    pub(crate) fn harvest_fold(&mut self, n_real: u32, n_rows: usize) {
        if self.ids_acc.is_none() {
            return;
        }
        let base = unsafe { self.ids_acc.as_mut().unwrap().bytes_mut().as_ptr() as *const u32 };
        let row_u32 = (self.ids_acc_stride / 4) as usize;
        for i in 0..n_rows.min(self.profile.len()) {
            let row =
                unsafe { std::slice::from_raw_parts(base.add(i * row_u32), n_real as usize * 8) };
            for &id in row {
                let e = id as usize;
                if e < N_EXP {
                    self.profile[i][e] = self.profile[i][e].saturating_add(1);
                }
            }
        }
    }

    /// XT31 (`MOE_PRELOAD=1`): bulk-DMA the top-K profiled experts of each non-resident spilled
    /// layer into free slots, so decode starts warm instead of paying `ensure()` misses spread over
    /// the first rounds. One reusable DMA command; experts that already hold a slot (ring-keep
    /// registrations under `PF_LAYERS`, tail quiet steps) are skipped. Freq is seeded from the
    /// profile count (saturating), so LRU treats them as proven-hot and ages them via the usual
    /// 4096-ensure halving. The profile persists across requests by design (session prior).
    pub(crate) fn preload(&mut self, gpu: &Gpu) -> Result<()> {
        if !preload_on() || self.ids_acc.is_none() {
            return Ok(());
        }
        let (_, n_ring) = self.prefill_ring_info();
        let resident = if ring_keep() && self.kv_planes_bytes == 0 {
            n_ring.min(self.spilled.len())
        } else {
            0
        };
        let n_targets = self.spilled.len().saturating_sub(resident);
        if n_targets == 0 {
            return Ok(());
        }
        let k_req = preload_topk();
        let free = self.n_slots.saturating_sub(self.filled);
        let k = (free / n_targets).min(k_req);
        if k == 0 {
            return Ok(());
        }
        // Fully resolved copy jobs: (src buf, src off, dst buf, dst off, size).
        let mut jobs: Vec<(vk::Buffer, u64, vk::Buffer, u64, u64)> = Vec::new();
        let mut dma_bytes = 0u64;
        let mut n_assigned = 0usize;
        let mut targets_done: Vec<usize> = Vec::new();
        let tick_start = self.tick;
        for ti in 0..n_targets {
            let il = self.spilled[ti];
            let mut order: Vec<(usize, u32)> = self.profile[ti]
                .iter()
                .copied()
                .enumerate()
                .filter(|&(_, c)| c > 0)
                .collect();
            order.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            order.truncate(k);
            if order.is_empty() {
                continue;
            }
            let (hb, ho, st) = {
                let cl = self.layers[il].as_ref().unwrap();
                (cl.host_buf, cl.host_off, cl.stride)
            };
            for &(e, cnt) in &order {
                if self.slot_of[il][e] != NONE {
                    continue; // already resident (ring-keep or a tail step)
                }
                self.tick += 1;
                let t = self.tick;
                let slot = if self.filled < self.n_slots {
                    let s = self.filled as u16;
                    self.filled += 1;
                    s
                } else {
                    self.pick_victim(tick_start)
                };
                let (old_l, old_e) = self.owner[slot as usize];
                if old_l != NONE {
                    self.slot_of[old_l as usize][old_e as usize] = NONE;
                    let old_cl = self.layers[old_l as usize].as_mut().unwrap();
                    let oe = old_e as u64;
                    Self::write_expert_ptrs(
                        old_cl,
                        old_e as usize,
                        [
                            old_cl.host_addr[0] + oe * old_cl.stride[0],
                            old_cl.host_addr[1] + oe * old_cl.stride[1],
                            old_cl.host_addr[2] + oe * old_cl.stride[2],
                        ],
                    );
                }
                self.owner[slot as usize] = (il as u16, e as u16);
                self.slot_of[il][e] = slot;
                self.last_used[slot as usize] = t;
                let (dbuf, doff, dst_base) = self.slot_dst(slot as u64);
                {
                    let cl = self.layers[il].as_mut().unwrap();
                    Self::write_expert_ptrs(
                        cl,
                        e,
                        [dst_base, dst_base + self.up_off, dst_base + self.down_off],
                    );
                }
                self.freq[il][e] = self.freq[il][e].max(cnt.min(u16::MAX as u32) as u16);
                let offs = [0u64, self.up_off, self.down_off];
                for m in 0..3 {
                    jobs.push((hb[m], ho[m] + e as u64 * st[m], dbuf, doff + offs[m], st[m]));
                }
                dma_bytes += st[0] + st[1] + st[2];
                n_assigned += 1;
            }
            targets_done.push(il);
        }
        if jobs.is_empty() {
            return Ok(());
        }
        let t_dma = Instant::now();
        self.stats.miss_runs += 1;
        self.stats.dma_bytes += dma_bytes;
        gpu.run_reusable(&self.copy_cmd, |r| {
            r.cat = gpu::DmaCat::Moe; // XT39 ledger
            for &(sb, so, db, doff, sz) in &jobs {
                r.copy_raw(sb, so, db, doff, sz);
            }
            r.barrier();
        })?;
        self.stats.dma_s += t_dma.elapsed().as_secs_f64();
        if !self.preload_logged {
            self.preload_logged = true;
            let mut parts = String::new();
            for &il in &targets_done {
                let ti = match self.spilled.iter().position(|&x| x == il) {
                    Some(t) => t,
                    None => continue,
                };
                let prof = &self.profile[ti];
                let total: u64 = prof.iter().map(|&c| c as u64).sum();
                let nz = prof.iter().filter(|&&c| c > 0).count();
                let mut idx: Vec<(u32, usize)> = prof
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(i, c)| (c, i))
                    .collect();
                idx.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                let top: Vec<String> = idx
                    .iter()
                    .take(64)
                    .map(|&(c, i)| format!("{}x{}", i, c))
                    .collect();
                parts.push_str(&format!(
                    " | L{} tot={} nz={} top[{}]",
                    il,
                    total,
                    nz,
                    top.join(",")
                ));
            }
            eprintln!(
                "MOE_PRELOAD: {} slots across layers {:?} (top-K={}, {:.1} MiB, seeded from the prefill routing profile){}",
                n_assigned,
                targets_done,
                k,
                dma_bytes as f64 / (1024.0 * 1024.0),
                parts
            );
        }
        Ok(())
    }

    /// (buffer handle, offset within it, device address) of a slot's first byte. XT29: slots at or
    /// past `ext_n_pool` live in the borrowed scratch extension instead of `pool`.
    fn slot_dst(&self, slot: u64) -> (vk::Buffer, u64, u64) {
        if (slot as usize) < self.ext_n_pool {
            let off = slot * self.slot_bytes;
            (self.pool.buf, off, self.pool.addr + off)
        } else {
            let k = slot - self.ext_n_pool as u64;
            let ext = self.ext_buf.expect("extension slot without attach");
            if (k as usize) < self.ext_a_n {
                let off = k * self.slot_bytes;
                (ext, off, self.ext_base + off)
            } else if (k as usize) < self.ext_a_n + self.ext_b_n {
                let k2 = k - self.ext_a_n as u64;
                let off = self.ext_b_off + k2 * self.slot_bytes;
                (ext, off, self.ext_b_base + k2 * self.slot_bytes)
            } else {
                // XT37 window C: residual region; reached only after pool+A+B fill.
                let k3 = k - (self.ext_a_n + self.ext_b_n) as u64;
                let off = self.ext_c_off + k3 * self.slot_bytes;
                (ext, off, self.ext_c_base + k3 * self.slot_bytes)
            }
        }
    }

    /// XT29 (`MOE_SCRATCH_POOL=1`): extend the slot space over two ranges of a foreign buffer (the
    /// prefill scratch) — A `[off_a, off_a+bytes_a)` (the leading xn/partials window) and B
    /// `[off_b, off_b+bytes_b)` (the dead fam head between residual and the planes tail). Window A's
    /// offset must be slot-aligned (the caller passes 0); window B's start is rounded UP to the next
    /// slot multiple and its byte count shrinks by the slack (XT33), so neither range can start inside
    /// a preceding region's tail. The host copies stay authoritative,
    /// so [`Self::invalidate_extra`] can drop every extension slot wholesale before the buffer is
    /// clobbered. No-op when already attached or when the two ranges fit fewer than 32 slots. If
    /// the build-time feasibility check failed (planes stayed in the pool tail), `set_kv_active`
    /// still shrinks to `n_slots_deep`, which excludes the extension — safe, just silently lossy.
    /// XT37 (default ON since 2026-12-11; opt out with `MOE_EXT_C=0`): activate window C — the residual region as extension
    /// slots. Route (a) fill-order safety; hardening route (b) (explicit handoff copy) in
    /// 7900xt_todo.md XT37 (documented hardening path; adoption verified empirically).
    fn ext_c_on() -> bool {
        !std::env::var("MOE_EXT_C").is_ok_and(|x| x == "0")
    }

    pub(crate) fn attach(
        &mut self,
        buf: &Buffer,
        off_a: u64,
        bytes_a: u64,
        off_b: u64,
        bytes_b: u64,
    ) {
        if self.ext_buf.is_some() {
            return;
        }
        // XT33: window B's start rounds UP to the next slot multiple. Flooring placed B slot 0 up to
        // one slot inside the residual region's capacity tail (latent overlap — masked because prompts
        // rarely end at a chunk multiple and B slots are only reached after A fills). Rounding up costs
        // <1 slot; `bytes_b` shrinks by the slack so the top end stays ≤ planes_start. Window A: the
        // sole caller passes off_a = 0 and `slot_dst`'s A branch ignores off_a, so no rounding applies
        // there — the assert documents that invariant.
        debug_assert_eq!(
            off_a % self.slot_bytes,
            0,
            "window A offset must be slot-aligned"
        );
        let off_b_up = off_b.next_multiple_of(self.slot_bytes);
        let bytes_b = bytes_b.saturating_sub(off_b_up - off_b);
        let off_b = off_b_up;
        let na = (bytes_a / self.slot_bytes) as usize;
        let nb = (bytes_b / self.slot_bytes) as usize;
        // XT37 (default ON): window C = the residual region itself, `[off_a+bytes_a, off_b)`
        // — the gap between A and B. Dead during decode after the round-1 `HSrc::Chunk`
        // handoff, while C indices are only reached after pool+A+B fill (sequential allocator):
        // route (a) fill-order safety. `invalidate_extra` covers C for free.
        let off_c = off_a + bytes_a;
        let nc = if Self::ext_c_on() {
            (off_b.saturating_sub(off_c) / self.slot_bytes) as usize
        } else {
            0
        };
        if na + nb + nc < 32 {
            return;
        }
        let extra = na + nb + nc;
        self.owner.resize(self.n_slots_max + extra, (NONE, NONE));
        self.last_used.resize(self.n_slots_max + extra, 0);
        self.ext_buf = Some(buf.buf);
        self.ext_base = buf.addr + (off_a / self.slot_bytes) * self.slot_bytes;
        self.ext_a_n = na;
        self.ext_b_off = off_b;
        self.ext_b_base = buf.addr + off_b;
        self.ext_b_n = nb;
        self.ext_c_off = off_c;
        self.ext_c_base = buf.addr + off_c;
        self.ext_c_n = nc;
        self.ext_n_pool = self.n_slots_max;
        self.n_slots_max += extra;
        self.n_slots = self.n_slots_max;
        eprintln!(
            "MOE_SCRATCH_POOL: +{} extension slots (A {} slots/{:.1} MiB @ 0x{:x}; B {} slots/{:.1} MiB @ 0x{:x}); {} slots total, ring {}",
            extra,
            na,
            (na as u64 * self.slot_bytes) as f64 / (1024.0 * 1024.0),
            self.ext_base,
            nb,
            (nb as u64 * self.slot_bytes) as f64 / (1024.0 * 1024.0),
            self.ext_b_base,
            self.n_slots_max,
            self.prefill_ring_info().1
        );
        if nc > 0 {
            eprintln!(
                "MOE_EXT_C: +{} slots ({:.1} MiB @ 0x{:x}) — residual region as window C (fill-order gated: reached only after pool+A+B; invalidated at prefill entry)",
                nc,
                (nc as u64 * self.slot_bytes) as f64 / (1024.0 * 1024.0),
                self.ext_c_base
            );
        }
    }

    pub(crate) fn ext_attached(&self) -> bool {
        self.ext_buf.is_some()
    }

    /// XT29: drop every cached expert that lives in the scratch extension — the buffer is about to
    /// be clobbered by prefill compute or the vision tower. Host copies stay authoritative, so the
    /// experts are simply re-DMA'd on their next miss; `filled` rewinds to the pool boundary so the
    /// extension refills before any main-pool victim is picked.
    pub(crate) fn invalidate_extra(&mut self) {
        if self.ext_buf.is_none() {
            return;
        }
        for s in self.ext_n_pool..self.n_slots_max {
            let (old_l, old_e) = self.owner[s];
            if old_l != NONE {
                self.slot_of[old_l as usize][old_e as usize] = NONE;
                let old_cl = self.layers[old_l as usize].as_mut().unwrap();
                let oe = old_e as u64;
                Self::write_expert_ptrs(
                    old_cl,
                    old_e as usize,
                    [
                        old_cl.host_addr[0] + oe * old_cl.stride[0],
                        old_cl.host_addr[1] + oe * old_cl.stride[1],
                        old_cl.host_addr[2] + oe * old_cl.stride[2],
                    ],
                );
                self.owner[s] = (NONE, NONE);
                self.last_used[s] = 0;
            }
        }
        self.filled = self.filled.min(self.ext_n_pool);
    }

    /// Removes and returns the missed `(layer, expert)` IDs accumulated since the last call
    /// (XT8 locality probe; capped between snapshots).
    pub fn take_miss_ids(&self) -> Vec<(u8, u16)> {
        std::mem::take(&mut *self.miss_ids.borrow_mut())
    }

    pub(crate) fn pool_buf(&self) -> &Buffer {
        &self.pool
    }

    pub(crate) fn pool_size(&self) -> u64 {
        self.pool.size
    }

    /// Returns `(layer_bytes, n_ring)` for borrowing `self.pool` as a 1- or 2-slot prefill ring.
    pub(crate) fn prefill_ring_info(&self) -> (u64, usize) {
        let Some(&first) = self.spilled.first() else {
            return (0, 0);
        };
        let cl = self.layers[first].as_ref().unwrap();
        // XT30: the slot-layout ring spans exactly 256 pool slots per layer; that is at most one
        // 256 B pad larger than the matrix-major `layer_bytes` (256*x is always 256-aligned).
        let layer_bytes = if ring_keep() {
            N_EXPERT * self.slot_bytes
        } else {
            (N_EXPERT * cl.stride[0]).next_multiple_of(256)
                + (N_EXPERT * cl.stride[1]).next_multiple_of(256)
                + (N_EXPERT * cl.stride[2]).next_multiple_of(256)
        };
        let usable = if self.kv_active {
            self.pool.size.saturating_sub(self.kv_planes_bytes)
        } else {
            self.pool.size
        };
        let mut n_ring = if usable >= 2 * layer_bytes {
            2
        } else if usable >= layer_bytes {
            1
        } else {
            0
        };
        // XT28 experiment: the prefill scratch is aliased out of this pool past the ring zone, so
        // the ring can never use more than one slot (two would overlap the scratch region).
        if unify_arena() {
            n_ring = n_ring.min(1);
        }
        (layer_bytes, n_ring)
    }

    pub(crate) fn ring_moe_w(&self, layer_idx: usize, slot: usize, orig: &MoeW) -> MoeW {
        let mut w = *orig;
        if ring_keep() {
            // XT30: slot-layout ring — expert e of ring slot `slot` lives at pool slot
            // slot*256+e (gate@+0, up@+up_off, down@+down_off), so the decode slot stride
            // addresses all three matrices.
            let base = self.pool.addr + (slot as u64) * N_EXPERT * self.slot_bytes;
            w.gate.addr = base;
            w.gate.stride = self.slot_bytes;
            w.up.addr = base + self.up_off;
            w.up.stride = self.slot_bytes;
            w.down.addr = base + self.down_off;
            w.down.stride = self.slot_bytes;
            return w;
        }
        let (layer_bytes, _) = self.prefill_ring_info();
        let cl = self.layers[layer_idx].as_ref().unwrap();
        let base = self.pool.addr + (slot as u64) * layer_bytes;
        let g_sz = (N_EXPERT * cl.stride[0]).next_multiple_of(256);
        let u_sz = (N_EXPERT * cl.stride[1]).next_multiple_of(256);
        w.gate.addr = base;
        w.gate.stride = cl.stride[0];
        w.up.addr = base + g_sz;
        w.up.stride = cl.stride[1];
        w.down.addr = base + g_sz + u_sz;
        w.down.stride = cl.stride[2];
        w
    }

    pub(crate) fn record_ring_copy(&self, r: &mut Recorder<'_>, layer_idx: usize, slot: usize) {
        let cl = self.layers[layer_idx].as_ref().unwrap();
        if ring_keep() {
            // XT30: copy in decode slot layout — expert e of ring slot `slot` lands at pool slot
            // slot*256+e. 768 small copies per layer instead of 3 bulk ones; same bytes, same
            // dma/comp semaphore overlap.
            let dst0 = (slot as u64) * N_EXPERT * self.slot_bytes;
            let offs = [0u64, self.up_off, self.down_off];
            for e in 0..N_EXP {
                for k in 0..3 {
                    r.copy_raw(
                        cl.host_buf[k],
                        cl.host_off[k] + (e as u64) * cl.stride[k],
                        self.pool.buf,
                        dst0 + (e as u64) * self.slot_bytes + offs[k],
                        cl.stride[k],
                    );
                }
            }
            r.barrier();
            return;
        }
        let (layer_bytes, _) = self.prefill_ring_info();
        let dst_base = (slot as u64) * layer_bytes;
        let g_sz = (N_EXPERT * cl.stride[0]).next_multiple_of(256);
        let u_sz = (N_EXPERT * cl.stride[1]).next_multiple_of(256);
        let dst_offs = [0u64, g_sz, g_sz + u_sz];
        for k in 0..3 {
            r.copy_raw(
                cl.host_buf[k],
                cl.host_off[k],
                self.pool.buf,
                dst_base + dst_offs[k],
                N_EXPERT * cl.stride[k],
            );
        }
        r.barrier();
    }

    pub(crate) fn reset_after_prefill(&mut self) {
        // XT30 (`MOE_RING_KEEP=1`, requires `MOE_SCRATCH_POOL=1`): the ring copies are already in
        // decode slot layout, so the last `n_ring` spilled layers can stay registered as resident
        // cache slots instead of being discarded. Registration needs the pool tail free of KV
        // planes (feasible SP geometry); the infeasible edge falls back to the wipe.
        let (_, n_ring) = self.prefill_ring_info();
        // XT30 review: mirror run_prefill_ring's PF_LAYERS truncation — only layers below the debug
        // cap were ring-copied, so only those may be registered; an empty kept list means the ring
        // path fell back to record_prefill and nothing is resident.
        let n_layers = std::env::var("PF_LAYERS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(N_LAYER);
        let kept: Vec<usize> = self
            .spilled
            .iter()
            .copied()
            .filter(|&il| il < n_layers)
            .collect();
        if ring_keep() && self.kv_planes_bytes == 0 && n_ring >= 1 && !kept.is_empty() {
            self.filled = 0;
            self.owner.fill((NONE, NONE));
            for &il in &self.spilled {
                self.slot_of[il].fill(NONE);
                let cl = self.layers[il].as_mut().unwrap();
                Self::init_ptrs(cl);
            }
            let keep_from = kept.len().saturating_sub(n_ring);
            let n_reg = kept.len() - keep_from;
            debug_assert!(n_reg * N_EXP <= self.n_slots_max);
            for (k, &il) in kept[keep_from..].iter().enumerate() {
                let r = (keep_from + k) % n_ring;
                let cl = self.layers[il].as_mut().unwrap();
                for e in 0..N_EXP {
                    let slot = (r * N_EXP + e) as u16;
                    self.owner[slot as usize] = (il as u16, e as u16);
                    self.slot_of[il][e] = slot;
                    self.last_used[slot as usize] = self.tick;
                    // Seeded hot so bump-allocator victims (freq 0) lose to them first, but still
                    // evictable once real decode traffic out-freqs the seed.
                    self.freq[il][e] = RING_KEEP_FREQ;
                    let dst = self.pool.addr + (slot as u64) * self.slot_bytes;
                    Self::write_expert_ptrs(cl, e, [dst, dst + self.up_off, dst + self.down_off]);
                }
            }
            // Registered ring slots are contiguous [0, n_reg*256); the bump allocator resumes past them.
            self.filled = n_reg * N_EXP;
            if !self.ring_keep_logged {
                self.ring_keep_logged = true;
                eprintln!(
                    "MOE_RING_KEEP: {} resident slots registered (layers {:?}, ring {}, freq seed {})",
                    n_reg * N_EXP,
                    &kept[keep_from..],
                    n_ring,
                    RING_KEEP_FREQ
                );
            }
            return;
        }
        self.filled = 0;
        self.owner.fill((NONE, NONE));
        for &il in &self.spilled {
            self.slot_of[il].fill(NONE);
            let cl = self.layers[il].as_mut().unwrap();
            Self::init_ptrs(cl);
        }
    }

    pub fn destroy(self, gpu: &Gpu) {
        gpu.destroy_reusable(self.copy_cmd);
        gpu.free(self.pool);
        gpu.free(self.ids_bar);
        if let Some(b) = self.ids_acc {
            gpu.free(b);
        }
        for cl in self.layers.into_iter().flatten() {
            gpu.free(cl.ptrs_bar);
        }
    }
}
