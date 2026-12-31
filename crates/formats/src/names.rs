// SPDX-License-Identifier: Apache-2.0
//! The names other programs use for sports.

use paceborne_core::sport::Sport;

/// Every name in small letters and digits only.
const NAMES: &[(Sport, &[&str])] = &[
    (
        Sport::Run,
        &[
            "running",
            "9",
            "jogging",
            "streetrunning",
            "roadrunning",
            "outdoorrun",
            "runningjogging",
            "ultrarun",
            "indooroutdoorrun",
        ],
    ),
    (
        Sport::Walk,
        &[
            "walking",
            "10",
            "casualwalking",
            "speedwalking",
            "outdoorwalk",
            "walkingfitness",
            "powerwalking",
            "nordicwalking",
            "strollerwalking",
        ],
    ),
    (Sport::Hike, &["hiking", "4", "mountaineering", "rucking", "backpacking"]),
    (
        Sport::Ride,
        &[
            "cycling",
            "biking",
            "1",
            "bike",
            "roadbiking",
            "roadcycling",
            "outdoorbike",
            "bicycling",
            "outdoorcycle",
            "cyclocross",
            "trackcycling",
            "recumbentcycling",
        ],
    ),
    (
        Sport::Treadmill,
        &["treadmillrunning", "treadmillrun", "indoorrunning", "indoorrun", "virtualrun", "runningtreadmill"],
    ),
    (Sport::TreadmillWalk, &["treadmillwalking", "indoorwalking", "indoorwalk", "walkingtreadmill"]),
    (Sport::TrailRun, &["trailrunning"]),
    (Sport::TrackRun, &["trackrunning"]),
    (
        Sport::IndoorRide,
        &[
            "indoorcycling",
            "virtualride",
            "spinning",
            "stationarybike",
            "stationarybiking",
            "bikingstationary",
            "exercisebike",
            "indoorcycle",
            "indoorbiking",
            "spin",
            "bikingspinning",
            "handcyclingindoor",
        ],
    ),
    (Sport::GravelRide, &["gravelcycling", "gravel", "gravelunpavedcycling"]),
    (
        Sport::MountainBike,
        &[
            "mountainbiking",
            "mountainbikeride",
            "mtb",
            "bikingmountain",
            "downhillbiking",
            "ebikemountain",
            "emountainbikeride",
            "bmx",
        ],
    ),
    (Sport::EBike, &["ebikeride", "ebiking", "electricbike", "electricbiking", "ebikefitness"]),
    (Sport::Handcycle, &["handcycling", "bikinghand"]),
    (Sport::Velomobile, &["velomobileride"]),
    (Sport::Wheelchair, &["wheelchairwalkpace", "wheelchairrunpace", "wheelchairpushwalk", "wheelchairpushrun"]),
    (Sport::PoolSwim, &["swim", "swimming", "16", "lapswimming", "poolswimming", "swimmingpool"]),
    (Sport::OpenSwim, &["openwaterswimming", "openwaterswim", "openwater", "swimmingopenwater"]),
    (Sport::Row, &["rowing", "23", "canoeing", "canoe"]),
    (Sport::IndoorRow, &["indoorrowing", "rowingmachine", "rower", "virtualrow"]),
    (Sport::Kayak, &["kayaking", "paddling", "rafting", "paddlesports", "whitewater"]),
    (Sport::Paddleboard, &["standuppaddling", "standuppaddleboarding", "paddleboarding", "sup"]),
    (Sport::Surf, &["surfing", "surfingsports"]),
    (Sport::Windsurf, &["windsurfing"]),
    (Sport::Kitesurf, &["kitesurfing", "kiteboarding"]),
    (Sport::Sail, &["sailing", "boating"]),
    (Sport::AlpineSki, &["skiing", "alpineskiing", "downhillskiing", "resortskiing", "skiingdownhill"]),
    (Sport::TourSki, &["backcountryski", "backcountryskiing", "skitouring", "skiingbackcountry"]),
    (
        Sport::NordicSki,
        &["crosscountryskiing", "nordicskiing", "skateskiing", "skiingcrosscountry", "rollerski", "rollerskiing"],
    ),
    (Sport::Snowboard, &["snowboarding"]),
    (Sport::Snowshoe, &["snowshoeing"]),
    (Sport::IceSkate, &["iceskating", "skating"]),
    (Sport::InlineSkate, &["inlineskating", "rollerskating", "rollerblading", "skatingsports"]),
    (Sport::Skateboard, &["skateboarding"]),
    (Sport::Elliptical, &["ellipticaltrainer"]),
    (
        Sport::Stairs,
        &[
            "stairstepper",
            "stairclimbing",
            "stairclimber",
            "stairclimbingmachine",
            "floorclimbing",
            "stepper",
            "steptraining",
        ],
    ),
    (
        Sport::Strength,
        &[
            "weighttraining",
            "strengthtraining",
            "traditionalstrengthtraining",
            "functionalstrengthtraining",
            "weights",
            "weightlifting",
            "weightmachine",
            "calisthenics",
            "crossfit",
            "kettlebell",
            "bodyweight",
        ],
    ),
    (Sport::Hybrid, &["hybridrace", "hybridtraining"]),
    (
        Sport::Hiit,
        &[
            "highintensityintervaltraining",
            "intervaltraining",
            "intervalworkout",
            "bootcamp",
            "circuittraining",
            "aerobicworkout",
        ],
    ),
    (Sport::Core, &["coretraining"]),
    (Sport::Yoga, &[]),
    (Sport::Pilates, &["barre"]),
    (
        Sport::Stretch,
        &["stretching", "flexibility", "flexibilitytraining", "cooldown", "preparationandrecovery", "mindandbody"],
    ),
    (Sport::Dance, &["dancing", "cardiodance", "socialdance", "zumba", "aerobics"]),
    (Sport::Martial, &["martialarts", "mixedmartialarts", "karate", "judo", "taichi", "fencing", "wrestling"]),
    (Sport::Boxing, &["kickboxing"]),
    (Sport::Climb, &["climbing", "rockclimbing", "indoorclimbing", "bouldering"]),
    (
        Sport::Football,
        &[
            "soccer",
            "footballsoccer",
            "americanfootball",
            "footballamerican",
            "footballaustralian",
            "australianfootball",
        ],
    ),
    (Sport::Rugby, &[]),
    (Sport::Hockey, &["fieldhockey", "icehockey", "lacrosse"]),
    (Sport::Basketball, &["netball", "handball"]),
    (Sport::Volleyball, &["beachvolleyball", "volleyballbeach", "volleyballindoor"]),
    (Sport::Tennis, &[]),
    (Sport::Padel, &["paddletennis"]),
    (Sport::Pickleball, &[]),
    (Sport::Badminton, &[]),
    (Sport::Squash, &["racquetball"]),
    (Sport::TableTennis, &["pingpong"]),
    (Sport::Golf, &["discgolf"]),
    (Sport::Garden, &["gardening", "housework", "yardwork"]),
    (
        Sport::Other,
        &[
            "workout",
            "sport",
            "generic",
            "training",
            "cardio",
            "cardiotraining",
            "mixedcardio",
            "crosstraining",
            "aerobic",
            "fitnessequipment",
            "unknown",
        ],
    ),
];

/// `None` when nobody here knows the name.
pub fn sport(name: &str) -> Option<Sport> {
    let mut key: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    if let Some(short) = key.strip_prefix("hkworkoutactivitytype") {
        key = short.to_string();
    }
    let own = Sport::ALL.iter().copied().find(|s| s.key().replace('-', "") == key);
    own.or_else(|| NAMES.iter().find(|(_, names)| names.contains(&key.as_str())).map(|(s, _)| *s))
}

/// Without its own name for the sport, a long name still tells the kind.
pub fn sport_like(name: &str) -> Sport {
    if let Some(s) = sport(name) {
        return s;
    }
    let low = name.to_ascii_lowercase();
    let has = |word: &str| low.contains(word);
    match () {
        () if has("trail") && has("run") => Sport::TrailRun,
        () if has("treadmill") => Sport::Treadmill,
        () if has("run") || has("jog") => Sport::Run,
        () if has("walk") => Sport::Walk,
        () if has("hik") => Sport::Hike,
        () if has("cycl") || has("bik") || has("ride") => Sport::Ride,
        () if has("swim") => Sport::PoolSwim,
        () if has("ski") => Sport::AlpineSki,
        () if has("row") => Sport::Row,
        () if has("yoga") => Sport::Yoga,
        () if has("strength") || has("weight") => Sport::Strength,
        () => Sport::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_usual_names() {
        for (name, want) in [
            ("Running", Sport::Run),
            ("trail_running", Sport::TrailRun),
            ("Biking", Sport::Ride),
            ("E-Bike Ride", Sport::EBike),
            ("Weight Training", Sport::Strength),
            ("HKWorkoutActivityTypeCrossCountrySkiing", Sport::NordicSki),
            ("9", Sport::Run),
            ("table-tennis", Sport::TableTennis),
            ("Open Water Swim", Sport::OpenSwim),
        ] {
            assert_eq!(sport(name), Some(want), "{name}");
        }
        assert_eq!(sport("Quidditch"), None);
        assert_eq!((sport_like("Evening jogging group"), sport_like("Quidditch")), (Sport::Run, Sport::Other));
    }

    #[test]
    fn no_name_stands_for_two_sports() {
        let mut seen = std::collections::BTreeMap::new();
        for (s, names) in NAMES {
            for n in *names {
                assert_eq!(seen.insert(*n, *s), None, "{n}");
                assert!(Sport::ALL.iter().all(|o| o.key().replace('-', "") != *n), "{n} is a key");
            }
        }
        assert_eq!(NAMES.len(), Sport::ALL.len());
    }
}
