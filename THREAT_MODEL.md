# Threat model

This document says what `datex2` is meant to defend against, what it trusts and where it stops,
and lists every threat it knows with its control and the tests that are the evidence. The same
text is published in the repository and in the crate documentation.

## Release status

This describes `datex2` 0.4: reading, streaming and writing DATEX II version 3 XML and JSON,
publications and Exchange 2020 message containers, including the German AFIR Recharging profile
for the Mobilithek.

The crate is a library. It reads bytes its caller gives it and writes bytes to a sink its caller
gives it. It opens no files and no sockets, starts no processes, holds no credentials and keeps no
state between calls. It contains no `unsafe` code and has one dependency, `quick-xml`.

## Adversary

| Who | Can do |
|---|---|
| **A feed publisher**, or anyone who can alter a feed in transit | Choose every byte of a document the caller reads |
| **A data source** of the caller: an operator's free-text field, another feed that was read | Choose values the caller places in a publication it writes |
| **The schema host**, or anyone between it and the maintainer | Serve an altered schema when the typed model is generated |
| **The profile host**, the repository that publishes the Mobilithek profile, or anyone between it and the maintainer | Serve an altered profile schema when the profile table is generated |

None of them can run code in the caller's process or choose the caller's limits.

## Assets

| Asset | What is at stake |
|---|---|
| **The caller's availability** | Memory and processing time while a document is read |
| **The data handed to the caller** | That it is what the document says: what road users are told, what a driver is charged |
| **The document the caller publishes** | That it holds what the caller set and nothing else, and that it is valid: against the 3.7 schemas, or against the profile's when written for the Mobilithek |
| **The generated model and the published crate** | That they are what the official schemas produce |

## Trusted

- The caller: its code, the limits it sets, the sink it writes to, and what it does with warnings.
- The Rust toolchain, the standard library and `quick-xml`.
- The pinned SHA-256 values of the schema and profile files, which are committed to the
  repository.
- The maintainer's machine and the CI that build and release the crate.

## In scope

- Any input to `v3::read`, `v3::read_with`, `v3::stream` and `v3::stream_with`, XML or JSON,
  whatever its size or content.
- Any value written with `v3::write`, `v3::to_string` and the writers of `v3::json` and
  `v3::json::mobilithek`, including text, identifiers, numbers, extended enumeration values and
  extension content that came from an untrusted source.
- The text of every `Error` and `Warning`, which callers log.
- The schema and profile files the generator reads.

## Out of scope

- **Whether a feed is authentic.** The crate does not know where bytes came from. Use TLS and
  whatever authentication the publisher offers.
- **Whether the data is true.** A well-formed document that says a road is open is read as saying
  so.
- **Uniqueness of identifiers** across a written document; the schema's identity constraints are
  not checked.
- **Transport.** Downloading, decompressing and time-outs are the caller's. A decompression bomb
  must be bounded where the decompression happens; the crate bounds only what it parses.
- **Total document size.** A whole read holds about 1.7 times the XML size in memory. A caller
  that cannot afford that for the feeds it reads should stream, or bound the input.
- **Side channels** such as timing.

## Threats

The identifiers are stable: an entry is never renumbered or reused. A threat that no longer
applies is marked `retired`, not removed. `Evidence` names test functions; a gate in the test
suite fails when one of them does not exist.

| Id | Threat | Status | Control | Evidence |
|---|---|---|---|---|
| T-01 | A document with extreme nesting, attribute counts or text lengths makes the reader use memory or time far beyond its size | mitigated | Limits on depth, attributes per element, namespace declarations in scope and token length, applied while reading and also to content that is skipped or kept raw; the parser's buffer is bounded per token | `tests/limits.rs::sr001_depth_limit_names_itself_and_can_be_raised` `tests/limits.rs::sr001_attribute_limit_names_itself_and_can_be_raised` `tests/limits.rs::sr001_text_limit_names_itself_and_can_be_raised` `tests/limits.rs::sr001_oversized_token_is_refused_before_it_is_buffered` `tests/limits.rs::sr001_namespace_declarations_in_scope_are_bounded` |
| T-02 | A document type declaration with internal or external entities makes the reader expand them or fetch a resource | mitigated | Any document type declaration is refused before content is read; only predefined entities and character references are decoded | `tests/limits.rs::sr003_document_type_declaration_is_refused_before_content` `tests/limits.rs::sr003_undeclared_entity_is_refused_by_name` |
| T-03 | A document with millions of deviations makes the warning list grow without bound | mitigated | The list is capped; further warnings are counted | `tests/limits.rs::sr004_warnings_are_capped_and_the_rest_is_counted` |
| T-04 | Prefix rebinding, look-alike namespaces or a forged type attribute make the reader attribute content to the wrong type, or drop it without telling | mitigated | Names are matched by namespace URI and local name; the two tolerated exceptions are exact and always reported; a type attribute counts only in the XML Schema instance namespace and only for a subtype of the declared type; everything skipped is reported | `tests/deviations.rs::sr005_prefix_rebound_to_a_foreign_namespace_is_not_standard_content` `tests/deviations.rs::sr005_type_attribute_outside_the_schema_instance_namespace_selects_nothing` `tests/deviations.rs::sr005_type_that_is_not_derived_from_the_declared_type_is_not_used` `tests/deviations.rs::sr005_near_miss_level_c_and_foreign_namespaces_are_foreign` `tests/deviations.rs::sr006_everything_skipped_is_counted` |
| T-05 | Control characters, terminal escapes or very long text in a document reach an error or warning and forge or flood the caller's log | mitigated | Quoted input, element names in paths and the parser's own messages are shortened and have control characters escaped | `tests/errors.rs::sr007_quoted_input_is_shortened_and_has_no_control_characters` `tests/errors.rs::sr007_element_names_in_the_path_are_made_safe_too` `tests/errors.rs::sr007_parser_messages_are_made_safe_too` |
| T-06 | An altered schema makes the generator emit a wrong or malicious model that is then published | mitigated | Every schema file is checked against a committed SHA-256 before it is read; identifiers are derived by a fixed rule and no schema text is copied into code; CI fails when the committed model differs from the generator's output | `xtask/src/main.rs::sr008_schema_that_fails_its_pin_is_refused` `xtask/src/main.rs::sr008_pin_file_rejects_paths_and_other_files` `xtask/src/main.rs::sr008_identifiers_are_always_valid` `xtask/src/main.rs::sr008_check_notices_any_difference` |
| T-07 | A large document makes the memory of a stream grow with the document although the caller chose streaming to prevent that | mitigated | A stream holds one record, the bounded parser buffer and the capped warning list, which the caller can empty | `tests/stream_memory.rs::stream_sr001_peak_memory_does_not_depend_on_the_number_of_records` `tests/stream.rs::stream_sr001_limits_apply_between_and_inside_records` |
| T-08 | A broken document makes a stream report the same failure for ever, so the caller's loop never ends | mitigated | After the first error and after the end, a stream yields nothing; every step consumes input or ends | `tests/stream.rs::stream_sr002_truncated_document_gives_the_records_before_the_cut_then_one_error_then_nothing` `tests/stream.rs::stream_sr002_finished_stream_stays_finished` |
| T-09 | Elements named like records, placed elsewhere or in foreign namespaces, make a stream deliver what a whole read would not treat as a record, or miss real records silently | mitigated | Records are found only along the generated route for the declared publication type; a publication that cannot hold the record type is an error or a warning, never an empty success | `tests/stream.rs::stream_sr003_elements_named_like_records_elsewhere_are_not_records` `tests/stream.rs::stream_sr003_record_in_another_datex_namespace_is_delivered_and_reported` `tests/stream.rs::root_publication_that_cannot_hold_the_record_type_fails_at_once` |
| T-10 | Markup in a text, an identifier or an extended enumeration value adds elements or attributes to a written document, or breaks it | mitigated | Every text and attribute value passes through one escaping routine; characters XML 1.0 cannot carry are an error; element, attribute and type names are constants | `tests/write.rs::write_sr001_markup_in_values_is_escaped_and_reads_back_identical` `tests/write.rs::write_sr001_characters_xml_cannot_carry_are_refused` |
| T-11 | Extension content, which is written as raw XML, breaks out of its element or brings a document type declaration or entity to the consumers of the feed | mitigated | Extension content is parsed before it is copied and refused unless it is well-formed, balanced, elements only at its top level, and free of document type declarations and custom entities; namespace bindings are written as checked attribute text | `tests/write.rs::write_sr002_extension_content_that_is_not_safe_is_refused` `tests/write.rs::write_sr002_well_formed_extension_content_survives` |
| T-12 | Data that lacks required content or breaks schema rules is written as if it were valid | mitigated | The writer fails on absent required content, list bounds and value rules; an independent validator checks what the tests write | `tests/write.rs::write_sr003_each_rule_is_named_in_the_error` `tests/write.rs::list_with_more_entries_than_allowed_is_refused` `tests/write.rs::write_sr003_publications_built_in_code_are_accepted_by_the_official_schema` |
| T-13 | A JSON document with extreme nesting, very long strings or numbers, or millions of deviations makes the reader use memory or time far beyond its size | mitigated | The XML limits apply to JSON: depth, token length and the warning cap, while reading and for skipped members | `tests/json.rs::json_sr001_limits_hold_while_reading` `tests/json.rs::json_sr001_limits_apply_to_skipped_content_and_warnings` |
| T-14 | A JSON document with a member twice, a member in both spellings, a number as text or a `null` makes the reader pick one meaning without telling | mitigated | The first value is kept and every other case is reported as a warning | `tests/json.rs::json_sr002_null_and_duplicate_members_are_reported` `tests/json.rs::json_sr002_number_as_text_and_both_spellings_are_reported` |
| T-15 | A text or extension content adds members to a written JSON document, or breaks it | mitigated | Every string passes through one escaping routine; extension content is written only when it is exactly one well-formed JSON object, and never when it was read from XML | `tests/json.rs::json_sr003_strings_are_escaped_and_read_back_identical` `tests/json.rs::json_sr003_extension_content_that_is_not_one_object_is_refused` `tests/json.rs::json_sr003_extension_content_does_not_cross_encodings` |
| T-16 | A price or a measurement changes its value on the way through JSON, so a driver is charged or told something else | mitigated | Decimals keep their digits and never pass through binary floating point; measurements are held in double precision and written as the shortest text that reads back to the same value; no process-wide JSON setting is involved, because there is no JSON dependency | `tests/json.rs::json_sr004_money_and_measurements_keep_their_exact_value` `tests/json.rs::json_sr004_json_support_adds_no_dependency` |
| T-17 | A publication written for the Mobilithek is rejected there, or carries content the profile does not allow | mitigated | The profile writer checks every member, enumeration value and required member against a table generated from the profile's schemas; an independent validator checks what the tests write against those schemas | `tests/json.rs::json_sr005_profile_refusals_name_the_place_the_rule_and_the_choices` `tests/json.rs::json_sr005_regulated_characteristics_the_profile_cannot_express_are_refused` `tests/json.rs::json_sr005_table_built_in_code_is_accepted_by_the_mobilithek_profile` |
| T-18 | An altered or changed profile makes the generator emit a profile table that lets invalid output through, or blocks valid output | mitigated | Every profile and JSON schema file is checked against a committed SHA-256 before it is read; the generator stops on any difference from 3.7 that its lists of known differences do not explain | `xtask/src/main.rs::sr008_schema_that_fails_its_pin_is_refused` `xtask/src/main.rs::sr006_unexplained_profile_difference_stops_the_generator` |
| T-19 | Text in a message container's exchange information (a supplier name, an address, a status description) adds elements to a written XML container, or a container missing required exchange information is written as if valid | mitigated | Containers are written by the same generated writers and the one escaping routine as publications, which refuse missing required members in every encoding; `xmllint` checks every container the tests write against the official Exchange 2020 schema | `tests/containers.rs::sr001_markup_in_exchange_text_reads_back_unchanged` `tests/containers.rs::sr002_missing_exchange_member_is_named_in_every_encoding` `tests/containers.rs::xml_container_is_valid_and_reads_back` |
| T-20 | A Mobilithek status delivery says it is complete when it is not, or states a time the producer never set, so consumers drop charging points or order messages wrongly | mitigated | `snapshot` and `delta` are two named functions, not a flag; both take the generation time from the caller and read no clock; the profile's container schema checks what they produce | `tests/json.rs::sr003_snapshot_and_delta_are_the_profile_sample_with_the_callers_time` `tests/json.rs::a_wrapped_container_can_be_changed` |
| T-21 | A price with more digits than usual is rounded, cut or padded when it is written, so a driver sees a price the operator did not set | mitigated | A decimal is written with exactly the digits it holds; the XML writer refuses what the schema's `AmountOfMoney` type refuses and names the type, its limits and the value | `tests/json.rs::sr005_prices_keep_their_digits_in_json_and_xml_refuses_what_its_schema_refuses` |
| T-22 | A test run without the schemas or a validator passes as if every written document had been checked, so the claim that the schemas accept the output goes out without evidence | mitigated | A skipped validation is printed in the normal output of the run; `DATEX2_REQUIRE_VALIDATORS=1`, set in CI and in the release job, turns it into a failure | `tests/containers.rs::xml_container_is_valid_and_reads_back` `tests/json.rs::sr003_snapshot_and_delta_are_the_profile_sample_with_the_callers_time` |
| T-23 | A document hides an unbounded amount of data in extension content or in front of the element that tells an untyped payload's kind, and the reader holds all of it | mitigated | The token length limit also bounds one extension member in JSON and the bytes kept while looking ahead | `tests/limits.rs::sr001_json_extension_content_is_bounded_by_the_text_limit` `tests/limits.rs::sr001_looking_ahead_for_the_payload_type_is_bounded` |
| T-24 | A second document or other content after the first is ignored, so the caller and another consumer of the same bytes see different data | mitigated | Both readers read on to the end of the input and fail on anything but white space, comments and processing instructions | `tests/encoding.rs::sr002_content_after_the_document_is_an_error_in_both_encodings` |
| T-25 | A coordinate moves, a date that does not exist is passed on, or a time zone is dropped without a word, so road users and drivers are told a place or a time the publisher did not send | mitigated | Double precision for every float of the schema; one validity rule for dates, times and offsets, applied when reading and when writing; a warning for each dropped zone and each completed time | `tests/feeds.rs::sr003_values_that_do_not_exist_are_refused_in_both_directions` `tests/feeds.rs::sr003_coordinates_keep_their_value_in_both_encodings` `tests/feeds.rs::sr003_dropped_time_zone_is_reported` `tests/feeds.rs::sr003_time_of_day_without_seconds_is_read_and_reported` |
| T-26 | A tolerance for deviating feeds puts content in the wrong place, such as an address on another location | mitigated | A deviation is read as something else only when exactly one reading is possible, never replaces a value that is there, and is always reported | `tests/feeds.rs::sr004_address_beside_the_point_is_joined_into_it` `tests/feeds.rs::sr004_joining_never_replaces_an_address` `tests/feeds.rs::sr004_member_without_prefix_is_read_and_reported` |
| T-27 | A status goes to the Mobilithek without its container, or a table inside one, and the delivery is dropped there | mitigated | The profile writer refuses both before it writes a byte and names the right form | `tests/json.rs::sr006_mobilithek_refuses_the_wrong_delivery_before_it_writes` |
| T-28 | The last block of output is not handed over, or the sink's error is lost, and a cut document is taken for a complete one | mitigated | Every write ends by handing over the last block and flushing, and returns the sink's error | `tests/write.rs::sr009_every_error_of_the_sink_is_returned` |
| T-29 | The comparison of a status with its table reports nothing although it compared nothing, or takes quadratic time on a national feed | mitigated | Any other pair of publications is an error, a reference without an id is a finding, and objects are looked up by hash | `tests/status_check.rs::sr007_reference_without_id_and_wrong_publications_are_reported` `tests/status_check.rs::sr007_two_hundred_thousand_points_are_compared_quickly` |

Beyond the tests, four fuzz targets (`read`, `stream`, `roundtrip`, `json`) assert that no input
makes the crate crash, hang or return unsafe text, and that whatever a writer accepts reads back
as the same value.

## Limits of the controls

- **T-01 bounds a token, not a document.** A document of many small elements is read in full by
  `v3::read`. Its memory is proportional to its size.
- **T-04 tolerates on purpose.** A known element in another DATEX II namespace is accepted and
  reported. A caller that needs strictness should treat `WrongNamespace` and `LevelCNamespace`
  warnings as failures.
- **T-12 does not cover identity constraints.** Two objects with the same identifier are written.
- **T-17 covers the profile's revision 2.** A later revision is a new pinned file set; until the
  generator is run on it, its differences are unknown to the writer.
- **T-20 cannot see the table.** Whether a snapshot really holds every point, and whether a
  status refers to objects and versions the table publication contains, takes both documents:
  `v3::check_status` compares them, and calling it is the producer's to do.
- **T-26 depends on what feeds do today.** A caller that needs strictness should treat `Repaired`
  and `Joined` warnings as failures.
- **Warnings are advice.** The controls of T-04 report; acting on the report is the caller's.

## Non-goals

- Authenticating or signing documents.
- Sandboxing the caller, or protecting against a caller that sets limits too high.
- Validating a document against the schema on reading. The reader is tolerant by design; the
  writer is the strict side.

## Reporting

Please report a suspected vulnerability privately; see `SECURITY.md` in the repository.
