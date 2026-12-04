#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "nsh-biometrics") | .version')
package=$PWD/target/package/nsh-biometrics-$version
if [ ! -d "$package" ]; then
  [ -f "$package.crate" ] || { echo "missing $package.crate; run scripts/publish-crates.sh verify first" >&2; exit 1; }
  tar xzf "$package.crate" -C target/package
fi

app=$(mktemp -d)
trap 'rm -rf "$app"' EXIT
cd "$app"
echo '{ "name": "consumer", "id": "dev.supernsh.consumer", "entry": "App.tsx" }' > nsh.json
cat > App.tsx <<'TSX'
import { mount, Text } from "nsh";
import { LocalAuth } from "nsh-biometrics";
import { memoryBackend } from "nsh-biometrics/memory";
import { rustBackend } from "nsh-biometrics/rust";

const auth = new LocalAuth({ backend: memoryBackend() });
const label = `${typeof auth.authenticate}:${typeof rustBackend}`;

mount(() => <Text>{label}</Text>);
TSX
nsh init .
nsh add --path "$package"
nsh check
nsh build
sed -i.bak 's/LocalAuth/LocalAuthh/g' App.tsx
if nsh check > check.log 2>&1; then echo "nsh check accepted a misspelled import" >&2; exit 1; fi
grep -q "LocalAuthh" check.log
