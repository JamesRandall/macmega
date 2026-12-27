#!/bin/sh
# Builds the Rust core as build/lib/libmega.a (and macmega-cli).
#   scripts/build-core.sh              this Mac's architecture
#   PROFILE=quick scripts/build-core.sh  the same, in seconds, and a little slower to run
#   UNIVERSAL=1 scripts/build-core.sh  Apple silicon and Intel
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=26.0
mkdir -p build/lib build/bin
if [ -n "$UNIVERSAL" ]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --target $t -p mega-ffi -p macmega-cli; done
    lipo -create target/aarch64-apple-darwin/release/libmega.a target/x86_64-apple-darwin/release/libmega.a -output build/lib/libmega.new
    lipo -create target/aarch64-apple-darwin/release/macmega-cli target/x86_64-apple-darwin/release/macmega-cli -output build/bin/macmega-cli
else
    PROFILE=${PROFILE:-release}
    cargo build --profile "$PROFILE" -p mega-ffi -p macmega-cli
    cp "target/$PROFILE/libmega.a" build/lib/libmega.new
    cp "target/$PROFILE/macmega-cli" build/bin/
fi
# SwiftPM doesn't notice when a library it links changes, so make it link again.
if cmp -s build/lib/libmega.new build/lib/libmega.a; then
    rm build/lib/libmega.new
else
    mv build/lib/libmega.new build/lib/libmega.a
    rm -f .build/out/Products/*/MacMega .build/out/Products/*/macmega-mcp
    rm -rf .build/out/Products/*/*.xctest
fi
