# jsonslice

An immutable JSON DOM in a single allocation. Borrow any subtree without copying. Built with safe Rust, `core` and `alloc`.

~~~rust
let doc = jsonslice::parse(r#"{"users":[{"name":"Conrad"}]}"#).unwrap();
let user = doc.root().get("users").unwrap().at(0).unwrap();
assert_eq!(user.get("name").unwrap().as_str(), Some("Conrad"));
let detached = user.to_document();
drop(doc);
assert_eq!(detached.root().get("name").unwrap().as_str(), Some("Conrad"));
~~~

## Construction

The parser consumes a UTF-8 input once, appending decoded keys and values in source order to one Vec. The other Vec holds unsigned LEB128 lengths, with a three-bit tag in the low bits for values. Each open container saves the enclosing frame as two backwards-readable distances and a kind byte on that same scratch stack. Closing it converts its pending lengths to offsets, discards those lengths and restores the parent. Parsing is iterative. When padding unsigned integers saves space, the parser expands their payload backwards in place. Growing either Vec can still copy bytes.

## Private layout

The final byte of a document holds the root tag. A borrowed Value carries the tag separately from its payload slice, so a child needs no local header. Detaching a subtree copies the payload and writes its tag once. All integers in the finished representation are little endian.

| Tag | Payload |
|---|---|
| 0, 1, 2 | Null, false, true, all empty |
| 3 | Original number text for negatives, fractional or exponent notation and integers above u64 |
| 4 | Decoded UTF-8 |
| 5, 6 | Array, object |
| 7 | Unsigned little-endian integer, minimal (empty for zero) except in padded arrays |

Objects with at least 32 keys set bit 7 of the descriptor. Clear that bit before reading the count width. Their index sits between the value ends and count. Array flags are unchanged.

* Objects with 32–4095 members store one fingerprint byte per key. Lookup checks decoded key bytes for each candidate.
* Objects with 4096 or more members store zero-based entry numbers sorted by decoded key bytes, breaking ties by input position. Each number uses the minimum whole bytes needed for the largest entry number. An iterative MSD radix sort reuses the pending lengths buffer to partition entries by key byte. Small buckets use comparison sorting and identical keys are ordered by entry number. Binary search takes O(log n) key comparisons for the first or last match. Finding all k matches takes two binary searches and O(k) iteration. Comparisons can read a long common prefix.

Empty containers have no bytes. Otherwise read the last byte of the container first.

* For a general container, the descriptor is (count_width - 1) << 3 OR (entry_width - 1). The preceding count gives the number of elements or pairs. Before the count are the tagged value ends, each (end << 3) OR tag. Objects additionally have a table of untagged key ends immediately before the value table, using the same width. Everything before the tables is payload. All offsets are relative to its start. Each key starts at the previous value end, or zero.
* Array descriptors 192–255 encode a pair. Bits 3–5 hold the first tag and bits 0–2 the second. Read a backwards unsigned LEB128 immediately before the descriptor. Its low bit selects the shorter child (0 for left, 1 for right), and the remaining bits give that child’s byte length. The rest of the payload belongs to the other child.
* Array descriptors 128–135 encode a singleton with the child tag in the low bits. Its payload is the entire preceding slice.
* Array descriptors 64–127 share a tag in bits 0–2 and stride in bits 3–5. For a nonzero stride, dividing the payload length by the stride gives the count. With zero stride only the count precedes the descriptor. The elements share a tag and width of at most seven bytes. Descriptor 136 extends this layout to eight-byte unsigned integers.

Array access is constant time. Object lookup compares decoded keys. `get` returns the first match, `get_last` returns the last and `get_all` iterates over every match in input order without allocating. Object iteration preserves order and duplicate keys. Safe string access rechecks UTF-8. Isolated surrogate escapes are rejected. This prototype has no external binary loader, async interface, serializer or configurable memory limits. Do not rely on binary stability.

~~~rust
let doc = jsonslice::parse(r#"{"tag":"a","id":1,"\u0074ag":"b"}"#).unwrap();
let root = doc.root();
assert_eq!(root.get("tag").unwrap().as_str(), Some("a"));
assert_eq!(root.get_last("tag").unwrap().as_str(), Some("b"));
assert!(root.get_all("tag").map(|v| v.as_str().unwrap()).eq(["a", "b"]));
~~~

## Reproduce

Run cargo test --release and cargo run --release --example space. The example prints byte counts. The parser reserves input.len() bytes for output and calls shrink_to_fit() after encoding. Combined capacity sums both buffers immediately before shrinking, while capacity reports the retained allocation. It excludes input, allocator overhead, temporary allocations during reallocation and the rest of the process.

A useful stress case is alternating 1 and 0. For arrays of three or more unsigned integers with different widths, the encoder compares padding to the widest element against storing an offset table. A million alternating digits use a million payload bytes, one array descriptor and one root tag.


## Array access

Keep the result of as_array() for repeated lookups. It caches the layout, including a pair split, a uniform stride or the start and width of the index. The forward iterator specialises fold by width. The value predicates is_null, is_boolean, is_number, is_string, is_array and is_object compare tags directly without decoding the payload.

## Tests and benchmarks

The in-place index sort uses `slice::as_chunks_mut` (Rust 1.88 or newer). Run `cargo test --locked` to exercise the parser and DOM. Run `cargo run --release --example space` to inspect buffer sizes. The [array benchmark](benchmarks/arrays/README.md) compares random access and iteration with sonny-jim and serde_json.
