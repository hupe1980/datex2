//! DATEX II v3 in JSON.
//!
//! The same typed model as XML, in the JSON encoding DATEX II 3.7 defines. **Reading** needs nothing
//! from this module: [`v3::read`](super::read) and [`v3::stream`](super::stream()) take JSON as they
//! take XML, in either spelling in use, the official 3.7 mapping and the German AFIR Recharging
//! profile that the Mobilithek requires. **Writing** produces one of them: [`write()`] the official
//! mapping, [`mobilithek::write`] the profile.
//!
//! ```
//! use datex2::v3::{self, json};
//!
//! let xml = include_str!("../../tests/fixtures/situation.xml");
//! let doc = v3::read(xml.as_bytes())?;
//! let text = json::to_string(&doc.publications[0])?;
//! assert!(text.starts_with(r#"{"payload":{"modelBaseVersionG":"3","sitSituationPublication":"#));
//!
//! let again = v3::read(text.as_bytes())?;
//! assert_eq!(again.publications, doc.publications);
//! # Ok::<(), datex2::Error>(())
//! ```
//!
//! Numbers keep their value exactly: a [`Decimal`](crate::Decimal) is written with its own
//! digits, an `f64` as the shortest text that reads back to the same value. No global JSON setting
//! is involved, and the crate does not depend on a JSON library.

use std::io::Write;

use super::Root;
use super::generated::{JSON, JSON_DEFS};
use super::message_container::MessageContainer;
use crate::error::Error;
use crate::json::{JsonWriter, Profile};

fn write_root(
    sink: &mut dyn Write,
    root: Root<'_>,
    profile: Option<&'static Profile>,
) -> Result<(), Error> {
    let mut w = JsonWriter::new(sink, &JSON, JSON_DEFS, profile);
    w.document_start()?;
    match root {
        Root::Publication(publication) => {
            w.root_key("payload")?;
            publication.write_json(&mut w)?;
        }
        Root::Container(container) => {
            w.root_key("messageContainer")?;
            container.write_json(&mut w, None)?;
        }
    }
    w.document_end()?;
    w.finish()
}

fn root_to_string(root: Root<'_>, profile: Option<&'static Profile>) -> Result<String, Error> {
    let mut bytes = Vec::new();
    write_root(&mut bytes, root, profile)?;
    Ok(String::from_utf8(bytes).expect("the writer produces UTF-8"))
}

/// Writes a publication (`{"payload": …}`) or a message container (`{"messageContainer": …}`) in
/// the official DATEX II 3.7 JSON encoding.
///
/// When the write succeeds, the official 3.7 JSON schemas accept each publication. The rules are
/// those of the XML writer with three differences: a language code is two lowercase letters, a
/// date and time carries a time zone, and a price may have more than two decimals. For the exchange part of a container, which has no
/// JSON schema, the writer applies the XML schema's rules.
///
/// # Errors
///
/// When the publication or container breaks a rule of the schema, holds extension content read
/// from XML, or the sink fails. The error names the member and the rule.
pub fn write<'a>(mut sink: impl Write, root: impl Into<Root<'a>>) -> Result<(), Error> {
    write_root(&mut sink, root.into(), None)
}

/// Writes a publication or a message container as official DATEX II 3.7 JSON in memory. See
/// [`write()`].
///
/// # Errors
///
/// As for [`write()`].
pub fn to_string<'a>(root: impl Into<Root<'a>>) -> Result<String, Error> {
    root_to_string(root.into(), None)
}

/// The German AFIR Recharging profile, as the Mobilithek requires it.
///
/// DATEX II profile "AFIR Energy Infrastructure" 01-00-00, revision 2 of 10 April 2026, published
/// by the Mobilithek. It has two deliveries:
///
/// - **Static data** (sites, stations, charging points, prices): a table publication, written
///   with [`write()`](mobilithek::write) or [`to_string()`](mobilithek::to_string).
/// - **Dynamic data** (status, current prices): a status publication in a message container.
///   [`snapshot()`](mobilithek::snapshot) and [`delta()`](mobilithek::delta) build the container,
///   the same functions write it.
///
/// ```
/// use datex2::v3::{Publication, json::mobilithek};
///
/// fn deliver(table: &Publication, status: Publication) -> Result<(String, String), datex2::Error> {
///     let generated = "2026-04-14T14:00:00+02:00".parse().expect("a date and time");
///     let static_data = mobilithek::to_string(table)?;
///     let dynamic_data = mobilithek::to_string(&mobilithek::snapshot(status, generated))?;
///     Ok((static_data, dynamic_data))
/// }
/// ```
///
/// The profile is DATEX II 3.7 cut down to the AFIR content, but taken from an earlier stage of
/// the model, so a few things are spelled differently. The writer takes care of them:
///
/// | DATEX II 3.7 (the model) | The profile writes |
/// |---|---|
/// | `energyProduct: [{"aegiElectricEnergy": {…}}]` | `electricEnergy: [{…}]` |
/// | `AfirFacilityLocation` in the location extension | `FacilityLocation` |
/// | `fault: {"comFault": {…}}` | `fault: {…}` |
/// | `roamingPlatform` on a site | `roamingPlatfom` |
/// | `regulatedCharacteristics: [{"euVehicleCategory": […]}]` | `euVehicleCategory: […]` |
/// | connector type `domesticFType` | `domesticF` |
/// | a time of day `08:00:00` | `08:00:00Z` |
///
/// Vehicle categories that only the profile lists, such as `l` and `other`, are held as
/// extended values (`EuVehicleCategoryEnum::Extended("l")`) and written back as the profile's
/// literal.
///
/// The profile also allows less than 3.7: fewer members, fewer enumeration values, and some
/// members are required. A write that would produce something the profile's schemas reject fails
/// and names the place and the rule. When the publication does not set its profile name and
/// version, the profile's are written.
///
/// # Rules the profile's schemas do not show
///
/// - **Which delivery goes how**: a status publication needs its container, snapshots included, and
///   a table goes without one. The writer refuses anything else before it writes a byte.
/// - **Time zones**: an offset such as `+01:00`, not `Europe/Berlin`.
///
/// Prices are written with exactly the digits they hold, never rounded. The limit of two decimals
/// in the XML schema's `AmountOfMoney` is not part of the JSON schemas, so it does not apply here.
///
/// One member exists only in the profile and cannot be held by the 3.7 model:
/// `refillPointByReference` on a station. It is read as an unknown member, with a warning.
pub mod mobilithek {
    use std::io::Write;

    use super::super::Publication;
    use super::super::exchange_information::{
        Agent, DynamicInformation, ExchangeContext, ExchangeInformation, ExchangeStatusEnum,
        ProtocolTypeEnum,
    };
    use super::super::generated::MOBILITHEK;
    use super::{MessageContainer, Root};
    use crate::{DateTime, Error, ErrorKind};

    /// The profile name the writer puts on a publication that sets none.
    pub const PROFILE_NAME: &str = "AFIR Energy Infrastructure";
    /// The profile version the writer puts on a publication that sets none.
    pub const PROFILE_VERSION: &str = "01-00-00";

    /// Writes a table publication or a status container for the Mobilithek.
    ///
    /// When the write succeeds, the profile's JSON schemas accept the output: the table schema for
    /// a publication, the container schema for a message container.
    ///
    /// # Errors
    ///
    /// When the publication or container holds something the profile does not allow (including a
    /// publication type outside the profile), breaks a rule of the schema, or the sink fails. The
    /// error names the member and the rule.
    pub fn write<'a>(mut sink: impl Write, root: impl Into<Root<'a>>) -> Result<(), Error> {
        let root = root.into();
        check_delivery(root)?;
        super::write_root(&mut sink, root, Some(&MOBILITHEK))
    }

    /// Writes a table publication or a status container for the Mobilithek in memory. See
    /// [`write()`].
    ///
    /// # Errors
    ///
    /// As for [`write()`].
    pub fn to_string<'a>(root: impl Into<Root<'a>>) -> Result<String, Error> {
        let root = root.into();
        check_delivery(root)?;
        super::root_to_string(root, Some(&MOBILITHEK))
    }

    /// Static data goes as a bare table, dynamic data in a container, snapshots included. The
    /// profile's schemas do not say so; its maintainers do.
    fn check_delivery(root: Root<'_>) -> Result<(), Error> {
        let is_status =
            |p: &Publication| matches!(p, Publication::AfirEnergyInfrastructureStatus(_));
        let (path, expected, publication) = match root {
            Root::Publication(p) if is_status(p) => (
                "payload",
                "a status publication in a message container (see mobilithek::snapshot and \
                 mobilithek::delta)",
                p,
            ),
            Root::Container(c) => match c.payload.iter().find(|p| !is_status(p)) {
                Some(p) => (
                    "messageContainer/payload",
                    "a status publication; a table is delivered without a container",
                    p,
                ),
                None => return Ok(()),
            },
            Root::Publication(_) => return Ok(()),
        };
        Err(Error {
            kind: ErrorKind::UnexpectedPublication,
            path: path.to_owned(),
            offset: 0,
            expected: expected.to_owned(),
            found: publication.type_name().to_owned(),
        })
    }

    /// Wraps a status publication as a **complete snapshot** (`snapshotPush`) generated at
    /// `generated`.
    ///
    /// A snapshot must hold every charging point of the table; consumers take missing ones as gone.
    /// For only the points that changed, use [`delta()`].
    ///
    /// The exchange information is the profile sample's: specification version `3.0`, an empty
    /// supplier, status `online`. No clock is read. The supplier is the one thing you may add.
    pub fn snapshot(publication: Publication, generated: DateTime) -> MessageContainer {
        container(ProtocolTypeEnum::SnapshotPush, publication, generated)
    }

    /// Wraps a status publication as a **delta** (`deltaPush`): only the points that changed since
    /// the last delivery. Otherwise as [`snapshot()`].
    pub fn delta(publication: Publication, generated: DateTime) -> MessageContainer {
        container(ProtocolTypeEnum::DeltaPush, publication, generated)
    }

    fn container(
        protocol: ProtocolTypeEnum,
        publication: Publication,
        generated: DateTime,
    ) -> MessageContainer {
        MessageContainer {
            payload: vec![publication],
            exchange_information: Some(Box::new(ExchangeInformation {
                exchange_context: Some(Box::new(ExchangeContext {
                    coded_exchange_protocol: Some(protocol),
                    exchange_specification_version: Some("3.0".to_owned()),
                    supplier_or_cis_requester: Some(Box::new(Agent::default())),
                    ..ExchangeContext::default()
                })),
                dynamic_information: Some(Box::new(DynamicInformation {
                    exchange_status: Some(ExchangeStatusEnum::Online),
                    message_generation_timestamp: Some(generated),
                    ..DynamicInformation::default()
                })),
                ..ExchangeInformation::default()
            })),
            ..MessageContainer::default()
        }
    }
}
