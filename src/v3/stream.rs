//! Reading a document one record at a time. The whole-document read is built on this too, so both
//! accept the same documents and report the same deviations.

use std::io::{BufRead, Cursor, Read};

use super::exchange_information::ExchangeInformation;
use super::record::Record;
use super::walk_json::JsonWalk;
use super::walk_xml::XmlWalk;
use super::{Encoding, Envelope};
use crate::error::{Error, ErrorKind, Warning};
use crate::xml::Limits;

/// Most white space looked through for the first character of the document.
const LEADING_MAX: usize = 64 * 1024;

enum Walk<'a, T> {
    Xml(Box<XmlWalk<'a, T>>),
    Json(Box<JsonWalk<'a, T>>),
}

/// The records of one document, read on demand.
///
/// Created by [`stream`](super::stream). It is an [`Iterator`] over `Result<T, Error>`: each step
/// reads as far as the next record and no further, so memory stays at one record however large
/// the document is. After an error, and after the last record, it yields nothing more.
///
/// Content of the publication outside the records (its time, its header, table identifiers) is
/// passed over. Deviations the reader tolerates are collected as in a whole-document read; take
/// them with [`take_warnings`](Stream::take_warnings).
pub struct Stream<'a, T> {
    walk: Walk<'a, T>,
    done: bool,
}

impl<T> std::fmt::Debug for Stream<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let encoding = match self.walk {
            Walk::Xml(_) => Encoding::Xml,
            Walk::Json(_) => Encoding::Json,
        };
        f.debug_struct("Stream")
            .field("encoding", &encoding)
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

/// The start of the input up to its first character, and that character.
fn look(input: &mut dyn BufRead) -> std::io::Result<(Vec<u8>, Option<u8>)> {
    let mut seen = Vec::new();
    loop {
        let buf = input.fill_buf()?;
        let Some(&b) = buf.first() else {
            return Ok((seen, None));
        };
        let mark = seen.len() < 3 && seen[..] == [0xEF, 0xBB, 0xBF][..seen.len()] && {
            b == [0xEF, 0xBB, 0xBF][seen.len()]
        };
        if !(mark || b.is_ascii_whitespace()) || seen.len() >= LEADING_MAX {
            return Ok((seen, Some(b)));
        }
        seen.push(b);
        input.consume(1);
    }
}

impl<'a, T: Record> Stream<'a, T> {
    pub(super) fn new(input: impl BufRead + 'a, limits: &Limits) -> Result<Self, Error> {
        let mut input: Box<dyn BufRead + 'a> = Box::new(input);
        let fail = |kind, expected: &str, found: &str| Error {
            kind,
            path: String::new(),
            offset: 0,
            expected: expected.to_owned(),
            found: found.to_owned(),
        };
        let (seen, first) = look(&mut *input).map_err(|e| {
            let message = crate::error::parser_message(&e.to_string());
            fail(ErrorKind::Io, "readable input", &message)
        })?;
        if first == Some(0x1F) {
            return Err(fail(
                ErrorKind::UnsupportedEncoding,
                "XML or JSON text",
                "what looks like gzip data; decompress it first",
            ));
        }
        let input: Box<dyn BufRead + 'a> = if seen.is_empty() {
            input
        } else {
            Box::new(Cursor::new(seen).chain(input))
        };
        let walk = if matches!(first, Some(b'{' | b'[')) {
            Walk::Json(Box::new(JsonWalk::new(input, limits)?))
        } else {
            Walk::Xml(Box::new(XmlWalk::new(input, limits)?))
        };
        Ok(Self { walk, done: false })
    }

    /// Whether the document is XML or JSON.
    pub fn encoding(&self) -> Encoding {
        match &self.walk {
            Walk::Xml(_) => Encoding::Xml,
            Walk::Json(_) => Encoding::Json,
        }
    }

    /// The warnings collected since the last call, or since the stream was created.
    ///
    /// Taking them regularly keeps a long stream from reaching [`Limits::max_warnings`], beyond
    /// which warnings are only counted.
    pub fn take_warnings(&mut self) -> Vec<Warning> {
        match &mut self.walk {
            Walk::Xml(w) => w.take_warnings(),
            Walk::Json(w) => w.take_warnings(),
        }
    }

    /// The exchange information of a message container, once the stream has read it. It says,
    /// among other things, whether a delivery is a complete snapshot or a delta
    /// (`exchange_context.coded_exchange_protocol`). In a container that puts it after its payloads,
    /// it is available after the last record.
    pub fn exchange_information(&self) -> Option<&ExchangeInformation> {
        match &self.walk {
            Walk::Xml(w) => w.exchange_information.as_deref(),
            Walk::Json(w) => w.exchange_information.as_deref(),
        }
    }

    pub(super) fn take_exchange_information(&mut self) -> Option<Box<ExchangeInformation>> {
        match &mut self.walk {
            Walk::Xml(w) => w.exchange_information.take(),
            Walk::Json(w) => w.exchange_information.take(),
        }
    }

    pub(super) fn envelope(&self) -> Envelope {
        match &self.walk {
            Walk::Xml(w) => w.envelope,
            Walk::Json(w) => w.envelope,
        }
    }

    pub(super) fn soap(&self) -> bool {
        matches!(&self.walk, Walk::Xml(w) if w.soap)
    }

    /// How many warnings were not kept because the list was full.
    pub fn suppressed_warnings(&self) -> usize {
        match &self.walk {
            Walk::Xml(w) => w.suppressed(),
            Walk::Json(w) => w.suppressed(),
        }
    }
}

impl<T: Record> Iterator for Stream<'_, T> {
    type Item = Result<T, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let next = match &mut self.walk {
            Walk::Xml(w) => w.advance(),
            Walk::Json(w) => w.advance(),
        };
        self.done = !matches!(next, Ok(Some(_)));
        next.transpose()
    }
}

impl<T: Record> std::iter::FusedIterator for Stream<'_, T> {}
