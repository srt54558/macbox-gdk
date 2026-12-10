#!/bin/sh
# Archiver for x86_64-pc-windows-gnullvm on macOS: Homebrew's llvm-ar, found
# through the Homebrew prefix so Intel and Apple Silicon installs both work.
LLVM="${LLVM_PREFIX:-${HOMEBREW_PREFIX:-$(brew --prefix)}/opt/llvm}"
exec "$LLVM/bin/llvm-ar" "$@"
