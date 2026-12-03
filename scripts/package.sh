#!/bin/sh
# Build home-folder release bundles.
# No arguments: this machine, 64-bit Raspberry Pi OS, and the Idun cartridge.
# Arguments: rustc triples to build instead. The host triple is a native build.
set -eu
cd "$(dirname "$0")/.."

if [ -n "${CARGO:-}" ] && [ -x "$CARGO" ]; then
  :
elif command -v cargo >/dev/null 2>&1; then
  CARGO=$(command -v cargo)
elif [ -x "$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo" ]; then
  CARGO=$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo
else
  echo "cargo not found. Set CARGO to the toolchain binary." >&2
  exit 1
fi

version=$(awk '
  /^\[package\]/ { in_pkg = 1; next }
  /^\[/ { in_pkg = 0 }
  in_pkg && /^version[[:space:]]*=/ {
    gsub(/"/, "", $3)
    print $3
    exit
  }
' Cargo.toml)

# `cargo rustc -vV` is rejected by cargo. `cargo -vV` prints the host triple.
host=$("$CARGO" -vV | awk '/^host: / { print $2; exit }')
if [ -z "$host" ]; then
  echo "Could not detect the rustc host triple from '$CARGO -vV'." >&2
  exit 1
fi
target_dir=${CARGO_TARGET_DIR:-target}

if [ "$#" -eq 0 ]; then
  set -- "$host" aarch64-unknown-linux-gnu aarch64-unknown-linux-musl
fi

ensure_rust_target() {
  triple=$1
  rustc=$(dirname "$CARGO")/rustc
  if [ -x "$rustc" ]; then
    libdir=$("$rustc" --print target-libdir --target "$triple" 2>/dev/null || true)
    if [ -n "$libdir" ] && [ -d "$libdir" ] && ls "$libdir"/libstd-*.rlib >/dev/null 2>&1; then
      return 0
    fi
  fi
  if ! command -v rustup >/dev/null 2>&1; then
    echo "The $triple standard library is not installed, and rustup is not on PATH." >&2
    echo "rustup target add $triple" >&2
    exit 1
  fi
  case "$CARGO" in
    */toolchains/*/bin/cargo)
      toolchain=${CARGO%/bin/cargo}
      toolchain=${toolchain##*/}
      rustup target add --toolchain "$toolchain" "$triple"
      ;;
    *)
      rustup target add "$triple"
      ;;
  esac
}

strip_pi_debug() {
  bin=$1
  case "$(file -b "$bin")" in
    *with\ debug_info*) ;;
    *) return 0 ;;
  esac
  if ! command -v llvm-strip >/dev/null 2>&1; then
    echo "llvm-strip is required to remove debug info from $bin." >&2
    echo "The host strip cannot read this aarch64 binary." >&2
    exit 1
  fi
  llvm-strip --strip-debug "$bin"
}

check_pi_gnu() {
  bin=$1
  if ! command -v readelf >/dev/null 2>&1; then
    echo "readelf is required to check the Raspberry Pi binary." >&2
    exit 1
  fi
  if ! command -v file >/dev/null 2>&1; then
    echo "file is required to check the Raspberry Pi binary." >&2
    exit 1
  fi
  if ! printf '1\n' | sort -V >/dev/null 2>&1; then
    echo "GNU sort is required to compare glibc versions." >&2
    exit 1
  fi
  desc=$(file -b "$bin")
  case "$desc" in
    *aarch64*) ;;
    *)
      echo "$bin is not an aarch64 executable." >&2
      echo "$desc" >&2
      exit 1
      ;;
  esac
  case "$desc" in
    *dynamically\ linked*) ;;
    *)
      echo "$bin is not dynamically linked." >&2
      echo "$desc" >&2
      exit 1
      ;;
  esac
  if ! readelf -d "$bin" | grep -q 'NEEDED.*libc\.so\.6'; then
    echo "$bin is not linked to libc.so.6." >&2
    exit 1
  fi
  highest=$(readelf -V "$bin" | sed -n 's/.*Name: GLIBC_\([0-9][0-9.]*\).*/\1/p' | sort -V | tail -n 1)
  if [ -z "$highest" ]; then
    echo "$bin has no GLIBC version need." >&2
    exit 1
  fi
  newest=$(printf '%s\n%s\n' "$highest" 2.36 | sort -V | tail -n 1)
  if [ "$newest" != "2.36" ]; then
    echo "$bin needs GLIBC_$highest. Raspberry Pi OS Bookworm is glibc 2.36." >&2
    exit 1
  fi
  if ! readelf -S "$bin" | grep -q '\.symtab'; then
    echo "$bin has no symbol table. A backtrace on the Pi would not name functions." >&2
    exit 1
  fi
  echo "$bin needs GLIBC_$highest"
}

check_idun_musl() {
  bin=$1
  if ! command -v file >/dev/null 2>&1; then
    echo "file is required to check the Idun binary." >&2
    exit 1
  fi
  desc=$(file -b "$bin")
  case "$desc" in
    *aarch64*statically\ linked*|*aarch64*static-pie\ linked*) ;;
    *)
      echo "$bin is not a statically linked aarch64 executable." >&2
      echo "$desc" >&2
      exit 1
      ;;
  esac
  echo "$bin is a static aarch64 binary"
}

pack_one() {
  triple=$1
  name="rust-edit-${version}-${triple}"
  stage="dist/$name"
  rm -rf "$stage"
  mkdir -p "$stage"
  if [ "$triple" = "$host" ]; then
    "$CARGO" build --release
    bin="$target_dir/release/rust-edit"
    cross=0
  else
    if ! command -v zig >/dev/null 2>&1; then
      echo "zig is required to build $triple. It compiles Oniguruma and links the binary." >&2
      exit 1
    fi
    ensure_rust_target "$triple"
    "$CARGO" build --release --target "$triple"
    bin="$target_dir/$triple/release/rust-edit"
    cross=1
  fi
  cp "$bin" "$stage/rust-edit"
  chmod 755 "$stage/rust-edit"
  if [ "$cross" -eq 1 ]; then
    case $triple in
      aarch64-unknown-linux-gnu)
        strip_pi_debug "$stage/rust-edit"
        check_pi_gnu "$stage/rust-edit"
        ;;
      aarch64-unknown-linux-musl) check_idun_musl "$stage/rust-edit" ;;
    esac
  fi
  cp docs/logo.svg "$stage/logo.svg"
  cp README.md "$stage/README.md"
  cp LICENSE "$stage/LICENSE"
  cp assets/dictionaries/en.LICENSE "$stage/en.LICENSE"
  cp scripts/install.sh "$stage/install.sh"
  chmod 755 "$stage/install.sh"
  printf '%s\n' "$version" > "$stage/VERSION"
  tar -C dist -czf "dist/${name}.tar.gz" "$name"
  echo "Wrote dist/${name}.tar.gz"
}

seen=" "
for triple in "$@"; do
  case $seen in
    *" $triple "*) continue ;;
  esac
  seen="$seen$triple "
  pack_one "$triple"
done
