# datex2

Read, stream and write [DATEX II](https://datex2.eu/), the European standard for road traffic and
travel information, as typed Rust data, in XML and JSON.

**Documentation: <https://hupe1980.github.io/datex2/>** · [API reference](https://docs.rs/datex2)

DATEX II **version 3**, including the German AFIR Recharging profile for the
Mobilithek. [What is proven and what is not](#status).

```rust,no_run
use datex2::v3::{self, Publication};
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let doc = v3::read(BufReader::new(File::open("incidents.xml")?))?;
    for publication in &doc.publications {
        if let Publication::Situation(p) = publication {
            println!("{} situations", p.situation.len());
        }
    }
    for warning in &doc.warnings {
        eprintln!("{warning}");
    }
    Ok(())
}
```

The same call reads XML and JSON, from a file or a byte slice, without a version, namespace or
schema to state.

## Why this crate

- **Every publication of DATEX II 3.7** as plain structs and enums named as in the standard:
  situations, traffic data, VMS, parking, energy infrastructure (including the AFIR namespaces),
  facilities, traffic regulations, controlled zones and more.
- **A reader that survives real feeds, and tells you.** National feeds deviate from the standard:
  Level C namespaces, a payload without `xsi:type`, required elements left out, an address beside
  the location it belongs to. The reader accepts these and reports each as a warning with its kind,
  the element path and the byte offset. Nothing is dropped silently and no value is made up.
- **A strict writer.** `write` takes a publication or a message container. When it succeeds,
  the official schema accepts the document; when it cannot, the error names the element, the
  rule and the schema type. Nothing is rounded to fit.
- **JSON, including the Mobilithek.** The official 3.7 JSON mapping and the AFIR Recharging
  profile the Mobilithek requires, read and written from the same model. Money keeps its exact
  digits; no JSON library is involved.
- **A check no schema makes.** `check_status` finds the charging points a status refers to that its
  table does not contain, and the ones without a status.
- **Bounded memory for large feeds.** `stream` delivers one record at a time, from XML and JSON:
  6 MB for a 189 MB file.
- **Safe on untrusted input.** Bounded nesting and token length, no document type declarations, fuzzed,
  no `unsafe`, one dependency, no I/O of its own. See the [threat model](THREAT_MODEL.md).

## Large files: one record at a time

```rust,no_run
use datex2::v3::{self, situation::Situation};
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = BufReader::new(File::open("roadworks.xml")?);
    for situation in v3::stream::<Situation>(file)? {
        let situation = situation?;
        println!(
            "{:?}: {} records",
            situation.id,
            situation.situation_record.len()
        );
    }
    Ok(())
}
```

You name the record type: `Situation`, `SituationRecord`, `MeasurementSite`,
`SiteMeasurements`, `VmsControllerStatus`, `EnergyInfrastructureSite` and 90 more. Asking for a
type that is not a record does not compile.
[More on streaming](https://hupe1980.github.io/datex2/docs/streaming/).

## Writing

```rust,no_run
use datex2::v3::{self, Publication, common, situation::SituationPublication};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let publication = Publication::Situation(Box::new(SituationPublication {
        lang: Some("en".into()),
        publication_time: Some("2026-11-19T12:00:00Z".parse()?),
        publication_creator: Some(Box::new(common::InternationalIdentifier {
            country: Some("NL".into()),
            national_identifier: Some("EXAMPLE".into()),
            ..Default::default()
        })),
        ..Default::default()
    }));
    v3::write(std::io::stdout().lock(), &publication)?;
    Ok(())
}
```

Namespaces, prefixes, `xsi:type`, element order and fixed attributes are the writer's business.
What the schema would reject is an error:

```text
required content missing: expected required element "sit:probabilityOfOccurrence", found none at payload/situation/situationRecord (byte 1432)
```

[More on writing](https://hupe1980.github.io/datex2/docs/writing/), including what the guarantee
does not cover.

## JSON and the Mobilithek

```rust,no_run
use datex2::v3::{self, json};
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Either spelling: the official 3.7 mapping or the Mobilithek's AFIR profile.
    let doc = v3::read(BufReader::new(File::open("charging-points.json")?))?;
    // For the Mobilithek; what the profile's schemas would reject is an error.
    json::mobilithek::write(std::io::stdout().lock(), &doc.publications[0])?;
    Ok(())
}
```

Static data is a table publication; dynamic data a status publication in a message container,
which `json::mobilithek::snapshot(status, generated)` or `delta(…)` builds. When a write succeeds,
the profile's schemas accept the output.
[More on JSON](https://hupe1980.github.io/datex2/docs/json/).

## Status

Early: one other project builds on it. While the version is 0.x, a minor release may break
the API; the [changelog](CHANGELOG.md) names each break with its migration.

| | Proven by | Not proven |
|---|---|---|
| Reading XML | 33 samples from open feeds of the Netherlands, Finland, Spain, France and Belgium; streamed records equal the whole read | Feeds behind a login; older drafts of parking and controlled zones, which lose elements |
| Reading JSON | Twelve Mobilithek feeds and Finland's national charging feed | The JSON of releases before 3.7, read only as far as it agrees with 3.7 |
| Writing | `xmllint` and Python `jsonschema` accept every document the tests write, against the official schemas | Uniqueness of identifiers, which the writer does not check |
| Writing for the Mobilithek | The profile's own schemas accept every document the tests write | Acceptance by the platform itself |
| Untrusted input | Limits with tests at each bound, four fuzz targets, no `unsafe` | An independent security review |

Not supported: DATEX II versions 1 and 2, transport (Exchange, SOAP services), schema validation of
what is read. [Tested feeds and known limits](https://hupe1980.github.io/datex2/docs/feeds/).

## Speed

On one core of an Apple M4 Pro, a 189 MB feed is read at 225 MB/s, or streamed in 6 MB of memory; the same
data as JSON is read at 150 MB/s. A clean debug build takes 15 s.
[All measurements](https://hupe1980.github.io/datex2/docs/performance/).

## Examples

| Example | What it does |
|---|---|
| [`inspect`](examples/inspect.rs) | Prints the encoding, the envelope, the publications and the warnings of a file |
| [`mobilithek`](examples/mobilithek.rs) | Publishes a charging site: table, prices and status |
| [`parking`](examples/parking.rs) | Publishes a car park: spaces, tariff and free spaces |
| [`rewrite`](examples/rewrite.rs) | Reads a document and writes it back, as XML or JSON |

```text
cargo run --release --example inspect -- incidents.xml
```

## Developing

```text
cargo xtask fetch            # download the official schemas and verify their checksums
cargo xtask codegen --check  # the committed model is what the schemas produce
cargo test                   # validates every written document when the validators are there
```

Validation needs `xmllint` and Python `jsonschema` (or `uv`). Without them it is skipped with a
note; `DATEX2_REQUIRE_VALIDATORS=1` makes that a failure.

The typed model is generated from the schemas published at <https://docs.datex2.eu/>; the schemas
themselves are not part of this repository.
[How the code is generated](https://hupe1980.github.io/datex2/docs/codegen/).

## Unofficial

This crate is not affiliated with or endorsed by the DATEX II organisation.

## License

Licensed under either the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT license](LICENSE-MIT), at your option.
