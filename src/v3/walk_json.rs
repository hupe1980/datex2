//! The walk through a JSON document: envelopes, publications, and the routes to the records.

use std::io::BufRead;
use std::marker::PhantomData;

use super::Envelope;
use super::exchange_information::ExchangeInformation;
use super::generated::{JSON, PUBLICATION_MEMBERS};
use super::record::{MANY, Record};
use crate::error::{Error, ErrorKind, Warning, WarningKind, quote};
use crate::json::{JsonReader, List};
use crate::xml::Limits;

type Routes = Vec<&'static [u32]>;

/// One open object or list the walk is inside of.
enum Level {
    /// The document's root object.
    Root,
    /// The payloads of the root or of a container. `sole` when the document has just this one.
    Payloads { list: List, sole: bool },
    /// The `messageContainer` object.
    Container { exchange: bool },
    /// The object around a publication, which also holds the profile's name and version. `other` is
    /// the first member that is neither.
    Payload {
        sole: bool,
        found: bool,
        other: Option<String>,
    },
    /// An object `depth` members down the routes that are still possible.
    Object {
        routes: Routes,
        depth: usize,
        seen: Vec<u32>,
    },
    /// The values of the member at `depth` of `routes`.
    Items {
        list: List,
        routes: Routes,
        depth: usize,
    },
}

/// The walk through one JSON document towards the records of type `T`.
pub(super) struct JsonWalk<'a, T> {
    json: JsonReader<'a>,
    stack: Vec<Level>,
    /// Whether the root's `payload` or `messageContainer` was seen.
    content: bool,
    pub(super) envelope: Envelope,
    pub(super) exchange_information: Option<Box<ExchangeInformation>>,
    record: PhantomData<fn() -> T>,
}

impl<'a, T: Record> JsonWalk<'a, T> {
    pub(super) fn new(input: Box<dyn BufRead + 'a>, limits: &Limits) -> Result<Self, Error> {
        let mut json = JsonReader::new(input, &JSON, limits);
        json.skip_byte_order_mark()?;
        if json.first_byte()? != Some(b'{') {
            return Err(json.error(ErrorKind::NotDatex2, "a JSON object", "another value"));
        }
        json.begin_object()?;
        let mut walk = Self {
            json,
            stack: vec![Level::Root],
            content: false,
            envelope: Envelope::Payload,
            exchange_information: None,
            record: PhantomData,
        };
        // Up to the first content, so that input which is not DATEX II, or a publication without
        // the records asked for, fails here and not at the first record.
        while matches!(
            walk.stack.last(),
            Some(
                Level::Root
                    | Level::Payloads { sole: true, .. }
                    | Level::Payload { sole: true, .. }
            )
        ) && !walk.at_whole_payload()
        {
            walk.step()?;
        }
        Ok(walk)
    }

    pub(super) fn take_warnings(&mut self) -> Vec<Warning> {
        self.json.take_warnings()
    }

    pub(super) fn suppressed(&self) -> usize {
        self.json.suppressed()
    }

    /// Whether the record is the payload itself and one may come next.
    fn at_whole_payload(&self) -> bool {
        matches!(self.stack.last(), Some(Level::Payloads { .. }))
            && T::JSON_ROUTES.iter().any(|(_, route)| route.is_empty())
    }

    /// Reads on to the next record. `Ok(None)` is the end of the document.
    pub(super) fn advance(&mut self) -> Result<Option<T>, Error> {
        while !self.stack.is_empty() {
            if let Some(record) = self.step()? {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// One member or list item further.
    fn step(&mut self) -> Result<Option<T>, Error> {
        let whole = self.at_whole_payload();
        let r = &mut self.json;
        let next = match self.stack.last_mut() {
            None => return Ok(None),
            Some(Level::Root) => return self.root_member().map(|()| None),
            Some(Level::Payloads { list, sole }) => {
                if !r.item(list)? {
                    None
                } else if whole {
                    return T::read_json_record(r);
                } else if r.begin_object()? {
                    Some(Level::Payload {
                        sole: *sole,
                        found: false,
                        other: None,
                    })
                } else {
                    return Ok(None);
                }
            }
            Some(Level::Container { exchange }) => {
                if r.next_key()?.is_none() {
                    if !*exchange {
                        r.warn(
                            WarningKind::MissingElement,
                            "required member \"exchangeInformation\"".to_owned(),
                        );
                    }
                    None
                } else {
                    match r.key_text() {
                        "payload" => Some(Level::Payloads {
                            list: r.list()?,
                            sole: false,
                        }),
                        "exchangeInformation" => {
                            *exchange = true;
                            return self.exchange().map(|()| None);
                        }
                        // Other exchange metadata is not interpreted.
                        "cisInformation"
                        | "informationManagement"
                        | "conMessageContainerExtensionG"
                        | "modelBaseVersionG" => {
                            r.skip_silently()?;
                            return Ok(None);
                        }
                        _ => {
                            r.skip_unknown()?;
                            return Ok(None);
                        }
                    }
                }
            }
            Some(Level::Payload { sole, found, other }) => match r
                .next_key()?
                .map(|key| r.unprefixed(PUBLICATION_MEMBERS).unwrap_or(key))
            {
                None if *found => None,
                None => {
                    return Err(r.error(
                        ErrorKind::UnknownPublication,
                        "a publication member such as \"sitSituationPublication\"",
                        other.take().unwrap_or_else(|| "none".to_owned()),
                    ));
                }
                Some(key) if PUBLICATION_MEMBERS.contains(&key) => {
                    if !r.first(found)? {
                        return Ok(None);
                    }
                    let routes: Routes = T::JSON_ROUTES
                        .iter()
                        .filter(|(publication, _)| *publication == key)
                        .map(|(_, route)| *route)
                        .collect();
                    if routes.is_empty() {
                        let name = r.key_text().to_owned();
                        if *sole {
                            return Err(r.error(
                                ErrorKind::UnexpectedPublication,
                                format!("a publication that holds {} records", T::NAME),
                                name,
                            ));
                        }
                        r.warn(
                            WarningKind::UnexpectedPublication,
                            format!("{name} holds no {} records", T::NAME),
                        );
                        r.skip_silently()?;
                        return Ok(None);
                    }
                    if !r.begin_object()? {
                        return Ok(None);
                    }
                    Some(Level::Object {
                        routes,
                        depth: 0,
                        seen: Vec::new(),
                    })
                }
                Some(_) => {
                    // The profile's name and version belong to a whole publication.
                    if JSON
                        .header
                        .iter()
                        .any(|h| JSON.names[*h as usize] == r.key_text())
                        || r.key_text() == "versionG"
                    {
                        r.skip_silently()?;
                    } else {
                        other.get_or_insert_with(|| quote(r.key_text()));
                        r.skip_unknown()?;
                    }
                    return Ok(None);
                }
            },
            Some(Level::Object {
                routes,
                depth,
                seen,
            }) => match r.next_key()? {
                None => None,
                Some(key) => {
                    let on: Routes = routes
                        .iter()
                        .copied()
                        .filter(|route| route.get(*depth).is_some_and(|k| k & !MANY == key))
                        .collect();
                    let Some(first) = on.first() else {
                        // Content of the publication that is not on the way to a record.
                        r.skip_silently()?;
                        return Ok(None);
                    };
                    let mut repeated = seen.contains(&key);
                    if !r.first(&mut repeated)? {
                        return Ok(None);
                    }
                    seen.push(key);
                    let list = if first[*depth] & MANY != 0 {
                        r.list()?
                    } else {
                        List::one()
                    };
                    Some(Level::Items {
                        list,
                        depth: *depth,
                        routes: on,
                    })
                }
            },
            Some(Level::Items {
                list,
                routes,
                depth,
            }) => {
                if !r.item(list)? {
                    None
                } else if routes.iter().any(|route| route.len() == *depth + 1) {
                    return T::read_json_record(r);
                } else if r.begin_object()? {
                    Some(Level::Object {
                        routes: routes.clone(),
                        depth: *depth + 1,
                        seen: Vec::new(),
                    })
                } else {
                    return Ok(None);
                }
            }
        };
        match next {
            Some(level) => self.stack.push(level),
            None => {
                self.stack.pop();
            }
        }
        Ok(None)
    }

    /// The next member of the root object, in whatever order they come.
    fn root_member(&mut self) -> Result<(), Error> {
        let r = &mut self.json;
        if r.next_key()?.is_none() {
            if !self.content && self.exchange_information.is_none() {
                return Err(r.error(
                    ErrorKind::NotDatex2,
                    "a member \"payload\" or \"messageContainer\"",
                    "none",
                ));
            }
            r.end()?;
            self.stack.pop();
            return Ok(());
        }
        match r.key_text() {
            "payload" if !self.content => {
                self.content = true;
                let list = r.list_quietly()?;
                let sole = !list.is_array();
                self.stack.push(Level::Payloads { list, sole });
            }
            "messageContainer" if !self.content => {
                self.content = true;
                self.envelope = Envelope::MessageContainer;
                if r.begin_object()? {
                    self.stack.push(Level::Container { exchange: false });
                }
            }
            // The profile allows exchange information beside the container, or on its own.
            "exchangeInformation" => {
                self.envelope = Envelope::MessageContainer;
                self.exchange()?;
            }
            _ if self.content || self.exchange_information.is_some() => r.skip_unknown()?,
            other => {
                let other = quote(other);
                return Err(r.error(
                    ErrorKind::NotDatex2,
                    "a DATEX II v3 JSON document: {\"payload\": …} or {\"messageContainer\": …}",
                    format!("member {other}"),
                ));
            }
        }
        Ok(())
    }

    /// Reads exchange information, which feeds send in the container, beside it, or both. A copy is
    /// not worth a warning; different content is.
    fn exchange(&mut self) -> Result<(), Error> {
        let info = ExchangeInformation::read_json(&mut self.json)?.map(Box::new);
        match &self.exchange_information {
            None => self.exchange_information = info,
            Some(kept) if info.is_none() || info.as_ref() == Some(kept) => {}
            Some(_) => self.json.warn(
                WarningKind::Repeated,
                "\"exchangeInformation\" again, with other content; the first is kept".to_owned(),
            ),
        }
        Ok(())
    }
}
