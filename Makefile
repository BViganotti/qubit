.PHONY: all build test test-release run fuzz fuzz100k bench check fmt playwright coverage clean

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
	cargo run --release -p qubit-fuzz -- 10000

fuzz100k:
	cargo run --release -p qubit-fuzz -- 100000

bench:
	cargo run --release -p qubit-bench

playwright:
	cargo build -p qubit-studio
	cd tests/playwright && npx playwright test

coverage:
	mkdir -p target/coverage
	RUSTFLAGS="-C instrument-coverage" LLVM_PROFILE_FILE="target/coverage/%p-%m.profraw" cargo test --workspace

verify: build test-release playwright fuzz100k

check:
	cargo check --all-targets

fmt:
	cargo fmt --all -- --check

clean:
	cargo clean
