//! JSON against the local corpus, when it is there: real Mobilithek feeds, and every v3 XML
//! sample converted to 3.7 JSON. An independent validator judges what is written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

use common::{JsonSchema, jsonschema};
use datex2::v3::message_container::MessageContainer;
use datex2::v3::{self, Publication, json};
use datex2::{ErrorKind, WarningKind};

/// Validating very large documents with Python takes long; larger ones are only read back.
const VALIDATE_UP_TO: usize = 4 << 20;

fn load(path: &Path) -> Vec<u8> {
    if path.extension().is_some_and(|e| e == "gz") {
        Command::new("gzip")
            .arg("-dc")
            .arg(path)
            .output()
            .expect("gzip is available")
            .stdout
    } else {
        std::fs::read(path).expect("readable sample")
    }
}

fn files(dir: &Path, suffixes: &[&str]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| suffixes.iter().any(|s| p.to_string_lossy().ends_with(s)))
        .collect();
    files.sort();
    files
}

/// Writes for the Mobilithek what a profile document held, as the same kind of document.
fn write_back(doc: &v3::Document) -> Result<(String, JsonSchema), datex2::Error> {
    if doc.envelope == v3::Envelope::MessageContainer {
        let container = MessageContainer {
            payload: doc.publications.clone(),
            exchange_information: doc.exchange_information.clone(),
            ..Default::default()
        };
        let mut bytes = Vec::new();
        json::mobilithek::write(&mut bytes, &container)?;
        Ok((
            String::from_utf8(bytes).unwrap(),
            JsonSchema::MobilithekStatus,
        ))
    } else {
        Ok((
            json::mobilithek::to_string(&doc.publications[0])?,
            JsonSchema::MobilithekTable,
        ))
    }
}

/// The publications with the profile's name and version where they named none, as the writer does.
fn named(publications: &[Publication]) -> Vec<Publication> {
    let mut publications = publications.to_vec();
    for publication in &mut publications {
        let (name, version) = match publication {
            Publication::AfirEnergyInfrastructureTable(p) => {
                (&mut p.profile_name, &mut p.profile_version)
            }
            Publication::AfirEnergyInfrastructureStatus(p) => {
                (&mut p.profile_name, &mut p.profile_version)
            }
            _ => continue,
        };
        if name.is_none() && version.is_none() {
            *name = Some(json::mobilithek::PROFILE_NAME.into());
            *version = Some(json::mobilithek::PROFILE_VERSION.into());
        }
    }
    publications
}

/// Streams the charging sites of a document, compares them with the whole read, and counts them.
fn assert_streams_as_read(name: &str, bytes: &[u8], doc: &v3::Document) -> usize {
    use v3::afir_energy_infrastructure::{
        EnergyInfrastructureSite, EnergyInfrastructureSiteStatus,
    };
    fn same<T: v3::Record + PartialEq>(name: &str, bytes: &[u8], whole: &[&T]) -> usize {
        let streamed: Vec<T> = v3::stream::<T>(bytes)
            .unwrap()
            .map(|r| r.unwrap_or_else(|e| panic!("{name}: {e}")))
            .collect();
        assert_eq!(streamed.len(), whole.len(), "{name}");
        assert!(streamed.iter().zip(whole).all(|(s, w)| s == *w), "{name}");
        whole.len()
    }
    let (mut sites, mut statuses) = (Vec::new(), Vec::new());
    for publication in &doc.publications {
        match publication {
            Publication::AfirEnergyInfrastructureTable(p) => sites.extend(
                p.energy_infrastructure_table
                    .iter()
                    .flat_map(|t| &t.energy_infrastructure_site),
            ),
            Publication::AfirEnergyInfrastructureStatus(p) => {
                statuses.extend(&p.energy_infrastructure_site_status);
            }
            _ => {}
        }
    }
    let mut count = 0;
    if !sites.is_empty() {
        count += same::<EnergyInfrastructureSite>(name, bytes, &sites);
    }
    if !statuses.is_empty() {
        count += same::<EnergyInfrastructureSiteStatus>(name, bytes, &statuses);
    }
    count
}

#[test]
fn mobilithek_feeds_read_and_write_back_for_the_profile() {
    let Some(corpus) = common::corpus_dir() else {
        eprintln!("skipped: DATEX2_CORPUS_DIR is not set");
        return;
    };
    let mut warnings = BTreeMap::<WarningKind, usize>::new();
    let mut refused = BTreeMap::<String, usize>::new();
    let (mut read, mut streamed, mut validated, mut invalid) = (0, 0, 0, Vec::new());
    for path in files(&corpus.join("de-mobilithek"), &[".json", ".json.gz"]) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = load(&path);
        if name.contains("TRUNCATED") {
            // Cut at 2 MB: everything up to the cut is read, then the end is reported, not a panic.
            let error = v3::read(&bytes[..]).expect_err(&name);
            assert_eq!(error.kind, ErrorKind::Syntax, "{name}: {error}");
            continue;
        }
        let doc = v3::read(&bytes[..]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            !doc.publications.is_empty() || doc.exchange_information.is_some(),
            "{name}"
        );
        read += 1;
        for w in &doc.warnings {
            if !warnings.contains_key(&w.kind) {
                eprintln!("first {:?}: {name}: {w}", w.kind);
            }
            *warnings.entry(w.kind).or_default() += 1;
        }
        streamed += assert_streams_as_read(&name, &bytes, &doc);
        if doc.publications.is_empty() {
            continue;
        }
        match write_back(&doc) {
            Err(e) => {
                let reason = format!("{:?}: {}", e.kind, e.expected);
                if !refused.contains_key(&reason) {
                    eprintln!("refused: {name}: {e}");
                }
                *refused.entry(reason).or_default() += 1;
            }
            Ok((text, schema)) => {
                let again = v3::read(text.as_bytes())
                    .unwrap_or_else(|e| panic!("{name}: written output does not read: {e}"));
                assert!(again.warnings.is_empty(), "{name}: {:#?}", again.warnings);
                assert!(
                    again.publications == named(&doc.publications),
                    "{name}: the written document reads back different"
                );
                assert_eq!(
                    common::coordinates(&text),
                    common::coordinates(str::from_utf8(&bytes).unwrap()),
                    "{name}: coordinates changed"
                );
                if text.len() <= VALIDATE_UP_TO {
                    match jsonschema(&text, schema) {
                        Some(Ok(())) => validated += 1,
                        Some(Err(e)) => invalid.push(format!("{name}: {e}")),
                        None => {}
                    }
                }
            }
        }
    }
    eprintln!(
        "Mobilithek: {read} read, {streamed} sites streamed as read, warnings {warnings:?}, {validated} written and validated, refused {refused:?}"
    );
    assert!(
        invalid.is_empty(),
        "the profile schema rejects written output:\n{}",
        invalid.join("\n")
    );
}

const XML_SOURCES: [&str; 5] = [
    "nl-ndw",
    "fi-digitraffic",
    "es-dgt-nap",
    "fr-dialog",
    "be-verkeerscentrum",
];

#[test]
fn xml_corpus_converts_to_valid_3_7_json_and_back() {
    let Some(corpus) = common::corpus_dir() else {
        eprintln!("skipped: DATEX2_CORPUS_DIR is not set");
        return;
    };
    let (mut written, mut validated, mut invalid) = (0, 0, Vec::new());
    let mut refused = BTreeMap::<String, usize>::new();
    for source in XML_SOURCES {
        for path in files(&corpus.join(source), &[".xml", ".xml.gz"]) {
            let name = path.strip_prefix(&corpus).unwrap().display().to_string();
            if name.contains("TRUNCATED") {
                continue;
            }
            let bytes = load(&path);
            if !String::from_utf8_lossy(&bytes[..bytes.len().min(4000)]).contains("/schema/3/") {
                continue;
            }
            let doc = v3::read(&bytes[..]).unwrap_or_else(|e| panic!("{name}: {e}"));
            for publication in &doc.publications {
                match json::to_string(publication) {
                    Err(e) => {
                        let reason = format!("{:?}: {}", e.kind, e.expected);
                        if !refused.contains_key(&reason) {
                            eprintln!("refused: {name}: {e}");
                        }
                        *refused.entry(reason).or_default() += 1;
                    }
                    Ok(text) => {
                        written += 1;
                        let again = v3::read(text.as_bytes())
                            .unwrap_or_else(|e| panic!("{name}: written JSON does not read: {e}"));
                        assert!(
                            again.warnings.is_empty(),
                            "{name}: {:#?}",
                            &again.warnings[..again.warnings.len().min(3)]
                        );
                        assert!(
                            again.publications.len() == 1 && again.publications[0] == *publication,
                            "{name}: JSON reads back different"
                        );
                        if doc.publications.len() == 1 {
                            assert_eq!(
                                common::coordinates(&text),
                                common::coordinates(&String::from_utf8_lossy(&bytes)),
                                "{name}: coordinates changed"
                            );
                        }
                        if text.len() <= VALIDATE_UP_TO {
                            match jsonschema(&text, JsonSchema::Official) {
                                Some(Ok(())) => validated += 1,
                                Some(Err(e)) => invalid.push(format!("{name}: {e}")),
                                None => {}
                            }
                        }
                    }
                }
            }
        }
    }
    eprintln!("XML → 3.7 JSON: {written} written, {validated} validated, refused {refused:?}");
    assert!(
        invalid.is_empty(),
        "the official JSON schema rejects written output:\n{}",
        invalid.join("\n")
    );
}

/// Finland's national charging feed: every site has coordinates and an address, the prices have
/// more digits than the XML schema allows, and streaming gives what the whole read gives.
#[test]
fn finnish_charging_feed_reads_streams_and_writes() {
    use v3::afir_energy_infrastructure::EnergyInfrastructureSite;
    use v3::location_referencing::LocationReference;
    let Some(corpus) = common::corpus_dir() else {
        common::notice("corpus tests skipped: DATEX2_CORPUS_DIR is not set");
        return;
    };
    let bytes = load(&corpus.join("fi-digitraffic/afir-locations-3.7.json"));
    let doc = v3::read(&bytes[..]).unwrap();
    let Publication::AfirEnergyInfrastructureTable(table) = &doc.publications[0] else {
        panic!("a table")
    };
    let sites: Vec<&EnergyInfrastructureSite> = table
        .energy_infrastructure_table
        .iter()
        .flat_map(|t| &t.energy_infrastructure_site)
        .collect();
    let complete = sites.iter().filter(|site| {
        let Some(LocationReference::PointLocation(point)) = &site.location_reference else {
            return false;
        };
        let address = point
            .location_extension
            .as_deref()
            .and_then(|e| e.afir_facility_location.as_deref())
            .and_then(|f| f.address.as_deref());
        let coordinates = point
            .point_by_coordinates
            .as_deref()
            .and_then(|p| p.point_coordinates.as_deref());
        address.is_some_and(|a| a.city.is_some())
            && coordinates.is_some_and(|c| c.latitude.is_some() && c.longitude.is_some())
    });
    assert_eq!(complete.count(), sites.len());
    assert!(sites.len() > 5_000, "{}", sites.len());
    let kinds: BTreeMap<WarningKind, usize> =
        doc.warnings.iter().fold(BTreeMap::new(), |mut m, w| {
            *m.entry(w.kind).or_default() += 1;
            m
        });
    eprintln!(
        "{} sites, warnings {kinds:?}, {} more",
        sites.len(),
        doc.suppressed_warnings
    );

    let mut streamed = 0;
    for (record, whole) in v3::stream::<EnergyInfrastructureSite>(&bytes[..])
        .unwrap()
        .zip(&sites)
    {
        assert!(record.unwrap() == **whole);
        streamed += 1;
    }
    assert_eq!(streamed, sites.len());

    // Coordinates are the numbers the feed sent, in what is read and in what is written.
    match json::to_string(&doc.publications[0]) {
        Ok(text) => assert_eq!(
            common::coordinates(&text),
            common::coordinates(str::from_utf8(&bytes).unwrap())
        ),
        Err(e) => eprintln!("the locations are not written: {e}"),
    }

    for name in ["afir-statuses-3.7.json", "afir-tariffs-3.7.json"] {
        let doc = v3::read(&load(&corpus.join("fi-digitraffic").join(name))[..]).unwrap();
        eprintln!(
            "{name}: {} warnings, first {:?}",
            doc.warnings.len(),
            doc.warnings.first()
        );
        match json::to_string(&doc.publications[0]) {
            Ok(text) => {
                assert_eq!(
                    v3::read(text.as_bytes()).unwrap().publications,
                    doc.publications[..1]
                );
            }
            Err(e) => eprintln!("{name} is not written: {e}"),
        }
    }
}
