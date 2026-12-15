//! Ways over the floor to a place, for a game that has no navigation mesh:
//! the game says how high the floor is at a point and whether a character
//! fits there, and nothing else. A search can be spread over many frames,
//! and what it finds is kept, so the next character to go there only has to
//! reach a way somebody else found.

use super::{Point, distance};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};

type Cell = (i32, i32, i32);

/// The grid ways are found on (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// The side of a cell.
    pub cell: f32,
    /// No two floors are nearer to each other than this.
    pub storey: f32,
    /// How far the floor may rise or fall from one cell to the next.
    pub step: f32,
    /// No way is longer than this.
    pub furthest: f32,
}

impl Default for Grid {
    /// A person in a house: 20 cm cells, stairs of up to 24 cm a step, and
    /// ways of up to 70 m.
    fn default() -> Self {
        Self {
            cell: 0.2,
            storey: 0.6,
            step: 0.24,
            furthest: 70.0,
        }
    }
}

impl Grid {
    fn cell(&self, at: Point) -> Cell {
        let round = |v: f32, size: f32| (v / size).round() as i32;
        (
            round(at[0], self.cell),
            round(at[2], self.cell),
            round(at[1], self.storey),
        )
    }

    fn point(&self, x: i32, z: i32, height: f32) -> Point {
        [x as f32 * self.cell, height, z as f32 * self.cell]
    }
}

/// Whole millimetres, so that costs compare exactly.
fn mm(metres: f32) -> u32 {
    (metres * 1000.0) as u32
}

/// A way to walk.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// How long it is (m).
    pub length: f32,
    /// Where to walk, in order; the last is the place itself.
    pub points: VecDeque<Point>,
}

/// The ways to one place that are known so far.
#[derive(Clone, Debug)]
pub struct Routes {
    to: Point,
    grid: Grid,
    /// Each cell's point, how far the place is from it (mm), and where to go
    /// next.
    cells: HashMap<Cell, (Point, u32, Option<Cell>)>,
}

impl Routes {
    pub fn new(to: Point, grid: Grid) -> Self {
        Self {
            to,
            grid,
            cells: HashMap::new(),
        }
    }

    pub fn to(&self) -> Point {
        self.to
    }

    /// At least how far it is from `at` (mm).
    fn ahead(&self, at: Point) -> u32 {
        mm(distance(at, self.to))
    }

    /// Looks for a way from `from` in one go; see [`Search`].
    pub fn find(
        &mut self,
        from: Point,
        reach: i32,
        floor: &mut dyn FnMut(Point) -> Option<f32>,
    ) -> Option<Route> {
        Search::new(from, reach).run(self, &mut || true, floor);
        self.from(from)
    }

    /// The known way from `from`, or from the nearest point of one within
    /// five cells.
    pub fn from(&self, from: Point) -> Option<Route> {
        let (x, z, level) = self.grid.cell(from);
        let mut nearest: Option<(f32, Cell)> = None;
        for dx in -5..=5 {
            for dz in -5..=5 {
                for dy in -1..=1 {
                    let key = (x + dx, z + dz, level + dy);
                    let Some((at, ..)) = self.cells.get(&key) else {
                        continue;
                    };
                    let far = distance(*at, from);
                    let level = (at[1] - from[1]).abs() < self.grid.storey / 2.0;
                    if level && nearest.is_none_or(|(best, _)| far < best) {
                        nearest = Some((far, key));
                    }
                }
            }
        }
        let (_, first) = nearest?;
        let mut points = VecDeque::new();
        let mut next = Some(first);
        while let Some(here) = next {
            let (at, _, on) = self.cells[&here];
            points.push_back(at);
            next = on;
        }
        points.push_back(self.to);
        Some(Route {
            length: self.cells[&first].1 as f32 / 1000.0,
            points,
        })
    }
}

/// A way being looked for, a little at a time: A* towards the place, or
/// towards any way that is already known to lead there.
pub struct Search {
    from: Point,
    /// Cells round the start that are still to be looked at.
    start: Vec<(i32, i32)>,
    /// Where each cell was reached from, and how far that was (mm).
    seen: HashMap<Cell, (Point, u32, Option<Cell>)>,
    open: BinaryHeap<Reverse<(u32, u32, Cell)>>,
    /// The floor at every point looked at. It may depend on how high one
    /// comes from.
    known: HashMap<(i32, i32, i32), Option<f32>>,
}

/// The search is out of time.
struct Later;

impl Search {
    /// From `from`, or from wherever there is room up to `reach` cells from
    /// it: somebody on a chair has none right where they are.
    pub fn new(from: Point, reach: i32) -> Self {
        let round = (-reach..=reach).flat_map(|x| (-reach..=reach).map(move |z| (x, z)));
        Self {
            from,
            start: round.collect(),
            seen: HashMap::new(),
            open: BinaryHeap::new(),
            known: HashMap::new(),
        }
    }

    pub fn start(&self) -> Point {
        self.from
    }

    /// Goes on looking while `go_on` says so. Whether it is over:
    /// [`Routes::from`] then has the way, if there is one. `floor` gives how
    /// high the floor is at a point, if a character fits there; it is asked
    /// once for each, and at least once in every run, so that a search with
    /// hardly any time still ends.
    pub fn run(
        &mut self,
        routes: &mut Routes,
        go_on: &mut dyn FnMut() -> bool,
        floor: &mut dyn FnMut(Point) -> Option<f32>,
    ) -> bool {
        let Self {
            from,
            start,
            seen,
            open,
            known,
        } = self;
        let grid = routes.grid;
        let mut asked = false;
        let mut look = |at: Point, height: f32| {
            let [x, y, z] = at.map(|v| (v * 20.0).round() as i32);
            let here = match known.get(&(x, y, z)) {
                Some(here) => *here,
                None if asked && !go_on() => return Err(Later),
                None => {
                    asked = true;
                    let here = floor(at);
                    known.insert((x, y, z), here);
                    here
                }
            };
            Ok(here.filter(|y| (y - height).abs() < grid.step))
        };

        let (x, z, _) = grid.cell(*from);
        while let Some((dx, dz)) = start.pop() {
            let at = grid.point(x + dx, z + dz, from[1]);
            match look(at, from[1]) {
                Err(Later) => {
                    start.push((dx, dz));
                    return false;
                }
                Ok(None) => {}
                Ok(Some(y)) => {
                    let at = [at[0], y, at[2]];
                    // Rather from near by.
                    let cost = mm(3.0 * distance(at, *from));
                    seen.insert(grid.cell(at), (at, cost, None));
                    open.push(Reverse((cost + routes.ahead(at), cost, grid.cell(at))));
                }
            }
        }

        let (along, across) = (
            mm(grid.cell),
            (grid.cell * 1000.0 * std::f32::consts::SQRT_2).round() as u32,
        );
        while let Some(Reverse((total, cost, here))) = open.pop() {
            let (at, best, _) = seen[&here];
            if cost > best || cost > mm(grid.furthest) {
                continue;
            }
            let there = distance(at, routes.to) < 2.0 * grid.cell;
            if there || routes.cells.contains_key(&here) {
                let mut far = routes
                    .cells
                    .get(&here)
                    .map_or_else(|| routes.ahead(at), |c| c.1);
                let mut on = here;
                routes.cells.entry(here).or_insert((at, far, None));
                while let Some(back) = seen[&on].2 {
                    far += seen[&on].1 - seen[&back].1;
                    let way = (seen[&back].0, far, Some(on));
                    routes.cells.entry(back).or_insert(way);
                    on = back;
                }
                return true;
            }
            for (dx, dz) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
                if (dx, dz) == (0, 0) {
                    continue;
                }
                let next = grid.point(here.0 + dx, here.1 + dz, at[1]);
                let y = match look(next, at[1]) {
                    Err(Later) => {
                        // The whole cell again: what is known stays known.
                        open.push(Reverse((total, cost, here)));
                        return false;
                    }
                    Ok(None) => continue,
                    Ok(Some(y)) => y,
                };
                let next = [next[0], y, next[2]];
                let cost = cost + if dx != 0 && dz != 0 { across } else { along };
                let key = grid.cell(next);
                if seen.get(&key).is_none_or(|old| cost < old.1) {
                    seen.insert(key, (next, cost, Some(here)));
                    open.push(Reverse((cost + routes.ahead(next), cost, key)));
                }
            }
        }
        true
    }
}

/// Leaves out the loops of a way somebody walked: where it comes back within
/// `near` of itself (m), the part between is skipped.
pub fn without_loops(way: &[Point], near: f32) -> Vec<Point> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < way.len() {
        out.push(way[i]);
        let again = (i + 1..way.len())
            .rev()
            .find(|&j| distance(way[j], way[i]) < near);
        i = again.unwrap_or(i + 1);
    }
    out
}
