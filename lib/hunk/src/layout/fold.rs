use super::{
    Folding, Layout,
    part::{Gap, Part},
};
use std::collections::BTreeSet;

#[cfg(creusot)]
use super::{
    lemmas::{a_folded_gap_adds_up, a_part_adds_its_gap, an_open_fold_adds_its_gap},
    logic::{adds_gap, is_cut, is_even, is_hidden_from, is_longer, is_member, opens, pushed},
};
#[cfg(creusot)]
use crate::logic::size;
#[cfg(creusot)]
use creusot_std::{
    logic::Int,
    macros::{ensures, proof_assert, requires, snapshot, trusted},
};

impl Layout {
    /// `kept` is how many lines may stay after the block before the gap, and before the block
    /// after it, if the context asks for that many.
    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>> opens(folding, open)
        ==> adds_gap(self.parts@, (^self).parts@, open, gap)))]
    #[cfg_attr(creusot, ensures(is_longer(self.parts@, (^self).parts@)))]
    #[cfg_attr(creusot, ensures(forall<part: Int> is_even(gap)
        && self.parts@.len() <= part && part < (^self).parts@.len()
        ==> match (^self).parts@[part] {
            Part::Unchanged(shown) => is_even(shown),
            Part::Fold { block: below, gap: hidden } => below == block
                && is_hidden_from(hidden, gap, kept, folding),
            _ => false,
        }))]
    pub(super) fn push_gap(
        &mut self,
        gap: Gap,
        block: usize,
        kept: (u32, u32),
        folding: Option<Folding<'_>>,
    ) {
        let Some(Folding { context, open }) = folding else {
            return self.push_unchanged(gap);
        };
        let Some(folded) = gap.fold((kept.0.min(context), kept.1.min(context))) else {
            return self.push_unchanged(gap);
        };
        #[cfg(creusot)]
        let start = snapshot! { self.parts@ };
        self.push_unchanged(folded.before);
        #[cfg(creusot)]
        let above = snapshot! { self.parts@ };
        self.push_fold(block, folded.hidden, open);
        #[cfg(creusot)]
        let below = snapshot! { self.parts@ };
        self.push_unchanged(folded.after);
        #[cfg(creusot)]
        proof_assert! {
            adds_gap(*start, *above, open, folded.before)
                && adds_gap(*above, *below, open, folded.hidden)
                && adds_gap(*below, self.parts@, open, folded.after)
        };
        #[cfg(creusot)]
        proof_assert! {
            is_even(gap) ==> {
                a_folded_gap_adds_up((*start, *above, *below, self.parts@), open, gap, folded);
                adds_gap(*start, self.parts@, open, gap)
            }
        };
    }

    #[cfg_attr(creusot, ensures(forall<open: &BTreeSet<usize>>
        adds_gap(self.parts@, (^self).parts@, open, gap)))]
    #[cfg_attr(creusot, ensures((^self).parts@ == pushed(self.parts@, Part::Unchanged(gap))))]
    fn push_unchanged(&mut self, gap: Gap) {
        self.push(Part::Unchanged(gap));
    }

    /// Hide the lines of `gap`, or show them below the row of their fold if that is open.
    #[cfg_attr(creusot, requires(size(gap.old) > 0))]
    #[cfg_attr(creusot, ensures(adds_gap(self.parts@, (^self).parts@, open, gap)))]
    #[cfg_attr(creusot, ensures(is_longer(self.parts@, (^self).parts@)))]
    #[cfg_attr(creusot, ensures(forall<part: Int>
        self.parts@.len() <= part && part < (^self).parts@.len()
            ==> match (^self).parts@[part] {
                Part::Unchanged(shown) => is_even(gap) ==> is_even(shown),
                Part::Fold { block: below, gap: hidden } => below == block && hidden == gap,
                _ => false,
            }))]
    fn push_fold(&mut self, block: usize, gap: Gap, open: &BTreeSet<usize>) {
        #[cfg(creusot)]
        let start = snapshot! { self.parts@ };
        self.push(Part::Fold { block, gap });
        #[cfg(creusot)]
        proof_assert! {
            is_even(gap) && !is_member(*open, &block) ==> {
                a_part_adds_its_gap(*start, Part::Fold { block, gap }, open, gap);
                adds_gap(*start, self.parts@, open, gap)
            }
        };
        if is_open(open, block) {
            let parts = gap.cut(1);
            self.push_unchanged(parts.1);
            #[cfg(creusot)]
            proof_assert! {
                is_even(gap) ==> is_cut(gap, parts.0, parts.1) && size(parts.0.old) == 1
                    && adds_gap(start.snoc(Part::Fold { block, gap }), self.parts@, open, parts.1)
            };
            #[cfg(creusot)]
            proof_assert! {
                is_even(gap) ==> {
                    an_open_fold_adds_its_gap(*start, self.parts@, open, (block, gap), parts);
                    adds_gap(*start, self.parts@, open, gap)
                }
            };
        }
    }
}

/// Whether the fold before `block` is open.
///
/// Creusot has no contract for a [`BTreeSet`], so this one is assumed rather than proved. It says
/// that the answer depends on nothing but the set and the index.
#[cfg_attr(creusot, trusted)]
#[cfg_attr(creusot, ensures(result == is_member(*open, &block)))]
fn is_open(open: &BTreeSet<usize>, block: usize) -> bool {
    open.contains(&block)
}
