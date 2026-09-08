//! Bounded approach paths and collision-checked movement shared by autonomous actors.
//! Paths choose walkable interaction cells, not the centre of a solid object.
use std::{cmp::Reverse, collections::{BTreeMap, BinaryHeap}};
use crate::{binary_struct, navigation::walkable, terrain::Atlas, streaming::Streaming,
    types::{Pos, Position}, Error, Result};

pub const MAX_ROUTE_NODES: usize = 4096;
pub const MAX_ROUTE_POINTS: usize = 2048;
pub const MAX_APPROACH_METRES: i32 = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePlan {
    pub destination: Pos,
    pub radius: u8,
    pub points: Vec<Pos>,
    pub cursor: usize,
}
binary_struct!(RoutePlan { destination, radius, points, cursor });

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionStep { Moving, Arrived, Obstructed }

/// Uniform-cost steps with a conservative Manhattan-to-circle heuristic.
/// `can_enter` is also used by deterministic fixtures; production uses the actual world.
pub fn find_route(start: Pos, target: Pos, radius: u8, budget: usize,
    mut can_enter: impl FnMut(Pos) -> bool) -> Result<RoutePlan> {
    if radius > 12 || start.manhattan(target) > MAX_APPROACH_METRES as u64 {
        return Err(Error::invalid("approach is limited to 256 metres and a 12 metre interaction radius"));
    }
    let reached = |p: Pos| p.distance2(target) <= i64::from(radius).pow(2);
    let heuristic = |p: Pos| p.manhattan(target).saturating_sub(u64::from(radius) * 2);
    let mut queue = BinaryHeap::new();
    let mut best = BTreeMap::new();
    let mut parent = BTreeMap::new();
    queue.push(Reverse((heuristic(start), 0_u64, start)));
    best.insert(start, 0_u64);
    let mut visited = 0;
    while let Some(Reverse((_, cost, at))) = queue.pop() {
        if best.get(&at).copied() != Some(cost) { continue; }
        visited += 1;
        if visited > budget.min(MAX_ROUTE_NODES) {
            return Err(Error::invalid("approach path search exhausted its node budget"));
        }
        if reached(at) && can_enter(at) {
            let mut points = vec![at];
            let mut current = at;
            while current != start {
                current = *parent.get(&current).ok_or_else(|| Error::invalid("invalid path predecessor"))?;
                points.push(current);
                if points.len() > MAX_ROUTE_POINTS {
                    return Err(Error::invalid("approach path exceeds the length budget"));
                }
            }
            points.reverse();
            // Include the start centre, so the first turn cannot cut a blocked corner.
            return Ok(RoutePlan { destination: target, radius, points, cursor: 0 });
        }
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = at.offset(dx, dy);
            if next.manhattan(start) > MAX_APPROACH_METRES as u64 || !can_enter(next) { continue; }
            let candidate = cost + 1;
            if candidate < best.get(&next).copied().unwrap_or(u64::MAX) {
                best.insert(next, candidate);
                parent.insert(next, at);
                queue.push(Reverse((candidate + heuristic(next), candidate, next)));
            }
        }
    }
    Err(Error::invalid("no walkable interaction position is reachable"))
}

pub fn approach_path(atlas: &Atlas, stream: &Streaming, start: Position, target: Pos, radius: u8) -> Result<RoutePlan> {
    if atlas.index(start.tile()).is_none() || atlas.index(target).is_none() {
        return Err(Error::invalid("approach position is outside the world"));
    }
    find_route(start.tile(), target, radius, MAX_ROUTE_NODES, |p| walkable(atlas, stream, p))
}

impl RoutePlan {
    pub fn validate(&self, atlas: &Atlas) -> Result<()> {
        if self.radius > 12 || self.points.is_empty() || self.points.len() > MAX_ROUTE_POINTS
            || self.cursor > self.points.len() || atlas.index(self.destination).is_none()
            || self.points.iter().any(|p| atlas.index(*p).is_none())
            || self.points.windows(2).any(|p| p[0].manhattan(p[1]) != 1)
            || self.points.last().is_some_and(|p| p.distance2(self.destination) > i64::from(self.radius).pow(2)) {
            return Err(Error::invalid("invalid stored approach path"));
        }
        Ok(())
    }
}

pub fn step_route(route: &mut RoutePlan, position: &mut Position, speed: u16,
    mut can_enter: impl FnMut(Pos) -> bool) -> MotionStep {
    while route.cursor < route.points.len() && *position == Position::at(route.points[route.cursor]) {
        route.cursor += 1;
    }
    let Some(&tile) = route.points.get(route.cursor) else { return MotionStep::Arrived; };
    if !can_enter(tile) || position.tile().manhattan(tile) > 1 { return MotionStep::Obstructed; }
    let target = Position::at(tile);
    let speed = i32::from(speed.min(48));
    if speed == 0 { return MotionStep::Moving; }
    let mut next = *position;
    // Only one axis moves per tick. This also centres an off-centre start safely.
    if next.x != target.x { next.x += (target.x - next.x).clamp(-speed, speed); }
    else { next.y += (target.y - next.y).clamp(-speed, speed); }
    if !can_enter(next.tile()) { return MotionStep::Obstructed; }
    *position = next;
    if *position == target {
        route.cursor += 1;
        if route.cursor == route.points.len() { return MotionStep::Arrived; }
    }
    MotionStep::Moving
}

pub fn advance_route(atlas: &Atlas, stream: &Streaming, route: &mut RoutePlan,
    position: &mut Position, speed: u16) -> MotionStep {
    step_route(route, position, speed, |p| walkable(atlas, stream, p))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approach_stops_beside_a_solid_target() {
        let target = Pos::new(5, 0);
        let route = find_route(Pos::new(0, 0), target, 1, 100, |p| p != target).unwrap();
        assert_eq!(route.points.last(), Some(&Pos::new(4, 0)));
        assert!(!route.points.contains(&target));
    }
    #[test]
    fn walls_are_not_crossed_and_motion_is_bounded() {
        let wall = Pos::new(1, 0);
        let mut path = find_route(Pos::new(0, 0), Pos::new(2, 0), 0, 100, |p| p != wall).unwrap();
        let mut pos = Position::at(Pos::new(0, 0));
        for _ in 0..200 {
            let old = pos;
            let state = step_route(&mut path, &mut pos, 18, |p| p != wall);
            assert!(pos.x.abs_diff(old.x) + pos.y.abs_diff(old.y) <= 18);
            assert_ne!(pos.tile(), wall);
            if state == MotionStep::Arrived { break; }
        }
        assert_eq!(pos, Position::at(Pos::new(2, 0)));
    }
    #[test]
    fn closed_route_reports_obstruction_instead_of_teleporting() {
        let mut route = find_route(Pos::new(0, 0), Pos::new(1, 0), 0, 100, |_| true).unwrap();
        let mut p = Position::at(Pos::new(0, 0));
        let before = p;
        assert_eq!(step_route(&mut route, &mut p, 18, |p| p.x != 1), MotionStep::Obstructed);
        assert_eq!(p, before);
    }
    #[test]
    fn search_has_hard_distance_and_node_limits() {
        assert!(find_route(Pos::new(0, 0), Pos::new(1000, 0), 0, 100, |_| true).is_err());
        assert!(find_route(Pos::new(0, 0), Pos::new(5, 0), 0, 1, |_| true).is_err());
    }
    #[test]
    fn equal_priority_paths_are_reproducible() {
        let a = find_route(Pos::new(0, 0), Pos::new(6, 5), 1, 1000, |_| true).unwrap();
        let b = find_route(Pos::new(0, 0), Pos::new(6, 5), 1, 1000, |_| true).unwrap();
        assert_eq!(a, b);
    }
}
