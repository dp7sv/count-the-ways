WASM = target/wasm32-unknown-unknown/release/count_the_ways.wasm

# Native command-line app and local server.
build:
	cargo build --release

test:
	cargo test --release

# WebAssembly build for the static site in docs/ (needs: rustup target add wasm32-unknown-unknown).
site:
	cargo build --release --target wasm32-unknown-unknown --lib
	cp $(WASM) docs/count_the_ways.wasm

# One self-contained page that works when opened straight from disk.
standalone: site
	{ sed '/<!--wasm-->/,$$d' docs/index.html; \
	  printf '<script id="wasm" type="application/base64">'; base64 -w0 docs/count_the_ways.wasm; printf '</script>\n'; \
	  sed '1,/<!--wasm-->/d' docs/index.html; } > count-the-ways.html

.PHONY: build test site standalone
