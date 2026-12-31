#!/bin/bash
export RUSTC_BOOTSTRAP=1 RUSTUP_TOOLCHAIN=stable CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar WINDRES=x86_64-w64-mingw32-windres
cargo "$@" -Z build-std=std,panic_abort,panic_unwind --target x86_64-pc-windows-gnu
