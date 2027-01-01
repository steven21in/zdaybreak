#!/bin/sh
# (EXTRA=-DTRY: a build to try switches of Chromium with, from flags.txt beside it.)
# Builds ../bin/nodx.dll from nodx.c, ../bin/engine.exe (the browser's engine program) from engine.c, guard.c,
# mover.c, menu.c, reader.c and login.c, and ../bin/adblock.dll from adblock/. Needs mingw-w64 (x86_64-w64-mingw32-gcc), Rust with the target
# x86_64-pc-windows-gnu, and CEF's headers and import library: the NuGet
# package cef.sdk, which this fetches unless CEF names a folder that has it unpacked.
set -e
cd "$(dirname "$0")"
mkdir -p ../bin
VERSION=158.0.7
SHA=0eb0d4ba2ad81d3c0fad32e7b3e6229b60c7a9bf1ea707f862c5190cff8467ec
if [ -z "$CEF" ]; then
    T=$(mktemp -d)
    trap 'rm -rf "$T"' EXIT
    curl -fsSL -o "$T/sdk.zip" "https://api.nuget.org/v3-flatcontainer/cef.sdk/$VERSION/cef.sdk.$VERSION.nupkg"
    echo "$SHA  $T/sdk.zip" | sha256sum -c -
    mkdir "$T/sdk"
    unzip -q "$T/sdk.zip" 'CEF/include/*' 'CEF/x64/release/libcef.lib' -d "$T/sdk"
    CEF=$T/sdk/CEF
fi
# (Linked by Rust's own LLD: GNU ld 2.41 gives thread-local offsets relocations they mustn't
# have, and the DLL reads the wrong memory unless it is loaded at its preferred address.)
M=x86_64-w64-mingw32-gcc
LIBS="-Clink-arg=-L$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained -Clink-arg=-L$(dirname "$($M -print-libgcc-file-name)") -Clink-arg=-L$(dirname "$($M -print-file-name=libmingw32.a)")"
# (Without the folders of the computer that builds it.)
LIBS="$LIBS --remap-path-prefix=$(cd ../.. && pwd)=/zarus --remap-path-prefix=$HOME=/home"
(cd adblock && CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=rust-lld RUSTFLAGS="-Clinker-flavor=ld.lld -Clink-self-contained=yes $LIBS" \
    cargo build --release --locked --target x86_64-pc-windows-gnu --target-dir target)
cp adblock/target/x86_64-pc-windows-gnu/release/lzadblock.dll ../bin/adblock.dll
$M -O2 $EXTRA -Wall -Wextra -s -mwindows -Wl,--no-insert-timestamp -I"$CEF" -o ../bin/engine.exe engine.c guard.c mover.c menu.c reader.c login.c "$CEF/x64/release/libcef.lib" -lole32 -lshell32 -luuid -ladvapi32
$M -O2 -Wall -Wextra -s -shared -Wl,--no-insert-timestamp -o ../bin/nodx.dll nodx.c
ls -l ../bin/nodx.dll ../bin/engine.exe ../bin/adblock.dll
