use jsonslice::*;
#[test]
fn navigate() {
    let d = parse(r#" {"":null,"a":[[],{},true,false,"",0,{"\u0061":"\ud83d\ude80\nπ"}],"a":2} "#)
        .unwrap();
    let o = d.root().as_object().unwrap();
    assert_eq!(o.iter().map(|(k, _)| k).collect::<Vec<_>>(), ["", "a", "a"]);
    assert!(matches!(o.get("").unwrap().kind(), Kind::Null));
    let a = o.get("a").unwrap().as_array().unwrap();
    assert!(a.get(0).unwrap().as_array().unwrap().is_empty());
    assert!(a.get(1).unwrap().as_object().unwrap().is_empty());
    assert!(matches!(a.get(2).unwrap().kind(), Kind::Bool(true)));
    assert!(matches!(a.get(3).unwrap().kind(), Kind::Bool(false)));
    assert_eq!(a.get(4).unwrap().as_str(), Some(""));
    assert!(matches!(
        a.get(5).unwrap().kind(),
        Kind::Number(Number::Unsigned(0))
    ));
    assert!(a.get(7).is_none());
    let child = a.iter().next_back().unwrap().to_document();
    drop(d);
    assert_eq!(child.root().get("a").unwrap().as_str(), Some("🚀\nπ"));
}
#[test]
fn malformed() {
    for s in [
        "",
        " ",
        "true0",
        "[",
        "{",
        "{1:2}",
        r#"{"x":1,}"#,
        r#"{"x" 1}"#,
        "[1,]",
        "[1 2]",
        "[}",
        "[[]",
        "-",
        "01",
        "-01",
        "1.",
        "1e+",
        "NaN",
        "null\0",
        "\"a\nb\"",
        r#""\ud800""#,
        r#""\udc01""#,
        r#""\ud800\u0000""#,
        r#""\x""#,
        "\"\\",
    ] {
        assert!(parse(s).is_err(), "{s:?}")
    }
}
#[test]
fn numbers() {
    for s in ["-0", "-1.23E+9999", "18446744073709551616"] {
        assert!(matches!(parse(s).unwrap().root().kind(),Kind::Number(Number::Decimal(x)) if x==s))
    }
    for x in [0, 1, 255, 256, 65536, u64::MAX] {
        assert!(
            matches!(parse(&x.to_string()).unwrap().root().kind(),Kind::Number(Number::Unsigned(y)) if x==y)
        )
    }
}
#[test]
fn boundaries() {
    for n in [
        0, 1, 31, 32, 127, 128, 255, 256, 8191, 8192, 2097151, 2097152,
    ] {
        let x = "a".repeat(n);
        let d = parse(&format!(r#"{{"{x}":[null,"{x}"],"y":true}}"#)).unwrap();
        assert_eq!(
            d.root().get(&x).unwrap().at(1).unwrap().as_str(),
            Some(x.as_str())
        );
        assert!(matches!(
            d.root().get("y").unwrap().kind(),
            Kind::Bool(true)
        ));
    }
}
#[test]
fn wide() {
    for n in [1, 2, 255, 256, 65535, 65536, 1000000] {
        let d = parse(&format!("[{}true]", "null,".repeat(n - 1))).unwrap();
        let a = d.root().as_array().unwrap();
        assert_eq!(a.len(), n);
        assert!(matches!(a.get(n - 1).unwrap().kind(), Kind::Bool(true)));
        assert!(d.encoded_len() <= n + 5);
    }
}
#[test]
fn deep() {
    let n = 100000;
    let s = format!("{}0{}", "[{\"a\":".repeat(n), "}]".repeat(n));
    let d = parse(&s).unwrap();
    let mut v = d.root();
    for _ in 0..n {
        v = v.at(0).unwrap().get("a").unwrap()
    }
    assert!(matches!(v.kind(), Kind::Number(Number::Unsigned(0))));
    assert!(parse(&s[..s.len() - 1]).is_err());
}
#[test]
fn uniform() {
    let d = parse(r#"[["abc","xyz"],[false,false],[1,2,255],[[],[]],["",""],[{},{}],[null,null]]"#)
        .unwrap();
    let a = d.root();
    assert_eq!(a.at(0).unwrap().at(1).unwrap().as_str(), Some("xyz"));
    assert!(matches!(
        a.at(1).unwrap().at(1).unwrap().kind(),
        Kind::Bool(false)
    ));
    assert!(matches!(
        a.at(2).unwrap().at(2).unwrap().kind(),
        Kind::Number(Number::Unsigned(255))
    ));
    assert!(a
        .at(3)
        .unwrap()
        .at(1)
        .unwrap()
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(a.at(4).unwrap().at(1).unwrap().as_str(), Some(""));
    assert!(a
        .at(5)
        .unwrap()
        .at(1)
        .unwrap()
        .as_object()
        .unwrap()
        .is_empty());
    assert!(matches!(a.at(6).unwrap().at(1).unwrap().kind(), Kind::Null));
}

#[test]
fn strings_across_word_boundaries() {
    for len in 0..32 {
        let prefix = "x".repeat(len);
        let text = format!(r#""{prefix}π🚀\\\"\n\u0000""#);
        let doc = parse(&text).unwrap();
        assert_eq!(doc.root().as_str().unwrap(), format!("{prefix}π🚀\\\"\n\0"));
        assert!(parse(&format!("\"{prefix}")).is_err());
        for c in 0..32u8 {
            assert_eq!(
                parse(&format!("\"{prefix}{}abc123456789\"", char::from(c)))
                    .err()
                    .unwrap()
                    .offset,
                len + 1
            );
        }
    }
}

#[test]
fn indexed_objects_keep_keys_and_order() {
    for n in [7, 15, 16, 17, 31, 32, 33, 39, 63, 64, 65, 257, 1025] {
        // More than 256 distinct keys necessarily collide in a byte table.
        let fields = (0..n)
            .map(|i| format!(r#""key{i}":"v{i}""#))
            .collect::<Vec<_>>()
            .join(",");
        let input =
            format!(r#"{{"child":{{{fields},"\u0061":true,"a":false,"":null,"🐈":"cat"}}}}"#);
        let d = parse(&input).unwrap();
        let child = d.root().get("child").unwrap().to_document();
        drop(d);
        let o = child.root().as_object().unwrap();
        assert_eq!(o.len(), n + 4);
        for i in 0..n {
            assert_eq!(
                o.get(&format!("key{i}")).unwrap().as_str().unwrap(),
                format!("v{i}")
            );
            assert!(o.get(&format!("kex{i}")).is_none());
        }
        assert!(matches!(o.get("a").unwrap().kind(), Kind::Bool(true)));
        assert!(matches!(o.get_last("a").unwrap().kind(), Kind::Bool(false)));
        assert_eq!(o.get_all("a").count(), 2);
        assert!(matches!(o.get("").unwrap().kind(), Kind::Null));
        assert_eq!(o.get("🐈").unwrap().as_str(), Some("cat"));
        assert!(o
            .iter()
            .rev()
            .take(4)
            .map(|(k, _)| k)
            .eq(["🐈", "", "a", "a"]));
    }
}

#[test]
fn tag_queries_and_partial_iteration() {
    let doc = parse(r#"[null,false,true,-1,2,"",[],{}]"#).unwrap();
    let array = doc.root().as_array().unwrap();
    for (i, v) in array.iter().enumerate() {
        let flags = [
            v.is_null(),
            v.is_boolean(),
            v.is_number(),
            v.is_string(),
            v.is_array(),
            v.is_object(),
        ];
        assert_eq!(flags.iter().filter(|&&flag| flag).count(), 1);
        assert!(flags[[0, 1, 1, 2, 2, 3, 4, 5][i]]);
    }
    let mut items = array.iter();
    assert!(items.next().unwrap().is_null());
    assert!(items.next_back().unwrap().is_object());
    assert_eq!(items.len(), 6);
    assert_eq!(items.map(|v| v.is_number() as usize).sum::<usize>(), 2);
    assert!(array.get(usize::MAX).is_none());
}

#[test]
fn uniform_iteration() {
    for (json, count) in [
        ("[]", 0),
        ("[null]", 1),
        ("[null,null,null]", 3),
        ("[42,43,44]", 0),
        (r#"["one long string"]"#, 0),
    ] {
        let d = parse(json).unwrap();
        let a = d.root().as_array().unwrap();
        assert_eq!(a.iter().map(|v| v.is_null() as usize).sum::<usize>(), count);
        assert_eq!(a.iter().rev().count(), a.len());
    }
}

#[test]
fn repeated_keys() {
    for n in [0, 26, 27, 28, 257] {
        let input = format!(
            r#"{{"":"first",{}"385":null,"":"middle","385":true,"":"last"}}"#,
            r#""other":0,"#.repeat(n)
        );
        let doc = parse(&input).unwrap();
        let root = doc.root();
        let object = root.as_object().unwrap();
        assert_eq!(object.len(), n + 5);
        assert_eq!(root.get("").unwrap().as_str(), Some("first"));
        assert_eq!(root.get_last("").unwrap().as_str(), Some("last"));
        // "385" and "" collide under the current fingerprint function.
        let mut values = root.get_all("");
        assert_eq!(values.next_back().unwrap().as_str(), Some("last"));
        assert_eq!(values.next().unwrap().as_str(), Some("first"));
        assert_eq!(values.next_back().unwrap().as_str(), Some("middle"));
        assert!(values.next().is_none());
        assert!(object.get_all("385").map(|v| v.is_null()).eq([true, false]));
        assert!(object.get_last("missing").is_none());
        assert_eq!(object.get_all("missing").count(), 0);
        let value = object.get_all(&String::from("385")).next().unwrap();
        assert!(value.is_null());
        assert!(value.get_last("").is_none());
        assert_eq!(value.get_all("").count(), 0);
    }
    let empty = parse("{}").unwrap();
    assert_eq!(empty.root().get_all("").count(), 0);
}

#[test]
fn sorted_object_boundaries() {
    for n in [4095, 4096, 4097, 65536, 65537] {
        // Reverse key order, with equal decoded keys at both ends and in the middle.
        let mut input = String::from(r#"{"nested":{"a":"first","#);
        for i in (0..n - 3).rev() {
            if i == n / 2 {
                input.push_str(r#""\u0061":"middle","#);
            }
            input.push_str(&format!(r#""key{i}":"{i}","#));
        }
        input.push_str(r#""a":"last"},"tail":true}"#);
        let doc = parse(&input).unwrap();
        assert!(doc.root().get("tail").unwrap().is_boolean());
        let detached = doc.root().get("nested").unwrap().to_document();
        drop(doc);
        let root = detached.root();
        let o = root.as_object().unwrap();
        assert_eq!(o.len(), n);
        assert_eq!(root.get("a").unwrap().as_str(), Some("first"));
        assert_eq!(root.get_last("a").unwrap().as_str(), Some("last"));
        let mut matches = root.get_all("a");
        for (value, expected) in [
            (matches.next_back(), "last"),
            (matches.next(), "first"),
            (matches.next(), "middle"),
        ] {
            assert_eq!(value.unwrap().as_str(), Some(expected));
        }
        assert!(matches.next_back().is_none());
        for missing in ["", "b", "key00", "z"] {
            assert!(o.get(missing).is_none());
            assert!(o.get_last(missing).is_none());
            assert_eq!(o.get_all(missing).count(), 0);
        }
        let keys = o.iter().filter(|(k, _)| *k != "a").map(|(k, _)| k);
        assert!(keys.eq((0..n - 3).rev().map(|i| format!("key{i}"))));
        for i in [0, 1, 99, 999, 1000, n - 4] {
            let key = format!("key{i}");
            let expected = i.to_string();
            assert_eq!(o.get(&key).unwrap().as_str(), Some(expected.as_str()));
            assert_eq!(o.get_last(&key).unwrap().as_str(), Some(expected.as_str()));
            assert_eq!(o.get_all(&key).count(), 1);
        }
    }
}

#[test]
fn sorted_identical_empty_keys() {
    let input = format!("{{{}\"\":true}}", "\"\":false,".repeat(4095));
    let doc = parse(&input).unwrap();
    let root = doc.root();
    assert!(matches!(root.get("").unwrap().kind(), Kind::Bool(false)));
    assert!(matches!(
        root.get_last("").unwrap().kind(),
        Kind::Bool(true)
    ));
    assert_eq!(root.get_all("").count(), 4096);
    assert!(root.get("385").is_none());
}

#[test]
fn radix_order_and_duplicate_runs() {
    // Force many pending ranges, a shared prefix, embedded NUL, multi-byte
    // characters and a terminal bucket larger than the comparison cutoff.
    let prefix = "a".repeat(128);
    let mut fields = Vec::new();
    let mut expected = std::collections::BTreeMap::<String, Vec<String>>::new();
    for i in 0..8192 {
        let (raw, decoded) = match i % 8 {
            0 => ("", ""),
            1 => (r"\u0000", "\0"),
            2 => (r"\u00e9", "é"),
            3 => ("é", "é"),
            4 => ("🚀", "🚀"),
            _ => ("z", "z"),
        };
        let c = (b'0' + (i * 37 % 43) as u8) as char;
        fields.push(format!(r#""{prefix}{c}{raw}":"{i}""#));
        expected
            .entry(format!("{prefix}{c}{decoded}"))
            .or_default()
            .push(i.to_string());
    }
    let input = format!(r#"[true,{{{}}},false]"#, fields.join(","));
    let doc = parse(&input).unwrap();
    let obj = doc.root().at(1).unwrap().as_object().unwrap();
    for (key, values) in expected {
        assert!(obj.get_all(&key).map(|v| v.as_str().unwrap()).eq(values));
    }
    assert!(matches!(
        doc.root().at(2).unwrap().kind(),
        Kind::Bool(false)
    ));
}

#[test]
fn pair_boundaries_and_iteration() {
    for n in [0, 1, 7, 8, 15, 16, 63, 64, 8191, 8192] {
        let a = "a".repeat(n);
        let b = "b".repeat(n + 1);
        for (left, right) in [(&a, &b), (&b, &a), (&b, &b)] {
            let doc = parse(&format!(r#"{{"pair":["{left}","{right}"],"end":0}}"#)).unwrap();
            let copy = doc.root().get("pair").unwrap().to_document();
            drop(doc);
            let pair = copy.root().as_array().unwrap();
            assert_eq!(pair.len(), 2);
            assert_eq!(
                pair.iter()
                    .map(|v| v.as_str().unwrap().len())
                    .sum::<usize>(),
                left.len() + right.len()
            );
            assert!(pair.get(2).is_none());
            assert_eq!(pair.get(0).unwrap().as_str(), Some(left.as_str()));
            assert_eq!(pair.get(1).unwrap().as_str(), Some(right.as_str()));
            assert!(pair.iter().map(|v| v.as_str().unwrap()).eq([left, right]));
            assert!(pair
                .iter()
                .rev()
                .map(|v| v.as_str().unwrap())
                .eq([right, left]));
        }
    }
    let doc = parse(r#"[{"a":42},false]"#).unwrap();
    assert_eq!(
        doc.encoded_len(),
        doc.root().at(0).unwrap().to_document().encoded_len() + 2
    );
    assert!(matches!(
        doc.root().at(1).unwrap().kind(),
        Kind::Bool(false)
    ));
}

#[test]
fn padded_unsigned_arrays() {
    for stride in 1..=8 {
        let max = 1u64 << (8 * (stride - 1));
        let mut numbers = vec![max; 64];
        numbers[0] = 0;
        numbers[15] = 1;
        numbers[63] = max - 1;
        let doc = parse(&format!(r#"[null,{numbers:?},true]"#)).unwrap();
        let copy = doc.root().at(1).unwrap().to_document();
        assert_eq!(copy.encoded_len(), numbers.len() * stride + 2);
        let array = copy.root().as_array().unwrap();
        assert_eq!(array.len(), numbers.len());
        for (i, &n) in numbers.iter().enumerate() {
            assert!(
                matches!(array.get(i).unwrap().kind(), Kind::Number(Number::Unsigned(x)) if x == n)
            );
        }
    }
    for (input, size) in [
        ("[1,0,1,0]", 6),
        ("[0,0,0]", 3),
        ("[0,0,18446744073709551615]", 14),
        ("[18446744073709551615,18446744073709551615]", 18),
    ] {
        assert_eq!(parse(input).unwrap().encoded_len(), size);
    }
    let mixed = parse("[0,1,2,-1]").unwrap();
    assert!(matches!(
        mixed.root().at(3).unwrap().kind(),
        Kind::Number(Number::Decimal("-1"))
    ));
}

#[test]
fn unsigned_padding_overlapping_moves() {
    for width in 1..=8 {
        let high = 1u64 << (8 * (width - 1));
        for gap in [0, 1, 15, 31] {
            for narrow in 0..width {
                let mut numbers = [high; 32];
                numbers[gap] = if narrow == 0 {
                    0
                } else {
                    (1u64 << (8 * narrow)) - 1
                };
                let doc = parse(&format!("{numbers:?}")).unwrap();
                assert_eq!(doc.encoded_len(), numbers.len() * width + 2);
                let a = doc.root().as_array().unwrap();
                assert!(a
                    .iter()
                    .map(|v| match v.kind() {
                        Kind::Number(number) => number,
                        _ => panic!("expected an integer"),
                    })
                    .eq(numbers.into_iter().map(Number::Unsigned)));
            }
        }
    }
}
