#!/usr/bin/env bash
set -euo pipefail
tag=${1:?expected vX.Y.Z}
if [[ ! $tag =~ ^v(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$ ]]; then
  echo "Tag inválida: esperado vX.Y.Z" >&2
  exit 1
fi
code=$((BASH_REMATCH[1] * 1000000 + BASH_REMATCH[2] * 1000 + BASH_REMATCH[3]))
version=${tag#v}
if ((code <= 1 || code > 2100000000)) ||
   ! grep -Fxq "version = \"$version\"" desktop/Cargo.toml ||
   ! grep -Fxq "pkgver=$version" packaging/arch/PKGBUILD; then
  echo "Confira a versão do Cargo.toml, o pkgver e o limite do versionCode Android." >&2
  exit 1
fi
echo "version=$version"
echo "code=$code"
