//! VRAM budgeting (XT58): one place computes every load-time partition and the
//! derived budgets the loader and the MoE pool consume, instead of each consumer
//! re-deriving its slice from the live heap (the drift that produced the
//! bar_shared and hot-ring merge bugs).
//!
//! Partitions, sized once from `(ctx, hot, q8)`:
//! - `kv_bytes`: hot ring + pooled keys + slot headers, ×11 caches (10 trunk + 1 MTP)
//! - `pf_bytes`: prefill scratch plan (passed in: it lives in `decode`)
//! - `moe_target`: MoE pool target (`MOE_TARGET_MIB`, floored at slot planes + 840 MiB)
//! - `fixed_bytes`: fixed decoder buffers (167 MiB, see `FIXED_BYTES`)
//! - `keep`: resolved device keep (`gpu::device_keep()`, default `DEVICE_KEEP`)
//!
//! Consumers: the server load path (`reserve = max(user reserve, Budgets::total)`),
//! the weights loader's fit gate (`weight_budget`, BAR-shared accounting in
//! `shared_bar_bytes`), and `MoeCache::new` (`pool_avail`). The XT55
//! `--vram-cap-mib` applies underneath in `gpu::budget()`, so every quantity here
//! automatically reflects a simulated smaller card. The partition itself is pure
//! arithmetic from `(ctx, hot, q8)` -- the same shape upstream carries for
//! multi-card accounting (XT/XTX/R9700), with enforcement at the loader gates.

use gpu::{Gpu, Heap, Result, device_keep};

/// Fixed decoder buffers reserved at load, summed from the allocation sites
/// at serving geometry (ctx 262144, vision on, default shortlist): decode
/// scratch arena ~2.7 MiB + verify-window scratch ~10.8 + GDN states
/// 30 x 2,195,456 B = 62.8 + GDN/PLE commit stores ~7.7 + draft shortlist
/// ~78.8 + step/mrope BAR ~4.1 = ~167 MiB. (The pre-XT58 estimate was
/// 175 MiB. This term feeds only the loader reserve via `total()`; pool
/// sizing reads live free heap via `pool_avail` and does not consume it.)
/// Checkpoint slots are host buffers and are not counted here.
pub const FIXED_BYTES: u64 = 167 << 20;

/// The `MOE_TARGET_MIB` env knob (MiB, default 900), read like the other knobs.
pub fn moe_target_mib() -> u64 {
    std::env::var("MOE_TARGET_MIB")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(900)
}

#[derive(Clone, Copy, Debug)]
pub struct Budgets {
    /// KV slot blocks per cache (0 = untiered); reported by the load log line.
    pub slots: u32,
    pub kv_bytes: u64,
    pub pf_bytes: u64,
    pub slot_planes_bytes: u64,
    pub moe_target: u64,
    pub fixed_bytes: u64,
    pub keep: u64,
}

impl Budgets {
    /// The load-time partition for one configuration. `moe_target_mib` is the
    /// `MOE_TARGET_MIB` value in MiB (see [`moe_target_mib`]).
    pub fn compute(ctx: u32, hot: u32, q8: bool, pf_bytes: u64, moe_target_mib: u64) -> Self {
        let slots = if hot < ctx {
            crate::attn::kv_slots(ctx, hot)
        } else {
            0
        };
        let slot_head_bytes = if slots != 0 {
            crate::attn::AttnCache::slot_head_bytes(ctx, slots) * 11
        } else {
            0
        };
        let slot_planes_bytes = if slots != 0 {
            crate::attn::AttnCache::slot_planes_bytes(q8, slots).next_multiple_of(256) * 11
        } else {
            0
        };
        let kv_bytes = crate::attn::AttnCache::bytes_hot(ctx, q8, hot) * 11 + slot_head_bytes;
        // XT29 C/E experiment: MOE_TARGET_MIB raises the MoeCache target. With KV_HOT
        // shrunk, raising it by the freed bytes keeps the reserve (and the spill set)
        // constant while the pool grows; alone it spills one more layer (zero-sum
        // reshuffle). Inert by default.
        let moe_target = (moe_target_mib << 20).max(slot_planes_bytes + (840 << 20));
        Self {
            slots,
            kv_bytes,
            pf_bytes,
            slot_planes_bytes,
            moe_target,
            fixed_bytes: FIXED_BYTES,
            keep: device_keep(),
        }
    }

    /// Everything except the weights themselves and the pool's own growth beyond
    /// the target: what the loader must keep free above the weights placement.
    pub fn total(&self) -> u64 {
        self.kv_bytes + self.pf_bytes + self.fixed_bytes + self.moe_target + self.keep
    }
}

/// The part of `bar_bytes` that draws on the *device* heap budget: on a
/// full-aperture (Resizable BAR) machine the BAR heap is the device heap, so
/// BAR placements consume the same free bytes the device plan is fitted against.
/// On split-heap machines they draw on their own heap and cost 0 here.
pub fn shared_bar_bytes(gpu: &Gpu, bar_bytes: u64) -> Result<u64> {
    Ok(
        if gpu.heap_index(Heap::Bar)? == gpu.heap_index(Heap::Device)? {
            bar_bytes
        } else {
            0
        },
    )
}

/// Device bytes available for the weights plan: live free minus the full reserve
/// and the BAR bytes that share the device heap.
pub fn weight_budget(gpu: &Gpu, reserve_total: u64, bar_shared_bytes: u64) -> Result<u64> {
    Ok(gpu
        .budget(Heap::Device)?
        .free()
        .saturating_sub(reserve_total + bar_shared_bytes))
}

/// Bytes available to the MoE pool after the prefill-scratch head reserve and
/// `DEVICE_KEEP` — `MoeCache::new`'s sizing input, computed once here.
pub fn pool_avail(gpu: &Gpu, head_reserve: u64) -> Result<u64> {
    Ok(gpu
        .budget(Heap::Device)?
        .free()
        .saturating_sub(head_reserve + device_keep()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_is_the_partition_sum() {
        let b = Budgets::compute(262144, 65536, true, 419 << 20, 900);
        assert_eq!(
            b.total(),
            b.kv_bytes + b.pf_bytes + b.fixed_bytes + b.moe_target + b.keep
        );
        assert_eq!(b.keep, device_keep());
        assert_eq!(b.fixed_bytes, FIXED_BYTES);
        assert_eq!(b.pf_bytes, 419 << 20);
    }

    #[test]
    fn moe_target_has_planes_floor() {
        let b = Budgets::compute(262144, 65536, true, 0, 1);
        assert!(b.moe_target >= b.slot_planes_bytes + (840 << 20));
        assert!(b.moe_target >= 900 << 20 || b.slot_planes_bytes + (840 << 20) < 900 << 20);
    }

    #[test]
    fn untiered_ctx_has_no_slot_planes() {
        let b = Budgets::compute(65536, 65536, true, 0, 900);
        assert_eq!(b.slot_planes_bytes, 0);
        assert_eq!(b.moe_target, 900 << 20);
    }

    #[test]
    fn tiered_ring_grows_with_hot() {
        let small = Budgets::compute(262144, 65536, true, 0, 900);
        let big = Budgets::compute(262144, 131072, true, 0, 900);
        assert!(small.slots > 0);
        assert!(big.kv_bytes > small.kv_bytes);
        assert!(big.total() > small.total());
    }

    #[test]
    fn q8_ring_is_smaller_than_f16() {
        let q8 = Budgets::compute(262144, 65536, true, 0, 900);
        let f16 = Budgets::compute(262144, 65536, false, 0, 900);
        assert!(q8.kv_bytes < f16.kv_bytes);
    }
}
