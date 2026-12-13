#!/usr/bin/env bash
# Local/CI lint entrypoint. Cargo owns target/dependency selection; isolated
# tools keep their lockfiles and evaluation-only dependencies out of the app.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings

# Isolated offline tools keep their own locks/dependency graphs. Copy only
# lint flags from Cargo's policy rather than maintaining a second rule list.
policy_text=$(python3 - <<'POLICY'
import tomllib
with open('Cargo.toml', 'rb') as source:
    groups = tomllib.load(source)['workspace']['lints']
for group, lints in groups.items():
    for name, level in lints.items():
        prefix = '' if group == 'rust' else group + '::'
        print({'deny': '-D', 'forbid': '-F', 'warn': '-W'}[level] + prefix + name)
POLICY
)
mapfile -t policy <<< "$policy_text"

cargo clippy --manifest-path tools/dictgen/Cargo.toml --all-targets --locked --offline -- -D warnings "${policy[@]}"
