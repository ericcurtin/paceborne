// SPDX-License-Identifier: Apache-2.0
use paceborne_core::{geo::Pos, Sport};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// A list without the entries of other versions that this one cannot read.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Known<T>(pub Vec<T>);

impl<'de, T: DeserializeOwned> Deserialize<'de> for Known<T> {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Known<T>, D::Error> {
        let all = Vec::<serde_json::Value>::deserialize(from)?;
        Ok(Known(all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()))
    }
}

macro_rules! data {
    ($($(#[$doc:meta])* $name:ident { $($(#[$fd:meta])* $field:ident: $ty:ty,)* })*) => {
        $($(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name { $($(#[$fd])* pub $field: $ty,)* })*
    };
}

macro_rules! choice {
    ($($(#[$doc:meta])* $name:ident { $($(#[$vd:meta])* $variant:ident,)* })*) => {
        $($(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($(#[$vd])* $variant,)* }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant,)*];
        })*
    };
}

choice! {
    /// Who can see something. Nobody else is the start.
    Seen { #[default] Me, Followers, /** Everybody on the server, and whoever has the link. */ All, }
    Sex { #[default] Unsaid, Female, Male, Other, }
    Follow { #[default] No, Asked, Yes, }
    Role { /** Waits to be let in. */ Asks, #[default] Member, Helper, Owner, }
    Aim {
        #[default] MostDistance, MostTime, MostAscent, MostActivities, MostEffort,
        /// The longest single activity.
        Longest,
        /// The best time for at least `meters`.
        Fastest,
        /// All together reach `goal`.
        Together,
    }
    NewsKind { #[default] Comment, Cheer, /** Somebody wrote my name. */ Called, Follows, /** Wants to follow me. */ Asks, }
    About { #[default] Item, Comment, Person, Club, Segment, }
    /// Whom a leaderboard shows.
    Among { #[default] All, Followed, }
}

data! {
    /// What everybody on the server may know about somebody.
    Person {
        name: String,
        shown: String,
        text: String,
        has_picture: bool,
        /// Whether I follow, and am followed.
        follow: Follow,
        follows_me: bool,
        /// They have to say yes to followers.
        approves: bool,
        blocked: bool,
        muted: bool,
        me: bool,
    }
    /// A person with what is only shown to those who may see it.
    Profile {
        person: Person,
        followers: u32,
        following: u32,
        /// The last four weeks and the whole time, of the activities that I may see.
        weeks: Sum,
        ever: Sum,
        items: Vec<Item>,
    }
    Sum { count: u32, meters: f64, moving_s: f64, ascent: f64, }
    /// What I say about myself.
    Mine {
        shown: String,
        text: String,
        /// Followers have to ask.
        approves: bool,
        /// Others find me by name.
        findable: bool,
        /// Only for groups in leaderboards, shown to nobody.
        sex: Sex,
        born: Option<u16>,
        /// One of `CLASSES`, never the weight itself.
        heavy: Option<u8>,
    }
    /// An activity as it leaves the device: hidden places are cut out and hidden values left away.
    Shared {
        /// The same activity again replaces the one before.
        key: String,
        sport: Sport,
        name: String,
        note: String,
        /// Without the hour when that is hidden.
        start_ms: i64,
        offset_min: i32,
        hour_hidden: bool,
        race: bool,
        meters: f64,
        moving_s: f64,
        elapsed_s: f64,
        ascent: Option<f64>,
        avg_heart: Option<f64>,
        avg_power: Option<f64>,
        kcal: Option<f64>,
        effort: Option<f64>,
        gear: Option<String>,
    }
    /// One point of a shared track.
    Spot {
        /// Seconds since the start.
        t: f32,
        lat: f64,
        lon: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        alt: Option<f32>,
        d: f32,
        #[serde(skip_serializing_if = "Option::is_none")]
        heart: Option<u8>,
    }
    Item {
        id: String,
        by: Person,
        at_ms: i64,
        seen: Seen,
        club: Option<Club>,
        /// The text of a post.
        text: String,
        /// A post has a picture.
        picture: bool,
        activity: Option<Shared>,
        /// The way in a few places, for a small picture.
        line: Vec<Pos>,
        cheers: u32,
        cheered: bool,
        comments: u32,
        muted: bool,
        /// Others who were on the same way at the same time.
        with: Vec<Person>,
    }
    /// What others did that has to do with me.
    News { kind: NewsKind, by: Person, at_ms: i64, item: Option<String>, /** The name of the item, or what was written. */ text: String, }
    Comment { id: String, by: Person, at_ms: i64, text: String, mine: bool, /** I may take it away. */ can_delete: bool, }
    Track { id: String, person: String, start_ms: i64, points: Vec<Spot>, }
    Thread { id: String, title: String, people: Vec<Person>, last: String, last_ms: i64, unread: u32, }
    Message { id: String, by: Person, at_ms: i64, text: String, item: Option<Item>, route: Option<SentRoute>, }
    /// A route in a message as it is shown there. All of it has its own question.
    SentRoute { name: String, sport: Sport, meters: f64, line: Vec<Pos>, }
    Club { id: String, name: String, text: String, /** Anybody may come in. */ open: bool, people: u32, role: Option<Role>, }
    ClubPage { club: Club, people: Vec<(Person, Role)>, board: Vec<Place>, events: Vec<Event>, items: Vec<Item>, }
    Event {
        id: String,
        club: Option<Club>,
        by: Person,
        title: String,
        text: String,
        /// The next time it takes place.
        at_ms: i64,
        offset_min: i32,
        minutes: u32,
        place: String,
        pos: Option<Pos>,
        way: Vec<Pos>,
        sport: Sport,
        meters: Option<f64>,
        /// Such as "Easy, 6:30".
        groups: Vec<String>,
        every_days: Option<u16>,
        places: Option<u32>,
        going: Vec<Person>,
        /// I come, with the number of the group.
        me: Option<u8>,
        /// Those who were there, by the tracks they shared.
        came: Vec<Person>,
        seen: Seen,
    }
    Challenge {
        id: String,
        club: Option<Club>,
        by: Person,
        title: String,
        text: String,
        aim: Aim,
        /// None are all.
        sports: Vec<Sport>,
        meters: Option<f64>,
        goal: Option<f64>,
        from_ms: i64,
        to_ms: i64,
        people: u32,
        joined: bool,
        seen: Seen,
    }
    /// A line of a leaderboard.
    Place { rank: u32, person: Person, value: f64, at_ms: i64, item: Option<String>, }
    Segment {
        id: String,
        name: String,
        sport: Sport,
        line: Vec<Pos>,
        meters: f64,
        up: Option<f64>,
        dangerous: bool,
        people: u32,
        best_s: Option<f64>,
        mine_s: Option<f64>,
        /// Who was here most often in the last 90 days, with the number of visits. Only for a single segment.
        regular: Option<Place>,
    }
    /// The week of somebody, as far as they send it.
    Week { steps: Option<u32>, meters: Option<f64>, effort: Option<f64>, }
    WeekPlace { person: Person, week: Week, }
    Live {
        token: String,
        person: Person,
        title: String,
        started_ms: i64,
        until_ms: i64,
        ended: bool,
        /// The last sign of life, which need not have a position.
        heard_ms: i64,
        spots: Vec<Spot>,
    }
    Report { id: String, by: Person, about: About, target: String, /** What it was about. */ shown: String, text: String, at_ms: i64, }
    Device { id: String, label: String, made_ms: i64, used_ms: i64, this: bool, }
    Greeting { version: u32, name: String, /** Strangers may make an account. */ open: bool, /** Nobody has an account yet. */ fresh: bool, }
    Me { person: Person, mine: Mine, owner: bool, asks: u32, unread: u32, reports: u32, news: u32, }
    Pass { token: String, me: Me, }
    File { name: String, at_ms: i64, size: u64, }
}
