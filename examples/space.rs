fn main() {
    for (name, s) in [
        ("mixed digits", format!("[{}1,0]", "1,0,".repeat(499999))),
        (
            "bools",
            format!("[{}false,true]", "false,true,".repeat(499999)),
        ),
        ("nulls", format!("[{}null]", "null,".repeat(999999))),
        ("ones", format!("[{}1]", "1,".repeat(999999))),
        (
            "deep",
            format!("{}0{}", "[".repeat(100000), "]".repeat(100000)),
        ),
        (
            "records",
            format!(
                "[{}null]",
                r#"{"id":42,"name":"Conrad","active":true},"#.repeat(100000)
            ),
        ),
        (
            "empty objects",
            format!("[{}{}]", "{},".repeat(999999), "{}"),
        ),
    ] {
        let (doc, stats) = jsonslice::parse_with_stats(&s).unwrap();
        println!(
            "{name}: input={} encoded={} capacity={} scratch={} combined={}",
            s.len(),
            doc.encoded_len(),
            doc.capacity(),
            stats.scratch_capacity,
            stats.output_capacity + stats.scratch_capacity
        );
    }
}
