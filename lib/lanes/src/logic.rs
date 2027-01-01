//! What the contracts are stated in.

use crate::{Commit, Edge, Lane, Node};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, requires},
};

/// Whether a lane waits for `node`.
#[logic(open(crate))]
pub fn awaited(lanes: Seq<Lane>, node: Node) -> bool {
    pearlite! { exists<lane: Int> 0 <= lane && lane < lanes.len() && lanes[lane].awaits == node }
}

/// Whether no two lanes wait for the same commit.
#[logic(open(crate))]
pub fn distinct(lanes: Seq<Lane>) -> bool {
    pearlite! {
        forall<left: Int, right: Int> 0 <= left && left < right && right < lanes.len()
            ==> lanes[left].awaits != lanes[right].awaits
    }
}

/// Whether `lane` ends before its commit.
#[logic(open(crate))]
pub fn parks(lane: Lane, patience: Option<u32>) -> bool {
    pearlite! {
        match patience {
            Some(patience) => lane.is_visible && lane.idle@ >= patience@,
            None => false,
        }
    }
}

/// Whether the first `count` lanes above, crossing the row of `commit`, leave a lane
/// that waits for `node`.
#[logic(open(crate))]
pub fn carried(above: Seq<Lane>, count: Int, commit: Commit, dot: Int, node: Node) -> bool {
    pearlite! {
        (dot < count && commit.parents@.len() > 0 && commit.parents@[0] == node)
        || exists<lane: Int> 0 <= lane && lane < count && lane != dot
            && !parks(above[lane], commit.patience) && above[lane].awaits == node
    }
}

/// Whether `met` is where the lane that waits for the `first` parent is.
#[logic(open(crate))]
pub fn first_is_met(below: Seq<Lane>, met: Option<usize>, first: Option<Node>) -> bool {
    pearlite! {
        match (first, met) {
            (Some(parent), Some(at)) => at@ < below.len() && below[at@].awaits == parent,
            (Some(parent), None) => !awaited(below, parent),
            (None, met) => met == None,
        }
    }
}

/// Whether every edge starts in a lane above and ends in one below: in that of a
/// parent if it comes from the commit, and else in that of the commit it is for.
#[logic(open(crate))]
pub fn edges_lead(
    edges: Seq<Edge>,
    above: Seq<Lane>,
    below: Seq<Lane>,
    dot: Int,
    parents: Seq<Node>,
) -> bool {
    pearlite! {
        forall<index: Int> 0 <= index && index < edges.len() ==> {
            let from = edges[index].from.0@;
            let to = edges[index].to.0@;
            to < below.len() && if from == dot {
                parents.contains(below[to].awaits)
            } else {
                from < above.len() && below[to].awaits == above[from].awaits
            }
        }
    }
}

/// Whether an edge leads from the commit to the lane that waits for `parent`.
#[logic(open(crate))]
pub fn has_edge_to(edges: Seq<Edge>, below: Seq<Lane>, dot: Int, parent: Node) -> bool {
    pearlite! {
        exists<index: Int> 0 <= index && index < edges.len() && edges[index].from.0@ == dot
            && edges[index].to.0@ < below.len() && below[edges[index].to.0@].awaits == parent
    }
}

/// Whether the lanes still wait for the same commits in the same places.
#[logic(open(crate))]
pub fn are_kept(before: Seq<Lane>, after: Seq<Lane>) -> bool {
    pearlite! {
        before.len() <= after.len() && forall<lane: Int> 0 <= lane && lane < before.len()
            ==> after[lane].awaits == before[lane].awaits
    }
}

/// One more edge and one more lane leave every parent with the edge that it had. Each pair
/// is what there was before, and what there is after.
#[logic]
#[requires(edges.0.len() <= edges.1.len() && are_kept(below.0, below.1))]
#[requires(forall<index: Int> 0 <= index && index < edges.0.len()
    ==> edges.1[index] == edges.0[index])]
#[ensures(forall<parent: Node> has_edge_to(edges.0, below.0, dot, parent)
    ==> has_edge_to(edges.1, below.1, dot, parent))]
pub fn edges_to_parents_stay(
    edges: (Seq<Edge>, Seq<Edge>),
    below: (Seq<Lane>, Seq<Lane>),
    dot: Int,
) {
}
