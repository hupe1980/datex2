//! Deviations of feeds published in December 2026, and values that must survive a read and a write.

mod common;

use common::afir::{point, table, table_for_3_7, time};
use common::*;
use datex2::v3::afir_energy_infrastructure as aegi;
use datex2::v3::common as com;
use datex2::v3::location_referencing::{LocationReference, PointCoordinates};
use datex2::v3::{self, Publication, json};
use datex2::{Date, DateTime, ErrorKind, Time, WarningKind};

fn site(doc: &v3::Document) -> &aegi::EnergyInfrastructureSite {
    let Some(Publication::AfirEnergyInfrastructureTable(p)) = doc.publications.first() else {
        panic!("a table: {:?}", doc.publications)
    };
    &p.energy_infrastructure_table[0].energy_infrastructure_site[0]
}

/// A table whose site has this location reference.
fn located(location: &str) -> v3::Document {
    let json = format!(
        r#"{{"payload":{{"aegiEnergyInfrastructureTablePublication":{{"lang":"fi","publicationTime":"2026-12-29T07:46:00Z",
        "publicationCreator":{{"country":"FI","nationalIdentifier":"X"}},"headerInformation":{{"confidentiality":{{"value":"noRestriction"}},"informationStatus":{{"value":"real"}}}},
        "energyInfrastructureTable":[{{"idG":"T","versionG":"1","energyInfrastructureSite":[{{"idG":"S","versionG":"1","locationReference":{location}}}]}}]}}}}}}"#
    );
    v3::read(json.as_bytes()).unwrap_or_else(|e| panic!("{e}\n{json}"))
}

fn postcode(location: &LocationReference) -> Option<&str> {
    let LocationReference::PointLocation(p) = location else {
        panic!("a point: {location:?}")
    };
    let extension = p.location_extension.as_deref()?;
    let facility = extension.afir_facility_location.as_deref()?;
    facility.address.as_deref()?.postcode.as_deref()
}

const POINT: &str = r#""locPointLocation":{"pointByCoordinates":{"pointCoordinates":{"latitude":60.1911,"longitude":24.875}}}"#;

fn address(code: &str) -> String {
    format!(
        r#""locLocationExtensionG":{{"AfirFacilityLocation":{{"address":{{"postcode":"{code}","countryCode":"FI"}}}}}}"#
    )
}

/// one-reader/SR-004: Finland's charging feed puts the coordinates in a point and the address in an
/// area beside it, where one location is allowed.
#[test]
fn sr004_address_beside_the_point_is_joined_into_it() {
    let area = format!(r#""locAreaLocation":{{{}}}"#, address("00330"));
    let doc = located(&format!("{{{POINT},{area}}}"));
    let location = site(&doc).location_reference.as_ref().unwrap();
    assert_eq!(postcode(location), Some("00330"));
    let LocationReference::PointLocation(p) = location else {
        unreachable!()
    };
    let coordinates = p.point_by_coordinates.as_ref().unwrap();
    let coordinates = coordinates.point_coordinates.as_ref().unwrap();
    assert_eq!(**coordinates, PointCoordinates::new(60.1911, 24.875));
    let warning = only_warning(&doc);
    assert_eq!(warning.kind, WarningKind::Joined);
    assert!(
        warning.path.ends_with("locationReference/locAreaLocation"),
        "{warning}"
    );
}

/// one-reader/SR-004: an address that is there is not replaced.
#[test]
fn sr004_joining_never_replaces_an_address() {
    let own = POINT.replacen('{', &format!("{{{},", address("11111")), 1);
    let area = format!(r#""locAreaLocation":{{{}}}"#, address("22222"));
    let doc = located(&format!("{{{own},{area}}}"));
    let location = site(&doc).location_reference.as_ref().unwrap();
    assert_eq!(postcode(location), Some("11111"));
    assert_eq!(only_warning(&doc).kind, WarningKind::Joined);
    assert!(
        only_warning(&doc)
            .detail
            .contains("the later one was dropped")
    );
}

/// one-reader/SR-004: a member without its prefix is read when only one can be meant.
#[test]
fn sr004_member_without_prefix_is_read_and_reported() {
    let doc = located(&format!("{{{}}}", POINT.replace("locPoint", "point")));
    let location = site(&doc).location_reference.as_ref().unwrap();
    assert!(matches!(location, LocationReference::PointLocation(_)));
    let warning = only_warning(&doc);
    assert_eq!(warning.kind, WarningKind::Repaired);
    assert_eq!(warning.detail, "\"pointLocation\" read as locPointLocation");

    for unknown in ["ointLocation", "Location", "point", "é"] {
        let doc = located(&format!("{{\"{unknown}\":{{}}}}"));
        assert!(site(&doc).location_reference.is_none(), "{unknown}");
        assert!(
            kinds(&doc).contains(&WarningKind::UnknownElement),
            "{unknown}"
        );
    }
}

/// one-reader/SR-004: the member that names the publication may lack its prefix too, unless two
/// namespaces have a publication of that name.
#[test]
fn sr004_publication_without_prefix_is_read_only_when_one_can_be_meant() {
    let xml = read(&document(&accident(COLLISION)));
    let text = json::to_string(&xml.publications[0]).unwrap();
    let bare = text.replace("sitSituationPublication", "situationPublication");
    assert_ne!(text, bare);
    let doc = v3::read(bare.as_bytes()).unwrap();
    assert_eq!(doc.publications, xml.publications);
    assert_eq!(only_warning(&doc).kind, WarningKind::Repaired);
    let streamed = v3::stream::<v3::situation::Situation>(bare.as_bytes()).unwrap();
    assert_eq!(streamed.map(Result::unwrap).count(), 1);

    // `aegi` and `egi` both have this one: neither is chosen, and the error names the member.
    let text = json::to_string(&table_for_3_7()).unwrap();
    let bare = text.replace(
        "aegiEnergyInfrastructureTablePublication",
        "energyInfrastructureTablePublication",
    );
    assert_ne!(text, bare);
    let read = v3::read(bare.as_bytes()).unwrap_err();
    let streamed = v3::stream::<aegi::EnergyInfrastructureSite>(bare.as_bytes())
        .err()
        .unwrap();
    for e in [read, streamed] {
        assert_eq!(e.kind, ErrorKind::UnknownPublication, "{e}");
        assert_eq!(e.found, "\"energyInfrastructureTablePublication\"");
    }
}

/// An exporter names the root after its abstract type.
#[test]
fn root_named_payload_publication_is_read_as_payload() {
    let xml = FIXTURE.replace("d2:payload", "d2:PayloadPublication");
    assert_ne!(xml, FIXTURE);
    let doc = read(&xml);
    assert_eq!(doc.publications, read(FIXTURE).publications);
    assert_eq!(only_warning(&doc).kind, WarningKind::Repaired);
    // The same name in another namespace is not DATEX II.
    let foreign = xml.replace(
        "http://datex2.eu/schema/3/d2Payload",
        "http://example.com/x",
    );
    assert_eq!(
        v3::read(foreign.as_bytes()).unwrap_err().kind,
        ErrorKind::NotDatex2
    );
}

const COLLISION: &str = "<sit:accidentType>collision</sit:accidentType>";

// ---- values -----------------------------------------------------------------------

fn period(times: &str) -> v3::Document {
    read(&document(&accident(COLLISION).replace(
        "</com:validityTimeSpecification>",
        &format!("<com:validPeriod>{times}</com:validPeriod></com:validityTimeSpecification>"),
    )))
}

fn first_period(doc: &v3::Document) -> &com::Period {
    let validity = first_accident(doc).validity.as_deref().unwrap();
    &validity
        .validity_time_specification
        .as_deref()
        .unwrap()
        .valid_period[0]
}

fn day(start: &str, end: &str) -> String {
    format!(
        "<com:recurringTimePeriodOfDay><com:startTimeOfPeriod>{start}</com:startTimeOfPeriod>\
         <com:endTimeOfPeriod>{end}</com:endTimeOfPeriod></com:recurringTimePeriodOfDay>"
    )
}

fn start_time(doc: &v3::Document) -> Option<Time> {
    first_period(doc).recurring_time_period_of_day[0].start_time_of_period
}

/// one-reader/SR-003: a time of day without seconds means one thing; it is read and reported.
#[test]
fn sr003_time_of_day_without_seconds_is_read_and_reported() {
    let xml = period(&day("07:00", "18:30:00"));
    assert_eq!(start_time(&xml), Time::new(7, 0, 0));
    assert_eq!(only_warning(&xml).kind, WarningKind::Repaired);
    assert_eq!(only_warning(&xml).detail, "\"07:00\" read as 07:00:00");
    let written = v3::to_string(&xml.publications[0]).unwrap();
    assert!(written.contains(">07:00:00<"), "{written}");
    assert_valid(&written);

    let text = json::to_string(&xml.publications[0]).unwrap();
    let short = text.replace("\"07:00:00\"", "\"07:00\"");
    assert_ne!(text, short);
    let doc = v3::read(short.as_bytes()).unwrap();
    assert_eq!(doc.publications, xml.publications);
    assert_eq!(only_warning(&doc).kind, WarningKind::Repaired);

    for wrong in ["7:00", "07:60", "25:00", "0700", "07", "07:0", "07:00:"] {
        let doc = period(&day(wrong, "18:30:00"));
        assert_eq!(start_time(&doc), None, "{wrong}");
        assert!(
            kinds(&doc).contains(&WarningKind::InvalidValue),
            "{wrong}: {:?}",
            doc.warnings
        );
    }
}

/// one-reader/SR-003: the model has no place for a zone on a time of day; dropping it is reported.
#[test]
fn sr003_dropped_time_zone_is_reported() {
    let doc = period(&day("07:00:00+01:00", "18:30:00"));
    assert_eq!(start_time(&doc), Time::new(7, 0, 0));
    assert_eq!(only_warning(&doc).kind, WarningKind::TimeZoneDropped);
    assert_eq!(
        only_warning(&doc).detail,
        "\"+01:00\" of \"07:00:00+01:00\""
    );

    // A bare date, in both encodings.
    let order = |date: &str| {
        format!(
            r#"<d2:payload xmlns:d2="http://datex2.eu/schema/3/d2Payload" xmlns:com="http://datex2.eu/schema/3/common" xmlns:tro="http://datex2.eu/schema/3/trafficRegulation" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="tro:TrafficRegulationPublication" lang="de"><com:publicationTime>2026-12-29T08:00:00Z</com:publicationTime><com:publicationCreator><com:country>DE</com:country><com:nationalIdentifier>X</com:nationalIdentifier></com:publicationCreator><tro:trafficRegulationsFromCompetentAuthorities><tro:trafficRegulationOrder id="O" version="1"><tro:legalBasis><tro:date>{date}</tro:date></tro:legalBasis></tro:trafficRegulationOrder></tro:trafficRegulationsFromCompetentAuthorities></d2:payload>"#
        )
    };
    let warnings = |doc: &v3::Document| -> Vec<String> {
        doc.warnings
            .iter()
            .filter(|w| w.kind == WarningKind::TimeZoneDropped)
            .map(|w| w.detail.clone())
            .collect()
    };
    let plain = read(&order("2026-11-19"));
    let zoned = read(&order("2026-11-19+01:00"));
    assert!(format!("{zoned:?}").contains("day: 19"), "{zoned:?}");
    assert_eq!(zoned.publications, plain.publications);
    assert_eq!(warnings(&plain), [""; 0]);
    assert_eq!(warnings(&zoned), ["\"+01:00\" of \"2026-11-19+01:00\""]);
    let publication = r#"{"payload":{"troTrafficRegulationPublication":{"trafficRegulationsFromCompetentAuthorities":{"trafficRegulationOrder":[{"troTrafficRegulationOrder":{"legalBasis":{"date":"2026-11-19+01:00"}}}]}}}}"#;
    let doc = v3::read(publication.as_bytes()).unwrap();
    assert!(format!("{doc:?}").contains("day: 19"), "{doc:?}");
    assert_eq!(warnings(&doc), ["\"+01:00\" of \"2026-11-19+01:00\""]);
}

/// one-reader/SR-003: dates and times that do not exist are neither read nor written.
#[test]
fn sr003_values_that_do_not_exist_are_refused_in_both_directions() {
    let at = |text: &str| {
        document(&accident(COLLISION)).replace(
            "<sit:situationRecordCreationTime>2026-11-19T11:40:00Z<",
            &format!("<sit:situationRecordCreationTime>{text}<"),
        )
    };
    let text = json::to_string(&read(&at("2026-11-19T11:40:00Z")).publications[0]).unwrap();
    assert!(text.contains("2026-11-19T11:40:00Z"));
    for bad in [
        "2026-02-31T10:00:00Z",
        "2026-13-01T10:00:00Z",
        "2026-02-29T10:00:00Z",
        "2026-11-19T24:30:00Z",
        "2026-11-19T10:60:00Z",
        "2026-11-19T10:00:00+15:00",
        "0000-01-01T00:00:00Z",
    ] {
        let doc = read(&at(bad));
        assert_eq!(
            first_accident(&doc).situation_record_creation_time,
            None,
            "{bad}"
        );
        assert!(kinds(&doc).contains(&WarningKind::InvalidValue), "{bad}");
        assert!(bad.parse::<DateTime>().is_err(), "{bad}");
        let text = text.replace("2026-11-19T11:40:00Z", bad);
        let doc = v3::read(text.as_bytes()).unwrap();
        assert_eq!(
            first_accident(&doc).situation_record_creation_time,
            None,
            "{bad}"
        );
        assert!(kinds(&doc).contains(&WarningKind::InvalidValue), "{bad}");
    }
    for good in [
        "2024-02-29T00:00:00Z",
        "2026-11-19T24:00:00Z",
        "2026-11-19T10:00:00-14:00",
    ] {
        let doc = read(&at(good));
        assert_eq!(
            first_accident(&doc)
                .situation_record_creation_time
                .unwrap()
                .to_string(),
            good
        );
        assert_valid(&v3::to_string(&doc.publications[0]).unwrap());
    }

    // Built in code, where the fields are public.
    let valid = time("2026-11-19T11:40:00Z").unwrap();
    let day = |year, month, day| DateTime {
        date: Date { year, month, day },
        ..valid
    };
    let mut late = valid;
    late.time.hour = 24;
    let mut leap = valid;
    leap.time.second = 60;
    let mut far = valid;
    far.offset_minutes = Some(15 * 60);
    for bad in [
        day(2026, 2, 31),
        day(2026, 99, 1),
        day(0, 1, 1),
        late,
        leap,
        far,
    ] {
        let mut table = table_for_3_7();
        let Publication::AfirEnergyInfrastructureTable(p) = &mut table else {
            unreachable!()
        };
        p.publication_time = Some(bad);
        for e in [
            v3::to_string(&table).unwrap_err(),
            json::to_string(&table).unwrap_err(),
            json::mobilithek::to_string(&table).unwrap_err(),
        ] {
            assert_eq!(e.kind, ErrorKind::InvalidValue, "{bad:?}: {e}");
            assert!(e.to_string().contains("publicationTime"), "{e}");
        }
    }
    assert_eq!(Date::new(2026, 2, 31), None);
    assert_eq!(Time::new(24, 0, 1), None);
}

/// one-reader/SR-003: single precision would move these points by up to 20 centimetres.
#[test]
fn sr003_coordinates_keep_their_value_in_both_encodings() {
    for (latitude, longitude) in [("50.779599", "6.103244"), ("52.52000812", "13.40495391")] {
        let mut publication = table_for_3_7();
        let Publication::AfirEnergyInfrastructureTable(p) = &mut publication else {
            unreachable!()
        };
        p.energy_infrastructure_table[0].energy_infrastructure_site[0].location_reference =
            Some(point(latitude.parse().unwrap(), longitude.parse().unwrap()));
        let xml = v3::to_string(&publication).unwrap();
        let text = json::to_string(&publication).unwrap();
        for document in [&xml, &text] {
            assert!(
                document.contains(latitude) && document.contains(longitude),
                "{document}"
            );
            assert_eq!(
                v3::read(document.as_bytes()).unwrap().publications,
                [publication.clone()]
            );
        }
    }
}

#[test]
fn values_convert_into_the_enums_that_hold_them() {
    let point = aegi::ElectricChargingPoint {
        id: Some("P".into()),
        ..Default::default()
    };
    let boxed: aegi::RefillPoint = point.into();
    assert_eq!(boxed.type_name(), "aegi:ElectricChargingPoint");
    assert_eq!(
        table().type_name(),
        "aegi:EnergyInfrastructureTablePublication"
    );
    let r = com::VersionedReference::new("SITE-1", "3");
    assert_eq!(
        (r.id.as_deref(), r.version.as_deref()),
        (Some("SITE-1"), Some("3"))
    );
    assert_eq!(com::Reference::new("X").id.as_deref(), Some("X"));
}
