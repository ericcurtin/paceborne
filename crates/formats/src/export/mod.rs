// SPDX-License-Identifier: Apache-2.0
//! Any file that a person may choose: a single activity, a table, or the whole archive that
//! another product hands out. Archives can have gigabytes, so everything that is found goes to
//! the caller at once and nothing is collected here that does not have to be.

mod activities;
mod apple;
mod buckets;
mod daily;
mod ecg;
mod garmin;
mod own;
mod points;
mod seen;
mod table;
mod tracker;

use crate::{
    fit, gpx,
    noted::{Meal, Notice, Sign, Trace},
    tcx,
    zip::{Entry, Zip},
    Course, Error, Found, Reading, Recording, Result, Sleep,
};
use flate2::read::MultiGzDecoder;
use paceborne_core::geo::Pos;
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom};

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Recording(Box<Recording>),
    Course(Box<Course>),
    Reading(Reading),
    Sleep(Sleep),
    Meal(Meal),
    Sign(Sign),
    /// Belongs to the recording that was given last.
    Picture(Box<Picture>),
    /// Something that is known but not kept, in plain words.
    LeftOut(&'static str),
    Notice(Notice),
    Trace(Trace),
    /// What could not be read, in plain words. Reading goes on after it.
    Problem(String),
    /// Files done, and files in all.
    Progress(usize, usize),
}

/// A photo of an activity, as the file of the archive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub text: String,
    /// `None`: the photo itself may say so.
    pub taken_ms: Option<i64>,
    pub pos: Option<Pos>,
    pub data: Vec<u8>,
}

/// Where items go.
pub type Sink<'a> = dyn FnMut(Item) + 'a;

/// Some files hold times on the wall without a zone. This gives the minutes east of UTC for such
/// a time, which itself is given in milliseconds as if it were UTC.
pub type Zone<'a> = dyn Fn(i64) -> i32 + 'a;

/// The origin of an activity whose file does not say what recorded it.
pub(crate) const ACCOUNT: &str = "Account export";

/// `source` of the values in an archive that this app wrote.
pub const OWN: &str = "own archive";

/// One file in memory has at most this many bytes. More is no activity but damage or an attack.
const MOST: u64 = 1 << 30;
const MOST_NESTED: u64 = 4 << 30;

/// Reads any known file. `name` is only used to tell files of the same form apart.
pub fn read(name: &str, mut from: impl Read + Seek, zone: &Zone, sink: &mut Sink) -> Result<()> {
    let mut head = [0; 4];
    let n = fill(&mut from, &mut head)?;
    from.seek(SeekFrom::Start(0))?;
    if head[..n].starts_with(b"PK") {
        return archive(from, zone, sink);
    }
    let mut any = false;
    let mut watched = |item: Item| {
        any |= !matches!(item, Item::Problem(_) | Item::Progress(..) | Item::LeftOut(_));
        sink(item);
    };
    if head[..n].starts_with(&[0x1f, 0x8b]) {
        let name = name.strip_suffix(".gz").unwrap_or(name);
        one(name, &mut BufReader::new(MultiGzDecoder::new(from)), zone, &mut watched)?;
    } else {
        one(name, &mut BufReader::new(from), zone, &mut watched)?;
    }
    if any {
        Ok(())
    } else {
        Err(Error::Empty)
    }
}

/// The same for bytes, with everything in one place. For small files.
pub fn read_all(name: &str, data: &[u8], zone: &Zone) -> Result<Found> {
    let mut found = Found::default();
    read(name, Cursor::new(data), zone, &mut |item| match item {
        Item::Recording(r) => found.recordings.push(*r),
        Item::Course(c) => found.courses.push(*c),
        Item::Reading(r) => found.readings.push(r),
        Item::Sleep(s) => found.sleeps.push(s),
        Item::Meal(m) => found.meals.push(m),
        Item::Sign(s) => found.signs.push(s),
        Item::Notice(n) => found.notices.push(n),
        Item::Trace(t) => found.traces.push(t),
        Item::Problem(p) => found.problems.push(p),
        Item::Picture(_) | Item::LeftOut(_) | Item::Progress(..) => {}
    })?;
    Ok(found)
}

fn fill(from: &mut impl Read, buffer: &mut [u8]) -> Result<usize> {
    let mut n = 0;
    while n < buffer.len() {
        match from.read(&mut buffer[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

pub(crate) fn give(found: Found, sink: &mut Sink) {
    found.recordings.into_iter().for_each(|r| sink(Item::Recording(Box::new(r))));
    found.courses.into_iter().for_each(|c| sink(Item::Course(Box::new(c))));
    found.readings.into_iter().for_each(|r| sink(Item::Reading(r)));
    found.sleeps.into_iter().for_each(|s| sink(Item::Sleep(s)));
    found.meals.into_iter().for_each(|m| sink(Item::Meal(m)));
    found.signs.into_iter().for_each(|s| sink(Item::Sign(s)));
    found.notices.into_iter().for_each(|n| sink(Item::Notice(n)));
    found.traces.into_iter().for_each(|t| sink(Item::Trace(t)));
    found.problems.into_iter().for_each(|p| sink(Item::Problem(p)));
}

pub(crate) fn all_bytes(from: &mut dyn Read) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    from.take(MOST + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MOST {
        return Err(crate::damaged("a single file is too large"));
    }
    Ok(out)
}

/// The last part of a path.
pub(crate) fn base(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// Whether the ending says that it is a picture that can be read here.
pub(crate) fn is_picture(name: &str) -> bool {
    let ending = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ending.as_str(), "jpg" | "jpeg" | "png" | "webp")
}

/// Whether one of the folders of a path has this name.
pub(crate) fn in_folder(path: &str, folder: &str) -> bool {
    path.rsplit_once('/').is_some_and(|(folders, _)| folders.split('/').any(|f| f == folder))
}

/// A file that holds one activity or course, by its first bytes.
pub(crate) fn track(data: &[u8]) -> Result<Found> {
    if data.starts_with(&[0x1f, 0x8b]) {
        return track(&all_bytes(&mut MultiGzDecoder::new(data))?);
    }
    if fit::is_fit(data) {
        return fit::read(data);
    }
    match root(data) {
        "gpx" => gpx::read(data),
        "TrainingCenterDatabase" => tcx::read(data),
        _ => Err(Error::Unknown),
    }
}

/// The name of the first element of an XML text.
fn root(data: &[u8]) -> &str {
    let mut rest = data;
    while let Some(i) = rest.iter().position(|b| *b == b'<') {
        rest = &rest[i + 1..];
        if !matches!(rest.first(), Some(b'?' | b'!')) {
            let end = rest.iter().position(|b| matches!(b, b' ' | b'>' | b'/' | b'\n' | b'\r' | b'\t'));
            let name = std::str::from_utf8(&rest[..end.unwrap_or(rest.len()).min(80)]).unwrap_or("");
            return name.rsplit(':').next().unwrap_or(name);
        }
    }
    ""
}

/// One file that is no archive.
fn one(name: &str, from: &mut dyn BufRead, zone: &Zone, sink: &mut Sink) -> Result<()> {
    let head = from.fill_buf()?;
    let start = head.iter().position(|b| !b.is_ascii_whitespace() && !matches!(b, 0xef | 0xbb | 0xbf)).unwrap_or(0);
    if head.is_empty() {
        return Err(Error::Empty);
    }
    if fit::is_fit(head) || head[start] == b'<' {
        if root(head) == "HealthData" {
            apple::read(from, sink)?;
            return Ok(());
        }
        give(track(&all_bytes(from)?)?, sink);
        return Ok(());
    }
    let is_json = matches!(head[start], b'{' | b'[');
    let data = all_bytes(from)?;
    if is_json {
        for reader in [points::json, tracker::json, garmin::json, daily::json] {
            if reader(name, &data, zone, sink)? {
                return Ok(());
            }
        }
        return Err(Error::Unknown);
    }
    if let Some(trace) = ecg::read(&data) {
        sink(Item::Trace(trace));
        return Ok(());
    }
    if tracker::csv(name, &data, zone, sink)? || daily::csv(name, &data, zone, sink)? {
        return Ok(());
    }
    table::read(&data, zone, sink)
}

fn archive(from: impl Read + Seek, zone: &Zone, sink: &mut Sink) -> Result<()> {
    let mut zip = Zip::open(from)?;
    let list: Vec<Entry> = zip.entries().iter().filter(|e| !e.name.contains("__MACOSX/")).cloned().collect();
    let has = |test: &dyn Fn(&str) -> bool| list.iter().any(|e| test(&e.name));
    if let Some(e) = list.iter().find(|e| base(&e.name) == "activities.csv") {
        let mut head = [0; 4096];
        let n = zip.read(e).and_then(|mut from| fill(&mut from, &mut head)).unwrap_or(0);
        if own::has_columns(&head[..n]) {
            return own::read(&mut zip, &list, e, sink);
        }
        if has(&|n| in_folder(n, "activities")) || activities::has_columns(&head[..n]) {
            return activities::read(&mut zip, &list, zone, sink);
        }
    }
    if let Some(e) = list.iter().find(|e| matches!(base(&e.name), "export.xml" | "Export.xml")) {
        return apple::read_archive(&mut zip, &list, e, sink);
    }
    if has(&tracker::is_part) {
        return tracker::read(&mut zip, &list, zone, sink);
    }
    if has(&|n| n.contains("DI_CONNECT") || n.contains("DI-Connect")) {
        return garmin::read(&mut zip, &list, zone, sink);
    }
    if has(&daily::is_part) {
        return daily::read(&mut zip, &list, zone, sink);
    }
    each(&mut zip, &list, zone, sink)
}

/// Every file for itself, for an archive of no known product and for simple collections.
fn each<R: Read + Seek>(zip: &mut Zip<R>, list: &[Entry], zone: &Zone, sink: &mut Sink) -> Result<()> {
    let mut any = false;
    for (i, e) in list.iter().enumerate() {
        sink(Item::Progress(i, list.len()));
        any |= file(zip, e, zone, sink);
    }
    sink(Item::Progress(list.len(), list.len()));
    if any {
        Ok(())
    } else {
        Err(Error::Empty)
    }
}

/// Reads one entry and tells whether it gave anything. A broken one becomes a problem.
fn file<R: Read + Seek>(zip: &mut Zip<R>, e: &Entry, zone: &Zone, sink: &mut Sink) -> bool {
    let low = e.name.to_ascii_lowercase();
    let known = [".fit", ".gpx", ".tcx", ".gz", ".csv", ".json", ".zip", ".xml"].iter().any(|x| low.ends_with(x));
    if !known {
        return false;
    }
    let mut any = false;
    let mut watched = |item: Item| {
        any |= !matches!(item, Item::Problem(_) | Item::Progress(..) | Item::LeftOut(_));
        if !matches!(item, Item::Progress(..)) {
            sink(item);
        }
    };
    let result = if low.ends_with(".zip") {
        // An archive in an archive, one level deep: it needs all its bytes at once.
        zip.bytes(e, MOST_NESTED).and_then(|data| {
            let mut inner = Zip::open(Cursor::new(data))?;
            let list = inner.entries().to_vec();
            for e in list.iter().filter(|e| !e.name.to_ascii_lowercase().ends_with(".zip")) {
                file(&mut inner, e, zone, &mut watched);
            }
            Ok(())
        })
    } else {
        let gz = low.ends_with(".gz");
        zip.read(e).and_then(|from| {
            if gz {
                let name = &e.name[..e.name.len() - 3];
                return one(name, &mut BufReader::new(MultiGzDecoder::new(from)), zone, &mut watched);
            }
            one(&e.name, &mut BufReader::new(from), zone, &mut watched)
        })
    };
    match result {
        Ok(()) | Err(Error::Empty | Error::Unknown | Error::NotA(_)) => {}
        Err(err) => sink(Item::Problem(format!("{}: {err}", base(&e.name)))),
    }
    any
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{raw, zip::ZipWriter};
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    pub const UTC: &Zone = &|_| 0;

    pub fn gz(data: &[u8]) -> Vec<u8> {
        let mut out = GzEncoder::new(Vec::new(), Compression::default());
        out.write_all(data).unwrap();
        out.finish().unwrap()
    }

    pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = ZipWriter::new();
        for (name, data) in files {
            w.add(name, data).unwrap();
        }
        w.finish()
    }

    #[test]
    fn knows_files_by_their_content() {
        let r = raw::tests::sample();
        let (gpx, tcx, fit) = (gpx::write(&r).unwrap(), tcx::write(&r), fit::write(&r));
        for data in [gpx.as_bytes(), tcx.as_bytes(), &fit, &gz(gpx.as_bytes()), &gz(&fit)] {
            let found = read_all("whatever", data, UTC).unwrap();
            assert_eq!(found.recordings[0].activity.summary.meters, 2700.0);
        }
        assert!(matches!(read_all("x", b"", UTC), Err(Error::Empty)));
        assert!(matches!(read_all("x", b"<kml/>", UTC), Err(Error::Unknown)));
        assert!(read_all("x", b"hello", UTC).is_err());
    }

    #[test]
    fn a_plain_archive_is_read_file_by_file() {
        let r = raw::tests::sample();
        let inner = zip(&[("deep.fit", &fit::write(&r))]);
        let data = zip(&[
            ("a.gpx", gpx::write(&r).unwrap().as_bytes()),
            ("b.tcx.gz", &gz(tcx::write(&r).as_bytes())),
            ("c.zip", &inner),
            ("broken.gpx", b"<gpx><trk>"),
            ("photo.jpg", b"xx"),
        ]);
        let found = read_all("all.zip", &data, UTC).unwrap();
        assert_eq!((found.recordings.len(), found.problems.len()), (3, 1));
        assert!(found.problems[0].starts_with("broken.gpx: "), "{:?}", found.problems);
        let empty = zip(&[("photo.jpg", b"xx")]);
        assert!(matches!(read_all("x.zip", &empty, UTC), Err(Error::Empty)));
    }

    #[test]
    fn finds_the_root() {
        assert_eq!(root(b"<?xml version='1.0'?>\n<!-- hi --><a:gpx version='1'>"), "gpx");
        assert_eq!((root(b"no"), root(b"<")), ("", ""));
    }
}
