.PHONY: prepare check test build update clean

LINT := $(wildcard $(HOME)/.claude/skills/code-as-me-rs/scripts/lint.py)
# Not --release: its LTO makes a cold test run six times longer.
CARGO_FLAGS := --locked

prepare:
	cargo +nightly fmt
	$(if $(LINT),$(LINT) fix)
	cargo clippy $(CARGO_FLAGS) --fix --all-targets --allow-dirty --allow-no-vcs -- -D warnings

check:
	cargo +nightly fmt --check
	cargo clippy $(CARGO_FLAGS) --all-targets -- -D warnings
	cargo clippy $(CARGO_FLAGS) --lib --no-default-features -- -D warnings
	RUSTDOCFLAGS="-D warnings" cargo doc $(CARGO_FLAGS) --lib --no-default-features --no-deps
	$(LINT)

test:
	cargo test $(CARGO_FLAGS)
	cargo test $(CARGO_FLAGS) --lib --no-default-features

build:
	cargo build $(CARGO_FLAGS) --release
	ls -lh target/release/unjar

update:
	cargo upgrade -i
	cargo update

clean:
	cargo clean

.PHONY: docs

docs: # the library docs as docs.rs builds them, opened in the browser
	RUSTDOCFLAGS="-D warnings" cargo doc --lib --no-default-features --locked --no-deps --open
