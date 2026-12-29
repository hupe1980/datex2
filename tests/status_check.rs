//! Comparing a charging status with its table.

mod common;

use std::time::{Duration, Instant};

use common::afir::{status, table};
use datex2::ErrorKind;
use datex2::v3::afir_energy_infrastructure as aegi;
use datex2::v3::common::VersionedReference;
use datex2::v3::{Mismatch, MismatchKind, ObjectKind, Publication, check_status};

fn sites(status: &mut Publication) -> &mut Vec<aegi::EnergyInfrastructureSiteStatus> {
    let Publication::AfirEnergyInfrastructureStatus(s) = status else {
        unreachable!()
    };
    &mut s.energy_infrastructure_site_status
}

fn point_status(id: &str) -> aegi::AnyRefillPointStatus {
    aegi::ElectricChargingPointStatus {
        reference: Some(Box::new(VersionedReference::new(id, "1"))),
        ..Default::default()
    }
    .into()
}

fn check(status: &Publication) -> Vec<Mismatch> {
    check_status(&table(), status).unwrap()
}

/// The fixture's status mentions one of two points.
fn complete() -> Publication {
    let mut status = status();
    sites(&mut status)[0].energy_infrastructure_station_status[0]
        .refill_point_status
        .push(point_status("POINT-AC"));
    status
}

#[test]
fn matching_pair_has_no_findings() {
    assert_eq!(check(&complete()), []);
}

#[test]
fn point_without_status_is_listed() {
    let found = check(&status());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, MismatchKind::WithoutStatus);
    assert_eq!(found[0].id, "POINT-AC");
    assert_eq!(
        found[0].to_string(),
        "refill point \"POINT-AC\" version \"1\" has no status"
    );
}

#[test]
fn unknown_ids_and_other_versions_are_told_apart() {
    let mut status = complete();
    let site = &mut sites(&mut status)[0];
    site.reference = Some(Box::new(VersionedReference::new("SITE-9", "1")));
    let station = &mut site.energy_infrastructure_station_status[0];
    station.reference = Some(Box::new(VersionedReference::new("STATION-1", "7")));
    station.refill_point_status.push(point_status("POINT-X"));
    let texts: Vec<String> = check(&status).iter().map(ToString::to_string).collect();
    assert_eq!(
        texts,
        [
            "site \"SITE-9\" version \"1\" is not in the table",
            "station \"STATION-1\" version \"7\" is version \"1\" in the table",
            "refill point \"POINT-X\" version \"1\" is not in the table",
        ]
    );
}

/// The id of one kind of object does not stand in for another's.
#[test]
fn ids_are_compared_per_kind_of_object() {
    let mut status = complete();
    sites(&mut status)[0].reference = Some(Box::new(VersionedReference::new("STATION-1", "1")));
    let found = check(&status);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].object, &found[0].kind),
        (ObjectKind::Site, &MismatchKind::Unknown)
    );
}

/// one-reader/SR-007: nothing is passed over in silence.
#[test]
fn sr007_reference_without_id_and_wrong_publications_are_reported() {
    let mut status = complete();
    sites(&mut status)[0].reference = None;
    let found = check(&status);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, MismatchKind::NoId);

    for (a, b) in [
        (&status, &table()),
        (&table(), &table()),
        (&status, &status),
    ] {
        let e = check_status(a, b).unwrap_err();
        assert_eq!(e.kind, ErrorKind::UnexpectedPublication, "{e}");
    }
}

/// The model of 2022 has its own types; the comparison is the same.
#[test]
fn the_model_of_2022_is_compared_too() {
    use datex2::v3::energy_infrastructure as egi;
    let reference = |id: &str| Some(Box::new(VersionedReference::new(id, "1")));
    let point = |id: &str| egi::ElectricChargingPoint {
        id: Some(id.into()),
        version: Some("1".into()),
        ..Default::default()
    };
    let table = egi::EnergyInfrastructureTablePublication {
        energy_infrastructure_table: vec![egi::EnergyInfrastructureTable {
            energy_infrastructure_site: vec![egi::EnergyInfrastructureSite {
                id: Some("S".into()),
                version: Some("1".into()),
                energy_infrastructure_station: vec![egi::EnergyInfrastructureStation {
                    refill_point: vec![point("P1").into(), point("P2").into()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let status = egi::EnergyInfrastructureStatusPublication {
        energy_infrastructure_site_status: vec![egi::EnergyInfrastructureSiteStatus {
            reference: reference("S"),
            energy_infrastructure_station_status: vec![egi::EnergyInfrastructureStationStatus {
                reference: reference("ST"),
                refill_point_status: vec![
                    egi::ElectricChargingPointStatus {
                        reference: reference("P1"),
                        ..Default::default()
                    }
                    .into(),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = check_status(&table.into(), &status.into()).unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|m| (&m.kind, m.object, m.id.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (&MismatchKind::Unknown, ObjectKind::Station, "ST"),
            (&MismatchKind::WithoutStatus, ObjectKind::RefillPoint, "P2"),
        ]
    );
}

/// A reference without a version names the object only; some feeds send none.
#[test]
fn reference_without_version_matches_any() {
    let mut status = complete();
    sites(&mut status)[0].reference.as_mut().unwrap().version = None;
    assert_eq!(check(&status), []);
}

/// one-reader/SR-007: a national feed takes time linear in its size.
#[test]
fn sr007_two_hundred_thousand_points_are_compared_quickly() {
    const POINTS: usize = 200_000;
    let mut table = table();
    let Publication::AfirEnergyInfrastructureTable(t) = &mut table else {
        unreachable!()
    };
    let station = &mut t.energy_infrastructure_table[0].energy_infrastructure_site[0]
        .energy_infrastructure_station[0];
    station.refill_point = (0..POINTS)
        .map(|i| {
            aegi::ElectricChargingPoint {
                id: Some(format!("P{i}")),
                version: Some("1".into()),
                ..Default::default()
            }
            .into()
        })
        .collect();
    let mut status = status();
    sites(&mut status)[0].energy_infrastructure_station_status[0].refill_point_status = (0..POINTS)
        .map(|i| point_status(&format!("P{i}")))
        .collect();
    let start = Instant::now();
    assert_eq!(check_status(&table, &status).unwrap(), []);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}
