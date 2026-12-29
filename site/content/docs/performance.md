+++
title = "Measurements"
description = "datex2 measured on real feeds: 225 MB/s reading XML, 150 MB/s reading JSON, 6 MB of memory to stream a 189 MB file, 15 s clean build."
weight = 110

[extra]
seo_title = "DATEX II parsing speed and memory in Rust"
+++

All figures: Apple M4 Pro, Rust 1.100, release build, one core, version 0.4.0, on
2026-12-29; the median of five runs. The input is the Dutch NDW roadworks and events feed, 189 MB of XML with
13,140 situations, unless stated.

| What | Result |
|---|---|
| Reading the whole file (`v3::read`) | 0.84 s, about 225 MB/s; 312 MB peak memory |
| Reading a 56 MB measured-data file | 0.30 s, about 188 MB/s; 71 MB peak memory |
| Streaming the file situation by situation (`v3::stream`) | 0.9 s; **6 MB** peak memory |
| Writing the publication back (`v3::to_string`, 185 MB) | 0.39 s, about 475 MB/s |
| Reading the same situations as 3.7 JSON (124 MB) | 0.81 s, about 150 MB/s; 294 MB peak memory |
| Streaming the same JSON situation by situation | 1.0 s; **6 MB** peak memory |
| Writing them as 3.7 JSON (`json::write`, 124 MB) | 0.45 s, about 275 MB/s |
| Reading the largest Mobilithek feed in the corpus (5.5 MB of AFIR JSON) | 0.08 s |
| Clean debug build of the crate | 15 s |
| Clean release build | 28 s |

Speeds are measured inside the process, on a document already in memory. The streaming times and
all memory figures are those of a whole program that reads the file.

For the JSON figures the feed's national extension content was removed first: it is XML, and
[stays XML](@/docs/json.md#extension-content-stays-in-its-encoding).

## Reproducing them

```sh
cargo build --release --examples
/usr/bin/time -l target/release/examples/inspect big.xml     # whole read
/usr/bin/time -l target/release/examples/stream              # reads ./roadworks.xml
target/release/examples/rewrite --json big.xml > big.json    # 3.7 JSON of the same data
/usr/bin/time -l target/release/examples/inspect big.json    # whole JSON read
```

`/usr/bin/time -l` is the macOS form; on Linux use `/usr/bin/time -v`.

## Why streaming memory is flat

A stream reads one record with the ordinary reader and hands it over. Between records it keeps
the parser's buffer, which is bounded by `Limits::max_text_len`, and the capped warning list.
A test with a counting allocator checks, for XML and for JSON, that peak heap use is the same for
200 and for 20,000 records.
