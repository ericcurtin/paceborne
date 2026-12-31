// SPDX-License-Identifier: Apache-2.0
//! An encrypted copy of everything. docs/BACKUP.md describes the file, so that it can also be
//! opened without this app.

use crate::{Error, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{
        stream::{DecryptorBE32, EncryptorBE32},
        KeyInit as _, Payload,
    },
    XChaCha20Poly1305,
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use paceborne_store::{Store, Take};
use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"PACEBRN1";
/// Magic, memory, passes, lanes, salt, nonce.
const HEAD: usize = 8 + 4 + 4 + 4 + 16 + 19;
const CHUNK: usize = 65_536;
const TAG: usize = 16;
/// 64 MiB, three passes, one lane: about a second on a phone.
pub(crate) const COST: (u32, u32, u32) = (65_536, 3, 1);
/// A made-up file must not take all the memory.
const MOST: (u32, u32, u32) = (1 << 20, 20, 8);
/// Shorter ones can be guessed.
pub const SHORTEST: usize = 8;
/// What the names of the files end with.
pub const ENDING: &str = "paceborne";

/// Whether a file says that it is a backup.
pub fn is_one(file: &Path) -> bool {
    let mut start = [0; 8];
    File::open(file).and_then(|mut f| f.read_exact(&mut start)).is_ok() && start == *MAGIC
}

fn key(password: &str, salt: &[u8], (memory, passes, lanes): (u32, u32, u32)) -> Result<XChaCha20Poly1305> {
    let params = Params::new(memory, passes, lanes, Some(32)).map_err(|_| Error::NotABackup)?;
    let mut key = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|_| Error::NotABackup)?;
    Ok(XChaCha20Poly1305::new(&key.into()))
}

/// Encrypts what is written into it.
struct Lock<W: Write> {
    out: W,
    head: Vec<u8>,
    stream: EncryptorBE32<XChaCha20Poly1305>,
    waiting: Vec<u8>,
}

impl<W: Write> Lock<W> {
    fn new(mut out: W, password: &str, cost: (u32, u32, u32)) -> Result<Lock<W>> {
        let mut random = [0; 16 + 19];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        let mut head = MAGIC.to_vec();
        for n in [cost.0, cost.1, cost.2] {
            head.extend(n.to_le_bytes());
        }
        head.extend(random);
        out.write_all(&head)?;
        let stream = EncryptorBE32::from_aead(key(password, &random[..16], cost)?, random[16..].into());
        Ok(Lock { out, head, stream, waiting: Vec::with_capacity(CHUNK) })
    }

    fn finish(self) -> Result<W> {
        let Lock { mut out, head, stream, waiting } = self;
        let last = stream.encrypt_last(Payload { msg: &waiting, aad: &head }).map_err(|_| Error::Locked)?;
        out.write_all(&last)?;
        out.flush()?;
        Ok(out)
    }
}

impl<W: Write> Write for Lock<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // A full block waits until more comes, because the last one is sealed as the last.
        if self.waiting.len() == CHUNK {
            let sealed = self
                .stream
                .encrypt_next(Payload { msg: &self.waiting, aad: &self.head })
                .map_err(|_| io::Error::other("the file is too large"))?;
            self.out.write_all(&sealed)?;
            self.waiting.clear();
        }
        let n = data.len().min(CHUNK - self.waiting.len());
        self.waiting.extend(&data[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Unpacks into a file next to the target. Nothing of it is used before the last block has proved right.
pub(crate) fn unlock(from: &Path, to: &Path, password: &str) -> Result<()> {
    let mut from = BufReader::new(File::open(from)?);
    let mut head = [0; HEAD];
    from.read_exact(&mut head).map_err(|_| Error::NotABackup)?;
    if !head.starts_with(MAGIC) {
        return Err(Error::NotABackup);
    }
    let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let cost = (number(8), number(12), number(16));
    if cost.0 > MOST.0 || cost.1 > MOST.1 || cost.2 > MOST.2 {
        return Err(Error::NotABackup);
    }
    let mut stream = DecryptorBE32::from_aead(key(password, &head[20..36], cost)?, head[36..].into());
    let packed = to.with_extension("packed");
    let result = (|| {
        let mut out = BufWriter::new(File::create(&packed)?);
        let mut block = Vec::with_capacity(CHUNK + TAG);
        loop {
            block.clear();
            from.by_ref().take((CHUNK + TAG) as u64).read_to_end(&mut block)?;
            let last = block.len() < CHUNK + TAG || io::BufRead::fill_buf(&mut from)?.is_empty();
            let sealed = Payload { msg: &block, aad: &head };
            if last {
                out.write_all(&stream.decrypt_last(sealed).map_err(|_| Error::Locked)?)?;
                break;
            }
            out.write_all(&stream.decrypt_next(sealed).map_err(|_| Error::Locked)?)?;
        }
        out.flush()?;
        drop(out);
        let mut plain = BufWriter::new(File::create(to)?);
        io::copy(&mut GzDecoder::new(BufReader::new(File::open(&packed)?)), &mut plain)?;
        plain.flush()?;
        Ok(())
    })();
    let _ = std::fs::remove_file(packed);
    result
}

/// Goes with everything in it when it is dropped, because it holds health data in the clear.
pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new(near: &Path) -> Result<Folder> {
        let dir = near.join(format!("backup-{}", paceborne_store::new_id(0)));
        std::fs::create_dir_all(&dir)?;
        Ok(Folder(dir))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn save_with(store: &Store, work: &Path, to: &Path, password: &str, cost: (u32, u32, u32)) -> Result<()> {
    let folder = Folder::new(work)?;
    let copy = folder.0.join(paceborne_store::FILE);
    store.copy_to(&copy)?;
    // A name of its own first, so that a full disk never spoils the last good backup.
    let part = to.with_extension("part");
    let written = (|| {
        let lock = Lock::new(BufWriter::new(File::create(&part)?), password, cost)?;
        let mut gz = GzEncoder::new(lock, Compression::default());
        io::copy(&mut File::open(&copy)?, &mut gz)?;
        let file = gz.finish()?.finish()?.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        std::fs::rename(&part, to)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(part);
    }
    written
}

/// A file as it lies in a backup, for the other devices of the same person.
pub(crate) fn sealed(file: &Path, password: &str, cost: (u32, u32, u32)) -> Result<Vec<u8>> {
    let mut gz = GzEncoder::new(Lock::new(Vec::new(), password, cost)?, Compression::default());
    io::copy(&mut File::open(file)?, &mut gz)?;
    gz.finish()?.finish()
}

/// Writes a backup. `work` is a private folder of the app for the time of the work.
pub fn save(store: &Store, work: &Path, to: &Path, password: &str) -> Result<()> {
    save_with(store, work, to, password, COST)
}

/// Brings a backup back. An error changes nothing.
pub fn restore(store: &mut Store, work: &Path, from: &Path, password: &str, take: Take) -> Result<()> {
    let folder = Folder::new(work)?;
    unlock(from, &folder.0.join(paceborne_store::FILE), password)?;
    // An older file gets the tables of today, a newer one is refused.
    drop(Store::open(&folder.0)?);
    store.take_from(&folder.0.join(paceborne_store::FILE), take)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::track::{Activity, Point};

    const CHEAP: (u32, u32, u32) = (64, 1, 1);

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("paceborne-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn activity(id: &str) -> Activity {
        Activity { id: id.into(), start_ms: 5, ..Activity::default() }
    }

    #[test]
    fn everything_comes_back_with_the_password_only() {
        let dir = folder("all");
        let file = dir.join("x.paceborne");
        let store = Store::open(&dir.join("old")).unwrap();
        let points: Vec<Point> =
            (0..100_000).map(|i| Point { t: i * 997, dist: f64::from(i * 7 % 13), ..Point::default() }).collect();
        store.save(&activity("a"), Some(&points)).unwrap();
        store.put("profile", &paceborne_store::Profile { name: "Robin".into(), ..Default::default() }).unwrap();
        save_with(&store, &dir, &file, "a long password", CHEAP).unwrap();
        let data = std::fs::read(&file).unwrap();
        assert!(!data.windows(5).any(|w| w == b"Robin"));

        let mut new = Store::open(&dir.join("new")).unwrap();
        new.save(&activity("b"), None).unwrap();
        assert!(matches!(restore(&mut new, &dir, &file, "wrong", Take::Replace), Err(Error::Locked)));
        assert_eq!(new.activities().unwrap()[0].id, "b");
        restore(&mut new, &dir, &file, "a long password", Take::Add).unwrap();
        assert_eq!((new.activities().unwrap().len(), new.profile().unwrap().name.as_str()), (2, "Robin"));
        restore(&mut new, &dir, &file, "a long password", Take::Replace).unwrap();
        assert_eq!((new.activities().unwrap().len(), new.points("a").unwrap()), (1, store.points("a").unwrap()));

        // One changed bit, a missing end or something behind it is found.
        for spoil in [
            |d: &mut Vec<u8>| d[HEAD + 40] ^= 1,
            |d: &mut Vec<u8>| d.truncate(d.len() - 9),
            |d: &mut Vec<u8>| d.push(0),
        ] {
            let mut bad = data.clone();
            spoil(&mut bad);
            std::fs::write(&file, bad).unwrap();
            assert!(restore(&mut new, &dir, &file, "a long password", Take::Replace).is_err());
        }
        std::fs::write(&file, b"hello").unwrap();
        assert!(matches!(restore(&mut new, &dir, &file, "x", Take::Add), Err(Error::NotABackup)));
        // No copy in the clear stays behind.
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 3, "{left:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn whole_blocks_are_sealed_right() {
        let dir = folder("blocks");
        for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK] {
            let mut lock = Lock::new(Vec::new(), "x", CHEAP).unwrap();
            lock.write_all(&vec![7; size]).unwrap();
            let data = lock.finish().unwrap();
            let blocks = size.div_ceil(CHUNK).max(1);
            assert_eq!(data.len(), HEAD + size + blocks * TAG, "{size}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
