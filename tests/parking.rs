//! The parking example: valid against the official schemas, and built from the same parts as an
//! operator's published table.

mod common;

#[path = "../examples/parking.rs"]
#[allow(dead_code)]
mod example;

use common::{JsonSchema, assert_json_valid, assert_valid};
use datex2::v3::{self, Publication, facilities as fac, json, parking};

fn places(publication: &Publication) -> Vec<&parking::Place> {
    let Publication::ParkingTable(p) = publication else {
        panic!("a parking table: {}", publication.type_name())
    };
    p.parking_table
        .iter()
        .flat_map(|t| &t.hierarchy_element_general)
        .filter_map(|e| match e {
            parking::HierarchyElementGeneral::Place(p) => Some(&**p),
            _ => None,
        })
        .collect()
}

fn spaces(place: &parking::Place) -> Option<u64> {
    let components = place.common_components.as_deref()?;
    components.characteristics.first()?.spaces_total
}

#[test]
fn car_park_tariff_and_free_spaces_are_valid_in_both_encodings() {
    let now = "2026-12-29T08:00:00+01:00".parse().unwrap();
    let table = example::car_park(now).unwrap();
    let status = example::free_spaces(now, 57);
    for publication in [&table, &status] {
        let xml = v3::to_string(publication).unwrap();
        assert_valid(&xml);
        let text = json::to_string(publication).unwrap();
        assert_json_valid(&text, JsonSchema::Official);
        for document in [xml, text] {
            let doc = v3::read(document.as_bytes()).unwrap();
            assert_eq!(doc.warnings, []);
            assert_eq!(doc.publications, std::slice::from_ref(publication));
        }
    }

    // The status names the car park of the table.
    let place = places(&table)[0];
    assert_eq!(spaces(place), Some(320));
    let Publication::ParkingStatus(s) = &status else {
        unreachable!()
    };
    let parking::AnyParkingStatusInformation::PlaceStatus(s) = &s.parking_status_information[0]
    else {
        unreachable!()
    };
    let reference = s.reference.as_ref().unwrap();
    assert_eq!(
        (&reference.id, &reference.version),
        (&place.id, &place.version)
    );
}

/// Slovenia's access point shows a table of several hundred car parks, some with a tariff. The
/// example says the same things in the same places.
#[test]
fn published_table_uses_the_same_parts() {
    let Some(corpus) = common::corpus_dir() else {
        common::notice("corpus tests skipped: DATEX2_CORPUS_DIR is not set");
        return;
    };
    let path = corpus.join("si-nap-portal-samples/v3-ParkingTablePublication-b76b374b.xml.gz");
    let output = std::process::Command::new("gzip")
        .arg("-dc")
        .arg(&path)
        .output()
        .expect("gzip is available");
    assert!(output.status.success(), "{}", path.display());
    let doc = v3::read(&output.stdout[..]).unwrap();
    let places = places(&doc.publications[0]);
    let with_spaces = places.iter().filter(|p| spaces(p).is_some()).count();
    let mut tariffs = 0;
    for place in &places {
        assert!(place.id.is_some() && place.version.is_some() && place.name.is_some());
        assert!(place.location_reference.is_some());
        if let Some(fac::Rates::RateTable(rates)) = &place.rates {
            tariffs += 1;
            for collection in &rates.rate_line_collection {
                let fac::AnyRateLineCollection::RateLineCollection(c) = collection else {
                    panic!("{collection:?}")
                };
                assert!(c.rate_line.iter().all(|l| l.rate_line_type.is_some()
                    && l.value.is_some()
                    && l.increment_period.is_some()));
            }
        }
    }
    eprintln!(
        "{} car parks, {with_spaces} with their number of spaces, {tariffs} with a tariff",
        places.len()
    );
    assert!(with_spaces > 300 && tariffs > 0);
}
