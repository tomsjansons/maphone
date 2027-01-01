//! What one line can be, and turning it into bytes and back.
use crate::MAX_LINE;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};

/// What is spoken on one socket. Each `*-api` crate has an empty type that implements it.
///
/// Who connects sends requests. Who listens sends answers and reports.
pub trait Protocol: 'static {
    /// What can be asked.
    type Request: Serialize + DeserializeOwned + Send + 'static;
    /// What comes back, once for each request at most.
    type Answer: Serialize + DeserializeOwned + Send + 'static;
    /// What comes unasked.
    type Report: Serialize + DeserializeOwned + Send + 'static;
}

/// A [`Line`] of this protocol.
pub type LineOf<P> =
    Line<<P as Protocol>::Request, <P as Protocol>::Answer, <P as Protocol>::Report>;
/// A [`Message`] of this protocol.
pub type MessageOf<P> =
    Message<<P as Protocol>::Request, <P as Protocol>::Answer, <P as Protocol>::Report>;

/// Everything that can be on one line.
///
/// `Hello`, `AskCounts` and `Counts` are for the plumbing. They aren't counted, and the program never sees them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line<Q, A, R> {
    /// The first line of who connects.
    Hello(Hello),
    /// Asks a program for its [`Counts`](crate::Counts).
    AskCounts,
    /// The answer to that.
    Counts(crate::Counts),
    /// Your line could not be read, or the answer could not be sent. Never answered itself.
    Error {
        /// The request it is about, if that much could be read.
        id: Option<u64>,
        /// What is wrong.
        error: Unreadable,
    },
    /// Please do this.
    Request {
        /// The number the answer will carry. Chosen by who asks, and never used twice on a connection.
        id: u64,
        /// What to do.
        body: Q,
    },
    /// What came of a request.
    Answer {
        /// The number of the request.
        id: u64,
        /// What came of it.
        body: A,
    },
    /// Something happened.
    Report {
        /// What happened.
        body: R,
    },
}

/// The lines that mean something to the program itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message<Q, A, R> {
    /// See [`Line::Request`].
    Request {
        /// The number the answer has to carry.
        id: u64,
        /// What to do.
        body: Q,
    },
    /// See [`Line::Answer`].
    Answer {
        /// The number of the request.
        id: u64,
        /// What came of it.
        body: A,
    },
    /// See [`Line::Report`].
    Report {
        /// What happened.
        body: R,
    },
}

/// Who connects introduces itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// The program, such as `phone`.
    pub program: String,
    /// A name for this connection that no other one has. Both ends use it in their counts.
    pub link: String,
    /// Whether this connection matters for quiet. `false` for `sim`.
    pub counted: bool,
}

/// Why a line could not be read or written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unreadable {
    /// Longer than [`MAX_LINE`].
    TooLong,
    /// Not JSON, or not a message that is known here. With the explanation of the reader.
    NotAMessage(String),
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(f, "the line is longer than {MAX_LINE} bytes"),
            Self::NotAMessage(why) => write!(f, "not a message: {why}"),
        }
    }
}

/// One line of `log/<program>.jsonl`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    /// The laptop's clock, in milliseconds since 1970. Only to put the logs of several programs in order.
    pub real_ms: u64,
    /// The made-up time since the world started, if the program knows it.
    pub at: Option<u64>,
    /// Who wrote it.
    pub program: String,
    /// What kind of thing happened, in one word.
    pub event: String,
    /// The thing itself.
    pub detail: serde_json::Value,
}

/// A value as one line, with the line break.
pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, Unreadable> {
    let mut line = serde_json::to_vec(value).map_err(|e| Unreadable::NotAMessage(e.to_string()))?;
    if line.len() > MAX_LINE {
        return Err(Unreadable::TooLong);
    }
    line.push(b'\n');
    Ok(line)
}

/// One line, with or without its line break, as a value.
pub fn decode<T: DeserializeOwned>(line: &[u8]) -> Result<T, Unreadable> {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    if line.len() > MAX_LINE {
        return Err(Unreadable::TooLong);
    }
    serde_json::from_slice(line).map_err(|e| Unreadable::NotAMessage(e.to_string()))
}

/// The number of a request whose body can't be read, so that the error can name it.
pub fn id_of(line: &[u8]) -> Option<u64> {
    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Only {
        Request {
            id: u64,
            #[serde(rename = "body")]
            _body: Option<IgnoredAny>,
        },
    }
    let Only::Request { id, .. } = decode(line).ok()?;
    Some(id)
}
