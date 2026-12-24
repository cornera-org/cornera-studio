# Cornera Studio. Run `just` to list the recipes.

default:
    @just --list

# Once: the interface's packages and the Git hooks.
setup:
    rustup target add wasm32-wasip1
    cd ui && npm ci
    pre-commit install

# The app, with changes to the interface showing up at once.
dev:
    cd app && ../ui/node_modules/.bin/tauri dev

# The app and its installers for this system.
build:
    node tools/notices.mjs target/THIRD-PARTY.txt
    cd app && ../ui/node_modules/.bin/tauri build --config release.conf.json

# The interface in a browser instead, at http://127.0.0.1:1421.
web data="target/web":
    cd ui && npm run build
    cargo run --release -p studio-service --example web -- {{data}}

# The service for a web page.
wasm:
    cargo build --release -p studio-web --target wasm32-wasip1

# Studio as a web page without a server behind it, in ui/dist-web.
page: wasm
    cd ui && npm run page
    cp LICENSE ui/dist-web/LICENSE.txt
    node tools/notices.mjs ui/dist-web/THIRD-PARTY.txt studio-web wasm32-wasip1

# The same, to try it at http://127.0.0.1:4173.
show-page: page
    cd ui && npm run show-page

# Tests of the engine, the service, the devices and the interface.
test: wasm
    cargo test
    cd ui && npm test

# With a virtual Mako: a built checkout of cornera-org/mako-sim.
test-device simulator:
    tools/simulator.sh {{simulator}}

lint:
    cargo fmt --all --check
    cargo clippy --all-targets --all-features -- -D warnings
    cargo clippy -p studio-web --target wasm32-wasip1 -- -D warnings
    cd ui && npm run lint && npm run typecheck

# TypeScript definitions from the Rust types.
types:
    cargo run -q -p studio-service --features ts --example types > ui/src/service/types.ts
