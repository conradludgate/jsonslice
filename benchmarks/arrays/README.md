# Array lookup comparison

Run python3 report.py to read the supplied CSVs. Run ./run.sh on Linux to fetch the pinned sonny-jim, rebuild and replace both CSVs. CPU defaults to 2. The repository root contains the updated crate. The baseline subdirectory contains the previous fingerprint-enabled crate with a distinct package name. All four versions run in the same Rust 1.88 release binary on a single virtual CPU. The previous and updated crates use the same encoder.

Queries use the same deterministic pseudorandom indices for each implementation. Each array repeats either [1,2,3,4] or [1,null,"abc",true]. Each test has four warmup batches and 32 measured batches per run, rotating order. The report pools both runs and shows median batch averages in ns per operation and previous/new speedup. Parsing, query generation and correctness checks are outside the timer.

* index retrieves a borrowed view or reference and passes it through black_box. The reference-based APIs can return an address without reading the element, while jsonslice constructs a bounded slice and a tag.
* null uses the previous kind match, the new is_null predicate, sonny-jim kind match and serde_json is_null. Random tests use 131072 queries per batch. Every query is checked against the known pattern. A uniform jsonslice array has one shared tag, so checking for null needs no element payload read.
* scan counts nulls over a full iterator using map and sum. Each batch visits at least 131072 elements. Results are per element. The new iterator dispatches once per forward fold. Individual next and next_back calls still use get.

These figures describe hot repeated workloads on synthetic data. The controls include different representations and compiler optimisations. Sub-nanosecond averages measure pipelined throughput, not isolated latency. All four changes are measured together.
