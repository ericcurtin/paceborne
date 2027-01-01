// SPDX-License-Identifier: Apache-2.0
//! Shoes, bikes and what else wears out, with the way they have gone.

use crate::Keep;
use paceborne_core::{Activity, Sport};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    #[default]
    Shoes,
    Bike,
    /// A chain, tyres, brake pads: it goes where its bike goes.
    Part,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gear {
    pub id: String,
    pub name: String,
    pub sort: Sort,
    /// What it had already gone before the app knew it.
    pub before_m: f64,
    /// Remind when it has gone this far.
    pub limit_m: Option<f64>,
    /// New recordings of these sports use it.
    pub sports: Vec<Sport>,
    pub retired: bool,
    /// The bike that a part belongs to, by its id.
    pub on: Option<String>,
    /// When the part was fitted, in milliseconds. Earlier rides do not count.
    pub since_ms: i64,
}

impl Keep for Gear {
    const KIND: &'static str = "gear";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Gear {
    /// An activity names its gear by id. One from a file brings a name.
    pub fn is(&self, named: &str) -> bool {
        self.id == named || self.name == named
    }

    /// The activities it was used in. `all` is the other gear, for a part that goes where its bike goes.
    pub fn used<'a>(&'a self, activities: &'a [Activity], all: &'a [Gear]) -> impl Iterator<Item = &'a Activity> {
        let whole = match &self.on {
            Some(id) if self.sort == Sort::Part => all.iter().find(|g| g.id == *id),
            _ => Some(self),
        };
        let from = if self.sort == Sort::Part { self.since_ms } else { i64::MIN };
        activities.iter().filter(move |a| {
            a.start_ms >= from && a.gear.as_deref().is_some_and(|name| whole.is_some_and(|w| w.is(name)))
        })
    }

    pub fn meters(&self, activities: &[Activity], all: &[Gear]) -> f64 {
        self.before_m + self.used(activities, all).map(|a| a.summary.meters).sum::<f64>()
    }

    /// The part of its life that is used up.
    pub fn worn(&self, activities: &[Activity], all: &[Gear]) -> Option<f64> {
        self.limit_m.filter(|l| *l > 0.0).map(|l| self.meters(activities, all) / l)
    }
}

/// What a new recording of a sport uses.
pub fn usual(all: &[Gear], sport: Sport) -> Option<&Gear> {
    all.iter().find(|g| !g.retired && g.sports.contains(&sport))
}

/// What activities name that no gear stands for yet, each once, with the sort that its sports speak for.
/// It has no id so far.
pub fn unknown(all: &[Gear], activities: &[Activity]) -> Vec<Gear> {
    let mut out: Vec<(Gear, [usize; 3])> = Vec::new();
    for a in activities {
        let Some(name) = a.gear.as_ref().filter(|n| !n.is_empty() && !all.iter().any(|g| g.is(n))) else { continue };
        let at = out.iter().position(|(g, _)| g.name == *name).unwrap_or_else(|| {
            out.push((Gear { name: name.clone(), ..Gear::default() }, [0; 3]));
            out.len() - 1
        });
        let sort = if a.sport.is_ride() {
            1
        } else if a.sport.is_run() || a.sport.is_walk() {
            0
        } else {
            2
        };
        out[at].1[sort] += 1;
    }
    let most = |[shoes, bike, other]: [usize; 3]| {
        if shoes >= bike && shoes >= other {
            Sort::Shoes
        } else if bike >= other {
            Sort::Bike
        } else {
            Sort::Other
        }
    };
    out.into_iter().map(|(g, n)| Gear { sort: most(n), ..g }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::Summary;

    #[test]
    fn counts_by_id_and_by_name() {
        let run = |gear: &str| Activity {
            gear: Some(gear.into()),
            summary: Summary { meters: 10_000.0, ..Summary::default() },
            ..Activity::default()
        };
        let list = [run("g1"), run("Blue"), run("Red"), run("Red")];
        let blue = Gear {
            id: "g1".into(),
            name: "Blue".into(),
            before_m: 5000.0,
            limit_m: Some(50_000.0),
            sports: vec![Sport::Run],
            ..Gear::default()
        };
        assert_eq!((blue.meters(&list, &[]), blue.worn(&list, &[])), (25_000.0, Some(0.5)));
        let new = unknown(std::slice::from_ref(&blue), &list);
        assert_eq!(new, [Gear { name: "Red".into(), ..Gear::default() }]);
        assert_eq!(new[0].meters(&list, &[]), 20_000.0);
        let ride = Activity { sport: Sport::Ride, ..run("Grey") };
        assert_eq!(unknown(&[], &[ride])[0].sort, Sort::Bike);
        assert_eq!(usual(std::slice::from_ref(&blue), Sport::Run), Some(&blue));
        assert_eq!(usual(&[Gear { retired: true, ..blue }], Sport::Run), None);
    }

    #[test]
    fn a_part_goes_where_its_bike_goes() {
        let ride = |start_ms, gear: &str| Activity {
            start_ms,
            gear: Some(gear.into()),
            summary: Summary { meters: 40_000.0, ..Summary::default() },
            ..Activity::default()
        };
        let list = [ride(1, "b"), ride(10, "b"), ride(20, "Old Red"), ride(30, "other")];
        let bike = Gear { id: "b".into(), name: "Old Red".into(), sort: Sort::Bike, ..Gear::default() };
        let chain = Gear {
            id: "c".into(),
            sort: Sort::Part,
            on: Some("b".into()),
            since_ms: 5,
            limit_m: Some(160_000.0),
            ..Gear::default()
        };
        let all = [bike, chain.clone()];
        assert_eq!((chain.meters(&list, &all), chain.worn(&list, &all)), (80_000.0, Some(0.5)));
        assert_eq!(chain.used(&list, &all).map(|a| a.start_ms).collect::<Vec<_>>(), [10, 20]);
        assert_eq!(chain.meters(&list, &[]), 0.0, "without its bike it goes nowhere");
    }
}
