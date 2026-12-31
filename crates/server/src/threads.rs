// SPDX-License-Identifier: Apache-2.0
use crate::*;
use paceborne_core::geo::{simplify, Pos};
use paceborne_formats::course::Course;
use paceborne_social::*;

/// Turns and places on one route at most.
const MOST_CUES: usize = 2000;

/// The route as it goes on, with what the list of messages shows of it.
fn checked(mut course: Course) -> Res<(SentRoute, Course)> {
    let good = (2..=MOST_POINTS).contains(&course.places.len())
        && course.cues.len() <= MOST_CUES
        && course.places.iter().all(|p| p.pos.is_valid() && p.dist.is_finite())
        && course.cues.iter().all(|c| c.pos.is_valid() && c.dist.is_finite());
    if !good {
        return no(Why::Wrong, "The route is damaged or too long.");
    }
    course.name = needed(&course.name, SHORT)?;
    course.note = text(&course.note, LONG)?;
    for cue in &mut course.cues {
        (cue.name, cue.note) = (text(&cue.name, LONG)?, text(&cue.note, LONG)?);
    }
    let all: Vec<Pos> = course.places.iter().map(|p| p.pos).collect();
    let line = simplify(&all, (course.meters() / 500.0).max(5.0)).into_iter().map(|i| all[i]).collect();
    Ok((SentRoute { name: course.name.clone(), sport: course.sport, meters: course.meters(), line }, course))
}

impl Ask<'_> {
    fn in_thread(&self, thread: &str) -> Res<i64> {
        let me = self.me()?;
        if !self.has("SELECT 1 FROM thread_people WHERE thread=? AND person=?", params![thread, me])? {
            return no(Why::NotFound, "This is not there, or not for you.");
        }
        Ok(me)
    }

    fn thread(&self, id: &str) -> Res<Thread> {
        let me = self.in_thread(id)?;
        let others =
            self.all("SELECT person FROM thread_people WHERE thread=? AND person!=?", params![id, me], |r| r.get(0))?;
        let last = self
            .db
            .query_row(
                "SELECT text, at, route FROM messages WHERE thread=? ORDER BY at DESC, id DESC LIMIT 1",
                [id],
                |r| {
                    let route = r.get::<_, Option<String>>(2)?.map(|t| unjson::<SentRoute>(&t).name);
                    Ok((
                        route
                            .filter(|_| r.get_ref(0).is_ok_and(|t| t.as_str() == Ok("")))
                            .map_or_else(|| r.get(0), Ok)?,
                        r.get(1)?,
                    ))
                },
            )
            .optional()
            .fine()?;
        let (last, last_ms) = last.unwrap_or_default();
        Ok(Thread {
            id: id.into(),
            title: self.one("SELECT title FROM threads WHERE id=?", [id])?,
            people: self.people(others)?,
            last,
            last_ms,
            unread: self.one(
                "SELECT COUNT(*) FROM messages m JOIN thread_people t ON t.thread=m.thread AND t.person=?2
                 WHERE m.thread=?1 AND m.at>t.read AND m.person!=?2",
                params![id, me],
            )?,
        })
    }
}

impl Do for Threads {
    fn run(self, ask: &Ask) -> Res<Vec<Thread>> {
        let ids = ask.all("SELECT thread FROM thread_people WHERE person=?", [ask.me()?], |r| r.get::<_, String>(0))?;
        let mut all = ids.iter().map(|id| ask.thread(id)).collect::<Res<Vec<_>>>()?;
        all.sort_by_key(|t| std::cmp::Reverse(t.last_ms));
        Ok(all)
    }
}

impl Do for NewThread {
    fn run(self, ask: &Ask) -> Res<Thread> {
        let me = ask.me()?;
        let mut people = vec![me];
        for name in &self.names {
            let id = ask.id_of(name)?;
            // Nobody gets messages from strangers.
            let known = ask.follows(id, me)? == Follow::Yes
                || ask.has("SELECT 1 FROM club_people a JOIN club_people b ON a.club=b.club WHERE a.person=? AND b.person=? AND a.role!='asks' AND b.role!='asks'", [me, id])?;
            if id != me && (!known || ask.blocked(me, id)?) {
                return no(Why::NotAllowed, "You can write to people who follow you or are in a club with you.");
            }
            if !people.contains(&id) {
                people.push(id);
            }
        }
        if people.len() < 2 || people.len() > 50 {
            return no(Why::Wrong, "Choose between one and 49 people.");
        }
        let two = (people.len() == 2 && self.title.trim().is_empty())
            .then(|| format!("{}-{}", people[0].min(people[1]), people[0].max(people[1])));
        let known: Option<String> =
            ask.db.query_row("SELECT id FROM threads WHERE two=?", [&two], |r| r.get(0)).optional().fine()?;
        let id = match known {
            Some(id) => id,
            None => {
                let id = new_id();
                ask.put(
                    "INSERT INTO threads(id, title, two) VALUES(?,?,?)",
                    params![id, text(&self.title, SHORT)?, two],
                )?;
                id
            }
        };
        for person in people {
            ask.put("INSERT OR IGNORE INTO thread_people(thread, person) VALUES(?,?)", params![id, person])?;
        }
        ask.thread(&id)
    }
}

impl Do for Read {
    fn run(self, ask: &Ask) -> Res<Vec<Message>> {
        let me = ask.in_thread(&self.thread)?;
        ask.put("UPDATE thread_people SET read=?3 WHERE thread=?1 AND person=?2", params![self.thread, me, ask.now])?;
        let rows = ask.all(
            "SELECT id, person, at, text, item, route FROM messages WHERE thread=? AND at<? ORDER BY at DESC, id DESC LIMIT 60",
            params![self.thread, self.before_ms.unwrap_or(i64::MAX)],
            |r| {
                let route = r.get::<_, Option<String>>(5)?.map(|t| unjson(&t));
                let message = Message { id: r.get(0)?, at_ms: r.get(2)?, text: r.get(3)?, route, ..Message::default() };
                Ok((r.get::<_, i64>(1)?, r.get::<_, Option<String>>(4)?, message))
            },
        )?;
        // The oldest first.
        rows.into_iter()
            .rev()
            .map(|(by, item, m)| Ok(Message { by: ask.person(by)?, item: item.and_then(|id| ask.item(&id).ok()), ..m }))
            .collect()
    }
}

impl Do for Write {
    fn run(self, ask: &Ask) -> Res<Message> {
        let me = ask.in_thread(&self.thread)?;
        let others =
            ask.all("SELECT person FROM thread_people WHERE thread=? AND person!=?", params![self.thread, me], |r| {
                r.get::<_, i64>(0)
            })?;
        if let [other] = others.as_slice() {
            if ask.blocked(me, *other)? {
                return no(Why::NotAllowed, "This person cannot be reached.");
            }
        }
        let item = self.item.map(|id| ask.item(&id)).transpose()?;
        let (route, course) = self.route.map(checked).transpose()?.unzip();
        let words = if item.is_some() || route.is_some() { text(&self.text, LONG)? } else { needed(&self.text, LONG)? };
        let id = new_id();
        ask.put(
            "INSERT INTO messages(id, thread, person, at, text, item, route, course) VALUES(?,?,?,?,?,?,?,?)",
            params![
                id,
                self.thread,
                me,
                ask.now,
                words,
                item.as_ref().map(|i| &i.id),
                route.as_ref().map(json),
                course.as_ref().map(json)
            ],
        )?;
        ask.put("UPDATE thread_people SET read=?3 WHERE thread=?1 AND person=?2", params![self.thread, me, ask.now])?;
        Ok(Message { id, by: ask.person(me)?, at_ms: ask.now, text: words, item, route })
    }
}

impl Do for GetSentRoute {
    fn run(self, ask: &Ask) -> Res<Course> {
        ask.in_thread(&self.thread)?;
        let course: Option<Option<String>> = ask
            .db
            .query_row("SELECT course FROM messages WHERE id=? AND thread=?", [&self.message, &self.thread], |r| {
                r.get(0)
            })
            .optional()
            .fine()?;
        match course.flatten() {
            Some(text) => Ok(unjson(&text)),
            None => no(Why::NotFound, "This is not there, or not for you."),
        }
    }
}

impl Do for LeaveThread {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.in_thread(&self.thread)?;
        ask.put("DELETE FROM thread_people WHERE thread=? AND person=?", params![self.thread, me])?;
        ask.put(
            "DELETE FROM threads WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM thread_people WHERE thread=?1)",
            [&self.thread],
        )
        .map(|_| ())
    }
}
