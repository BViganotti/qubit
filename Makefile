.PHONY: all build test test-release run fuzz bench check fmt clean

all: build test

build:
	cargo build --release

test:
	cargo test

test-release:
	cargo test --release

run:
	cargo run --release -p qubit-studio

fuzz:
	cargo run --release -p qubit-fuzz -- 100000

bench:
	cargo run --release -p qubit-bench

check:
	cargo check --all-targets

fmt:
	cargo fmt --all -- --check

clean:
	cargo clean
