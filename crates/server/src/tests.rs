// SPDX-License-Identifier: Apache-2.0
//! Several people on one server, each with their own phone.

use crate::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    Sport,
};
use paceborne_formats::course::Course;
use paceborne_social::*;
use std::{path::Path, sync::atomic::Ordering};

const NOW: i64 = 1_798_538_400_000;
const HOUR: i64 = 3_600_000;
const HOME: Pos = Pos { lat: 53.35, lon: -6.26 };

struct World {
    server: Server,
}

/// Somebody with a pass.
struct Who<'a> {
    world: &'a World,
    token: String,
    name: &'static str,
}

impl World {
    fn new() -> World {
        let conf =
            Conf { name: "Club".into(), open: false, address: String::new(), code: "first".into(), room: 100_000 };
        let server = Server::open(Path::new(""), conf).unwrap();
        server.clock.store(NOW, Ordering::Relaxed);
        World { server }
    }

    fn sign_up(&self, name: &'static str, invite: String) -> Res<Who<'_>> {
        let call = SignUp {
            name: name.into(),
            password: format!("{name} has a long one"),
            shown: String::new(),
            invite,
            device: "Phone".into(),
        };
        self.server.call(None, call).map(|p| Who { world: self, token: p.token, name })
    }

    fn people<const N: usize>(&self, names: [&'static str; N]) -> [Who<'_>; N] {
        let mut first: Option<String> = None;
        names.map(|name| {
            let invite = match &first {
                None => "first".into(),
                Some(token) => self.server.call(Some(token), NewInvite {}).unwrap(),
            };
            let who = self.sign_up(name, invite).unwrap();
            first.get_or_insert_with(|| who.token.clone());
            who
        })
    }

    fn later(&self, ms: i64) {
        self.server.clock.fetch_add(ms, Ordering::Relaxed);
    }
}

impl Who<'_> {
    fn ask<C: Do>(&self, call: C) -> Res<C::Answer> {
        self.world.server.call(Some(&self.token), call)
    }

    #[track_caller]
    fn refused<C: Do>(&self, call: C) -> Why
    where
        C::Answer: std::fmt::Debug,
    {
        self.ask(call).unwrap_err().why
    }

    fn follow(&self, whom: &Who) {
        self.ask(SetFollow { name: whom.name.into(), on: true }).unwrap();
        whom.ask(AnswerAsk { name: self.name.into(), yes: true }).unwrap();
    }

    fn run(&self, key: &str, start: i64, pace: f64, seen: Seen) -> Item {
        self.run_from(HOME, key, start, pace, seen, None)
    }

    /// Three kilometres to the east with so many seconds for one.
    fn run_from(&self, from: Pos, key: &str, start: i64, pace: f64, seen: Seen, club: Option<String>) -> Item {
        let points: Vec<Spot> = (0..=300)
            .map(|i| {
                let d = f64::from(i) * 10.0;
                let p = from.moved(90.0, d);
                Spot { t: (d / 1000.0 * pace) as f32, lat: p.lat, lon: p.lon, d: d as f32, ..Spot::default() }
            })
            .collect();
        let activity = Shared {
            key: key.into(),
            name: format!("Run of {}", self.name),
            start_ms: start,
            meters: 3000.0,
            moving_s: pace * 3.0,
            elapsed_s: pace * 3.0,
            ..Shared::default()
        };
        self.ask(Share { activity, points, seen, club, heat: true }).unwrap()
    }

    fn sees(&self, id: &str) -> bool {
        let one = self.ask(GetItem { id: id.into() }).is_ok();
        assert_eq!(one, self.ask(GetTrack { id: id.into() }).is_ok());
        assert_eq!(one, self.ask(Cheers { id: id.into() }).is_ok());
        one
    }

    fn feed(&self) -> Vec<String> {
        self.ask(Feed { before_ms: None, club: None }).unwrap().into_iter().map(|i| i.id).collect()
    }
}

#[test]
fn accounts_need_a_code_or_an_invitation() {
    let w = World::new();
    assert!(w.server.call(None, Hello {}).unwrap().fresh);
    assert_eq!(w.sign_up("ann", "guess".into()).err().unwrap().why, Why::NotAllowed);
    let [ann, _ben] = w.people(["ann", "ben"]);
    assert!(ann.ask(GetMe {}).unwrap().owner);
    assert!(!w.server.call(None, Hello {}).unwrap().fresh);
    // An invitation works once, and the first code never again.
    let code = ann.ask(NewInvite {}).unwrap();
    assert!(w.sign_up("cat", code.clone()).is_ok());
    assert!(w.sign_up("dan", code).is_err());
    assert!(w.sign_up("dan", "first".into()).is_err());
    // A name that is taken does not use the invitation up.
    let code = ann.ask(NewInvite {}).unwrap();
    assert!(w.sign_up("ann", code.clone()).is_err());
    assert!(w.sign_up("dan", code).is_ok());
}

#[test]
fn passwords_are_guarded() {
    let w = World::new();
    let [ann] = w.people(["ann"]);
    let sign_in = |password: &str| {
        w.server.call(None, SignIn { name: "ann".into(), password: password.into(), device: "Desk".into() })
    };
    let other = sign_in("ann has a long one").unwrap().token;
    assert_eq!(ann.ask(Devices {}).unwrap().len(), 2);
    ann.ask(SetPassword { old: "ann has a long one".into(), new: "another long one".into() }).unwrap();
    // The other device is out, this one stays.
    assert_eq!(w.server.call(Some(&other), GetMe {}).unwrap_err().why, Why::SignIn);
    assert!(ann.ask(GetMe {}).is_ok());
    for _ in 0..8 {
        assert_eq!(sign_in("wrong wrong wrong").unwrap_err().why, Why::NotAllowed);
    }
    assert_eq!(sign_in("another long one").unwrap_err().why, Why::TooMany);
    w.later(HOUR);
    assert!(sign_in("another long one").is_ok());
    ann.ask(SignOut {}).unwrap();
    assert_eq!(ann.refused(GetMe {}), Why::SignIn);
}

#[test]
fn nothing_works_without_a_pass() {
    let w = World::new();
    w.people(["ann"]);
    for path in PATHS {
        if ["hello", "sign-up", "sign-in", "sign-out"].contains(path) {
            continue;
        }
        // Without its fields a question is not understood; those that have none need the pass.
        let e = http::answer(&w.server, path, None, b"{}").unwrap_err();
        assert!(matches!(e.why, Why::SignIn | Why::Wrong), "{path}: {e:?}");
    }
    assert_eq!(w.server.call(None, Feed { before_ms: None, club: None }).unwrap_err().why, Why::SignIn);
    assert_eq!(w.server.call(None, GetTrack { id: "x".into() }).unwrap_err().why, Why::SignIn);
}

#[test]
fn every_question_has_an_answer() {
    let (mut known, mut all) = (http::KNOWN.to_vec(), PATHS.to_vec());
    known.sort_unstable();
    all.sort_unstable();
    assert_eq!(known, all);
}

#[test]
fn only_the_chosen_people_see_an_activity() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let mine = ann.run("1", NOW - 10 * HOUR, 360.0, Seen::Me);
    let close = ann.run("2", NOW - 9 * HOUR, 360.0, Seen::Followers);
    let open = ann.run("3", NOW - 8 * HOUR, 360.0, Seen::All);
    // Asking to follow is not enough.
    assert_eq!(ben.ask(SetFollow { name: "ann".into(), on: true }).unwrap(), Follow::Asked);
    assert!(!ben.sees(&close.id) && ben.sees(&open.id));
    assert!(ben.feed().is_empty());
    assert_eq!(ann.ask(GetMe {}).unwrap().asks, 1);
    ann.ask(AnswerAsk { name: "ben".into(), yes: true }).unwrap();
    assert!(ben.sees(&close.id) && !ben.sees(&mine.id));
    assert_eq!(ben.feed(), [open.id.clone(), close.id.clone()]);
    assert!(!cat.sees(&close.id));
    // A page for strangers shows what is for everybody and nothing else.
    assert!(w.server.activity_page(&open.id).unwrap().contains("Run of ann"));
    let framed = w.server.embed_page(&open.id).unwrap();
    assert!(framed.contains("Run of ann") && framed.contains(&format!("href=\"/a/{}\"", open.id)));
    assert!(w.server.embed_page(&close.id).is_err());
    assert!(w.server.activity_page(&close.id).is_err() && w.server.activity_page(&mine.id).is_err());
    // The sums on a profile hold only what I may see.
    let count = |who: &Who| who.ask(GetProfile { name: "ann".into() }).unwrap().ever.count;
    assert_eq!((count(&ann), count(&ben), count(&cat)), (3, 2, 1));
    ann.ask(SetSeen { id: open.id.clone(), seen: Seen::Me }).unwrap();
    assert!(!cat.sees(&open.id) && w.server.activity_page(&open.id).is_err());
    ann.ask(DropFollower { name: "ben".into() }).unwrap();
    assert!(!ben.sees(&close.id) && ben.feed().is_empty());
    // Nobody changes or deletes what belongs to others.
    assert_eq!(ben.refused(SetSeen { id: mine.id.clone(), seen: Seen::All }), Why::NotFound);
    ben.ask(Unshare { id: mine.id.clone() }).unwrap();
    assert!(ann.sees(&mine.id));
}

#[test]
fn sharing_again_replaces() {
    let w = World::new();
    let [ann] = w.people(["ann"]);
    let one = ann.run("same", NOW - HOUR, 360.0, Seen::Me);
    let two = ann.run("same", NOW - HOUR, 300.0, Seen::All);
    assert_eq!(one.id, two.id);
    assert_eq!(ann.ask(SharedKeys {}).unwrap(), [("same".to_string(), one.id, Seen::All)]);
}

#[test]
fn a_block_works_both_ways_everywhere() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    ben.follow(&ann);
    ann.follow(&ben);
    let open = ann.run("1", NOW - HOUR, 360.0, Seen::All);
    let theirs = ben.run("1", NOW - 5 * HOUR, 360.0, Seen::All);
    let third = cat.run("1", NOW - 9 * HOUR, 360.0, Seen::All);
    ben.ask(Say { id: third.id.clone(), text: "Good".into() }).unwrap();
    let thread = ben.ask(NewThread { names: vec!["ann".into()], title: String::new() }).unwrap();
    ann.ask(StartLive { title: "Out".into(), hours: 2, followers: true }).unwrap();
    assert_eq!(ben.ask(Lives {}).unwrap().len(), 1);
    ann.ask(SetBlock { name: "ben".into(), on: true }).unwrap();
    assert!(!ben.sees(&open.id) && !ann.sees(&theirs.id));
    assert_eq!(ben.refused(GetProfile { name: "ann".into() }), Why::NotFound);
    assert!(ben.ask(Find { text: "ann".into() }).unwrap().is_empty());
    assert!(ben.ask(Lives {}).unwrap().is_empty());
    assert!(ann.ask(GetItem { id: third.id.clone() }).unwrap().1.is_empty());
    assert_eq!(
        ben.refused(Write { thread: thread.id, text: "Hello?".into(), item: None, route: None }),
        Why::NotAllowed
    );
    assert_eq!(ben.refused(SetFollow { name: "ann".into(), on: true }), Why::NotFound);
    // Taking the block back does not bring the following back.
    ann.ask(SetBlock { name: "ben".into(), on: false }).unwrap();
    assert_eq!(ben.ask(GetProfile { name: "ann".into() }).unwrap().person.follow, Follow::No);
}

#[test]
fn cheers_comments_and_mutes() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    ben.follow(&ann);
    let item = ann.run("1", NOW - HOUR, 360.0, Seen::Followers).id;
    assert_eq!(ben.ask(Cheer { id: item.clone(), on: true }).unwrap(), 1);
    assert_eq!(ben.ask(Cheer { id: item.clone(), on: true }).unwrap(), 1);
    assert_eq!(cat.refused(Cheer { id: item.clone(), on: true }), Why::NotFound);
    assert_eq!(cat.refused(Say { id: item.clone(), text: "Hi".into() }), Why::NotFound);
    let said = ben.ask(Say { id: item.clone(), text: "  Well done  ".into() }).unwrap();
    let seen = ann.ask(GetItem { id: item.clone() }).unwrap();
    assert_eq!(
        (seen.0.cheers, seen.0.comments, seen.1[0].text.as_str(), seen.1[0].can_delete),
        (1, 1, "Well done", true)
    );
    cat.ask(Unsay { id: said.id.clone() }).unwrap();
    assert_eq!(ann.ask(GetItem { id: item.clone() }).unwrap().1.len(), 1);
    ann.ask(Unsay { id: said.id }).unwrap();
    assert!(ann.ask(GetItem { id: item.clone() }).unwrap().1.is_empty());
    ben.ask(MuteItem { id: item.clone(), on: true }).unwrap();
    assert!(ben.feed().is_empty() && ben.sees(&item));
    ben.ask(MuteItem { id: item, on: false }).unwrap();
    ben.ask(SetMute { name: "ann".into(), on: true }).unwrap();
    assert!(ben.feed().is_empty());
}

#[test]
fn news_of_what_others_did() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    ben.follow(&ann);
    let item = ann.run("1", NOW - HOUR, 360.0, Seen::Followers).id;
    ann.ask(GetNews {}).unwrap();
    w.later(1000);
    ben.ask(Cheer { id: item.clone(), on: true }).unwrap();
    ben.ask(Say { id: item.clone(), text: "Fast, @ann and @cat!".into() }).unwrap();
    assert_eq!(ann.ask(GetMe {}).unwrap().news, 2);
    // Cat was called on something that is not for them.
    assert_eq!(cat.ask(GetMe {}).unwrap().news, 0);
    ann.ask(SetSeen { id: item, seen: Seen::All }).unwrap();
    assert_eq!(cat.ask(GetNews {}).unwrap()[0].kind, NewsKind::Called);
    let news = ann.ask(GetNews {}).unwrap();
    assert_eq!((news.len(), ann.ask(GetMe {}).unwrap().news), (3, 0));
    ann.ask(SetMute { name: "ben".into(), on: true }).unwrap();
    assert!(ann.ask(GetNews {}).unwrap().is_empty());
}

#[test]
fn pictures_go_with_their_post() {
    let w = World::new();
    let [ann, ben] = w.people(["ann", "ben"]);
    let post = |picture: &str| {
        ann.ask(Post { text: "Look".into(), seen: Seen::Me, club: None, picture: Some(picture.into()) })
    };
    assert!(post("bm90IGEgcGljdHVyZQ==").is_err());
    let id = post("iVBORw0KGgoAAAA=").unwrap();
    assert!(id.picture);
    assert!(ann.ask(GetItemPicture { id: id.id.clone() }).unwrap().is_some());
    assert_eq!(ben.refused(GetItemPicture { id: id.id }), Why::NotFound);
}

#[test]
fn messages_only_from_people_who_know_each_other() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let to = |name: &str| NewThread { names: vec![name.into()], title: String::new() };
    assert_eq!(ann.refused(to("ben")), Why::NotAllowed);
    ben.follow(&ann);
    let thread = ann.ask(to("ben")).unwrap();
    let write = |who: &Who, text: &str| {
        who.ask(Write { thread: thread.id.clone(), text: text.into(), item: None, route: None })
    };
    write(&ann, "Tomorrow at 7?").unwrap();
    w.later(1000);
    assert_eq!(ben.ask(GetMe {}).unwrap().unread, 1);
    assert_eq!(ben.ask(Read { thread: thread.id.clone(), before_ms: None }).unwrap()[0].text, "Tomorrow at 7?");
    assert_eq!(ben.ask(GetMe {}).unwrap().unread, 0);
    w.later(1000);
    write(&ben, "Yes").unwrap();
    assert_eq!(ann.ask(Threads {}).unwrap()[0].last, "Yes");
    assert_eq!(cat.refused(Read { thread: thread.id.clone(), before_ms: None }), Why::NotFound);
    assert!(write(&cat, "Me too").is_err());
}

#[test]
fn a_route_goes_in_a_message() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    ben.follow(&ann);
    let thread = ann.ask(NewThread { names: vec!["ben".into()], title: String::new() }).unwrap().id;
    let send =
        |route: Course| ann.ask(Write { thread: thread.clone(), text: String::new(), item: None, route: Some(route) });
    let course = Course::new("Harbour", Sport::Run, (0..20).map(|n| (HOME.moved(90.0, f64::from(n) * 50.0), None)));
    let id = send(course.clone()).unwrap().id;
    let shown = ben.ask(Read { thread: thread.clone(), before_ms: None }).unwrap().remove(0).route.unwrap();
    assert_eq!((shown.name.as_str(), shown.meters), (course.name.as_str(), course.meters()));
    assert!(shown.line.len() > 1);
    assert_eq!(ben.ask(Threads {}).unwrap()[0].last, course.name);
    let ask = || GetSentRoute { thread: thread.clone(), message: id.clone() };
    assert_eq!(ben.ask(ask()).unwrap(), course);
    assert_eq!(cat.refused(ask()), Why::NotFound);
    assert_eq!(ann.ask(Export {}).unwrap()["messages"][0]["route"]["name"], course.name.as_str());
    assert!(send(Course::default()).is_err());
}

#[test]
fn a_club_with_roles() {
    let w = World::new();
    let [ann, ben, cat, dan] = w.people(["ann", "ben", "cat", "dan"]);
    let club = ann.ask(SetClub { id: None, name: "Harriers".into(), text: String::new(), open: false }).unwrap().id;
    assert_eq!(ben.ask(JoinClub { id: club.clone(), on: true }).unwrap(), Some(Role::Asks));
    let item = ann.run_from(HOME, "1", NOW - HOUR, 360.0, Seen::Me, Some(club.clone())).id;
    // Whoever waits at the door sees as much as a stranger.
    assert!(!ben.sees(&item) && ben.ask(GetClub { id: club.clone() }).unwrap().items.is_empty());
    let role = |who: &Who, name: &str, role| who.ask(SetRole { id: club.clone(), name: name.into(), role });
    role(&ann, "ben", Some(Role::Member)).unwrap();
    assert!(ben.sees(&item) && !cat.sees(&item));
    let page = ben.ask(GetClub { id: club.clone() }).unwrap();
    assert_eq!((page.items.len(), page.board.len(), page.people.len()), (1, 1, 2));
    cat.ask(JoinClub { id: club.clone(), on: true }).unwrap();
    dan.ask(JoinClub { id: club.clone(), on: true }).unwrap();
    assert!(role(&ben, "cat", Some(Role::Member)).is_err());
    role(&ann, "ben", Some(Role::Helper)).unwrap();
    role(&ben, "cat", Some(Role::Member)).unwrap();
    assert!(role(&ben, "cat", Some(Role::Helper)).is_err() && role(&ben, "ann", None).is_err());
    // The owner goes, and the helper takes over.
    ann.ask(JoinClub { id: club.clone(), on: false }).unwrap();
    assert_eq!(ben.ask(GetClub { id: club.clone() }).unwrap().club.role, Some(Role::Owner));
    assert!(!cat.sees(&item));
    assert_eq!(cat.refused(EndClub { id: club.clone() }), Why::NotAllowed);
    ben.ask(EndClub { id: club.clone() }).unwrap();
    assert!(cat.ask(Clubs { all: true }).unwrap().is_empty());
}

#[test]
fn a_question_to_a_club_is_for_the_club() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let club = ann.ask(SetClub { id: None, name: "Harriers".into(), text: String::new(), open: true }).unwrap().id;
    ben.ask(JoinClub { id: club.clone(), on: true }).unwrap();
    cat.follow(&ann);
    let post = Post { text: "A flat loop?".into(), seen: Seen::Me, club: Some(club.clone()), picture: None };
    assert_eq!(cat.refused(post.clone()), Why::NotAllowed);
    let id = ann.ask(post).unwrap().id;
    let feed = Feed { club: Some(club), before_ms: None };
    assert_eq!([&ann, &ben].map(|who| who.ask(feed.clone()).unwrap().len()), [1, 1]);
    assert_eq!(cat.refused(feed), Why::NotAllowed);
    ben.ask(Say { id: id.clone(), text: "Along the water.".into() }).unwrap();
    assert_eq!(ann.ask(GetItem { id: id.clone() }).unwrap().0.comments, 1);
    assert_eq!(cat.refused(GetItem { id }), Why::NotFound);
}

#[test]
fn an_event_every_week() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let club = ann.ask(SetClub { id: None, name: "Harriers".into(), text: String::new(), open: true }).unwrap().id;
    ben.ask(JoinClub { id: club.clone(), on: true }).unwrap();
    let event = Event {
        title: "Tuesday; easy, 5 km".into(),
        at_ms: NOW + HOUR,
        minutes: 60,
        pos: Some(HOME),
        groups: vec!["Easy".into(), "Fast".into()],
        every_days: Some(7),
        places: Some(1),
        ..Event::default()
    };
    assert_eq!(ben.refused(SetEvent { event: event.clone(), club: Some(club.clone()) }), Why::NotAllowed);
    let made = ann.ask(SetEvent { event, club: Some(club.clone()) }).unwrap();
    assert!(cat.ask(Events { near: None }).unwrap().is_empty());
    assert_eq!(ben.ask(Events { near: Some(HOME) }).unwrap().len(), 1);
    assert!(ben.ask(Events { near: Some(Pos::new(48.0, 11.0)) }).unwrap().is_empty());
    let come = |who: &Who, group| who.ask(Come { id: made.id.clone(), group });
    assert_eq!(come(&ben, Some(2)).unwrap_err().why, Why::Wrong);
    assert_eq!(come(&ben, Some(1)).unwrap().me, Some(1));
    assert_eq!(come(&ann, Some(0)).unwrap_err().why, Why::NotAllowed);
    ben.run("1", NOW + HOUR, 360.0, Seen::Followers);
    w.later(2 * HOUR);
    ann.follow(&ben);
    let names = |people: Vec<Person>| people.into_iter().map(|p| p.name).collect::<Vec<_>>();
    // While it is on, and in the week after.
    assert_eq!(names(ann.ask(Events { near: None }).unwrap().remove(0).came), ["ben"]);
    w.later(3 * HOUR);
    let next = ann.ask(Events { near: None }).unwrap().remove(0);
    assert_eq!(
        (next.at_ms, next.going.len(), names(next.came.clone())),
        (NOW + HOUR + 7 * 24 * HOUR, 0, vec!["ben".to_string()])
    );
    // Only an event for everybody has a file for strangers.
    assert!(w.server.event_file(&made.id).is_err());
    ann.ask(SetEvent { event: Event { seen: Seen::All, ..next }, club: Some(club) }).unwrap();
    let file = w.server.event_file(&made.id).unwrap();
    assert!(file.contains("SUMMARY:Tuesday\\; easy\\, 5 km\r\n") && file.contains("INTERVAL=7"), "{file}");
}

#[test]
fn a_challenge_counts_only_what_i_may_see() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let challenge = Challenge {
        title: "Most km".into(),
        from_ms: NOW - 24 * HOUR,
        to_ms: NOW + 24 * HOUR,
        seen: Seen::All,
        sports: vec![Sport::Run],
        ..Challenge::default()
    };
    let id = ann.ask(SetChallenge { challenge, club: None }).unwrap().id;
    for who in [&ben, &cat] {
        who.ask(JoinChallenge { id: id.clone(), on: true }).unwrap();
    }
    ann.run("1", NOW - HOUR, 360.0, Seen::All);
    ben.run("1", NOW - 5 * HOUR, 360.0, Seen::All);
    ben.run("2", NOW - 9 * HOUR, 360.0, Seen::All);
    ben.run("old", NOW - 90 * HOUR, 360.0, Seen::All);
    cat.run("1", NOW - 2 * HOUR, 360.0, Seen::Me);
    let board = |who: &Who| -> Vec<(u32, String, f64)> {
        who.ask(GetBoard { id: id.clone() }).unwrap().1.into_iter().map(|p| (p.rank, p.person.name, p.value)).collect()
    };
    assert_eq!(board(&ann), [(1, "ben".into(), 6000.0), (2, "ann".into(), 3000.0)]);
    assert_eq!(board(&cat).len(), 3);
    let fastest = Challenge {
        title: "Fastest 3 km".into(),
        aim: Aim::Fastest,
        meters: Some(3000.0),
        from_ms: NOW - 24 * HOUR,
        to_ms: NOW + HOUR,
        seen: Seen::All,
        ..Challenge::default()
    };
    let id = ann.ask(SetChallenge { challenge: fastest, club: None }).unwrap().id;
    ann.run("fast", NOW - 3 * HOUR, 240.0, Seen::All);
    assert_eq!(ann.ask(GetBoard { id: id.clone() }).unwrap().1[0].value, 720.0);
    assert_eq!(ben.refused(EndChallenge { id }), Why::NotAllowed);
}

#[test]
fn a_season_is_told_by_many() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let missions: Vec<String> = ["one", "two", "three"].map(String::from).to_vec();
    let challenge = Challenge {
        title: "Season 1 together".into(),
        aim: Aim::Season,
        missions: missions.clone(),
        from_ms: NOW - 24 * HOUR,
        to_ms: NOW + 24 * HOUR,
        seen: Seen::All,
        ..Challenge::default()
    };
    let none = Challenge { missions: Vec::new(), ..challenge.clone() };
    assert_eq!(ann.refused(SetChallenge { challenge: none, club: None }), Why::Wrong);
    let id = ann.ask(SetChallenge { challenge, club: None }).unwrap().id;
    ben.ask(JoinChallenge { id: id.clone(), on: true }).unwrap();
    let run = |who: &Who, key: &str, hours: i64, missions: &[&str], seen| {
        let activity = Shared {
            key: key.into(),
            start_ms: NOW - hours * HOUR,
            missions: missions.iter().map(|m| m.to_string()).collect(),
            ..Shared::default()
        };
        who.ask(Share { activity, points: Vec::new(), seen, club: None, heat: false }).unwrap()
    };
    run(&ann, "1", 9, &["one"], Seen::All);
    run(&ann, "2", 3, &["one", "another"], Seen::All);
    run(&ben, "1", 6, &["one", "two"], Seen::All);
    run(&ben, "2", 2, &["three"], Seen::Me);
    // Does not take part.
    run(&cat, "1", 5, &["three"], Seen::All);
    let told: Vec<(String, String)> =
        ann.ask(GetTold { id: id.clone() }).unwrap().into_iter().map(|t| (t.mission, t.by.name)).collect();
    assert_eq!(told, [("one".into(), "ann".into()), ("two".into(), "ben".into())]);
    let board: Vec<(String, f64)> =
        ann.ask(GetBoard { id }).unwrap().1.into_iter().map(|p| (p.person.name, p.value)).collect();
    assert_eq!(board, [("ben".into(), 2.0), ("ann".into(), 1.0)]);
}

#[test]
fn weeks_go_to_followers_only() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    ben.follow(&ann);
    let monday = "2026-12-28".to_string();
    let week = |steps| SetWeek { monday: monday.clone(), week: Week { steps: Some(steps), ..Week::default() } };
    ann.ask(week(9000)).unwrap();
    ben.ask(week(12_000)).unwrap();
    let seen = |who: &Who| who.ask(Weeks { monday: monday.clone() }).unwrap().len();
    assert_eq!((seen(&ann), seen(&ben), seen(&cat)), (1, 2, 0));
    assert_eq!(ann.refused(Weeks { monday: "2026-12-29".into() }), Why::Wrong);
}

#[test]
fn segments_find_times_before_and_after() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let old = ann.run("1", NOW - 30 * HOUR, 300.0, Seen::All).id;
    let line: Vec<Pos> = (0..=10).map(|i| HOME.moved(90.0, 500.0 + f64::from(i) * 100.0)).collect();
    let made = ann.ask(AddSegment { name: "Straight".into(), sport: Sport::Run, line, up: None }).unwrap();
    assert!((made.meters - 1000.0).abs() < 2.0 && made.people == 1);
    ben.run("1", NOW - 20 * HOUR, 240.0, Seen::All);
    let hidden = cat.run("1", NOW - 10 * HOUR, 200.0, Seen::Followers).id;
    // Somebody else is on another road.
    cat.run_from(HOME.moved(0.0, 300.0), "2", NOW - 5 * HOUR, 200.0, Seen::All, None);
    let get = |who: &Who, among, sex| {
        let call = GetSegment { id: made.id.clone(), among, club: None, sex, age: None, weight: None, since_ms: None };
        who.ask(call).unwrap().1.into_iter().map(|p| (p.person.name, p.value.round())).collect::<Vec<_>>()
    };
    assert_eq!(get(&ann, Among::All, None), [("ben".to_string(), 240.0), ("ann".to_string(), 300.0)]);
    assert_eq!(get(&cat, Among::All, None).len(), 3);
    let regular = || {
        let call = GetSegment {
            id: made.id.clone(),
            among: Among::All,
            club: None,
            sex: None,
            age: None,
            weight: None,
            since_ms: None,
        };
        ann.ask(call).unwrap().0.regular.map(|p| (p.person.name, p.value))
    };
    assert_eq!(regular(), None);
    let before = ann.run("4", NOW - 100 * 24 * HOUR, 310.0, Seen::All).id;
    assert_eq!(regular(), None);
    let again = ann.run("5", NOW - 3 * HOUR, 320.0, Seen::All).id;
    assert_eq!(regular(), Some(("ann".to_string(), 2.0)));
    ann.ask(Unshare { id: again }).unwrap();
    ann.ask(Unshare { id: before }).unwrap();
    // Nobody runs a kilometre in a minute and a half.
    ben.run("6", NOW - 2 * HOUR, 90.0, Seen::All);
    assert_eq!(get(&ann, Among::All, None)[0], ("ben".to_string(), 240.0));
    assert_eq!(get(&ann, Among::Followed, None).len(), 1);
    ben.ask(SetMe {
        mine: Mine { shown: "Ben".into(), sex: Sex::Male, born: Some(1990), heavy: Some(75), ..Mine::default() },
    })
    .unwrap();
    assert_eq!(get(&ann, Among::All, Some(Sex::Male)).len(), 1);
    let group = |age, weight| {
        let call =
            GetSegment { id: made.id.clone(), among: Among::All, club: None, sex: None, age, weight, since_ms: None };
        ann.ask(call).unwrap().1.into_iter().map(|p| p.person.name).collect::<Vec<_>>()
    };
    assert_eq!((group(Some(30), None), group(Some(40), None)), (vec!["ben".to_string()], vec![]));
    assert_eq!((group(None, Some(75)), group(None, Some(65))), (vec!["ben".to_string()], vec![]));
    let within = Bounds::of([HOME.moved(225.0, 3000.0), HOME.moved(45.0, 3000.0)]).unwrap();
    assert_eq!(ann.ask(Segments { within, sport: Some(Sport::Walk) }).unwrap().len(), 1);
    assert!(ann.ask(Segments { within, sport: Some(Sport::Ride) }).unwrap().is_empty());
    ann.ask(Unshare { id: old }).unwrap();
    assert_eq!(get(&ann, Among::All, None).len(), 1);
    cat.ask(Unshare { id: hidden }).unwrap();
    // Everybody may warn, but not everybody takes the warning back.
    ben.ask(SetDangerous { id: made.id.clone(), on: true }).unwrap();
    assert!(get(&ann, Among::All, None).is_empty());
    assert_eq!(cat.refused(SetDangerous { id: made.id.clone(), on: false }), Why::NotAllowed);
    ben.run("3", NOW - HOUR, 240.0, Seen::All);
    assert!(get(&ann, Among::All, None).is_empty());
}

#[test]
fn the_heatmap_needs_a_crowd() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let within = Bounds::of([HOME.moved(225.0, 5000.0), HOME.moved(45.0, 5000.0)]).unwrap();
    let heat = || ann.ask(Heat { within, sport: None, days: None }).unwrap();
    for i in 0..5 {
        ann.run(&i.to_string(), NOW - 20 * HOUR - i * HOUR, 300.0, Seen::Followers);
    }
    ben.run("1", NOW - 10 * HOUR, 300.0, Seen::Followers);
    assert!(heat().is_empty());
    let last = cat.run("1", NOW - 8 * HOUR, 300.0, Seen::Followers).id;
    let cells = heat();
    assert!(cells.len() > 40 && cells.iter().all(|c| c.2 == 3), "{}", cells.len());
    cat.ask(Unshare { id: last }).unwrap();
    assert!(heat().is_empty());
}

#[test]
fn people_who_ran_together_are_found() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let one = ann.run("1", NOW - 5 * HOUR, 360.0, Seen::All).id;
    let two = ben.run("1", NOW - 5 * HOUR + 10_000, 362.0, Seen::All).id;
    // The same way an hour later is not together.
    cat.run("1", NOW - 4 * HOUR, 360.0, Seen::All);
    let with =
        |id: &str| cat.ask(GetItem { id: id.into() }).unwrap().0.with.into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!((with(&one), with(&two)), (vec!["ben".to_string()], vec!["ann".to_string()]));
    assert_eq!(cat.ask(GetTogether { id: one.clone() }).unwrap().len(), 2);
    assert_eq!(cat.refused(LeaveTogether { id: one.clone() }), Why::NotAllowed);
    ben.ask(LeaveTogether { id: two }).unwrap();
    assert!(with(&one).is_empty());
}

#[test]
fn a_live_position_ends_and_leaves_nothing() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    ben.follow(&ann);
    let live = ann.ask(StartLive { title: "<b>Long run</b>".into(), hours: 2, followers: true }).unwrap();
    let spots = |from: u32| {
        (from..from + 50)
            .map(|i| {
                let p = HOME.moved(90.0, f64::from(i) * 30.0);
                Spot { t: i as f32 * 10.0, lat: p.lat, lon: p.lon, d: i as f32 * 30.0, ..Spot::default() }
            })
            .collect::<Vec<_>>()
    };
    // Late ones come in order.
    ann.ask(SendLive { token: live.token.clone(), spots: spots(50) }).unwrap();
    ann.ask(SendLive { token: live.token.clone(), spots: spots(0) }).unwrap();
    assert_eq!(ben.refused(SendLive { token: live.token.clone(), spots: spots(0) }), Why::NotFound);
    let seen = ben.ask(Lives {}).unwrap().remove(0);
    assert!(seen.token.is_empty() && seen.spots.len() == 100 && seen.spots.windows(2).all(|s| s[0].t < s[1].t));
    assert!(cat.ask(Lives {}).unwrap().is_empty());
    let page = w.server.live_page(&live.token).unwrap();
    assert!(
        page.contains("<svg")
            && page.contains("2.97 km")
            && page.contains("&lt;b&gt;Long run")
            && !page.contains("<b>Long")
    );
    ann.ask(EndLive { token: live.token.clone() }).unwrap();
    let page = w.server.live_page(&live.token).unwrap();
    assert!(page.contains("has ended") && !page.contains("<svg"));
    // A forgotten one ends by itself.
    let live = ann.ask(StartLive { title: String::new(), hours: 1, followers: false }).unwrap();
    assert!(ben.ask(Lives {}).unwrap().is_empty());
    w.later(HOUR + 1);
    assert!(w.server.live_page(&live.token).unwrap().contains("has ended"));
    w.later(48 * HOUR);
    w.server.tidy().unwrap();
    assert!(w.server.live_page(&live.token).is_err());
}

#[test]
fn the_owner_answers_reports() {
    let w = World::new();
    let [ann, ben, cat] = w.people(["ann", "ben", "cat"]);
    let bad = cat.ask(Post { text: "Rude words".into(), seen: Seen::All, club: None, picture: None }).unwrap().id;
    ben.ask(Tell { about: About::Item, target: bad.clone(), text: "Rude".into() }).unwrap();
    ben.ask(Tell { about: About::Person, target: "cat".into(), text: String::new() }).unwrap();
    assert_eq!(cat.refused(Reports {}), Why::NotAllowed);
    let reports = ann.ask(Reports {}).unwrap();
    assert_eq!((reports.len(), reports[0].shown.as_str()), (2, "cat: Rude words"));
    ann.ask(Decide { id: reports[0].id.clone(), away: true }).unwrap();
    assert!(!ben.sees(&bad));
    ann.ask(Decide { id: reports[1].id.clone(), away: true }).unwrap();
    assert_eq!(cat.refused(GetMe {}), Why::SignIn);
    assert!(ann.ask(Reports {}).unwrap().is_empty());
}

#[test]
fn files_have_limited_room_and_are_mine() {
    let w = World::new();
    let [ann, ben] = w.people(["ann", "ben"]);
    ann.ask(PutFile { name: "copy".into(), data: "x".repeat(60_000) }).unwrap();
    ann.ask(PutFile { name: "copy".into(), data: "y".repeat(90_000) }).unwrap();
    assert_eq!(ann.refused(PutFile { name: "more".into(), data: "x".repeat(20_000) }), Why::TooMany);
    assert_eq!(ann.ask(Files {}).unwrap()[0].size, 90_000);
    assert_eq!(ben.refused(GetFile { name: "copy".into() }), Why::NotFound);
}

#[test]
fn leaving_takes_everything_away() {
    let w = World::new();
    let [ann, ben] = w.people(["ann", "ben"]);
    ann.follow(&ben);
    let item = ben.run("1", NOW - HOUR, 360.0, Seen::All).id;
    let club = ben.ask(SetClub { id: None, name: "Mine".into(), text: String::new(), open: true }).unwrap().id;
    ben.ask(PutFile { name: "copy".into(), data: "secret".into() }).unwrap();
    ben.ask(StartLive { title: String::new(), hours: 1, followers: true }).unwrap();
    let all = ben.ask(Export {}).unwrap();
    assert_eq!(all["items"][0]["track"].as_array().unwrap().len(), 301);
    assert_eq!(ben.refused(Leave { password: "not the right one".into() }), Why::NotAllowed);
    ben.ask(Leave { password: "ben has a long one".into() }).unwrap();
    assert!(!ann.sees(&item));
    assert_eq!(ann.refused(GetClub { id: club }), Why::NotFound);
    assert_eq!(ann.refused(GetProfile { name: "ben".into() }), Why::NotFound);
    let left = w.server.with_ask(None, |ask| {
        let tables = ask.all("SELECT name FROM sqlite_master WHERE type='table'", [], |r| r.get::<_, String>(0))?;
        tables
            .into_iter()
            .map(|t| Ok((ask.one::<i64>(&format!("SELECT COUNT(*) FROM {t}"), [])?, t)))
            .collect::<Res<Vec<_>>>()
    });
    for (count, table) in left.unwrap() {
        assert_eq!(count, i64::from(["people", "devices"].contains(&table.as_str())), "{table}");
    }
}

#[test]
fn it_answers_on_the_network() {
    let w = World::new();
    let [ann] = w.people(["ann"]);
    let token = ann.token.clone();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let socket = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let at = format!("http://{}", socket.local_addr().unwrap());
    drop(ann);
    let routes = http::routes(std::sync::Arc::new(w.server));
    runtime.spawn(async move { axum::serve(socket, routes).await });
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let send = |path: &str, token: &str, body: String| {
        agent.post(format!("{at}/api/{path}")).header("Authorization", format!("Bearer {token}")).send(body)
    };
    let post = |path: &str, token: &str, body: String| {
        let mut answer = send(path, token, body).unwrap();
        (answer.status().as_u16(), answer.body_mut().read_to_string().unwrap())
    };
    let (code, text) = post("me", &token, json(&GetMe {}));
    assert_eq!((code, unjson::<Me>(&text).person.name.as_str()), (200, "ann"));
    assert_eq!(post("me", "wrong", json(&GetMe {})).0, 401);
    assert_eq!(post("nothing", &token, "{}".into()).0, 404);
    assert_eq!(post("follow", &token, "{".into()).0, 400);
    // The server may hang up before it has heard everything.
    assert!(send("post", &token, " ".repeat(9 << 20)).map_or(true, |a| a.status() == 413));
    let mut home = agent.get(&at).call().unwrap();
    assert!(home.headers()["content-security-policy"].to_str().unwrap().starts_with("default-src 'none'"));
    assert!(home.body_mut().read_to_string().unwrap().contains("Paceborne server"));
}
