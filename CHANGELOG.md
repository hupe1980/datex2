# Changelog

All notable changes to this crate are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows
[Semantic Versioning](https://semver.org/). While the version is 0.x, a minor release may break
the API; each break is named here with its migration.

## [Unreleased]

## [0.4.0] - 2026-12-29

### Added

- `v3::read` and `v3::stream` take XML **and JSON** and detect which it is; `Document::encoding` and
  `Stream::encoding()` say so. Streaming JSON takes constant memory.
- `v3::check_status(&table, &status)`: references of a charging status that its table does not
  contain, and charging points without a status.
- More deviations are read with a warning: two locations in one JSON wrapper, a time of day without
  seconds, a JSON name without its prefix when only one can be meant, a root element named
  `PayloadPublication`. New warning kinds `Repaired`, `Joined` and `TimeZoneDropped`.
- `From` for every kind into the enum that holds it (`accident.into()`), and `type_name()` on those
  enums.
- Constructors: `Reference::new`, `VersionedReference::new`, `PointCoordinates::new`, `Date::new`,
  `Time::new`, `DateTime::from_unix_timestamp`, `From<SystemTime> for DateTime`; `is_valid()` on
  dates and times.
- `examples/parking.rs`: a car park, its tariff and its free spaces.
- A CycloneDX bill of materials with each GitHub release.

### Changed

- **Breaking:** `v3::json::read` and `v3::json::read_with` are removed. Migration: `v3::read` and
  `v3::read_with`, same arguments.
- **Breaking:** single precision fields (coordinates, speeds, power) are `f64` instead of `f32`, which
  moved coordinates by up to 0.21 m. Migration: drop conversions to `f32`; a test that expects
  `50.7796` gets the document's `50.779599`.
- **Breaking:** the Mobilithek writer refuses a status publication outside a message container, and
  a table inside one. Migration: wrap a status with `mobilithek::snapshot` or `mobilithek::delta`;
  pass a table as it is.
- **Breaking:** dates and times that do not exist (31 February, 24:30, an offset of 15 hours) are not
  written, and read as `None` with a warning. Migration: check values you build with `is_valid()`.
- **Breaking:** content after the document, such as a second root element, fails the read. Migration:
  split concatenated documents before reading.
- The JSON writers accept prices with more than two decimals, as the JSON schemas do.
- The writers buffer their output; a `BufWriter` is not needed.
- `ErrorKind::Syntax` prints "malformed document" instead of "malformed XML".
- `quick-xml` 0.43.

### Fixed

- `Limits::max_text_len` also bounds JSON extension content and the search for the type of an
  untyped payload.
- `exchangeInformation` before the payload in a JSON container no longer hides the payload.
- A time zone dropped from a date or a time of day is reported.
- A version 2 document inside a SOAP envelope is named as such, at its start.

## [0.3.0] - 2026-11-20

### Added

- Message containers in XML: `v3::write` and `v3::to_string` write a `MessageContainer` that the
  official Exchange 2020 schema accepts.
- `json::mobilithek::snapshot` and `json::mobilithek::delta`: a status publication in the container
  the Mobilithek expects, in one call.
- `MultilingualString::new(lang, text)`.

### Changed

- **Breaking:** every writer takes a publication or a message container (`impl Into<v3::Root>`).
  `json::write_container` and `json::mobilithek::write_container` are removed. Migration: call
  `write` with the same arguments, or `to_string(&container)` for a `String`.
- **Breaking:** errors from a value rule of a named schema type name the type, for example
  `… in "value" of type AmountOfMoney`. Code matching on `Error::expected` text adapts.

## [0.2.0] - 2026-11-20

### Added

- DATEX II version 3 **JSON**, read and written with the same types as XML (`v3::json`): the
  official 3.7 mapping, with `json::read`, `json::write`, `json::to_string` and
  `json::write_container`. When a write succeeds, the official 3.7 JSON schemas accept the output.
- The German **AFIR Recharging profile** that the Mobilithek requires (`v3::json::mobilithek`),
  revision 2 of profile 01-00-00: table publications for static data, status publications in a
  message container marked as snapshot or delta for dynamic data. The reader takes the profile's
  spelling without a setting; the writer produces it and refuses what the profile's schemas
  would reject, naming the member and the rule.
- Exact numbers in JSON: decimals keep their digits, `f32` values are written as the shortest
  text that reads back to the same value. No JSON dependency.
- Exchange 2020 types (`v3::exchange_information`, `v3::message_container` and two more), and
  `Document::exchange_information`, read from XML and JSON containers.
- Examples `mobilithek` (a charging site with an AC and a DC point, written for the
  Mobilithek) and `rewrite --json`.
- A `json` fuzz target, and threats T-13 to T-18 in the threat model.

### Changed

- **Breaking:** `Extension` has a new public field `json` for extension content read from JSON,
  and `Time` a new public field `fraction_digits`, so that a time is written back with the
  digits it was read with (`12:00:00.010` stays `12:00:00.010`). Code that builds an
  `Extension` with a struct literal adds `..Default::default()`; code that builds a `Time` adds
  `fraction_digits: 0`, which writes as many digits as the nanoseconds need. Parsing with
  `"08:00:00".parse::<Time>()` is unchanged.
- The exchange information of an XML `messageContainer` is now read instead of skipped, so a
  container with incomplete exchange information gives warnings about it.
- A refusal of a missing required member names the object that lacks it, not the member before.

## [0.1.0] - 2026-11-19

### Added

- Reading DATEX II version 3 XML into typed data with `v3::read`: all 19 payload namespaces of
  release 3.7, any document shape (`payload`, `messageContainer`, a root named after the
  publication, SOAP around them), tolerant of the deviations found in national feeds and
  reporting each as a `Warning`.
- Streaming records one at a time in bounded memory with `v3::stream::<T>` for 96 record types.
- Writing schema-valid DATEX II version 3 XML with `v3::write` and `v3::to_string`, with an error
  naming the element and the rule for anything the schema would reject.
- `Limits` on nesting depth, attributes, token length and warnings for untrusted input.
- Examples `read`, `stream`, `write`, `inspect` and `rewrite`.
- A threat model, published in the repository and in the crate documentation.

## [0.0.1]

Placeholder release that reserved the crate name. No functionality.
