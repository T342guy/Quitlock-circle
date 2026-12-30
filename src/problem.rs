//! What can go wrong while answering someone, and what they are told of it.

use std::fmt;

#[derive(Debug)]
pub enum Problem {
    /// What the person asked for cannot be done. The text says why, in words
    /// a page can show as they are.
    Plain(String),
    /// Nothing there, or nothing this person may see: the two look the same.
    NotFound,
    /// Something is wrong here, not with what was asked. A page says only
    /// that; the cause goes to the log, so it holds nothing anyone typed.
    Failed(String),
}

pub type Result<T> = std::result::Result<T, Problem>;

impl Problem {
    pub fn plain(text: impl Into<String>) -> Problem {
        Problem::Plain(text.into())
    }

    pub fn failed(cause: impl Into<String>) -> Problem {
        Problem::Failed(cause.into())
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Plain(text) => f.write_str(text),
            Problem::NotFound => f.write_str("There is nothing here."),
            Problem::Failed(cause) => write!(f, "Something went wrong: {cause}."),
        }
    }
}

impl std::error::Error for Problem {}

impl From<rusqlite::Error> for Problem {
    fn from(error: rusqlite::Error) -> Problem {
        // SQLite's own words name tables and columns, never what is in them.
        // Others can quote a value, so of those only the kind is kept.
        Problem::Failed(match &error {
            rusqlite::Error::SqliteFailure(code, _) => format!("the database answered {code}"),
            rusqlite::Error::QueryReturnedNoRows => "a row is missing".into(),
            rusqlite::Error::InvalidColumnName(name) => format!("there is no column {name}"),
            rusqlite::Error::InvalidColumnType(_, name, kind) => {
                format!("column {name} holds {kind}")
            }
            _ => "the database could not be read".into(),
        })
    }
}

impl From<quitlock_core::cjson::Error> for Problem {
    fn from(error: quitlock_core::cjson::Error) -> Problem {
        Problem::Failed(error.to_string())
    }
}
