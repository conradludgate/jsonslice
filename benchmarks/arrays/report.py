import csv, statistics, collections
cases=collections.defaultdict(list)
for path in ["samples.csv","repeat.csv"]:
  with open(path) as f:
    for row in list(csv.reader(f))[1:]:
        cases[tuple(row[:3])].append(list(map(float,row[3:])))
print("layout n test previous jsonslice sonny-jim serde_json speedup")
for k,v in cases.items():
    assert len(v)==64
    a,b,c,d=map(statistics.median,zip(*v))
    print(*k,*[round(x,3) for x in [a,b,c,d,a/b]])
assert len(cases)==12
