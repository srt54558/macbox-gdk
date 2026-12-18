//! One limit for all loops of a nest together, next to [`LOOP_LIMIT`] for each.

use super::*;

/// Loops inside a loop multiply, so [`LOOP_LIMIT`] alone lets three of them
/// run 2^42 times, which never ends. All iterations of a nest together, each
/// loop's counted, stop at this many times the limit of one loop: from then on
/// every loop of the nest is left at its next round.
const TOTAL_LOOP_FACTOR: u32 = 4;

impl Lower<'_> {
    /// Gives every block of a loop that holds another loop the count of the
    /// nest's iterations so far (`total`). Only a back edge adds to it, so a
    /// block with one way in has its predecessor's. `order`: reverse postorder.
    pub(super) fn count_nests(&mut self, order: &[usize]) {
        let blocks = &self.x.p.blocks;
        let mut nest = vec![false; blocks.len()];
        for &header in self.counters.keys() {
            // The natural loop: what reaches a latch without the header.
            let mut body = vec![false; blocks.len()];
            body[header] = true;
            let mut work: Vec<usize> = blocks[header]
                .preds
                .iter()
                .copied()
                .filter(|&q| self.block[q].is_some() && self.rpo[header] <= self.rpo[q])
                .collect();
            while let Some(b) = work.pop() {
                if !std::mem::replace(&mut body[b], true) {
                    work.extend(blocks[b].preds.iter().copied().filter(|&q| self.block[q].is_some()));
                }
            }
            if self.counters.keys().any(|&h| h != header && body[h]) {
                nest.iter_mut().zip(&body).for_each(|(n, &b)| *n |= b);
            }
        }
        for &b in order.iter().filter(|&&b| nest[b]) {
            let mut ways = blocks[b].preds.iter().copied().filter(|&q| self.block[q].is_some());
            let before = match (ways.next(), ways.next()) {
                (Some(q), None) if !self.counters.contains_key(&b) => self.total.get(&q).copied(),
                _ => None,
            };
            let total = before.unwrap_or_else(|| {
                self.total_phis.push(b);
                let blk = self.block[b].expect("reachable");
                self.s.m.phi(blk, self.s.t.i32)
            });
            self.total.insert(b, total);
        }
    }

    /// The iteration counted at this back edge to `to` counts for the nest as
    /// well. `one_loop` is the loop's own comparison by `p` (`count_iteration`);
    /// the result is the two together.
    pub(super) fn count_in_nest(&mut self, to: usize, p: u8, one_loop: V) -> V {
        let Some(&total) = self.total.get(&self.cur_ir) else {
            return one_loop;
        };
        let c = self.cur;
        let one = self.s.m.i32(1);
        let next = self.s.m.bin(c, Bin::Add, total, one);
        self.total_next.insert((self.cur_ir, to), next);
        let limit = self.s.m.i32(crate::emit::loop_limit().saturating_mul(TOTAL_LOOP_FACTOR));
        let nest = self.s.m.cmp(c, p, next, limit);
        let both = if p == pred::IULT { Bin::And } else { Bin::Or };
        self.s.m.bin(c, both, one_loop, nest)
    }

    /// Gives the phis of `count_nests` their values, once every block is done.
    pub(super) fn fill_nests(&mut self) {
        let p = self.x.p;
        for b in std::mem::take(&mut self.total_phis) {
            let mut incoming = Vec::new();
            for &q in &p.blocks[b].preds {
                let Some(qb) = self.tail[q] else { continue };
                let qb = self.edges.get(&(q, b)).copied().unwrap_or(qb);
                // From outside the nest the count starts at 0.
                let so_far = self.total_next.get(&(q, b)).or_else(|| self.total.get(&q)).copied();
                incoming.push((so_far.unwrap_or_else(|| self.s.m.i32(0)), qb));
            }
            self.s.m.set_phi(self.total[&b], incoming);
        }
    }
}
