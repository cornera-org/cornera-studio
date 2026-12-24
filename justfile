# Cornera Studio. Run `just` to list the recipes.

default:
    @just --list

# Once: the interface's packages and the Git hooks.
setup:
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

# Tests of the engine, the service, the devices and the interface.
test:
    cargo test
    cd ui && npm test

# With a virtual Mako: a built checkout of cornera-org/mako-sim.
test-device simulator:
    tools/simulator.sh {{simulator}}

lint:
    cargo fmt --all --check
    cargo clippy --all-targets --all-features -- -D warnings
    cd ui && npm run lint && npm run typecheck

# TypeScript definitions from the Rust types.
types:
    cargo run -q -p studio-service --features ts --example types > ui/src/service/types.ts
