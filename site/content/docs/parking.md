+++
title = "Publishing a car park"
description = "Publish a car park as DATEX II 3.7 in Rust: location, number of spaces, tariff and free spaces, valid against the official schemas."
weight = 57

[extra]
seo_title = "Publish car park data and free spaces as DATEX II in Rust"
+++

A car park needs two publications. The table says what changes rarely: where it is, how many spaces it
has, what it costs. The status says how many spaces are free, every few minutes.

[`examples/parking.rs`](https://github.com/hupe1980/datex2/blob/main/examples/parking.rs) writes both:

```sh
cargo run --example parking      # writes parking.xml and free-spaces.xml
```

The model is that of release 3.7, where a car park is a `Place`.

## The car park

| What | Field of `parking::Place` |
|---|---|
| Identity | `id` and `version`; the status refers to both |
| Position | `location_reference`, a `PointLocation` |
| Opening hours | `operating_hours`; `OpenAllHours` when it never closes |
| Number of spaces | `common_components`, then `characteristics`, `spaces_total` |
| Tariff | `rates` |

## The tariff

`rates` is a `RateTable` with lines of time and money. 2.50 EUR for each hour begun, at most 18 EUR a day:

```rust
use datex2::v3::facilities as fac;

fn tariff() -> Result<fac::RateTable, Box<dyn std::error::Error>> {
    Ok(fac::RateTable {
        id: Some("RATE-1".into()),
        version: Some("1".into()),
        applicable_currency: vec!["EUR".into()],
        rate_line_collection: vec![
            fac::RateLineCollection {
                collection_sequence: Some(1),
                max_value_collection: Some("18.00".parse()?),
                rate_line: vec![fac::RateLine {
                    sequence: Some(1),
                    rate_line_type: Some(fac::RateLineTypeEnum::IncrementingRate),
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
```

A free car park has `fac::FreeOfCharge::default().into()` instead.

## The free spaces

```rust
use datex2::DateTime;
use datex2::v3::{common::VersionedReference, facilities as fac, parking};

fn free(now: DateTime, vacant: u64) -> parking::PlaceStatus {
    parking::PlaceStatus {
        reference: Some(Box::new(VersionedReference::new("P-STATION", "1"))),
        last_updated: Some(now),
        opening_status: Some(fac::OpeningStatusEnum::Open),
        occupancy: Some(Box::new(parking::Occupancy {
            number_of_vacant_spaces: Some(vacant),
            ..Default::default()
        })),
        ..Default::default()
    }
}
```

It goes into the `parking_status_information` of a `ParkingStatusPublication`, one entry per car park.

## What was checked

- The official 3.7 schemas accept both publications, as XML and as JSON.
- The table uses the parts a real one uses: a sample on Slovenia's access point with 375 car
  parks, five of them with a tariff, reads without an unknown element and has these values in the fields
  named above.
- **Not checked:** the status against a published one. The open Dutch truck-parking status follows an
  older draft ([known limits](@/docs/feeds.md#known-limits)).
