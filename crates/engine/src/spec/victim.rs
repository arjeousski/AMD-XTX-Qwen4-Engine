//! XT85: park victim retry — when the host cap refuses a live sequence's park,
//! free cold shelf data (thin checkpoints first, then evict whole entries) so the
//! current session takes precedence. Gated by `MOE_PARK_VICTIM_RETRY=1` in the
//! refusal path of [`super::session`]; default off (refusals behave as before).

use super::*;

impl Session {
    /// XT85 (`MOE_PARK_VICTIM_RETRY=1`): free cold shelf data so a live sequence
    /// refused at the host cap takes precedence instead of being lost. Victims are
    /// shelved entries only — oldest (`used`) first, the returning sequence (`keep`)
    /// exempt. XT85-#2/#5: fates are planned up front with PHYSICAL accounting (see
    /// [`plan_victim_fates`]) — thin unprotected checkpoints first (preserving KV
    /// resumability), evict whole entries only when thinning cannot reach the
    /// shortfall, credit an eviction with its slot buffers plus only those pages whose
    /// refs drop to 0 (shared pages free nothing while another referrer lives; the seq
    /// Vec is plain host malloc the ledger never tracked), and never thin an entry the
    /// eviction walk will remove. Returns the planned physical freed bytes: below
    /// `short` (or zero when planning found the rescue futile) the caller's gate keeps
    /// the original refusal — under-crediting is therefore safe, and over-freeing stays
    /// bounded to one entry past the goal.
    pub(super) fn free_victims(
        &mut self,
        dec: &mut Decoder,
        st: &mut Stats,
        short: u64,
        keep: Option<u64>,
    ) -> u64 {
        // Candidates in used order (oldest first), exempt entries excluded.
        let mut cand: Vec<usize> = (0..self.shelf.len()).collect();
        cand.retain(|&i| Some(self.shelf[i].used) != keep);
        cand.sort_by_key(|&i| self.shelf[i].used);
        // Per-candidate planning inputs. Slot bytes = Parked::bytes() - page_bytes
        // (the private `slots` vec's buffer sizes); thinnable = unprotected ckpts.
        let mut thinnable = Vec::with_capacity(cand.len());
        let mut slots = Vec::with_capacity(cand.len());
        let mut pages: Vec<Vec<usize>> = Vec::with_capacity(cand.len());
        for &i in &cand {
            let e = &self.shelf[i];
            let protected = e.marks.keep_lens(e.seq.len());
            let n_drop =
                e.p.checkpoints()
                    .iter()
                    .filter(|l| !protected.contains(l))
                    .count();
            thinnable.push(dec.checkpoint_bytes() * n_drop as u64);
            slots.push(e.p.bytes().saturating_sub(e.p.page_bytes));
            pages.push(e.p.pages.clone());
        }
        let Some(plan) = plan_victim_fates(
            &thinnable,
            &slots,
            &pages,
            &|id: usize| dec.page_ref_size(id),
            short,
        ) else {
            // XT85-R3 (generalized to physical accounting): even evicting everything
            // cannot reach the shortfall — freeing would destroy cold data for a
            // refusal that stands either way.
            eprintln!(
                "shelf: victim retry skipped — freeable below short {short} B (futile; refusal stands)"
            );
            return 0;
        };
        let mut freed = 0u64;
        // Phase 1 — thin the planned entries (no removals; shelf indices stay valid).
        for &pos in &plan.thin {
            let entry = &mut self.shelf[cand[pos]];
            let protected = entry.marks.keep_lens(entry.seq.len());
            let drop: Vec<u32> = entry
                .p
                .checkpoints()
                .into_iter()
                .filter(|l| !protected.contains(l))
                .collect();
            if drop.is_empty() {
                continue;
            }
            freed += dec.checkpoint_bytes() * drop.len() as u64;
            dec.park_thin(&mut entry.p, &drop);
            st.thinned += drop.len();
        }
        // Phase 2 — evict the planned entries, descending shelf index so each removal
        // leaves the lower ones valid (eviction_removal_order).
        let gone: Vec<usize> = plan.evict.iter().map(|&pos| cand[pos]).collect();
        for i in eviction_removal_order(&gone) {
            self.evict(dec, st, i, "victim_retry");
        }
        freed += plan.evict_freed;
        if freed > 0 {
            eprintln!(
                "shelf: victim retry freed ~{freed} B (short {short} B) for the live sequence, shelf {} seqs",
                self.shelf.len()
            );
        }
        freed
    }
}

/// XT85-#2/#5: planned victim fates — positions into the candidate arrays (used order,
/// exempt entries already excluded by the caller), mutually exclusive; `evict_freed` is
/// the planned physical credit of the eviction set (slot buffers + pages whose refs drop
/// to 0).
struct VictimPlan {
    thin: Vec<usize>,
    evict: Vec<usize>,
    evict_freed: u64,
}

/// XT85-#2/#5: pure victim-fate planner with physical accounting. Preference is unchanged
/// from the original two-phase design: thin oldest-first while thinning alone can reach
/// `short` (it preserves KV resumability); only when it cannot, walk oldest-first evicting
/// until the total reaches `short`, crediting each eviction with its full slot buffers plus
/// only those pages whose refs drop to 0 — a shared page frees nothing while another
/// referrer lives, and the seq Vec is plain host malloc the host ledger never tracked. The
/// walk stops at the FIRST crossing because extending it never decreases the total
/// (slots >= thinnable per entry), so the evict set is minimal; entries in it are
/// deliberately NOT thinned (#5 — their checkpoints die with the entry, and thinning them
/// was wasted work plus `st.thinned` inflation). Returns None when even evicting every
/// candidate cannot reach `short`: freeing would be futile (the refusal stands either way),
/// so nothing is destroyed (XT85-R3's guarantee, now on physical accounting).
fn plan_victim_fates(
    thinnable: &[u64],
    slots: &[u64],
    pages: &[Vec<usize>],
    page_ref_size: &dyn Fn(usize) -> Option<(u32, u64)>,
    short: u64,
) -> Option<VictimPlan> {
    let n = thinnable.len();
    assert_eq!(slots.len(), n);
    assert_eq!(pages.len(), n);
    // Thinning alone first — the cheap phase, preserving everything else.
    let total_thinnable: u64 = thinnable.iter().sum();
    if total_thinnable >= short {
        let mut freed = 0u64;
        let mut thin = Vec::new();
        for i in 0..n {
            if freed >= short {
                break;
            }
            thin.push(i);
            freed += thinnable[i];
        }
        return Some(VictimPlan {
            thin,
            evict: Vec::new(),
            evict_freed: 0,
        });
    }
    // Virtual refcounts seeded from the store's current refs: a page contributes only
    // when its LAST referrer is evicted. Refs held by exempt or resident sequences keep
    // a page above zero forever — correctly never credited.
    let mut vrefs: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
    for pgs in pages {
        for &id in pgs {
            vrefs
                .entry(id)
                .or_insert_with(|| page_ref_size(id).map(|(refs, _)| refs).unwrap_or(0));
        }
    }
    // Suffix sums of thinnable: if the walk stops after position k, every later candidate
    // is thinned in phase 1 instead.
    let mut suff: Vec<u64> = vec![0; n + 1];
    for i in (0..n).rev() {
        suff[i] = suff[i + 1] + thinnable[i];
    }
    let mut prefix = 0u64;
    let mut evict_freed = 0u64;
    let mut evict = Vec::new();
    for i in 0..n {
        let mut contrib = slots[i];
        for &id in &pages[i] {
            let r = vrefs.get(&id).copied().unwrap_or(0);
            if r == 1 {
                contrib += page_ref_size(id).map(|(_, s)| s).unwrap_or(0);
            }
            vrefs.insert(id, r.saturating_sub(1));
        }
        prefix += contrib;
        evict_freed += contrib;
        evict.push(i);
        if prefix + suff[evict.len()] >= short {
            let thin: Vec<usize> = (evict.len()..n).collect();
            return Some(VictimPlan {
                thin,
                evict,
                evict_freed,
            });
        }
    }
    // Evicting every candidate still falls short — futile; destroy nothing.
    None
}

/// XT85 regression guard: victim indices are collected in `used` order (oldest first), which is
/// generally NOT index order. Removals must proceed in descending *index* order so each
/// `remove(i)` leaves the lower indices valid — removing in reverse used-order indexed stale
/// positions and panicked in `shelf.rs` evict ("len 3 but the index is 3", 2026-12-16).
fn eviction_removal_order(gone: &[usize]) -> Vec<usize> {
    let mut order = gone.to_vec();
    order.sort_unstable();
    order.reverse();
    order
}

#[cfg(test)]
mod tests {
    #[test]
    fn victim_removal_is_descending_index_never_oob() {
        // Victim shelf-indices collected in used-order (oldest first) — deliberately NOT index
        // order: the exact shape that triggered the crash.
        let gone_used_order = [2usize, 0, 3, 1];

        let order = super::eviction_removal_order(&gone_used_order);
        assert_eq!(
            order,
            vec![3usize, 2, 1, 0],
            "removals must go highest index -> lowest"
        );

        // Simulate the removals against a shelf of that length: no index may ever be >= the
        // remaining length (that is the out-of-bounds condition).
        let mut len = gone_used_order.len();
        for &i in &order {
            assert!(i < len, "stale index {i} >= shelf len {len} (OOB)");
            len -= 1;
        }

        // Counter-check: the pre-fix order (reverse of the used-order collection) WOULD have gone
        // out of bounds — so this test is meaningful, not vacuous.
        let mut buggy = gone_used_order.to_vec();
        buggy.reverse();
        let mut len2 = gone_used_order.len();
        let mut oob = false;
        for &i in &buggy {
            if i >= len2 {
                oob = true;
                break;
            }
            len2 -= 1;
        }
        assert!(
            oob,
            "pre-fix reverse-used-order should index OOB (test must be meaningful)"
        );
    }

    #[test]
    fn plan_thins_first_when_thinning_reaches_short() {
        // 3 entries, thinnable 100/100/100, short 150 -> thin the oldest two only.
        let p = super::plan_victim_fates(
            &[100, 100, 100],
            &[500, 500, 500],
            &[vec![], vec![], vec![]],
            &|_| Some((1, 0)),
            150,
        )
        .unwrap();
        assert_eq!(p.thin, vec![0, 1]);
        assert!(p.evict.is_empty());
    }

    #[test]
    fn plan_shared_page_credits_once_at_last_referrer() {
        // Two entries sharing one page (refs=2): evicting the first frees nothing of it;
        // the second drops refs to 0 and credits it exactly once. short exceeds what the
        // first entry's physical credit alone reaches, so both are evicted — and neither
        // is thinned (#5: their checkpoints die with the entry).
        let pages = vec![vec![7usize], vec![7, 8]];
        let refs = |id: usize| match id {
            7 => Some((2, 1000)),
            _ => Some((1, 400)),
        };
        let p = super::plan_victim_fates(&[300, 300], &[500, 500], &pages, &refs, 2000).unwrap();
        assert_eq!(p.evict, vec![0, 1]);
        assert!(p.thin.is_empty());
        // e0: slots only (page 7 still held by e1). e1: slots + page 7 (last ref) + page 8.
        assert_eq!(p.evict_freed, 500 + (500 + 1000 + 400));
    }

    #[test]
    fn plan_is_futile_when_physical_freeing_cannot_reach_short() {
        // Logical bytes() would claim 2x1500 (the shared page counted per entry);
        // physically only the last referrer's eviction frees it -> max physical is
        // 500 + 500 + 1000 = 2000.
        let pages = vec![vec![7usize], vec![7]];
        let refs = |_: usize| Some((2, 1000));
        // Exactly reachable: evict both.
        let p = super::plan_victim_fates(&[0, 0], &[500, 500], &pages, &refs, 2000).unwrap();
        assert_eq!(p.evict, vec![0, 1]);
        // One byte beyond: futile — nothing destroyed (R3's guarantee).
        assert!(super::plan_victim_fates(&[0, 0], &[500, 500], &pages, &refs, 2001).is_none());
    }

    #[test]
    fn plan_walk_stops_at_first_crossing() {
        // e0 alone reaches short physically -> evict only it; the walk must not continue.
        let p = super::plan_victim_fates(
            &[0, 0],
            &[2000, 500],
            &[vec![], vec![]],
            &|_| Some((1, 0)),
            1500,
        )
        .unwrap();
        assert_eq!(p.evict, vec![0]);
        assert_eq!(p.evict_freed, 2000);
    }
}
