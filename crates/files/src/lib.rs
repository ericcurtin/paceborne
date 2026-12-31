// SPDX-License-Identifier: Apache-2.0
//! Files of other programs come in, everything goes out, and a backup keeps it safe.

pub mod backup;
pub mod code;
pub mod give;
pub mod pdf;
mod photo;
pub mod sync;
pub mod take;
pub mod watch;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Format(#[from] paceborne_formats::Error),
    #[error(transparent)]
    Store(#[from] paceborne_store::StoreError),
    #[error("the file could not be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("this is not a backup of Paceborne")]
    NotABackup,
    #[error("the password is wrong, or the file is damaged")]
    Locked,
    #[error("it was stopped")]
    Stopped,
    /// What a server said, in words for people.
    #[error("{0}")]
    Refused(String),
}

pub type Result<T> = std::result::Result<T, Error>;
