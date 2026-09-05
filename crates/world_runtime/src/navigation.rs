//! Deterministic bounded A*. Equal priorities are broken by stable coordinates.
use std::{cmp::Reverse,collections::{BTreeMap,BinaryHeap}};
use crate::{terrain::{Atlas,FLAG_BRIDGE,FLAG_WALL},streaming::Streaming,types::*};

#[derive(Debug,Clone,PartialEq,Eq)]
pub enum PathResult { Found(Vec<Pos>), Unreachable, BudgetExceeded }
pub fn astar(start:Pos,goal:Pos,budget:usize,mut cost:impl FnMut(Pos)->Option<u32>)->PathResult {
    if start==goal {return PathResult::Found(Vec::new());}
    if budget==0 {return PathResult::BudgetExceeded;}
    let mut queue=BinaryHeap::new();let mut best=BTreeMap::new();let mut previous=BTreeMap::new();
    queue.push(Reverse((start.manhattan(goal),0u64,start)));best.insert(start,0u64);
    let mut visits=0;
    while let Some(Reverse((_,g,at)))=queue.pop() {
        if best.get(&at).copied()!=Some(g) {continue;}
        if at==goal {
            let mut path=Vec::new();let mut p=goal;
            while p!=start {path.push(p);let Some(&prev)=previous.get(&p) else {return PathResult::Unreachable;};p=prev;}
            path.reverse();return PathResult::Found(path);
        }
        visits+=1;if visits>budget {return PathResult::BudgetExceeded;}
        for (dx,dy) in [(0,-1),(-1,0),(1,0),(0,1)] {
            let next=at.offset(dx,dy);let Some(step)=cost(next) else {continue;};
            let Some(candidate)=g.checked_add(u64::from(step.max(1))) else {continue;};
            if candidate<best.get(&next).copied().unwrap_or(u64::MAX) {
                best.insert(next,candidate);previous.insert(next,at);
                queue.push(Reverse((candidate.saturating_add(next.manhattan(goal)),candidate,next)));
            }
        }
    }
    PathResult::Unreachable
}
pub fn walkable(atlas:&Atlas,stream:&Streaming,at:Pos)->bool {
    if atlas.index(at).is_none() {return false;}
    let t=stream.tile(atlas,at);if t.flags&FLAG_WALL!=0 {return false;}
    t.water_mm<800||t.flags&FLAG_BRIDGE!=0||atlas.index(at).is_some_and(|i|atlas.cells[i].ice_l>4096*100)
}
pub fn local_path(atlas:&Atlas,stream:&Streaming,start:Pos,goal:Pos,budget:usize)->PathResult {
    astar(start,goal,budget,|p| {
        if !walkable(atlas,stream,p) {return None;}
        let t=stream.tile(atlas,p);
        Some(10+(t.water_mm/100).min(20)+u32::from(t.plant_biomass_g_m2/5000))
    })
}
pub fn macro_path(atlas:&Atlas,start:usize,goal:usize)->PathResult {
    let a=Pos::new((start%atlas.side) as i32,(start/atlas.side) as i32);let b=Pos::new((goal%atlas.side) as i32,(goal/atlas.side) as i32);
    astar(a,b,atlas.cells.len().min(100_000),|p| {
        if p.x<0||p.y<0||p.x>=atlas.side as i32||p.y>=atlas.side as i32 {return None;}
        let c=&atlas.cells[p.y as usize*atlas.side+p.x as usize];
        if c.habitat==Habitat::Ocean {return None;}
        Some(10+u32::from(c.elevation_dm.unsigned_abs())/100+if c.habitat==Habitat::Wetland {15}else{0})
    })
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn bounded_search_returns_budget_status() {assert_eq!(astar(Pos::new(0,0),Pos::new(100,100),2,|_|Some(1)),PathResult::BudgetExceeded);}
    #[test] fn path_avoids_obstacle() {
        let path=astar(Pos::new(0,0),Pos::new(2,0),100,|p|if (-3..=3).contains(&p.x)&&(-3..=3).contains(&p.y)&&p!=Pos::new(1,0){Some(1)}else{None});
        let PathResult::Found(path)=path else {panic!("expected path");};assert!(!path.contains(&Pos::new(1,0)));assert_eq!(path.last(),Some(&Pos::new(2,0)));
    }
}
