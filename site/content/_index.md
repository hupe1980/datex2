+++
title = "datex2"
description = "Read, stream and write DATEX II v3 road traffic data in Rust, XML and JSON, with AFIR charging data for the Mobilithek. Tolerant reader, strict writer."
template = "index.html"
+++

```rust,no_run
use datex2::v3::{self, Publication};
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = BufReader::new(File::open("incidents.xml")?);
    let doc = v3::read(file)?;

    for publication in &doc.publications {
        if let Publication::Situation(p) = publication {
            println!("{} situations", p.situation.len());
        }
    }
    for warning in &doc.warnings {
        eprintln!("{warning}"); // what was tolerated, and where
    }
    Ok(())
}
```
