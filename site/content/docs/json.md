+++
title = "JSON and the Mobilithek"
description = "Read and write DATEX II v3 JSON in Rust: the official 3.7 mapping and the AFIR Recharging profile for Germany's Mobilithek, valid against both schemas."
weight = 55

[extra]
seo_title = "DATEX II JSON and Mobilithek AFIR publications in Rust"
+++

## Two spellings, one model

DATEX II 3.7 defines a JSON encoding of the same model as XML. The crate reads and writes it with
the same typed structs, in two spellings:

- **The official 3.7 mapping**, which the 3.7 JSON schemas describe.
- **The German AFIR Recharging profile** ("AFIR Energy Infrastructure" 01-00-00, revision 2),
  which the Mobilithek, Germany's National Access Point, requires for charging point data.

The reader takes both without a setting. The writer produces the one you call.

```rust,no_run
use datex2::v3::{self, json};
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let doc = v3::read(BufReader::new(File::open("charging-points.json")?))?;
    for warning in &doc.warnings {
        eprintln!("{warning}");
    }
    json::write(std::io::stdout().lock(), &doc.publications[0])?;
    Ok(())
}
```

`v3::read` and [`v3::stream`](@/docs/streaming.md) take JSON as they take XML. So XML in, JSON out,
and the reverse, work the same way: write with `v3::write`, `json::write` or
`json::mobilithek::write`.

## Reading

The reader accepts:

- `{"payload": …}` with one publication or an array of them;
- `{"messageContainer": …}` with publications and exchange information, which lands in
  `Document::exchange_information`;
- `{"exchangeInformation": …}` beside or without a container, as the profile allows.

As with XML, the reader is tolerant and says so. A number written as a string, an enumeration
written as a bare string, an integer written as `22000.0`, `null` for a value, a member written
twice: each is accepted where the meaning is clear and listed as a warning. A number with an
exponent, such as `1.5E+2`, is valid JSON and is read as the exact value 150, without a warning.
Unknown members are skipped with a warning. [Limits](@/docs/security.md) apply as for XML:
nesting depth, text length and the warning cap.

## Writing the official 3.7 mapping

```rust,no_run
use datex2::v3::{self, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let doc = v3::read(&std::fs::read("incidents.xml")?[..])?;
    json::write(std::io::stdout().lock(), &doc.publications[0])?;
    Ok(())
}
```

**When `json::write` returns `Ok`, the official 3.7 JSON schemas accept the output.** The rules
are those of the [XML writer](@/docs/writing.md) with three differences the schemas have: a language
code is two lowercase letters, a date and time carries a time zone, and a price may have
[more than two decimals](#prices). The tests
check every document they write with Python `jsonschema`, a validator this project did not write.

Pass a message container instead and they write `{"messageContainer": …}`. 3.7 has no JSON
schema for the exchange part, so the writer applies its XML schema's rules there.

## Writing for the Mobilithek

Static data (sites, stations, charging points, prices) is a table publication. Dynamic data
(status, current prices) is a status publication in a message container, built by `snapshot` or
`delta`:

```rust,no_run
use datex2::v3::{Publication, json::mobilithek};

fn publish(table: &Publication, status: Publication) -> Result<(), Box<dyn std::error::Error>> {
    mobilithek::write(std::fs::File::create("table.json")?, table)?;
    let snapshot = mobilithek::snapshot(status, "2026-11-20T08:05:00+01:00".parse()?);
    mobilithek::write(std::fs::File::create("status.json")?, &snapshot)?;
    Ok(())
}
```

A snapshot must hold every charging point of the table; consumers take missing ones as gone. A
delta holds only the points that changed. Both fill the exchange information as the profile's
sample does; the container is plain data you can change.

A complete, runnable site with an AC point of 22 kW and a DC point of 150 kW is
[`examples/mobilithek.rs`](https://github.com/hupe1980/datex2/blob/main/examples/mobilithek.rs);
its test validates both files against the profile's schemas.

### Two deliveries the profile forbids

A status publication without a container, and a table inside one, both occur in production, and
the profile's schemas do not catch the first. The profile's maintainers have
[ruled both out](https://github.com/MobilithekDE/AFIR-DATEX-II-Recharging-Profil/issues/15), so the
writer refuses them before it writes a byte. The reader takes them.

### Rules of the delivery the crate cannot see

- A snapshot at the latest after 3,500 deltas or 6 hours; at most one delta per second.
- `versionG` of an object is either a counter or a timestamp, never mixed for one id.
- The `Z` on a time of day is part of the profile's format and does not mean UTC.

### What the writer guarantees

**When `json::mobilithek::write` returns `Ok`, the profile's JSON schemas accept the output**,
for a container its container schema too.
The profile is 3.7 cut down to the AFIR content, but taken from an earlier stage of the model, so
some things are spelled differently. The writer handles them:

| DATEX II 3.7 (the model) | The profile writes |
|---|---|
| `energyProduct: [{"aegiElectricEnergy": {…}}]` | `electricEnergy: [{…}]` |
| `AfirFacilityLocation` in the location extension | `FacilityLocation` |
| `fault: {"comFault": {…}}` | `fault: {…}` |
| `roamingPlatform` on a site | `roamingPlatfom` |
| `regulatedCharacteristics: [{"euVehicleCategory": […]}]` | `euVehicleCategory: […]` |
| connector type `domesticFType` | `domesticF` |
| a time of day `08:00:00` | `08:00:00Z` |

Vehicle categories only the profile lists, such as `l` and `other`, are held as extended values
and written back as the profile's literal. The profile also allows less than 3.7, and requires
more in places. The error says where and what:

```text
value not allowed by the schema: expected content the AFIR Energy Infrastructure profile allows here, found "selfService" of "afirEnergyInfrastructure:ServiceTypeEnum", which the profile does not list (it lists physicalAttendance, unattended) at payload/aegiEnergyInfrastructureTablePublication/energyInfrastructureTable/energyInfrastructureSite/energyInfrastructureStation/serviceType/serviceType (byte 1913)
required content missing: expected member "numberOfRefillPoints" that the AFIR Energy Infrastructure profile requires, found none at payload/aegiEnergyInfrastructureTablePublication/energyInfrastructureTable/energyInfrastructureSite/energyInfrastructureStation (byte 2589)
```

### Prices

Prices are written with exactly the digits you give, never rounded or padded: `0.159333` per minute
is `0.159333`. The XML schema limits `AmountOfMoney` to 8 digits, 2 of them after the point; the JSON
schemas, official and profile, do not, and national feeds use more. So the JSON writers accept
such a price, and the [XML writer](@/docs/writing.md) refuses it and names the rule. A publication you
deliver in both encodings needs prices that fit the XML rule.

A time zone is an offset, `+01:00` or `Z`; `Europe/Berlin` is refused.

When the publication does not set a profile name and version, the writer puts the profile's.
One member, `refillPointByReference` on a station, exists only in the profile; the 3.7 model
cannot hold it, so it is read as an unknown member with a warning.

## Does the status match its table?

A status that names a charging point its table does not contain, or another version of it, is
valid against every schema and dropped by consumers without a word. Compare the two before you
send them, or after you receive them:

```rust
use datex2::v3::{self, Publication};

fn compare(table: &Publication, status: &Publication) -> Result<(), datex2::Error> {
    for mismatch in v3::check_status(table, status)? {
        eprintln!("{mismatch}");
    }
    Ok(())
}
```

```text
refill point "DE*ABC*E1" version "2" is version "1" in the table
refill point "DE*ABC*E7" version "1" is not in the table
refill point "DE*ABC*E9" version "1" has no status
```

The last kind, `MismatchKind::WithoutStatus`, is expected in a delta. In a snapshot, consumers take
the point as gone. It works for the AFIR model and for the 2022 model, read from XML or JSON.

## Reading charging data: two traps

- The EVSE ID is in a point's `external_identifier`, not in its `id`, which only links table and
  status.
- Current prices can stand on the station's status (`energy_rate_update`) as well as on the point's.

## Numbers are exact

A [`Decimal`](https://docs.rs/datex2/latest/datex2/struct.Decimal.html), used for money, keeps
the digits it was given: `0.590` is written as `0.590`, never as `0.59000000000000004`. An `f64`
is written as the shortest text that reads back to the same value: `22000`, `52.520008`. No
global JSON setting is involved, and the crate does not depend on a JSON library.

## Extension content stays in its encoding

Extension content keeps the encoding it was read from. Content read from XML is XML text and is
not written as JSON, and the reverse; the writer refuses it rather than invent a translation.
