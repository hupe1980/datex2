//! An AFIR charging table and its status, built in code.

use datex2::v3::Publication;
use datex2::v3::afir_energy_infrastructure as aegi;
use datex2::v3::afir_facilities as afac;
use datex2::v3::common as com;
use datex2::v3::exchange_information as ex;
use datex2::v3::location_extension as locx;
use datex2::v3::location_referencing as loc;
use datex2::v3::message_container::MessageContainer;
use datex2::{DateTime, Decimal, LangString, MultilingualString};

pub fn time(text: &str) -> Option<DateTime> {
    Some(text.parse().unwrap())
}

pub fn money(text: &str) -> Option<Decimal> {
    Some(text.parse().unwrap())
}

pub fn german(text: &str) -> MultilingualString {
    MultilingualString {
        values: vec![LangString {
            lang: "de".into(),
            text: text.into(),
        }],
    }
}

pub fn point(latitude: f64, longitude: f64) -> loc::LocationReference {
    let coordinates = loc::PointCoordinates {
        latitude: Some(latitude),
        longitude: Some(longitude),
        ..Default::default()
    };
    loc::LocationReference::PointLocation(Box::new(loc::PointLocation {
        coordinates_for_display: Some(Box::new(coordinates.clone())),
        location_extension: Some(Box::new(loc::LocationExtensionType {
            afir_facility_location: Some(Box::new(afac::AfirFacilityLocation {
                address: Some(Box::new(locx::Address {
                    postcode: Some("10117".into()),
                    city: Some(german("Berlin")),
                    country_code: Some("DE".into()),
                    address_line: vec![locx::AddressLine {
                        order: Some(0),
                        r#type: Some(locx::AddressLineTypeEnum::Street),
                        text: Some(german("Unter den Linden 1")),
                        ..Default::default()
                    }],
                    ..Default::default()
                })),
                ..Default::default()
            })),
            ..Default::default()
        })),
        point_by_coordinates: Some(Box::new(loc::PointByCoordinates {
            point_coordinates: Some(Box::new(coordinates)),
            ..Default::default()
        })),
        ..Default::default()
    }))
}

/// A price list of one energy rate, ad hoc, per kWh plus a session fee.
pub fn ad_hoc_rate(id: &str, per_kwh: &str) -> aegi::AnyEnergyProduct {
    aegi::AnyEnergyProduct::ElectricEnergy(Box::new(aegi::ElectricEnergy {
        energy_rate: vec![aegi::EnergyRate {
            id: Some(id.into()),
            rate_policy: Some(aegi::RatePolicyEnum::AdHoc),
            last_updated: time("2026-11-20T08:00:00+01:00"),
            applicable_currency: vec!["EUR".into()],
            energy_price: vec![
                aegi::EnergyPrice {
                    price_type: Some(aegi::PriceTypeEnum::PricePerKWh),
                    value: money(per_kwh),
                    tax_included: Some(true),
                    ..Default::default()
                },
                aegi::EnergyPrice {
                    price_type: Some(aegi::PriceTypeEnum::BasePrice),
                    value: money("0.00"),
                    tax_included: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }))
}

pub fn charging_point(
    id: &str,
    current: aegi::CurrentTypeEnum,
    watt: f64,
    connector: aegi::ConnectorTypeEnum,
    rate: &str,
    per_kwh: &str,
) -> aegi::RefillPoint {
    aegi::RefillPoint::ElectricChargingPoint(Box::new(aegi::ElectricChargingPoint {
        id: Some(id.into()),
        version: Some("1".into()),
        last_updated: time("2026-11-20T08:00:00+01:00"),
        delivery_unit: Some(aegi::DeliveryUnitEnum::KWh),
        energy_product: vec![ad_hoc_rate(rate, per_kwh)],
        current_type: Some(current),
        number_of_connectors: Some(1),
        available_charging_power: vec![watt],
        connector: vec![aegi::Connector {
            connector_type: Some(connector),
            connector_format: Some(aegi::ConnectorFormatTypeEnum::CableMode3),
            max_power_at_socket: Some(watt),
            ..Default::default()
        }],
        ..Default::default()
    }))
}

pub fn operator() -> afac::Organisation {
    afac::Organisation::AnOrganisation(Box::new(afac::AnOrganisation {
        name: Some(german("Beispiel Laden GmbH")),
        ..Default::default()
    }))
}

/// A site with one station: an AC point of 22 kW and a DC point of 150 kW, ad-hoc prices.
pub fn table() -> Publication {
    let station = aegi::EnergyInfrastructureStation {
        id: Some("STATION-1".into()),
        version: Some("1".into()),
        last_updated: time("2026-11-20T08:00:00+01:00"),
        operating_hours: Some(afac::OperatingHours::OpenAllHours(Box::default())),
        location_reference: Some(point(52.520008, 13.404954)),
        total_maximum_power: Some(172_000.0),
        authentication_and_identification_methods: vec![
            aegi::AuthenticationAndIdentificationEnum::CreditCard,
        ],
        number_of_refill_points: Some(2),
        service_type: vec![aegi::ServiceType {
            service_type: Some(aegi::ServiceTypeEnum::Unattended),
            ..Default::default()
        }],
        refill_point: vec![
            charging_point(
                "POINT-AC",
                aegi::CurrentTypeEnum::Ac,
                22_000.0,
                aegi::ConnectorTypeEnum::Iec62196T2,
                "RATE-AC",
                "0.59",
            ),
            charging_point(
                "POINT-DC",
                aegi::CurrentTypeEnum::Dc,
                150_000.0,
                aegi::ConnectorTypeEnum::Iec62196T2COMBO,
                "RATE-DC",
                "0.690",
            ),
        ],
        ..Default::default()
    };
    let site = aegi::EnergyInfrastructureSite {
        id: Some("SITE-1".into()),
        version: Some("1".into()),
        last_updated: time("2026-11-20T08:00:00+01:00"),
        operating_hours: Some(afac::OperatingHours::OpenAllHours(Box::default())),
        location_reference: Some(point(52.520008, 13.404954)),
        operator: Some(operator()),
        energy_infrastructure_station: vec![station],
        ..Default::default()
    };
    Publication::AfirEnergyInfrastructureTable(Box::new(
        aegi::EnergyInfrastructureTablePublication {
            lang: Some("de".into()),
            publication_time: time("2026-11-20T08:00:00+01:00"),
            publication_creator: Some(Box::new(com::InternationalIdentifier {
                country: Some("DE".into()),
                national_identifier: Some("DE-EXAMPLE".into()),
                ..Default::default()
            })),
            header_information: Some(Box::new(com::HeaderInformation {
                confidentiality: Some(com::ConfidentialityValueEnum::NoRestriction),
                information_status: Some(com::InformationStatusEnum::Real),
                ..Default::default()
            })),
            energy_infrastructure_table: vec![aegi::EnergyInfrastructureTable {
                id: Some("TABLE-1".into()),
                version: Some("1".into()),
                energy_infrastructure_site: vec![site],
                ..Default::default()
            }],
            ..Default::default()
        },
    ))
}

/// The table as 3.7 wants it: every energy price carries its price group index.
pub fn table_for_3_7() -> Publication {
    let mut publication = table();
    for_each_price(&mut publication, |price| price.price_group_index = Some(0));
    publication
}

pub fn for_each_price(publication: &mut Publication, mut f: impl FnMut(&mut aegi::EnergyPrice)) {
    let Publication::AfirEnergyInfrastructureTable(p) = publication else {
        unreachable!()
    };
    for table in &mut p.energy_infrastructure_table {
        for site in &mut table.energy_infrastructure_site {
            for station in &mut site.energy_infrastructure_station {
                for refill in &mut station.refill_point {
                    let aegi::RefillPoint::ElectricChargingPoint(point) = refill else {
                        continue;
                    };
                    for product in &mut point.energy_product {
                        let aegi::AnyEnergyProduct::ElectricEnergy(energy) = product else {
                            continue;
                        };
                        energy
                            .energy_rate
                            .iter_mut()
                            .flat_map(|r| &mut r.energy_price)
                            .for_each(&mut f);
                    }
                }
            }
        }
    }
}

pub fn reference(id: &str) -> Option<Box<com::VersionedReference>> {
    Some(Box::new(com::VersionedReference {
        id: Some(id.into()),
        version: Some("1".into()),
    }))
}

/// A status publication: the DC point is charging.
pub fn status() -> Publication {
    let point = aegi::ElectricChargingPointStatus {
        reference: reference("POINT-DC"),
        last_updated: time("2026-11-20T08:05:00+01:00"),
        status: Some(aegi::RefillPointStatusEnum::Charging),
        ..Default::default()
    };
    let station = aegi::EnergyInfrastructureStationStatus {
        reference: reference("STATION-1"),
        last_updated: time("2026-11-20T08:05:00+01:00"),
        refill_point_status: vec![aegi::AnyRefillPointStatus::ElectricChargingPointStatus(
            Box::new(point),
        )],
        ..Default::default()
    };
    let site = aegi::EnergyInfrastructureSiteStatus {
        reference: reference("SITE-1"),
        last_updated: time("2026-11-20T08:05:00+01:00"),
        energy_infrastructure_station_status: vec![station],
        ..Default::default()
    };
    Publication::AfirEnergyInfrastructureStatus(Box::new(
        aegi::EnergyInfrastructureStatusPublication {
            lang: Some("de".into()),
            publication_time: time("2026-11-20T08:05:00+01:00"),
            publication_creator: Some(Box::new(com::InternationalIdentifier {
                country: Some("DE".into()),
                national_identifier: Some("DE-EXAMPLE".into()),
                ..Default::default()
            })),
            table_reference: vec![*reference("TABLE-1").unwrap()],
            header_information: Some(Box::new(com::HeaderInformation {
                confidentiality: Some(com::ConfidentialityValueEnum::NoRestriction),
                information_status: Some(com::InformationStatusEnum::Real),
                ..Default::default()
            })),
            energy_infrastructure_site_status: vec![site],
            ..Default::default()
        },
    ))
}

pub fn container(protocol: ex::ProtocolTypeEnum) -> MessageContainer {
    MessageContainer {
        payload: vec![status()],
        exchange_information: Some(Box::new(ex::ExchangeInformation {
            exchange_context: Some(Box::new(ex::ExchangeContext {
                coded_exchange_protocol: Some(protocol),
                exchange_specification_version: Some("3.0".into()),
                supplier_or_cis_requester: Some(Box::default()),
                ..Default::default()
            })),
            dynamic_information: Some(Box::new(ex::DynamicInformation {
                exchange_status: Some(ex::ExchangeStatusEnum::Online),
                message_generation_timestamp: time("2026-11-20T08:05:00+01:00"),
                ..Default::default()
            })),
            ..Default::default()
        })),
        ..Default::default()
    }
}
