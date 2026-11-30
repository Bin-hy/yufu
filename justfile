default:
    @just --list

dev config="conf/yufu.local.toml":
    cargo run --bin yufu --features webui -- --config "{{config}}" --allow-insecure-loopback-cookies

frontend:
    pnpm dev:web

build:
    pnpm build:web
    cargo build --bin yufu --features webui --release

check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
    cargo test --workspace --all-targets --all-features -- --test-threads=1 --skip identity_browser_e2e
    pnpm --filter @yufu/web test

browser:
    python3 scripts/readiness.py run web-build
    python3 scripts/readiness.py run rust-browser

# Mirror CI before a release: evidence lands under docs/specs/product-readiness/evidence/runs.
ci:
    python3 scripts/readiness.py run fmt
    python3 scripts/readiness.py run clippy
    python3 scripts/readiness.py run web-build
    python3 scripts/readiness.py run web-tests
    python3 scripts/readiness.py run web-check
    python3 scripts/readiness.py run web-lint
    python3 scripts/readiness.py run rust-tests
    python3 scripts/readiness.py run rust-doc
    python3 scripts/readiness.py run rust-browser

docker-build:
    docker build -f deploy/docker/Dockerfile -t yufu:local .
