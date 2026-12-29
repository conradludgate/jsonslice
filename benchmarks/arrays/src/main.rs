use sonny_jim::{Arena, LeafValue, ValueKind};
use std::{hint::black_box as bb, time::Instant};
fn indices(n: usize, count: usize) -> Vec<usize> {
    let mut seed = 0x11fedcba987u64;
    (0..count)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize % n
        })
        .collect()
}
fn timed<Q, T>(q: &[Q], f: impl Fn(&Q) -> T) -> f64 {
    let t = Instant::now();
    for k in q {
        bb(f(k));
    }
    t.elapsed().as_nanos() as f64 / q.len() as f64
}
fn sample(name: &str, n: usize, test: &str, funcs: [&dyn Fn() -> f64; 4]) {
    let mut rows = Vec::with_capacity(32);
    for i in 0..36 {
        let mut row = [0.; 4];
        for j in 0..4 {
            let k = if (i / 4) % 2 == 0 {
                (i + j) % 4
            } else {
                (i + 4 - j) % 4
            };
            row[k] = funcs[k]();
        }
        if i >= 4 {
            rows.push(row)
        }
    }
    for [p, t, s, j] in rows {
        println!("{name},{n},{test},{p},{t},{s},{j}")
    }
}
fn iterate(n: usize, f: impl Fn() -> usize) -> f64 {
    let repeats = (131072 / n).max(1);
    let start = Instant::now();
    for _ in 0..repeats {
        bb(f());
    }
    start.elapsed().as_nanos() as f64 / (n * repeats) as f64
}
fn arrays(n: usize, uniform: bool) {
    let name = if uniform { "uniform" } else { "mixed" };
    let src = format!(
        "[{}]",
        if uniform {
            "1,2,3,4,"
        } else {
            "1,null,\"abc\",true,"
        }
        .repeat(n / 4)
        .trim_end_matches(',')
    );
    let old = previous::parse(&src).unwrap();
    let doc = jsonslice::parse(&src).unwrap();
    assert_eq!(old.encoded_len(), doc.encoded_len());
    let mut arena = Arena::new(&src);
    let r = sonny_jim::parse(&mut arena).unwrap();
    let j: serde_json::Value = serde_json::from_str(&src).unwrap();
    let ValueKind::Array(ar) = r.kind() else {
        panic!()
    };
    let a = old.root().as_array().unwrap();
    let b = doc.root().as_array().unwrap();
    let c = &arena[&ar.values];
    let d = j.as_array().unwrap();
    assert_eq!([a.len(), b.len(), c.len(), d.len()], [n; 4]);
    let q = indices(n, 131072);
    let old_test = |&i: &usize| matches!(a.get(i).unwrap().kind(), previous::Kind::Null);
    let new_test = |&i: &usize| b.get(i).unwrap().is_null();
    let sj_test = |&i: &usize| matches!(c[i].kind(), ValueKind::Leaf(LeafValue::Null));
    let serde_test = |&i: &usize| d[i].is_null();
    for i in &q {
        assert_eq!(
            [old_test(i), new_test(i), sj_test(i), serde_test(i)],
            [!uniform && i % 4 == 1; 4]
        );
    }
    sample(
        name,
        n,
        "index",
        [
            &|| timed(&q, |&i| a.get(i)),
            &|| timed(&q, |&i| b.get(i)),
            &|| timed(&q, |&i| c.get(i)),
            &|| timed(&q, |&i| d.get(i)),
        ],
    );
    sample(
        name,
        n,
        "null",
        [
            &|| timed(&q, old_test),
            &|| timed(&q, new_test),
            &|| timed(&q, sj_test),
            &|| timed(&q, serde_test),
        ],
    );
    let p = || {
        bb(a)
            .iter()
            .map(|v| matches!(v.kind(), previous::Kind::Null) as usize)
            .sum::<usize>()
    };
    let t = || bb(b).iter().map(|v| v.is_null() as usize).sum::<usize>();
    let s = || {
        bb(c)
            .iter()
            .map(|v| matches!(v.kind(), ValueKind::Leaf(LeafValue::Null)) as usize)
            .sum::<usize>()
    };
    let j = || bb(d).iter().map(|v| v.is_null() as usize).sum::<usize>();
    assert_eq!([p(), t(), s(), j()], [if uniform { 0 } else { n / 4 }; 4]);
    sample(
        name,
        n,
        "scan",
        [
            &|| iterate(n, p),
            &|| iterate(n, t),
            &|| iterate(n, s),
            &|| iterate(n, j),
        ],
    );
}
fn main() {
    eprintln!(
        "Array bytes {} -> {}",
        std::mem::size_of::<previous::Array>(),
        std::mem::size_of::<jsonslice::Array>()
    );
    println!("layout,n,test,previous,jsonslice,sonny-jim,serde_json");
    for n in [1024, 1048576] {
        for u in [true, false] {
            arrays(n, u)
        }
    }
}
