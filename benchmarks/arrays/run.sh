#!/bin/sh
set -eu
cd "$(dirname "$0")"
commit=f8f76b6c8079c3813f5409e63e2c64a1baf85947
if [ ! -d ../sonny-jim ]; then
  curl -fsSL "https://codeload.github.com/conradludgate/sonny-jim/tar.gz/$commit" -o ../source.tar.gz
  tar -C .. -xzf ../source.tar.gz
  mv "../sonny-jim-$commit" ../sonny-jim
fi
cargo build --release --locked
taskset -c "${CPU:-2}" target/release/dom-bench > samples.csv
taskset -c "${CPU:-2}" target/release/dom-bench > repeat.csv
python3 report.py
