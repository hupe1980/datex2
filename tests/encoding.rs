//! One call for XML and JSON: which it is, how a document may start and how it must end.

mod common;

use common::afir::{container, status, table_for_3_7};
use common::*;
use datex2::v3::exchange_information::ProtocolTypeEnum;
use datex2::v3::situation::Situation;
use datex2::v3::{self, Encoding, Publication, json};
use datex2::{ErrorKind, WarningKind};

fn situation() -> Publication {
    read(FIXTURE).publications.remove(0)
}

#[test]
fn the_same_call_reads_xml_and_json_and_says_which_it_was() {
    let publication = situation();
    let xml = v3::to_string(&publication).unwrap();
    let text = json::to_string(&publication).unwrap();
    for (document, encoding) in [(&xml, Encoding::Xml), (&text, Encoding::Json)] {
        let doc = v3::read(document.as_bytes()).unwrap();
        assert_eq!(doc.encoding, encoding);
        assert_eq!(doc.publications, std::slice::from_ref(&publication));
        assert_eq!(doc.warnings, []);

        let mut stream = v3::stream::<Situation>(document.as_bytes()).unwrap();
        assert_eq!(stream.encoding(), encoding);
        let streamed: Vec<Situation> = stream.by_ref().map(Result::unwrap).collect();
        let Publication::Situation(p) = &publication else {
            unreachable!()
        };
        assert_eq!(streamed, p.situation);
    }
}

#[test]
fn byte_order_mark_and_leading_space_are_passed_over() {
    let publication = situation();
    for document in [
        // An XML declaration must come first; a document without one may have space before it.
        FIXTURE[FIXTURE.find("<d2:payload").unwrap()..].to_owned(),
        json::to_string(&publication).unwrap(),
    ] {
        for start in ["\u{feff}", "\r\n  ", "\u{feff}\n"] {
            let doc = v3::read(format!("{start}{document}").as_bytes())
                .unwrap_or_else(|e| panic!("{start:?}: {e}"));
            assert_eq!(
                doc.publications,
                std::slice::from_ref(&publication),
                "{start:?}"
            );
        }
    }
}

#[test]
fn input_that_is_neither_says_what_it_is() {
    for (input, kind, part) in [
        (&b""[..], ErrorKind::Syntax, "end of the input"),
        (b"  \n", ErrorKind::Syntax, "end of the input"),
        (
            b"\x1f\x8b\x08\0\0\0",
            ErrorKind::UnsupportedEncoding,
            "gzip",
        ),
        (b"[1, 2]", ErrorKind::NotDatex2, "object"),
        (
            b"{\"type\": \"FeatureCollection\"}",
            ErrorKind::NotDatex2,
            "payload",
        ),
        (b"<html><body/></html>", ErrorKind::NotDatex2, "html"),
    ] {
        let e = v3::read(input).unwrap_err();
        assert_eq!(e.kind, kind, "{e}");
        assert!(e.to_string().contains(part), "{part} not in: {e}");
    }
}

/// one-reader/SR-002: what follows the document is not ignored.
#[test]
fn sr002_content_after_the_document_is_an_error_in_both_encodings() {
    let publication = situation();
    let xml = v3::to_string(&publication).unwrap();
    let body = &xml[xml.find("<d2:payload").unwrap()..];
    let text = json::to_string(&publication).unwrap();
    for (document, junk) in [
        (&xml, body),
        (&xml, "<a/>"),
        (&xml, "text"),
        (&xml, "</a>"),
        (&text, &text[..]),
        (&text, "}"),
        (&text, ","),
        (&text, "x"),
    ] {
        let both = format!("{document}\n{junk}");
        let e = v3::read(both.as_bytes()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Syntax, "{junk:.20}: {e}");
        assert!(e.offset >= document.len() as u64, "{junk:.20}: {e}");
        // A stream delivers the records first and the error last.
        let items: Vec<_> = v3::stream::<Situation>(both.as_bytes()).unwrap().collect();
        assert!(items.len() >= 2 && items[..items.len() - 1].iter().all(Result::is_ok));
        assert_eq!(
            items.last().unwrap().as_ref().unwrap_err().kind,
            ErrorKind::Syntax
        );
    }
    for end in ["\n", "<!-- end -->\n", "<?end?>"] {
        assert!(v3::read(format!("{xml}{end}").as_bytes()).is_ok(), "{end}");
    }
    assert!(v3::read(format!("{text}\r\n\t ").as_bytes()).is_ok());
}

/// The exchange information may stand before or after the payload.
#[test]
fn order_inside_a_json_container_does_not_matter() {
    let container = container(ProtocolTypeEnum::SnapshotPush);
    let text = json::to_string(&container).unwrap();
    let value: serde_free::Members = serde_free::members(&text);
    let swapped = format!(
        "{{\"messageContainer\":{{{},{}}}}}",
        value.exchange_information, value.payload
    );
    let payload_first = format!(
        "{{\"messageContainer\":{{{},{}}}}}",
        value.payload, value.exchange_information
    );
    for document in [swapped, payload_first] {
        let doc = v3::read(document.as_bytes()).unwrap_or_else(|e| panic!("{e}\n{document}"));
        assert_eq!(doc.publications, container.payload);
        assert_eq!(doc.exchange_information, container.exchange_information);
        assert_eq!(doc.warnings, []);

        let mut stream =
            v3::stream::<v3::afir_energy_infrastructure::EnergyInfrastructureSiteStatus>(
                document.as_bytes(),
            )
            .unwrap();
        assert_eq!(stream.by_ref().map(Result::unwrap).count(), 1);
        assert_eq!(
            stream.exchange_information(),
            container.exchange_information.as_deref()
        );
    }
}

/// Splits the writer's own output into its two members, without a JSON library.
mod serde_free {
    pub struct Members {
        pub payload: String,
        pub exchange_information: String,
    }

    pub fn members(text: &str) -> Members {
        let inner = text
            .strip_prefix("{\"messageContainer\":{")
            .and_then(|t| t.strip_suffix("}}"))
            .expect("the writer's form");
        let at = inner.find("\"exchangeInformation\"").expect("a member");
        let (one, two) = inner.split_at(at);
        if one.is_empty() {
            let at = two.find(",\"payload\"").expect("a member");
            Members {
                payload: two[at + 1..].to_owned(),
                exchange_information: two[..at].to_owned(),
            }
        } else {
            Members {
                payload: one.trim_end_matches(',').to_owned(),
                exchange_information: two.to_owned(),
            }
        }
    }
}

#[test]
fn json_records_stream_as_the_whole_read_gives_them() {
    use v3::afir_energy_infrastructure as aegi;
    let text = json::to_string(&table_for_3_7()).unwrap();
    let Publication::AfirEnergyInfrastructureTable(table) = table_for_3_7() else {
        unreachable!()
    };
    let sites = &table.energy_infrastructure_table[0].energy_infrastructure_site;
    let streamed: Vec<aegi::EnergyInfrastructureSite> = v3::stream(text.as_bytes())
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(&streamed, sites);
    let stations: Vec<aegi::EnergyInfrastructureStation> = v3::stream(text.as_bytes())
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(stations, sites[0].energy_infrastructure_station);

    // A publication without such records fails at once, as in XML.
    let e = v3::stream::<Situation>(text.as_bytes()).unwrap_err();
    assert_eq!(e.kind, ErrorKind::UnexpectedPublication, "{e}");
    // The profile's spelling streams too.
    let profile = json::mobilithek::to_string(&common::afir::table()).unwrap();
    let mut stream = v3::stream::<aegi::EnergyInfrastructureStation>(profile.as_bytes()).unwrap();
    assert_eq!(stream.by_ref().map(Result::unwrap).count(), 1);
    assert_eq!(stream.take_warnings(), []);
}

#[test]
fn truncated_json_gives_the_records_before_the_cut_then_one_error() {
    let mut text = json::to_string(&status()).unwrap();
    let record = text.find("\"energyInfrastructureSiteStatus\":[").unwrap() + 34;
    let end = text.rfind("]}}}").or_else(|| text.rfind("]}}")).unwrap();
    let site = text[record..end].to_owned();
    text.truncate(record);
    text.push_str(&format!("{site},{site},{}", &site[..site.len() / 2]));
    let mut stream = v3::stream::<v3::afir_energy_infrastructure::EnergyInfrastructureSiteStatus>(
        text.as_bytes(),
    )
    .unwrap();
    assert!(stream.next().unwrap().is_ok());
    assert!(stream.next().unwrap().is_ok());
    assert_eq!(stream.next().unwrap().unwrap_err().kind, ErrorKind::Syntax);
    assert!(stream.next().is_none());
    assert!(stream.next().is_none());
}

#[test]
fn a_repeated_member_on_the_way_to_the_records_is_reported() {
    let text = json::to_string(&situation()).unwrap();
    let doubled = text.replacen("\"situation\":[", "\"situation\":[],\"situation\":[", 1);
    assert_ne!(text, doubled);
    let mut stream = v3::stream::<Situation>(doubled.as_bytes()).unwrap();
    assert_eq!(stream.by_ref().map(Result::unwrap).count(), 0);
    let warnings = stream.take_warnings();
    assert!(
        warnings.iter().any(|w| w.kind == WarningKind::Repeated),
        "{warnings:?}"
    );
    let doc = v3::read(doubled.as_bytes()).unwrap();
    assert!(kinds(&doc).contains(&WarningKind::Repeated));
}
