//! Prints what a DATEX II v3 file contains, XML or JSON, and every deviation the reader tolerated.
//!
//! ```text
//! cargo run --release --example inspect -- incidents.xml
//! cargo run --release --example inspect -- charging-points.json
//! gzip -dc incidents.xml.gz | cargo run --release --example inspect
//! ```

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};

use datex2::v3;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1);
    let input: Box<dyn BufRead> = match &path {
        Some(path) => Box::new(BufReader::new(std::fs::File::open(path)?)),
        None => Box::new(BufReader::new(std::io::stdin())),
    };
    let doc = v3::read(input)?;

    println!(
        "{:?}, envelope: {:?}{}",
        doc.encoding,
        doc.envelope,
        if doc.soap { " in SOAP" } else { "" }
    );
    for publication in &doc.publications {
        let time = publication.publication_time().map(ToString::to_string);
        println!(
            "{}, published {}",
            publication.type_name(),
            time.as_deref().unwrap_or("at an unknown time")
        );
    }

    let mut by_kind = BTreeMap::new();
    for warning in &doc.warnings {
        *by_kind.entry(warning.kind).or_insert(0usize) += 1;
    }
    for (kind, count) in &by_kind {
        let first = doc
            .warnings
            .iter()
            .find(|w| w.kind == *kind)
            .expect("counted above");
        println!("{count:>6} × {kind:?}, first: {first}");
    }
    if doc.suppressed_warnings > 0 {
        println!("{:>6} further warnings not kept", doc.suppressed_warnings);
    }
    Ok(())
}
