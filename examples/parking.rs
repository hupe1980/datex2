//! Publishes a car park: where it is, how many spaces it has and what it costs as `parking.xml`, and
//! how many spaces are free as `free-spaces.xml`.
//!
//! The first changes rarely, the second every few minutes. The status refers to the car park by its
//! id and version. Run it with `cargo run --example parking`.

use datex2::v3::{
    self, Publication, common as com, facilities as fac, location_referencing as loc, parking,
};
use datex2::{DateTime, MultilingualString, Time};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn main() -> Result<()> {
    let now: DateTime = "2026-12-29T08:00:00+01:00".parse()?;
    v3::write(std::fs::File::create("parking.xml")?, &car_park(now)?)?;
    v3::write(
        std::fs::File::create("free-spaces.xml")?,
        &free_spaces(now, 57),
    )?;
    println!("wrote parking.xml and free-spaces.xml");
    Ok(())
}

/// The static data: a multi-storey car park with 320 spaces that is always open.
pub fn car_park(now: DateTime) -> Result<Publication> {
    let place = parking::Place {
        id: Some("P-STATION".into()),
        version: Some("1".into()),
        name: Some(MultilingualString::new("en", "Station car park")),
        last_updated: Some(now),
        operating_hours: Some(fac::OpenAllHours::default().into()),
        location_reference: Some(
            loc::PointLocation {
                point_by_coordinates: Some(Box::new(loc::PointByCoordinates {
                    point_coordinates: Some(Box::new(loc::PointCoordinates::new(
                        52.520008, 13.404954,
                    ))),
                    ..Default::default()
                })),
                ..Default::default()
            }
            .into(),
        ),
        rates: Some(tariff(now)?.into()),
        layer: Some(1),
        r#type: Some(parking::HierarchyElementTypeEnum::Place),
        common_components: Some(Box::new(parking::CommonComponents {
            characteristics: vec![parking::Characteristics {
                structure_type: Some(parking::StructureTypeEnum::OffStreetStructure),
                open_to_public: Some(true),
                spaces_total: Some(320),
                access_for_persons_with_disabilities: vec![true],
                ..Default::default()
            }],
            ..Default::default()
        })),
        ..Default::default()
    };
    Ok(parking::ParkingTablePublication {
        lang: Some("en".into()),
        publication_time: Some(now),
        publication_creator: Some(creator()),
        header_information: Some(header()),
        parking_table: vec![parking::ParkingTable {
            id: Some("TABLE-1".into()),
            version: Some("1".into()),
            version_time: Some(now),
            hierarchy_element_general: vec![place.into()],
            ..Default::default()
        }],
        ..Default::default()
    }
    .into())
}

/// The tariff: 2.50 EUR for each hour begun, at most 18 EUR a day.
fn tariff(now: DateTime) -> Result<fac::RateTable> {
    Ok(fac::RateTable {
        id: Some("RATE-1".into()),
        version: Some("1".into()),
        applicable_currency: vec!["EUR".into()],
        last_updated: Some(now),
        rate_table_name: Some(MultilingualString::new("en", "Day tariff")),
        rate_type: Some(fac::RateTypeEnum::Hourly),
        rate_line_collection: vec![
            fac::RateLineCollection {
                collection_sequence: Some(1),
                max_value_collection: Some("18.00".parse()?),
                tax_included: Some(true),
                rate_line: vec![fac::RateLine {
                    sequence: Some(1),
                    rate_line_type: Some(fac::RateLineTypeEnum::IncrementingRate),
                    duration_start: Time::new(0, 0, 0),
                    duration_end: Time::new(24, 0, 0),
                    increment_period: Some("PT1H".into()),
                    value: Some("2.50".parse()?),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .into(),
        ],
        ..Default::default()
    })
}

/// The dynamic data: how many of the spaces are free now.
pub fn free_spaces(now: DateTime, vacant: u64) -> Publication {
    parking::ParkingStatusPublication {
        lang: Some("en".into()),
        publication_time: Some(now),
        publication_creator: Some(creator()),
        header_information: Some(header()),
        parking_table_reference: vec![com::VersionedReference::new("TABLE-1", "1")],
        parking_status_information: vec![
            parking::PlaceStatus {
                reference: Some(Box::new(com::VersionedReference::new("P-STATION", "1"))),
                last_updated: Some(now),
                opening_status: Some(fac::OpeningStatusEnum::Open),
                occupancy: Some(Box::new(parking::Occupancy {
                    number_of_vacant_spaces: Some(vacant),
                    ..Default::default()
                })),
                ..Default::default()
            }
            .into(),
        ],
        ..Default::default()
    }
    .into()
}

fn creator() -> Box<com::InternationalIdentifier> {
    Box::new(com::InternationalIdentifier {
        country: Some("DE".into()),
        national_identifier: Some("EXAMPLE".into()),
        ..Default::default()
    })
}

fn header() -> Box<com::HeaderInformation> {
    Box::new(com::HeaderInformation {
        information_status: Some(com::InformationStatusEnum::Real),
        ..Default::default()
    })
}
