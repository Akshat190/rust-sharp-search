# Convenience targets. On Windows use `cargo ...` directly if you do not have `make`.
.PHONY: build release test fmt bench bench-bots bench-search check bundle clean

build:
	cargo build

release:
	cargo build --release --bin sharpsight

test:
	cargo test

fmt:
	cargo fmt --all

# Live bot-detection benchmark: 61 sites behind bot detection (~3 min, needs network).
bench-bots:
	cargo run --release --bin bots

# Live search hit-rate + latency benchmark (needs network and Node.js 18+).
bench-search: release
	node scripts/bench.mjs target/release/sharpsight

# End-to-end stdio + HTTP smoke test (Linux/macOS; needs curl).
check: release
	./scripts/check-mcp.sh ./target/release/sharpsight

# Rebuild the embedded bot-check bundle (needs Node.js 18+).
bundle:
	cd challenge-bundle && npm install && npm run build

clean:
	cargo clean
