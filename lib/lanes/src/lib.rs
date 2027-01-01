//! The lanes of a commit graph, and the lines between its rows.
//!
//! A list shows each commit before its parents. Between the two, a lane waits for
//! the parent, and a [`Row`] holds the edges that lead from the lanes of one row to
//! those of the next.
//!
//! Creusot proves that nothing here panics, and that for every history:
//!
//! - no two lanes wait for the same commit;
//! - an edge of a commit leads to a lane that waits for one of its parents, every
//!   parent has such a lane, and any other edge stays with the commit it is for;
//! - a lane ends only at its commit, or where [`Row::parked`] says so.

#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "Creusot proves that none of them can panic"
)]

#[cfg(creusot)]
pub mod logic;
#[cfg(creusot)]
#[expect(dead_code, reason = "a theorem is proved rather than called")]
mod theorems;

use std::mem;

#[cfg(creusot)]
use creusot_std::{
    invariant::Invariant,
    logic::Int,
    macros::{ensures, invariant, logic, proof_assert, requires, snapshot},
};
#[cfg(creusot)]
use logic::{
    are_kept, awaited, carried, distinct, edges_lead, edges_to_parents_stay, first_is_met,
    has_edge_to, parks,
};

/// How many colours the lanes take turns in.
pub const COLOURS: u8 = 14;

/// A commit, by the order in which its history first named it.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Node(pub u32);

/// Where a lane is in a row, counted from the left.
#[cfg_attr(not(creusot), derive(Debug, Eq, Ord, PartialEq, PartialOrd))]
#[derive(Clone, Copy)]
pub struct LaneIndex(pub usize);

/// A line on its way down to the commit it waits for.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Lane {
    awaits: Node,
    colour: u8,
    /// How many rows it has crossed since it last met a commit.
    idle: u32,
    /// Whether a commit above leads here. A reserved lane is blank until one does.
    is_visible: bool,
}

/// A piece of a line, from the middle of one row to the middle of the next.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Edge {
    /// The lane in the row it starts in.
    pub from: LaneIndex,
    /// The lane in the next row.
    pub to: LaneIndex,
    pub colour: u8,
}

/// The commit that a row shows, and when the lanes that cross the row give up.
#[cfg_attr(not(creusot), derive(Debug))]
#[derive(Clone, Copy)]
pub struct Commit<'parents> {
    pub node: Node,
    pub parents: &'parents [Node],
    /// How many rows a lane may cross without meeting a commit. Any number if [`None`].
    pub patience: Option<u32>,
}

/// What one row of the graph shows.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
pub struct Row {
    /// The lane of the commit.
    pub dot: LaneIndex,
    pub colour: u8,
    /// Whether no line from above reaches the commit.
    pub is_tip: bool,
    /// The lines down to the next row.
    pub edges: Vec<Edge>,
    /// The lanes that end here although their commit is further down.
    pub parked: Vec<LaneIndex>,
}

/// The lanes between two rows.
#[cfg_attr(not(creusot), derive(Clone, Debug, Default, Eq, PartialEq))]
pub struct Lanes {
    lanes: Vec<Lane>,
    next_colour: u8,
}

#[cfg(creusot)]
impl Invariant for Lanes {
    #[logic(open(crate))]
    fn invariant(self) -> bool {
        pearlite! { distinct(self.lanes@) }
    }
}

impl Lanes {
    /// How many lanes there are.
    #[cfg_attr(creusot, ensures(result@ == self.lanes@.len()))]
    #[must_use]
    pub fn width(&self) -> usize {
        self.lanes.len()
    }

    /// The lane that waits for `node`, after adding a blank one on the right if there
    /// was none.
    #[cfg_attr(creusot, ensures(result.0@ < (^self).lanes@.len()))]
    #[cfg_attr(creusot, ensures((^self).lanes@[result.0@].awaits == node))]
    #[cfg_attr(creusot, ensures(awaited(self.lanes@, node) ==> (^self).lanes == self.lanes))]
    #[cfg_attr(creusot, ensures(!awaited(self.lanes@, node) ==> !(^self).lanes@[result.0@].is_visible
        && result.0@ == self.lanes@.len() && (^self).lanes@.len() == self.lanes@.len() + 1
        && forall<lane: Int> 0 <= lane && lane < self.lanes@.len()
            ==> (^self).lanes@[lane] == self.lanes@[lane]))]
    pub fn reserve(&mut self, node: Node) -> LaneIndex {
        if let Some(lane) = position(&self.lanes, node) {
            return LaneIndex(lane);
        }
        let lane = self.lanes.len();
        let colour = self.next_colour;
        self.next_colour = if colour < COLOURS - 1 { colour + 1 } else { 0 };
        self.lanes.push(Lane {
            awaits: node,
            colour,
            idle: 0,
            is_visible: false,
        });
        LaneIndex(lane)
    }

    /// Place the commit of the next row, and turn the lanes above it into those below.
    #[cfg_attr(creusot, ensures(forall<parent: Int> 0 <= parent && parent < commit.parents@.len()
        ==> awaited((^self).lanes@, commit.parents@[parent])))]
    #[cfg_attr(creusot, ensures(forall<other: Node> commit.patience == None && other != commit.node
        && awaited(self.lanes@, other) ==> awaited((^self).lanes@, other)))]
    #[cfg_attr(creusot, ensures(forall<lane: Int> 0 <= lane && lane < self.lanes@.len()
        && self.lanes@[lane].awaits == commit.node ==> result.dot.0@ == lane))]
    #[cfg_attr(creusot, ensures(edges_lead(
        result.edges@, self.lanes@, (^self).lanes@, result.dot.0@, commit.parents@)))]
    #[cfg_attr(creusot, ensures(forall<parent: Int> 0 <= parent && parent < commit.parents@.len()
        ==> has_edge_to(result.edges@, (^self).lanes@, result.dot.0@, commit.parents@[parent])))]
    pub fn place(&mut self, commit: Commit<'_>) -> Row {
        let lane = self.reserve(commit.node);
        let dot = lane.0;
        let above = mem::take(&mut self.lanes);
        let mut row = Row {
            dot: lane,
            colour: above[dot].colour,
            is_tip: !above[dot].is_visible,
            edges: Vec::new(),
            parked: Vec::new(),
        };
        self.lanes = cross(&above, commit, &mut row);
        let mut index = 1;
        #[cfg_attr(creusot, invariant(index@ >= 1 && row.dot == lane && distinct(self.lanes@)))]
        #[cfg_attr(creusot, invariant(forall<node: Node> awaited(self.lanes@, node)
            == (carried(above@, above@.len(), commit, dot@, node)
                || exists<parent: Int> 1 <= parent && parent < index@
                    && parent < commit.parents@.len() && commit.parents@[parent] == node)))]
        #[cfg_attr(creusot, invariant(edges_lead(
            row.edges@, above@, self.lanes@, dot@, commit.parents@)))]
        #[cfg_attr(creusot, invariant(forall<parent: Int> 0 <= parent && parent < index@
            && parent < commit.parents@.len()
            ==> has_edge_to(row.edges@, self.lanes@, dot@, commit.parents@[parent])))]
        while index < commit.parents.len() {
            #[cfg(creusot)]
            let (edges, below) = (snapshot! { row.edges@ }, snapshot! { self.lanes@ });
            let to = self.reserve(commit.parents[index]);
            #[cfg(creusot)]
            proof_assert! { are_kept(*below, self.lanes@) };
            self.lanes[to.0].is_visible = true;
            self.lanes[to.0].idle = 0;
            row.edges.push(Edge {
                from: lane,
                to,
                colour: self.lanes[to.0].colour,
            });
            #[cfg(creusot)]
            proof_assert! { are_kept(*below, self.lanes@) };
            #[cfg(creusot)]
            proof_assert! {
                edges_to_parents_stay((*edges, row.edges@), (*below, self.lanes@), dot@);
                has_edge_to(row.edges@, self.lanes@, dot@, commit.parents@[index@])
                    && forall<parent: Int> 0 <= parent && parent < index@
                        ==> has_edge_to(row.edges@, self.lanes@, dot@, commit.parents@[parent])
            };
            index += 1;
        }
        row
    }
}

/// Carry the lanes over the row of `commit`. Its own goes on to its first parent, and
/// joins the lane that waits for that one already, whichever is further left.
#[cfg_attr(creusot, requires(distinct(above@) && row.dot.0@ < above@.len()))]
#[cfg_attr(creusot, requires(above@[row.dot.0@].awaits == commit.node))]
#[cfg_attr(creusot, requires(row.edges@.len() == 0))]
#[cfg_attr(creusot, ensures(distinct(result@)))]
#[cfg_attr(creusot, ensures(forall<node: Node> awaited(result@, node)
    == carried(above@, above@.len(), commit, row.dot.0@, node)))]
#[cfg_attr(creusot, ensures((^row).dot == row.dot))]
#[cfg_attr(creusot, ensures(commit.parents@.len() > 0
    ==> has_edge_to((^row).edges@, result@, row.dot.0@, commit.parents@[0])))]
#[cfg_attr(creusot, ensures(edges_lead(
    (^row).edges@, above@, result@, row.dot.0@, commit.parents@)))]
fn cross(above: &[Lane], commit: Commit<'_>, row: &mut Row) -> Vec<Lane> {
    #[cfg(creusot)]
    let start = snapshot! { *row };
    let first = commit.parents.first().copied();
    let mut below = Vec::with_capacity(above.len());
    let mut met = None;
    let mut index = 0;
    #[cfg_attr(creusot, invariant(index@ <= above@.len() && row.dot == start.dot))]
    #[cfg_attr(creusot, invariant(distinct(below@) && first_is_met(below@, met, first)))]
    #[cfg_attr(creusot, invariant(forall<node: Node>
        awaited(below@, node) == carried(above@, index@, commit, row.dot.0@, node)))]
    #[cfg_attr(creusot, invariant(edges_lead(
        row.edges@, above@, below@, row.dot.0@, commit.parents@)))]
    #[cfg_attr(creusot, invariant(row.dot.0@ < index@ && commit.parents@.len() > 0
        ==> has_edge_to(row.edges@, below@, row.dot.0@, commit.parents@[0])))]
    while index < above.len() {
        let lane = above[index];
        if index == row.dot.0 {
            if let Some(parent) = first {
                let lane = Lane {
                    awaits: parent,
                    idle: 0,
                    is_visible: true,
                    ..lane
                };
                let to = carry(&mut below, &mut met, lane, first);
                row.edges.push(Edge {
                    from: LaneIndex(index),
                    to: LaneIndex(to),
                    colour: lane.colour,
                });
            }
        } else if gives_up(lane, commit.patience) {
            row.parked.push(LaneIndex(index));
        } else {
            let to = carry(&mut below, &mut met, rested(lane), first);
            if lane.is_visible {
                row.edges.push(Edge {
                    from: LaneIndex(index),
                    to: LaneIndex(to),
                    colour: lane.colour,
                });
            }
        }
        index += 1;
    }
    below
}

/// Add `lane` to those below, unless one waits for the same commit already. Only the
/// `first` parent can have one, and `met` is where that is.
#[cfg_attr(creusot, requires(distinct(below@) && first_is_met(below@, *met, first)))]
#[cfg_attr(creusot, requires(first == Some(lane.awaits) || !awaited(below@, lane.awaits)))]
#[cfg_attr(creusot, ensures(distinct((^below)@) && first_is_met((^below)@, ^met, first)))]
#[cfg_attr(creusot, ensures(result@ < (^below)@.len()))]
#[cfg_attr(creusot, ensures((^below)@[result@].awaits == lane.awaits))]
#[cfg_attr(creusot, ensures(below@.len() <= (^below)@.len()))]
#[cfg_attr(creusot, ensures(forall<at: Int> 0 <= at && at < below@.len()
    ==> (^below)@[at].awaits == below@[at].awaits))]
#[cfg_attr(creusot, ensures(forall<at: Int> below@.len() <= at && at < (^below)@.len()
    ==> (^below)@[at].awaits == lane.awaits))]
fn carry(below: &mut Vec<Lane>, met: &mut Option<usize>, lane: Lane, first: Option<Node>) -> usize {
    let is_first = match first {
        Some(parent) => parent.0 == lane.awaits.0,
        None => false,
    };
    if let (true, Some(at)) = (is_first, *met) {
        below[at].is_visible |= lane.is_visible;
        below[at].idle = 0;
        return at;
    }
    let at = below.len();
    if is_first {
        *met = Some(at);
    }
    below.push(lane);
    at
}

/// Whether the line in `lane` has crossed as many rows as `patience` allows.
#[cfg_attr(creusot, ensures(result == parks(lane, patience)))]
fn gives_up(lane: Lane, patience: Option<u32>) -> bool {
    match patience {
        Some(patience) => lane.is_visible && lane.idle >= patience,
        None => false,
    }
}

/// `lane` after it crossed a row without meeting a commit.
#[cfg_attr(creusot, ensures(result.awaits == lane.awaits))]
fn rested(lane: Lane) -> Lane {
    let idle = if lane.is_visible {
        lane.idle.saturating_add(1)
    } else {
        0
    };
    Lane { idle, ..lane }
}

/// The lane that waits for `node`.
#[cfg_attr(creusot, ensures(match result {
    Some(lane) => lane@ < lanes@.len() && lanes@[lane@].awaits == node,
    None => !awaited(lanes@, node),
}))]
fn position(lanes: &[Lane], node: Node) -> Option<usize> {
    let mut lane = 0;
    #[cfg_attr(creusot, invariant(forall<other: Int> 0 <= other && other < lane@
        ==> lanes@[other].awaits != node))]
    #[cfg_attr(creusot, invariant(lane@ <= lanes@.len()))]
    while lane < lanes.len() {
        if lanes[lane].awaits.0 == node.0 {
            return Some(lane);
        }
        lane += 1;
    }
    None
}

#[cfg(test)]
mod tests;
