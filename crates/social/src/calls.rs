// SPDX-License-Identifier: Apache-2.0
//! Every question to the server with its answer. Each is sent as JSON to `/api/` and its path.

use crate::types::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    Sport,
};
use paceborne_formats::course::Course;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub trait Call: Serialize + DeserializeOwned + Send + 'static {
    type Answer: Serialize + DeserializeOwned + Send + 'static;
    const PATH: &'static str;
}

macro_rules! calls {
    ($($(#[$doc:meta])* $name:ident $path:literal { $($(#[$fd:meta])* $field:ident: $ty:ty,)* } -> $answer:ty;)*) => {
        $($(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct $name { $($(#[$fd])* pub $field: $ty,)* }

        impl Call for $name {
            type Answer = $answer;
            const PATH: &'static str = $path;
        })*

        pub const PATHS: &[&str] = &[$($path,)*];
    };
}

calls! {
    // Accounts
    Hello "hello" {} -> Greeting;
    SignUp "sign-up" {
        name: String, password: String, shown: String,
        /// Of a friend or of the owner. The first account needs the code from the log of the server.
        invite: String,
        device: String,
    } -> Pass;
    SignIn "sign-in" { name: String, password: String, device: String, } -> Pass;
    SignOut "sign-out" {} -> ();
    GetMe "me" {} -> Me;
    SetMe "set-me" { mine: Mine, } -> Me;
    /// A JPEG or PNG in base64, or nothing to take it away.
    SetPicture "set-picture" { picture: Option<String>, } -> ();
    GetPicture "picture" { name: String, } -> Option<String>;
    SetPassword "set-password" { old: String, new: String, } -> ();
    Devices "devices" {} -> Vec<Device>;
    EndDevice "end-device" { id: String, } -> ();
    NewInvite "invite" {} -> String;
    /// Takes away the account and everything that belongs to it.
    Leave "leave" { password: String, } -> ();
    /// All that the server has about me.
    Export "export" {} -> serde_json::Value;

    // People
    Find "find" { text: String, } -> Vec<Person>;
    GetProfile "profile" { name: String, } -> Profile;
    SetFollow "follow" { name: String, on: bool, } -> Follow;
    /// People who want to follow me.
    Asks "asks" {} -> Vec<Person>;
    AnswerAsk "answer-ask" { name: String, yes: bool, } -> ();
    DropFollower "drop-follower" { name: String, } -> ();
    /// Of me: those who follow, and those I follow.
    Followers "followers" {} -> (Vec<Person>, Vec<Person>);
    SetBlock "block" { name: String, on: bool, } -> ();
    SetMute "mute" { name: String, on: bool, } -> ();

    // What people share
    Share "share" { activity: Shared, points: Vec<Spot>, seen: Seen, club: Option<String>, /** May count in the shared heatmap. */ heat: bool, } -> Item;
    Post "post" { text: String, seen: Seen, club: Option<String>, /** A JPEG or PNG in base64. */ picture: Option<String>, } -> Item;
    GetItemPicture "item-picture" { id: String, } -> Option<String>;
    /// The newest first. They count as read then.
    GetNews "news" {} -> Vec<News>;
    SetSeen "set-seen" { id: String, seen: Seen, } -> ();
    Unshare "unshare" { id: String, } -> ();
    /// Of my activities: their keys with their numbers here.
    SharedKeys "shared" {} -> Vec<(String, String, Seen)>;
    Feed "feed" { /** Older than this. */ before_ms: Option<i64>, club: Option<String>, } -> Vec<Item>;
    GetItem "item" { id: String, } -> (Item, Vec<Comment>);
    GetTrack "track" { id: String, } -> Track;
    /// The tracks of all who were there together.
    GetTogether "together" { id: String, } -> Vec<Track>;
    LeaveTogether "leave-together" { id: String, } -> ();
    MuteItem "mute-item" { id: String, on: bool, } -> ();
    Cheer "cheer" { id: String, on: bool, } -> u32;
    Cheers "cheers" { id: String, } -> Vec<Person>;
    Say "comment" { id: String, text: String, } -> Comment;
    Unsay "delete-comment" { id: String, } -> ();

    // Messages
    Threads "threads" {} -> Vec<Thread>;
    /// With these people. A thread of two exists once.
    NewThread "new-thread" { names: Vec<String>, title: String, } -> Thread;
    Read "read" { thread: String, before_ms: Option<i64>, } -> Vec<Message>;
    Write "write" { thread: String, text: String, item: Option<String>, #[serde(default)] route: Option<Course>, } -> Message;
    /// The whole route of a message, with its turns.
    GetSentRoute "sent-route" { thread: String, message: String, } -> Course;
    LeaveThread "leave-thread" { thread: String, } -> ();

    // Clubs
    Clubs "clubs" { /** All that may be found, or only mine. */ all: bool, } -> Vec<Club>;
    SetClub "set-club" { id: Option<String>, name: String, text: String, open: bool, } -> Club;
    GetClub "club" { id: String, } -> ClubPage;
    JoinClub "join-club" { id: String, on: bool, } -> Option<Role>;
    /// Without a role the person goes.
    SetRole "set-role" { id: String, name: String, role: Option<Role>, } -> ();
    EndClub "end-club" { id: String, } -> ();

    // Events
    Events "events" { /** Near this place, within 50 km. */ near: Option<Pos>, } -> Vec<Event>;
    SetEvent "set-event" { event: Event, club: Option<String>, } -> Event;
    /// With the number of a group, or nothing for no.
    Come "come" { id: String, group: Option<u8>, } -> Event;
    EndEvent "end-event" { id: String, } -> ();

    // Challenges and leaderboards
    Challenges "challenges" {} -> Vec<Challenge>;
    SetChallenge "set-challenge" { challenge: Challenge, club: Option<String>, } -> Challenge;
    JoinChallenge "join-challenge" { id: String, on: bool, } -> ();
    GetBoard "board" { id: String, } -> (Challenge, Vec<Place>);
    GetTold "told" { id: String, } -> Vec<Told>;
    EndChallenge "end-challenge" { id: String, } -> ();
    /// Monday of the week as a date, and what I want to show of it.
    SetWeek "set-week" { monday: String, week: Week, } -> ();
    Weeks "weeks" { monday: String, } -> Vec<WeekPlace>;

    // Segments
    AddSegment "add-segment" { name: String, sport: Sport, line: Vec<Pos>, up: Option<f64>, } -> Segment;
    Segments "segments" { within: Bounds, sport: Option<Sport>, } -> Vec<Segment>;
    GetSegment "segment" {
        id: String, among: Among, club: Option<String>, sex: Option<Sex>,
        /// From this age, for ten years.
        age: Option<u8>,
        /// One of `CLASSES`.
        weight: Option<u8>,
        since_ms: Option<i64>,
    } -> (Segment, Vec<Place>);
    /// True marks a place where nobody should race: times are no longer kept.
    SetDangerous "dangerous" { id: String, on: bool, } -> ();
    EndSegment "end-segment" { id: String, } -> ();
    /// Cells of `HEAT` degrees with the number of people, only where there are enough.
    Heat "heat" { within: Bounds, sport: Option<Sport>, /** Only the last days. */ days: Option<u16>, } -> Vec<(i32, i32, u32)>;

    // Live position
    StartLive "start-live" { title: String, hours: u8, /** Followers see it in the app. Others need the link. */ followers: bool, } -> Live;
    SendLive "send-live" { token: String, spots: Vec<Spot>, } -> ();
    EndLive "end-live" { token: String, } -> ();
    Lives "lives" {} -> Vec<Live>;

    // Safety
    Tell "report" { about: About, target: String, text: String, } -> ();
    Reports "reports" {} -> Vec<Report>;
    /// Hide what was reported, close the account of a person, or do nothing.
    Decide "decide" { id: String, away: bool, } -> ();

    // Files for my other devices. The app encrypts them before.
    Files "files" {} -> Vec<File>;
    PutFile "put-file" { name: String, data: String, } -> ();
    GetFile "get-file" { name: String, } -> String;
    DropFile "drop-file" { name: String, } -> ();
}

/// Degrees of one cell of the shared heatmap: about 55 m to the north.
pub const HEAT: f64 = 0.0005;

/// Why the server did not do it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refused {
    pub why: Why,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// Sign in again.
    SignIn,
    NotFound,
    NotAllowed,
    Wrong,
    TooMany,
    Broken,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_path_is_there_once() {
        let mut paths = PATHS.to_vec();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), PATHS.len());
    }
}
