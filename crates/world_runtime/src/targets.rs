//! Stable, read-only interaction targets shared by players, tools and agents.
//! Selecting an object never invokes an action and never redirects to a different object.
use crate::{activity::ActorRef, BuildKind, Game, Pos};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetRef {
    Person(u64), Work(u64), Structure(u64), Market(u64), Building(u64),
    Road(u64), Irrigation(u64), Loot(u64), Production(u64), Tile(Pos),
}
impl TargetRef {
    pub fn key(self) -> String {
        match self {
            Self::Production(id) => format!("production:{id}"),
            Self::Person(id) => format!("person:{id}"), Self::Work(id) => format!("work:{id}"),
            Self::Structure(id) => format!("structure:{id}"), Self::Market(id) => format!("market:{id}"),
            Self::Building(id) => format!("building:{id}"), Self::Road(id) => format!("road:{id}"),
            Self::Irrigation(id) => format!("irrigation:{id}"), Self::Loot(id) => format!("loot:{id}"),
            Self::Tile(p) => format!("tile:{}:{}", p.x, p.y),
        }
    }
    pub fn parse(key: &str) -> Option<Self> {
        let parts: Vec<_> = key.split(':').collect();
        if let ["tile", x, y] = parts.as_slice() { return Some(Self::Tile(Pos::new(x.parse().ok()?, y.parse().ok()?))); }
        let [kind, id] = parts.as_slice() else { return None; };
        let id = id.parse().ok()?;
        Some(match *kind {
            "production" => Self::Production(id),
            "person" => Self::Person(id), "work" => Self::Work(id), "structure" => Self::Structure(id),
            "market" => Self::Market(id), "building" => Self::Building(id), "road" => Self::Road(id),
            "irrigation" => Self::Irrigation(id), "loot" => Self::Loot(id), _ => return None,
        })
    }
}
/// Capability groups guide menu navigation. Actual actions still revalidate in Game::command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetUse { Talk(u64), Trade(u16), Craft, Gather, Garden, UseItem, Work, Store(u64), Loot(u64), Gate(u64), Irrigation(u64), Workshop(u64), Production(u64), Survey }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetDetails {
    pub target: TargetRef, pub at: Pos, pub title: String, pub summary: String,
    pub distance2: i64, pub interaction_radius: u32, pub uses: Vec<TargetUse>,
}
impl TargetDetails {
    /// Advisory only. Some grouped actions have their own shorter ranges or other conditions.
    pub fn in_reach(&self) -> bool { self.distance2 <= i64::from(self.interaction_radius).pow(2) }
}
impl Game {
    pub fn target_details(&self, target: TargetRef) -> Option<TargetDetails> {
        let (at, title, summary, radius, uses) = match target {
            TargetRef::Production(id) => {
                let j=self.ateliers.orders.get(&id)?;
                (j.cargo_at,format!("Production #{id}"),format!("{} | batches {}/{} | {}",j.stage.key(),j.completed_batches,j.batches,j.blocked),3,vec![TargetUse::Production(id)])
            }
            TargetRef::Person(id) => {
                let p = self.society.person(id)?;
                let state = self.actor_activity(ActorRef::Person(id))?;
                (p.position.tile(), p.name.clone(), format!("{} | {} | HP {} | trust {}. {}", p.occupation,
                    state.kind.label(false), p.hp, p.player_trust, state.reason), 4,
                    if p.hp > 0 { vec![TargetUse::Talk(id)] } else { Vec::new() })
            }
            TargetRef::Work(id) => {
                let j = self.work.orders.get(&id)?;
                let reason = self.work_block(id).map_or_else(|| "Conditions currently permit work.".into(), |b| b.message);
                (j.at, j.title.clone(), format!("{:?} | {}/{} labor ticks | reserved wages {}. {}", j.status,
                    j.progress_ticks, j.labor_ticks, j.wage_escrow, reason), 12, vec![TargetUse::Work])
            }
            TargetRef::Market(id) => {
                let (index, s) = self.economy.settlements.iter().enumerate().find(|(_, s)| s.id == id)?;
                (s.center, format!("{} market", s.name), format!("{} residents | {} item types in store | treasury {}. Prices are live.",
                    s.population, s.inventory.stacks.len(), s.treasury), 32, vec![TargetUse::Trade(u16::try_from(index).ok()?)])
            }
            TargetRef::Building(id) => {
                let b = self.economy.buildings.iter().find(|b| b.id == id)?;
                let uses = if b.station.is_empty() { Vec::new() } else { vec![TargetUse::Craft,TargetUse::Workshop(id)] };
                (b.door, if b.station.is_empty() { b.kind.clone() } else { format!("{} / {}", b.kind, b.station) },
                    format!("Entrance {},{} | condition {}. Station availability is checked by each recipe.", b.door.x, b.door.y, b.condition), 6, uses)
            }
            TargetRef::Road(id) => {
                let r = self.economy.roads.iter().find(|r| r.id == id)?;
                let cell = r.bridge_cell.or_else(|| r.cells.get(r.cells.len()/2).copied())?;
                (self.atlas.centre(cell), format!("{} - {} crossing", self.economy.settlements.get(r.from)?.name,
                    self.economy.settlements.get(r.to)?.name), format!("Condition {}/1000 | {} m. Repair restores passage, not cargo or price.", r.condition, r.length_m),
                    12, vec![TargetUse::Work])
            }
            TargetRef::Irrigation(id) => {
                let c = self.waterworks.channels.get(&id)?;
                (c.at, format!("Irrigation #{id}"), format!("{} | last {} L | lifetime {} L. Uses existing water only.",
                    if c.enabled {"ON"} else {"OFF"}, c.last_transfer_l, c.transferred_l), 4, vec![TargetUse::Irrigation(id), TargetUse::Work])
            }
            TargetRef::Loot(id) => {
                let l = self.loot.get(&id)?;
                (l.at, format!("Bag #{id}"), format!("{} item types. Ownership and carrying capacity are rechecked on collection.", l.inventory.stacks.len()), 2, vec![TargetUse::Loot(id)])
            }
            TargetRef::Structure(id) => {
                let s = self.structures.get(&id)?;
                let uses = match s.kind {
                    BuildKind::Chest => vec![TargetUse::Store(id)], BuildKind::Gate => vec![TargetUse::Gate(id)],
                    BuildKind::Campfire => vec![TargetUse::Craft], BuildKind::Farm => vec![TargetUse::Garden, TargetUse::UseItem, TargetUse::Gather],
                    _ => vec![TargetUse::Gather, TargetUse::UseItem],
                };
                (s.at, format!("{:?} #{id}", s.kind), format!("Health {} | {}", s.health, if s.open {"open"} else {"closed"}), 3, uses)
            }
            TargetRef::Tile(at) => {
                let i = self.atlas.index(at)?;
                let tile = self.stream.tile(&self.atlas, at);
                (at, format!("Ground {},{}", at.x, at.y), format!("{:?} | water {} mm | regional soil {} L. Regional resources are abstractions, not individual visible objects.",
                    self.atlas.cells[i].habitat, tile.water_mm, self.atlas.cells[i].soil_l), 3,
                    vec![TargetUse::Gather, TargetUse::Garden, TargetUse::UseItem, TargetUse::Survey])
            }
        };
        Some(TargetDetails { target, at, title, summary, interaction_radius: radius, uses,
            distance2: at.distance2(self.player.position.tile()) })
    }
    /// Bounds both returned targets and query radius. IDs, not vector indices, break ties.
    pub fn nearby_targets(&self, radius: u32) -> Vec<TargetDetails> {
        let r2 = i64::from(radius.min(64)).pow(2);
        let origin = self.player.position.tile();
        let mut refs = Vec::new();
        refs.extend(self.ateliers.orders.values().filter(|j|!j.recovered&&j.cargo_at.distance2(origin)<=r2).map(|j|TargetRef::Production(j.id)));
        refs.extend(self.society.people.iter().filter(|p| p.hp > 0 && p.position.tile().distance2(origin) <= r2).map(|p| TargetRef::Person(p.id)));
        refs.extend(self.work.orders.values().filter(|j| (!j.status.terminal() || j.refundable()) && j.at.distance2(origin) <= r2).map(|j| TargetRef::Work(j.id)));
        refs.extend(self.economy.settlements.iter().filter(|s| s.center.distance2(origin) <= r2).map(|s| TargetRef::Market(s.id)));
        refs.extend(self.economy.buildings.iter().filter(|b| b.door.distance2(origin) <= r2).map(|b| TargetRef::Building(b.id)));
        refs.extend(self.structures.values().filter(|s| s.at.distance2(origin) <= r2).map(|s| TargetRef::Structure(s.id)));
        refs.extend(self.loot.values().filter(|s| s.at.distance2(origin) <= r2).map(|s| TargetRef::Loot(s.id)));
        refs.extend(self.waterworks.channels.values().filter(|s| s.at.distance2(origin) <= r2).map(|s| TargetRef::Irrigation(s.id)));
        refs.extend(self.economy.roads.iter().filter(|r| r.condition < 1000).map(|r| TargetRef::Road(r.id)));
        let mut found: Vec<_> = refs.into_iter().filter_map(|r| self.target_details(r)).filter(|d| d.distance2 <= r2).collect();
        found.sort_by_key(|d| (d.distance2, d.target));
        found.truncate(64);
        found
    }
}

impl crate::codec::Binary for TargetRef {
    fn encode(&self, out: &mut Vec<u8>) {
        use crate::codec::Binary;
        let (tag, id) = match self {
            Self::Person(id) => (0u8, *id), Self::Work(id) => (1, *id), Self::Structure(id) => (2, *id),
            Self::Market(id) => (3, *id), Self::Building(id) => (4, *id), Self::Road(id) => (5, *id),
            Self::Irrigation(id) => (6, *id), Self::Loot(id) => (7, *id),
            Self::Production(id) => (9,*id),
            Self::Tile(p) => { 8u8.encode(out); p.encode(out); return; }
        };
        tag.encode(out); id.encode(out);
    }
    fn decode(r: &mut crate::codec::Reader<'_>) -> crate::Result<Self> {
        use crate::codec::Binary;
        Ok(match u8::decode(r)? {
            0 => Self::Person(u64::decode(r)?), 1 => Self::Work(u64::decode(r)?), 2 => Self::Structure(u64::decode(r)?),
            3 => Self::Market(u64::decode(r)?), 4 => Self::Building(u64::decode(r)?), 5 => Self::Road(u64::decode(r)?),
            6 => Self::Irrigation(u64::decode(r)?), 7 => Self::Loot(u64::decode(r)?), 8 => Self::Tile(crate::Pos::decode(r)?),
            9 => Self::Production(u64::decode(r)?),
            _ => return Err(crate::Error::invalid("invalid approach target tag")),
        })
    }
}
