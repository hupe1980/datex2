//! The comparison of a status publication with the table it refers to.

use std::collections::{HashMap, HashSet};
use std::fmt;

use super::common::VersionedReference;
use super::{Publication, afir_energy_infrastructure as aegi, energy_infrastructure as egi};
use crate::error::{Error, ErrorKind, quote};

/// The kind of object a [`Mismatch`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum ObjectKind {
    /// An energy infrastructure table.
    Table,
    /// A site.
    Site,
    /// A station.
    Station,
    /// A refill point, which includes charging points.
    RefillPoint,
}

/// What is wrong between a status and its table.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MismatchKind {
    /// The status refers to an object the table does not contain.
    Unknown,
    /// The status refers to a version of the object the table does not contain.
    OtherVersion {
        /// The version in the table.
        table: Option<String>,
    },
    /// The status has an entry whose reference has no id.
    NoId,
    /// The table contains a refill point the status does not mention. Expected in a delta; in a
    /// snapshot, consumers take the point as gone.
    WithoutStatus,
}

/// One finding of [`check_status`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Mismatch {
    /// What is wrong.
    pub kind: MismatchKind,
    /// The kind of object.
    pub object: ObjectKind,
    /// The object's id; empty when the reference has none.
    pub id: String,
    /// The version the status refers to; for a point without a status, the table's.
    pub version: Option<String>,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let object = match self.object {
            ObjectKind::Table => "table",
            ObjectKind::Site => "site",
            ObjectKind::Station => "station",
            ObjectKind::RefillPoint => "refill point",
        };
        write!(f, "{object} {}", quote(&self.id))?;
        if let Some(version) = &self.version {
            write!(f, " version {}", quote(version))?;
        }
        match &self.kind {
            MismatchKind::Unknown => f.write_str(" is not in the table"),
            MismatchKind::OtherVersion { table: Some(v) } => {
                write!(f, " is version {} in the table", quote(v))
            }
            MismatchKind::OtherVersion { table: None } => {
                f.write_str(" has no version in the table")
            }
            MismatchKind::NoId => f.write_str(": the reference has no id"),
            MismatchKind::WithoutStatus => f.write_str(" has no status"),
        }
    }
}

/// The objects of a table, and the findings so far.
#[derive(Default)]
struct Comparison<'a> {
    objects: HashMap<(ObjectKind, &'a str), Vec<Option<&'a str>>>,
    /// Refill points in table order.
    points: Vec<(&'a str, Option<&'a str>)>,
    mentioned: HashSet<&'a str>,
    found: Vec<Mismatch>,
}

impl<'a> Comparison<'a> {
    fn table(&mut self, object: ObjectKind, id: &'a Option<String>, version: &'a Option<String>) {
        // An object without an id cannot be referred to; the reader reported it.
        let Some(id) = id.as_deref() else { return };
        let version = version.as_deref();
        self.objects.entry((object, id)).or_default().push(version);
        if object == ObjectKind::RefillPoint {
            self.points.push((id, version));
        }
    }

    fn status(&mut self, object: ObjectKind, reference: Option<&'a VersionedReference>) {
        let version = reference.and_then(|r| r.version.as_deref());
        let id = reference.and_then(|r| r.id.as_deref());
        let kind = match id {
            None => MismatchKind::NoId,
            Some(id) => {
                if object == ObjectKind::RefillPoint {
                    self.mentioned.insert(id);
                }
                match self.objects.get(&(object, id)) {
                    None => MismatchKind::Unknown,
                    // A reference without a version, which some feeds send, names the object only.
                    Some(versions) if version.is_none() || versions.contains(&version) => return,
                    Some(versions) => MismatchKind::OtherVersion {
                        table: versions.last().copied().flatten().map(str::to_owned),
                    },
                }
            }
        };
        self.found.push(Mismatch {
            kind,
            object,
            id: id.unwrap_or_default().to_owned(),
            version: version.map(str::to_owned),
        });
    }

    fn finish(mut self) -> Vec<Mismatch> {
        for (id, version) in self.points {
            // `insert`: a point listed twice is reported once.
            if self.mentioned.insert(id) {
                self.found.push(Mismatch {
                    kind: MismatchKind::WithoutStatus,
                    object: ObjectKind::RefillPoint,
                    id: id.to_owned(),
                    version: version.map(str::to_owned),
                });
            }
        }
        self.found
    }
}

/// The two models have the same shape in different types.
macro_rules! compare {
    ($table:expr, $status:expr, $model:ident, $($point:ident),*) => {{
        let mut c = Comparison::default();
        for table in &$table.energy_infrastructure_table {
            c.table(ObjectKind::Table, &table.id, &table.version);
            for site in &table.energy_infrastructure_site {
                c.table(ObjectKind::Site, &site.id, &site.version);
                for station in &site.energy_infrastructure_station {
                    c.table(ObjectKind::Station, &station.id, &station.version);
                    for point in &station.refill_point {
                        match point {
                            $($model::RefillPoint::$point(p) => c.table(ObjectKind::RefillPoint, &p.id, &p.version),)*
                        }
                    }
                }
            }
        }
        for reference in &$status.table_reference {
            c.status(ObjectKind::Table, Some(reference));
        }
        for site in &$status.energy_infrastructure_site_status {
            c.status(ObjectKind::Site, site.reference.as_deref());
            for station in &site.energy_infrastructure_station_status {
                c.status(ObjectKind::Station, station.reference.as_deref());
                for point in &station.refill_point_status {
                    let reference = match point {
                        $model::AnyRefillPointStatus::RefillPointStatus(p) => &p.reference,
                        $model::AnyRefillPointStatus::ElectricChargingPointStatus(p) => &p.reference,
                    };
                    c.status(ObjectKind::RefillPoint, reference.as_deref());
                }
            }
        }
        c.finish()
    }};
}

/// Compares the references of a charging status publication with the table publication they refer to.
///
/// No schema notices a status that names a charging point, or a version of one, that the table does
/// not contain, and consumers drop such data without telling. This finds every such reference, and
/// the refill points of the table that have no status. An empty list means that everything matches.
///
/// ```
/// use datex2::v3::{self, Publication};
///
/// fn before_sending(table: &Publication, status: &Publication) -> Result<(), datex2::Error> {
///     for mismatch in v3::check_status(table, status)? {
///         eprintln!("{mismatch}"); // refill point "DE*ABC*E1" version "2" is not in the table
///     }
///     Ok(())
/// }
/// ```
///
/// # Errors
///
/// When the two are not an energy infrastructure table and an energy infrastructure status of the
/// same model (both AFIR, or both not), in this order.
pub fn check_status(table: &Publication, status: &Publication) -> Result<Vec<Mismatch>, Error> {
    match (table, status) {
        (
            Publication::AfirEnergyInfrastructureTable(t),
            Publication::AfirEnergyInfrastructureStatus(s),
        ) => Ok(compare!(
            t,
            s,
            aegi,
            AlternativeFuelsRefillPoint,
            DieselRefillPoint,
            ElectricChargingPoint,
            PetrolRefillPoint
        )),
        (Publication::EnergyInfrastructureTable(t), Publication::EnergyInfrastructureStatus(s)) => {
            Ok(compare!(
                t,
                s,
                egi,
                DieselRefillPoint,
                ElectricChargingPoint,
                HydrogenRefillPoint,
                OrganicGasRefillPoint,
                PetrolRefillPoint
            ))
        }
        _ => Err(Error {
            kind: ErrorKind::UnexpectedPublication,
            path: String::new(),
            offset: 0,
            expected: "an energy infrastructure table and a status publication of the same model"
                .to_owned(),
            found: format!("{} and {}", table.type_name(), status.type_name()),
        }),
    }
}
