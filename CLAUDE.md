# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Bare-metal embedded Rust firmware for controlling NeoPixel (WS2812B) LED grids on an ESP32-C6 (RISC-V) microcontroller. This is a `no_std`, `no_main` project — no OS, no standard library.

## Build Commands

The target is always `riscv32imac-unknown-none-elf` (configured as default in `.cargo/config.toml`).

```bash
# Build
cargo build

# Build release (fat LTO, size-optimized)
cargo build --release

# Flash to ESP32-C6 and open serial monitor (uses espflash runner)
cargo run --release

# Lint
cargo clippy
```

The `cargo run` runner is configured to: `espflash flash --monitor --chip esp32c6 --log-format defmt`.

## Architecture

- **Single binary target** at `src/bin/main.rs` — the firmware entry point (`-> !` never-return loop)
- **Library crate** at `src/lib.rs` — shared code (currently minimal)
- **Logging** uses `defmt` (efficient binary-encoded embedded logging), not `println!`. Default log level is `info` (set via `DEFMT_LOG` env var in `.cargo/config.toml`)
- **Panic handler** provided by `esp-backtrace`; requires `-C force-frame-pointers` rustflag

## Key Dependencies

- `esp-hal` — Hardware abstraction layer for ESP32-C6 peripherals
- `esp-hal-smartled` + `smart-leds` — WS2812B LED control via RMT peripheral. Use `smart_led_buffer!` macro for PulseCode buffer allocation, `SmartLedsWrite` trait for output, and `smart_leds::hsv::hsv2rgb` for color conversion
- `defmt` + `esp-println` — Logging (use `defmt::info!()` etc., not `println!`)
- `esp-backtrace` — Panic handler with stack traces
- `esp-bootloader-esp-idf` — ESP-IDF compatible bootloader descriptor

## Hardware

- **Board:** Seeed Studio XIAO ESP32-C6
- **NeoPixel data pin:** GPIO0 (D0)
- **LED grid:** 16x16 WS2812 (256 LEDs), serpentine-wired (even rows L-to-R, odd rows R-to-L)
- Grid mapping helper `xy_to_index(x, y)` handles the serpentine layout

## Embedded Constraints

- No heap allocation by default — avoid `Box`, `Vec`, `String`
- Clippy enforces: `deny(clippy::mem_forget)`, `deny(clippy::large_stack_frames)` with 1024-byte stack threshold
- Both dev and release profiles use `opt-level = "s"` (size optimization)
- `build.rs` configures linker scripts (`defmt.x`, `linkall.x`) and provides diagnostic hints for common linker errors
