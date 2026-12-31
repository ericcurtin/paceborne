// SPDX-License-Identifier: Apache-2.0
use crate::*;
use argon2::Argon2;
use base64::{prelude::BASE64_STANDARD, Engine as _};
use paceborne_social::*;

const SALT: usize = 16;
/// So many wrong passwords in a quarter of an hour.
const TRIES: u32 = 8;
const WAIT: i64 = 15 * 60_000;
const PICTURE: usize = 300_000;

fn slow_hash(password: &str, salt: &[u8]) -> Res<[u8; 32]> {
    let mut out = [0; 32];
    match Argon2::default().hash_password_into(password.as_bytes(), salt, &mut out) {
        Ok(()) => Ok(out),
        Err(_) => no(Why::Wrong, "This password cannot be used."),
    }
}

fn sealed(password: &str) -> Res<Vec<u8>> {
    if password.chars().count() < 10 {
        return no(Why::Wrong, "The password needs at least 10 characters.");
    }
    if password.len() > 500 {
        return no(Why::Wrong, "The password is too long.");
    }
    let salt = random::<SALT>();
    let hash = slow_hash(password, &salt)?;
    Ok([salt.as_slice(), &hash].concat())
}

fn fits(password: &str, sealed: &[u8]) -> Res<bool> {
    let Some((salt, hash)) = sealed.split_at_checked(SALT) else { return Ok(false) };
    let mine = slow_hash(password, salt)?;
    // Takes the same time wherever the difference is.
    Ok(hash.len() == mine.len() && hash.iter().zip(mine).fold(0, |all, (a, b)| all | (a ^ b)) == 0)
}

pub fn is_picture(picture: &str) -> Res<()> {
    let data = BASE64_STANDARD.decode(picture).unwrap_or_default();
    let known = data.starts_with(&[0xff, 0xd8, 0xff]) || data.starts_with(b"\x89PNG\r\n\x1a\n");
    if known && data.len() <= PICTURE {
        return Ok(());
    }
    no(Why::Wrong, "A picture is a JPEG or PNG of at most 300 kB.")
}

impl Ask<'_> {
    fn pass(&self, person: i64, label: &str) -> Res<Pass> {
        let token = hex(&random::<32>());
        self.put(
            "INSERT INTO devices(hash, person, label, made, used) VALUES(?,?,?,?,?)",
            params![hashed(&token), person, text(label, SHORT)?, self.now, self.now],
        )?;
        let ask = Ask { who: Some(person), device: hashed(&token), ..*self };
        Ok(Pass { token, me: GetMe {}.run(&ask)? })
    }

    /// The password of somebody, with a limit for guessing.
    fn check(&self, name: &str, password: &str) -> Res<Option<i64>> {
        let mut tries = self.tries.lock().unwrap_or_else(PoisonError::into_inner);
        tries.retain(|_, (_, at)| self.now - *at < WAIT);
        if tries.get(name).is_some_and(|t| t.0 >= TRIES) {
            return no(Why::TooMany, "Too many wrong passwords. Try again in a quarter of an hour.");
        }
        let known: Option<(i64, Vec<u8>)> = self
            .db
            .query_row("SELECT id, password FROM people WHERE name=? AND closed=0", [name], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .fine()?;
        // An unknown name takes as long as a known one.
        let (id, seal) = known.map_or((None, vec![0; SALT + 32]), |(id, seal)| (Some(id), seal));
        if fits(password, &seal)? && id.is_some() {
            tries.remove(name);
            return Ok(id);
        }
        if tries.len() < 100_000 {
            let one = tries.entry(name.into()).or_insert((0, self.now));
            *one = (one.0 + 1, self.now);
        }
        Ok(None)
    }

    fn my_name(&self) -> Res<String> {
        self.one("SELECT name FROM people WHERE id=?", [self.me()?])
    }

    fn sure(&self, password: &str) -> Res<i64> {
        self.check(&self.my_name()?, password)?.map_or_else(|| no(Why::NotAllowed, "The password is not right."), Ok)
    }
}

impl Do for Hello {
    fn run(self, ask: &Ask) -> Res<paceborne_social::Greeting> {
        Ok(paceborne_social::Greeting {
            version: VERSION,
            name: ask.conf.name.clone(),
            open: ask.conf.open,
            fresh: !ask.has("SELECT 1 FROM people", [])?,
        })
    }
}

impl Do for SignUp {
    fn run(self, ask: &Ask) -> Res<Pass> {
        let first = !ask.has("SELECT 1 FROM people", [])?;
        let invite = self.invite.trim();
        if first {
            if invite != ask.conf.code {
                return no(Why::NotAllowed, "The first account needs the code that the server wrote to its log.");
            }
        } else if !ask.conf.open && ask.put("DELETE FROM invites WHERE code=?", [invite])? == 0 {
            return no(Why::NotAllowed, "This invitation is not known, or it was used already.");
        }
        if !is_name(&self.name) {
            return no(
                Why::Wrong,
                "A name has 2 to 30 small letters, digits, dots or hyphens, and begins with a letter or digit.",
            );
        }
        if ask.has("SELECT 1 FROM people WHERE name=?", [&self.name])? {
            return no(Why::Wrong, "This name is taken.");
        }
        let shown = text(&self.shown, SHORT)?;
        let shown = if shown.is_empty() { self.name.clone() } else { shown };
        ask.put(
            "INSERT INTO people(name, shown, password, owner, made) VALUES(?,?,?,?,?)",
            params![self.name, shown, sealed(&self.password)?, first, ask.now],
        )?;
        ask.pass(ask.db.last_insert_rowid(), &self.device)
    }
}

impl Do for SignIn {
    fn run(self, ask: &Ask) -> Res<Pass> {
        match ask.check(&self.name.trim().to_lowercase(), &self.password)? {
            Some(id) => ask.pass(id, &self.device),
            None => no(Why::NotAllowed, "The name or the password is not right."),
        }
    }
}

impl Do for SignOut {
    fn run(self, ask: &Ask) -> Res<()> {
        ask.put("DELETE FROM devices WHERE hash=?", [&ask.device]).map(|_| ())
    }
}

impl Do for GetMe {
    fn run(self, ask: &Ask) -> Res<Me> {
        let me = ask.me()?;
        let (mine, owner) = ask
            .db
            .query_row(
                "SELECT shown, text, approves, findable, sex, born, owner, heavy FROM people WHERE id=?",
                [me],
                |r| {
                    let mine = Mine {
                        shown: r.get(0)?,
                        text: r.get(1)?,
                        approves: r.get(2)?,
                        findable: r.get(3)?,
                        sex: unword(&r.get::<_, String>(4)?),
                        born: r.get(5)?,
                        heavy: r.get(7)?,
                    };
                    Ok((mine, r.get(6)?))
                },
            )
            .fine()?;
        Ok(Me {
            person: ask.person(me)?,
            mine,
            owner,
            asks: ask.one("SELECT COUNT(*) FROM follows WHERE whom=? AND ok=0", [me])?,
            unread: ask.one(
                "SELECT COUNT(*) FROM messages m JOIN thread_people t ON t.thread=m.thread AND t.person=?1 WHERE m.at>t.read AND m.person!=?1",
                [me],
            )?,
            news: ask.unread_news(me)?,
            reports: if owner { ask.one("SELECT COUNT(*) FROM reports WHERE done=0", [])? } else { 0 },
        })
    }
}

impl Do for SetMe {
    fn run(self, ask: &Ask) -> Res<Me> {
        let (me, m) = (ask.me()?, self.mine);
        ask.put(
            "UPDATE people SET shown=?, text=?, approves=?, findable=?, sex=?, born=?, heavy=? WHERE id=?",
            params![
                needed(&m.shown, SHORT)?,
                text(&m.text, LONG)?,
                m.approves,
                m.findable,
                word(&m.sex),
                m.born,
                m.heavy.filter(|h| CLASSES.contains(h)),
                me
            ],
        )?;
        if !m.approves {
            // Nobody has to wait any longer.
            ask.put("UPDATE follows SET ok=1 WHERE whom=?", [me])?;
        }
        GetMe {}.run(ask)
    }
}

impl Do for SetPicture {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.me()?;
        if let Some(picture) = &self.picture {
            is_picture(picture)?;
        }
        ask.put("UPDATE people SET picture=? WHERE id=?", params![self.picture, me]).map(|_| ())
    }
}

impl Do for GetPicture {
    fn run(self, ask: &Ask) -> Res<Option<String>> {
        ask.me()?;
        ask.one("SELECT picture FROM people WHERE id=?", [ask.id_of(&self.name)?])
    }
}

impl Do for SetPassword {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.sure(&self.old)?;
        ask.put("UPDATE people SET password=? WHERE id=?", params![sealed(&self.new)?, me])?;
        // Whoever knew the old one is out.
        ask.put("DELETE FROM devices WHERE person=? AND hash!=?", params![me, ask.device]).map(|_| ())
    }
}

impl Do for Devices {
    fn run(self, ask: &Ask) -> Res<Vec<Device>> {
        ask.all("SELECT hash, label, made, used FROM devices WHERE person=? ORDER BY used DESC", [ask.me()?], |r| {
            let hash: String = r.get(0)?;
            Ok(Device { this: hash == ask.device, id: hash, label: r.get(1)?, made_ms: r.get(2)?, used_ms: r.get(3)? })
        })
    }
}

impl Do for EndDevice {
    fn run(self, ask: &Ask) -> Res<()> {
        ask.put("DELETE FROM devices WHERE person=? AND hash=?", params![ask.me()?, self.id]).map(|_| ())
    }
}

impl Do for NewInvite {
    fn run(self, ask: &Ask) -> Res<String> {
        let me = ask.me()?;
        if ask.one::<u32>("SELECT COUNT(*) FROM invites WHERE person=?", [me])? >= 20 {
            return no(Why::TooMany, "There are 20 open invitations already.");
        }
        let code = hex(&random::<6>());
        ask.put("INSERT INTO invites(code, person, made) VALUES(?,?,?)", params![code, me, ask.now])?;
        Ok(code)
    }
}

impl Do for Leave {
    fn run(self, ask: &Ask) -> Res<()> {
        let me = ask.sure(&self.password)?;
        // A club does not stay without somebody who runs it.
        for club in
            ask.all("SELECT club FROM club_people WHERE person=? AND role='owner'", [me], |r| r.get::<_, String>(0))?
        {
            ask.hand_over(&club, me)?;
        }
        ask.put("DELETE FROM people WHERE id=?", [me])?;
        ask.put("DELETE FROM threads WHERE NOT EXISTS(SELECT 1 FROM thread_people t WHERE t.thread=threads.id)", [])?;
        Ok(())
    }
}

impl Do for Export {
    fn run(self, ask: &Ask) -> Res<serde_json::Value> {
        let me = ask.me()?;
        let texts = |sql: &str| {
            ask.all(sql, [me], |r| {
                Ok(serde_json::json!({ "at_ms": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)? }))
            })
        };
        let messages = ask.all("SELECT at, text, course FROM messages WHERE person=? ORDER BY at", [me], |r| {
            let mut message = serde_json::json!({ "at_ms": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)? });
            if let Some(route) = r.get::<_, Option<String>>(2)? {
                message["route"] = serde_json::from_str(&route).unwrap_or_default();
            }
            Ok(message)
        })?;
        let mut items = Vec::new();
        for id in ask.all("SELECT id FROM items WHERE person=? ORDER BY at", [me], |r| r.get::<_, String>(0))? {
            let item = ask.item(&id)?;
            items.push(serde_json::json!({ "track": ask.points(&id)?, "item": item }));
        }
        let (followers, following) = Followers {}.run(ask)?;
        Ok(serde_json::json!({
            "me": GetMe {}.run(ask)?,
            "followers": followers, "following": following,
            "items": items,
            "comments": texts("SELECT at, text FROM comments WHERE person=? ORDER BY at")?,
            "messages": messages,
            "clubs": Clubs { all: false }.run(ask)?,
            "devices": Devices {}.run(ask)?,
            "files": Files {}.run(ask)?,
        }))
    }
}
