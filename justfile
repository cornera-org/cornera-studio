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
    cd app && ../ui/node_modules/.bin/tauri build

# Tests of the engine, the service, the devices and the interface.
test:
    cargo test
    cd ui && npm test

lint:
    cargo fmt --all --check
    cargo clippy --all-targets --all-features -- -D warnings
    cd ui && npm run lint && npm run typecheck

# TypeScript definitions from the Rust types.
types:
    cargo run -q -p studio-service --features ts --example types > ui/src/service/types.ts
