// SPDX-License-Identifier: Apache-2.0
//! The base: what is found on runs is spent on buildings, and buildings open new things.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Item {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
}

const fn item(id: &'static str, name: &'static str, about: &'static str) -> Item {
    Item { id, name, about }
}

pub const ITEMS: [Item; 12] = [
    item("lamp-oil", "Lamp oil", "Keeps the light burning."),
    item("rope", "Rope", "For boats, nets and ladders."),
    item("tins", "Tinned food", "Labels long gone. Every meal is a surprise."),
    item("bandage", "Bandages", "Clean, if you do not ask how old."),
    item("copper", "Copper wire", "Radios eat it by the metre."),
    item("timber", "Timber", "Doors, floors and firewood."),
    item("seeds", "Seeds", "Next year in a paper bag."),
    item("tools", "Hand tools", "Everybody borrows them. Nobody returns them."),
    item("batteries", "Batteries", "Half full is still full enough."),
    item("cloth", "Sailcloth", "Tents, coats and, once a year, sails."),
    item("books", "Books", "The school takes any of them."),
    item("medicine", "Medicine", "Goes straight to the infirmary."),
];

pub fn item_name(id: &str) -> String {
    ITEMS.iter().find(|i| i.id == id).map_or_else(|| id.replace('-', " "), |i| i.name.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Building {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub levels: u8,
    /// Needed for the first level; each level more needs as much again.
    pub cost: &'static [(&'static str, u32)],
    /// How much the settlement grows with each level.
    pub people: u32,
    pub after: Option<&'static str>,
    /// The mission in which the reason for it comes up.
    pub mission: Option<&'static str>,
    /// What each level gives.
    pub gives: &'static [(Need, u32)],
}

/// What the people at the base live on. All of it is counted in people that it is enough for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Need {
    Food,
    Beds,
    Spirits,
    Safety,
}

impl Need {
    pub const ALL: [Need; 4] = [Need::Food, Need::Beds, Need::Spirits, Need::Safety];

    pub fn name(self) -> &'static str {
        match self {
            Need::Food => "Food",
            Need::Beds => "Beds",
            Need::Spirits => "Spirits",
            Need::Safety => "Safety",
        }
    }
}

/// A piece of ground that can be cleared. Each building stands on one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Land {
    pub name: &'static str,
    pub about: &'static str,
    pub cost: &'static [(&'static str, u32)],
}

/// Buildings that fit inside the old wall of the station.
pub const YARD: usize = 5;

pub const LAND: [Land; 7] = [
    Land {
        name: "The keepers' car park",
        about: "Two cars, no wheels, one family of hens.",
        cost: &[("tools", 1), ("rope", 1)],
    },
    Land {
        name: "The south green",
        about: "It was a putting green. Dilys has the scorecards.",
        cost: &[("tools", 1), ("timber", 2)],
    },
    Land {
        name: "Nettle Bank",
        about: "Nettles to the shoulder, good soil below.",
        cost: &[("tools", 2), ("cloth", 1)],
    },
    Land {
        name: "The top of the slip",
        about: "Level, dry, and full of other people's nets.",
        cost: &[("rope", 3), ("timber", 2)],
    },
    Land { name: "The coal yard", about: "No coal. Plenty of yard.", cost: &[("tools", 2), ("timber", 3)] },
    Land {
        name: "Sheep Field",
        about: "The sheep were asked. They have moved over.",
        cost: &[("timber", 4), ("rope", 2)],
    },
    Land {
        name: "The far side of the wall",
        about: "Nobody thought we would need it. Now we do.",
        cost: &[("tools", 3), ("timber", 4), ("rope", 2)],
    },
];

pub const BUILDINGS: [Building; 12] = [
    Building {
        id: "lamp",
        name: "Lamp room",
        about: "A brighter light brings more people in.",
        levels: 5,
        cost: &[("lamp-oil", 3), ("copper", 1)],
        people: 4,
        after: None,
        mission: None,
        gives: &[(Need::Safety, 8)],
    },
    Building {
        id: "kitchen",
        name: "Kitchen",
        about: "Hot meals, and a table long enough for everybody.",
        levels: 4,
        cost: &[("tins", 3), ("timber", 2)],
        people: 5,
        after: None,
        mission: None,
        gives: &[(Need::Food, 19), (Need::Spirits, 2)],
    },
    Building {
        id: "infirmary",
        name: "Infirmary",
        about: "Four beds and one very stubborn doctor.",
        levels: 4,
        cost: &[("bandage", 3), ("medicine", 1)],
        people: 3,
        after: Some("kitchen"),
        mission: Some("s01m02"),
        gives: &[(Need::Beds, 5), (Need::Safety, 6)],
    },
    Building {
        id: "radio",
        name: "Radio room",
        about: "Better reception, more broadcasts.",
        levels: 4,
        cost: &[("copper", 3), ("batteries", 2)],
        people: 2,
        after: Some("lamp"),
        mission: Some("s01m05"),
        gives: &[(Need::Spirits, 16)],
    },
    Building {
        id: "garden",
        name: "Walled garden",
        about: "Out of the wind. Potatoes first, flowers later.",
        levels: 4,
        cost: &[("seeds", 3), ("tools", 1)],
        people: 4,
        after: Some("kitchen"),
        mission: None,
        gives: &[(Need::Food, 20)],
    },
    Building {
        id: "boats",
        name: "Boat shed",
        about: "From here the islands are within reach.",
        levels: 4,
        cost: &[("rope", 3), ("cloth", 2), ("timber", 1)],
        people: 3,
        after: Some("lamp"),
        mission: Some("s01m10"),
        gives: &[(Need::Food, 7), (Need::Safety, 4)],
    },
    Building {
        id: "workshop",
        name: "Workshop",
        about: "If it is broken, it comes here. If it works, it comes here later.",
        levels: 4,
        cost: &[("tools", 3), ("timber", 2)],
        people: 3,
        after: Some("kitchen"),
        mission: Some("s01m09"),
        gives: &[(Need::Safety, 5), (Need::Beds, 8)],
    },
    Building {
        id: "school",
        name: "School",
        about: "One room, eleven children, no agreement on anything.",
        levels: 3,
        cost: &[("books", 4), ("timber", 2)],
        people: 6,
        after: Some("garden"),
        mission: Some("s01m24"),
        gives: &[(Need::Spirits, 18)],
    },
    Building {
        id: "wall",
        name: "Sea wall",
        about: "Everybody sleeps better behind it.",
        levels: 5,
        cost: &[("timber", 4), ("tools", 1), ("rope", 1)],
        people: 5,
        after: Some("workshop"),
        mission: Some("s01m13"),
        gives: &[(Need::Safety, 14)],
    },
    Building {
        id: "cottages",
        name: "Cottages",
        about: "Four walls, a door that shuts, and somebody else on the other side of it.",
        levels: 5,
        cost: &[("timber", 3), ("cloth", 1)],
        people: 6,
        after: None,
        mission: None,
        gives: &[(Need::Beds, 26)],
    },
    Building {
        id: "room",
        name: "Long room",
        about: "For meetings, dancing, and arguments about the piano.",
        levels: 3,
        cost: &[("timber", 3), ("batteries", 1)],
        people: 3,
        after: Some("kitchen"),
        mission: Some("s01m16"),
        gives: &[(Need::Spirits, 18)],
    },
    Building {
        id: "lookout",
        name: "Lookout",
        about: "A chair, a bell, and somebody awake in it.",
        levels: 3,
        cost: &[("timber", 2), ("rope", 2)],
        people: 2,
        after: Some("lamp"),
        mission: Some("s01m19"),
        gives: &[(Need::Safety, 12)],
    },
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Base {
    pub items: BTreeMap<String, u32>,
    pub built: BTreeMap<String, u8>,
    /// Pieces of [`LAND`] that are cleared.
    pub land: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cannot {
    Unknown,
    Finished,
    NeedsFirst(&'static str),
    /// The mission that opens it.
    NeedsMission(&'static str),
    NoLand,
    Missing,
}

impl Base {
    pub fn level(&self, building: &str) -> u8 {
        self.built.get(building).copied().unwrap_or(0)
    }

    pub fn add(&mut self, items: &BTreeMap<String, u32>) {
        for (item, count) in items {
            *self.items.entry(item.clone()).or_default() += count;
        }
    }

    pub fn cost(&self, building: &Building) -> Vec<(&'static str, u32)> {
        let times = u32::from(self.level(building.id)) + 1;
        building.cost.iter().map(|(item, n)| (*item, n * times)).collect()
    }

    fn has(&self, cost: &[(&str, u32)]) -> bool {
        cost.iter().all(|(item, n)| self.items.get(*item).copied().unwrap_or(0) >= *n)
    }

    fn pay(&mut self, cost: &[(&str, u32)]) {
        for (item, n) in cost {
            if let Some(have) = self.items.get_mut(*item) {
                *have -= n;
            }
        }
        self.items.retain(|_, n| *n > 0);
    }

    /// Pieces of ground on which nothing stands.
    pub fn room(&self) -> usize {
        (YARD + usize::from(self.land)).saturating_sub(self.built.len())
    }

    /// The ground that can be cleared next, and whether the store has enough for it.
    pub fn next_land(&self) -> Option<(&'static Land, bool)> {
        LAND.get(usize::from(self.land)).map(|l| (l, self.has(l.cost)))
    }

    pub fn clear_land(&mut self) -> bool {
        let Some((land, true)) = self.next_land() else { return false };
        self.pay(land.cost);
        self.land += 1;
        true
    }

    /// `done` says whether a mission is finished.
    pub fn can_build(&self, id: &str, done: impl Fn(&str) -> bool) -> Result<&'static Building, Cannot> {
        let building = BUILDINGS.iter().find(|b| b.id == id).ok_or(Cannot::Unknown)?;
        if self.level(id) >= building.levels {
            return Err(Cannot::Finished);
        }
        if let Some(after) = building.after.filter(|a| self.level(a) == 0) {
            return Err(Cannot::NeedsFirst(after));
        }
        // What stands already stays open.
        if self.level(id) == 0 {
            if let Some(mission) = building.mission.filter(|m| !done(m)) {
                return Err(Cannot::NeedsMission(mission));
            }
            if self.room() == 0 {
                return Err(Cannot::NoLand);
            }
        }
        self.has(&self.cost(building)).then_some(building).ok_or(Cannot::Missing)
    }

    pub fn build(&mut self, id: &str, done: impl Fn(&str) -> bool) -> Result<u8, Cannot> {
        let building = self.can_build(id, done)?;
        self.pay(&self.cost(building));
        let level = self.built.entry(id.into()).or_default();
        *level += 1;
        Ok(*level)
    }

    /// Everything that the work so far has cost.
    pub fn spent(&self) -> BTreeMap<String, u32> {
        let mut out = BTreeMap::new();
        for b in &BUILDINGS {
            // Level n costs n times the first level.
            let level = u32::from(self.level(b.id));
            for (item, n) in b.cost.iter().filter(|_| level > 0) {
                *out.entry(item.to_string()).or_default() += n * level * (level + 1) / 2;
            }
        }
        out
    }

    /// Takes every building down and puts all it cost back into the store. Cleared ground stays clear.
    pub fn restart(&mut self) {
        let back = self.spent();
        self.add(&back);
        self.built.clear();
    }

    /// People for whom there is enough of something. `runs` are the days with a run in the last
    /// week: they lift the spirits, and a week without one takes nothing away.
    pub fn enough(&self, need: Need, runs: u32) -> u32 {
        let start = match need {
            Need::Food => 20,
            Need::Beds => 22,
            Need::Spirits => 24 + 6 * runs.min(4),
            Need::Safety => 24,
        };
        let given = |b: &Building| b.gives.iter().filter(|g| g.0 == need).map(|g| g.1).sum::<u32>();
        start + BUILDINGS.iter().map(|b| given(b) * u32::from(self.level(b.id))).sum::<u32>()
    }

    /// People who would like to live here.
    pub fn wish(&self) -> u32 {
        14 + BUILDINGS.iter().map(|b| b.people * u32::from(self.level(b.id))).sum::<u32>()
    }

    /// What keeps more people from staying, if anything does.
    pub fn short_of(&self, runs: u32) -> Option<Need> {
        let least = Need::ALL.into_iter().min_by_key(|n| self.enough(*n, runs))?;
        (self.enough(least, runs) < self.wish()).then_some(least)
    }

    /// People who live at the base: as many as wish to and as it is enough for.
    pub fn people(&self, runs: u32) -> u32 {
        Need::ALL.into_iter().map(|n| self.enough(n, runs)).fold(self.wish(), u32::min)
    }

    /// The share of all building work that is done.
    pub fn progress(&self) -> f32 {
        let all: u32 = BUILDINGS.iter().map(|b| u32::from(b.levels)).sum();
        let done: u32 = BUILDINGS.iter().map(|b| u32::from(self.level(b.id))).sum();
        done as f32 / all as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_built_in_some_order() {
        let mut base = Base::default();
        let all = |_: &str| true;
        assert_eq!(base.can_build("lamp", all), Err(Cannot::Missing));
        assert_eq!(base.can_build("school", all), Err(Cannot::NeedsFirst("garden")));
        base.add(&ITEMS.iter().map(|i| (i.id.to_string(), 500)).collect());
        while base.progress() < 1.0 {
            let before = base.progress();
            for b in &BUILDINGS {
                let _ = base.build(b.id, all);
            }
            base.clear_land();
            assert!(base.progress() > before);
        }
        assert_eq!(base.build("lamp", all), Err(Cannot::Finished));
        assert_eq!((base.room(), base.next_land()), (0, None));
        // The whole of it is enough for everybody who wants to come, also in a week of rest.
        assert_eq!((base.people(0), base.short_of(0)), (base.wish(), None));
        assert!(base.people(0) > 150);
    }

    #[test]
    fn a_building_waits_for_its_mission_and_for_ground() {
        let mut base = Base::default();
        base.add(&ITEMS.iter().map(|i| (i.id.to_string(), 100)).collect());
        let early = |m: &str| m == "s01m02";
        for id in ["lamp", "kitchen", "garden", "cottages"] {
            base.build(id, early).unwrap();
        }
        assert_eq!(base.can_build("radio", early), Err(Cannot::NeedsMission("s01m05")));
        base.build("infirmary", early).unwrap();
        assert_eq!(base.can_build("radio", |_| true), Err(Cannot::NoLand));
        // More of what stands needs no ground.
        base.build("lamp", early).unwrap();
        assert!(base.clear_land());
        assert_eq!((base.room(), base.items["tools"]), (1, 98));
        base.build("radio", |_| true).unwrap();
        base.restart();
        assert_eq!((base.land, base.room()), (1, YARD + 1));
    }

    #[test]
    fn as_many_people_stay_as_there_is_enough_for() {
        let mut base = Base::default();
        assert_eq!((base.people(0), base.short_of(0)), (14, None));
        base.built = BTreeMap::from([("lamp".into(), 3)]);
        assert_eq!((base.wish(), base.people(3), base.short_of(3)), (26, 20, Some(Need::Food)));
        base.built.insert("kitchen".into(), 1);
        assert_eq!((base.people(3), base.short_of(3)), (22, Some(Need::Beds)));
        assert!(base.enough(Need::Spirits, 4) > base.enough(Need::Spirits, 0));
        assert_eq!(base.enough(Need::Spirits, 7), base.enough(Need::Spirits, 4));
    }

    #[test]
    fn a_new_start_gives_everything_back() {
        let mut base = Base::default();
        let all: BTreeMap<String, u32> = ITEMS.iter().map(|i| (i.id.to_string(), 60)).collect();
        base.add(&all);
        for id in ["lamp", "kitchen", "kitchen", "radio", "kitchen", "garden"] {
            base.build(id, |_| true).unwrap();
        }
        assert_ne!(base.items, all);
        base.restart();
        assert_eq!((base.items, base.built.len()), (all, 0));
    }

    #[test]
    fn building_uses_the_items_up() {
        let mut base = Base::default();
        base.add(&BTreeMap::from([("lamp-oil".into(), 4), ("copper".into(), 1)]));
        assert_eq!(base.build("lamp", |_| true), Ok(1));
        assert_eq!(base.items, BTreeMap::from([("lamp-oil".to_string(), 1)]));
        assert_eq!(base.can_build("lamp", |_| true), Err(Cannot::Missing));
    }

    #[test]
    fn costs_name_real_items() {
        for (item, _) in BUILDINGS.iter().map(|b| b.cost).chain(LAND.iter().map(|l| l.cost)).flatten() {
            assert!(ITEMS.iter().any(|i| i.id == *item), "{item}");
        }
        for mission in BUILDINGS.iter().filter_map(|b| b.mission) {
            assert!(crate::library::library().mission(mission).is_some(), "{mission}");
        }
        // Room for each of them in the end.
        assert_eq!(YARD + LAND.len(), BUILDINGS.len());
    }
}
