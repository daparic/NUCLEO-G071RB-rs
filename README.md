# NUCLEO-G0B1RE — Blink + Button (Rust)

Rust port of the STM32 HAL C demo at [`../NUCLEO-G071RB/`](../NUCLEO-G071RB/)
(originally written for the STM32G071RB; adapted here for the STM32G0B1RE).

Pressing the **USER** button cycles the onboard LED through five blink speeds.
Each speed change is reported over the virtual COM port (USART2 via ST-LINK).

## MCU

| Property | Value |
|----------|-------|
| Device | STM32G0B1RET6 |
| Core | Cortex-M0+ |
| Max clock | 64 MHz |
| Flash | 512 KB @ 0x0800_0000 |
| SRAM | 144 KB @ 0x2000_0000 |
| Package | LQFP64 |

## Hardware

| Signal | Pin | Notes |
|--------|-----|-------|
| LED4 (green) | PA5 | Push-pull output |
| USART2 TX | PA2 | AF1 — ST-LINK virtual COM |
| USART2 RX | PA3 | AF1 |
| USER button | PC13 | Active-low, external pull-up on board |

## Blink speeds

| Button press | Half-period | Full cycle |
|:---:|---:|---:|
| 0 (boot) | 1000 ms | 2.0 s |
| 1 | 500 ms | 1.0 s |
| 2 | 250 ms | 0.5 s |
| 3 | 125 ms | 0.25 s |
| 4 | 62 ms | ~125 ms |
| 5 | wraps → 1000 ms | — |

## Clocks

```
HSI (16 MHz) → PLL (÷1 × 8 ÷2) → 64 MHz SYSCLK
```

PLL parameters in code: `m=1` (÷1), `n=8` (×8), `r=2` (÷2).
VCO = 128 MHz; SYSCLK = 64 MHz.

## Crate dependencies

| Crate | Source | Role |
|-------|--------|------|
| `stm32g0xx-hal` | git main (unreleased) | STM32G0 peripheral HAL — `stm32g0b1` feature |
| `cortex-m` | 0.7 | Core peripherals, critical sections, SysTick delay |
| `cortex-m-rt` | 0.7 | Reset handler, vector table, `#[entry]`, `#[interrupt]` |
| `panic-halt` | 0.2 | Panic handler (infinite loop) |

> `stm32g0b1` support is not yet in any published release of `stm32g0xx-hal`
> (latest published: 0.2.0, January 2023).  `Cargo.toml` therefore points to
> the `main` branch on GitHub.

### Migration fixes from 0.2.0 → git main

Switching from the published 0.2.0 to the git dependency introduced three
breaking API changes that required fixes in `src/main.rs`.

**1. PAC register accessor changed from field to method**

The underlying `stm32g0` PAC (Peripheral Access Crate) moved register
accessors from struct fields to methods. Any direct field access on a
peripheral register block now fails to compile.

```rust
// 0.2.0 — field access
(*stm32::EXTI::ptr()).fpr1.modify(|_, w| w.bits(1 << 13));

// git main — method call
(*stm32::EXTI::ptr()).fpr1().modify(|_, w| unsafe { w.bits(1 << 13) });
```

**2. `w.bits()` inside `modify` closures requires `unsafe`**

In the new PAC, `w.bits(value)` — which writes a raw value to a register
without checking individual field validity — is an `unsafe` function.
Rust closures do not inherit the `unsafe` context from an enclosing `unsafe`
block, so the `unsafe` marker must appear inside the closure itself.

This is the same line as fix #1; both were needed together.

**3. `FullConfig` replaced by `BasicConfig` for USART2**

In 0.2.0, there was a single `FullConfig` type for all USART configuration.
In git main, the HAL splits this into two types:

- `BasicConfig` — baud rate, word length, parity, stop bits, pin inversion/swap.
  Implemented for all USARTs.
- `FullConfig` — extends `BasicConfig` with FIFO control, FIFO interrupts, and
  receiver timeout.  Only implemented for USARTs that have a hardware FIFO
  (USART1 and USART2 on the G0B1).

Both `SerialExt<BasicConfig>` and `SerialExt<FullConfig>` are implemented for
USART2.  When the compiler encounters ambiguity between two valid
implementations, it resolves to whichever was expanded first in the macro —
`BasicConfig` in this case.  Passing a `FullConfig` value then produces a
type-mismatch error.

This project only needs 115200 8N1 with no FIFO, so `BasicConfig` is correct:

```rust
// 0.2.0
use stm32g0xx_hal::serial::FullConfig;
dp.USART2.usart((pa2, pa3), FullConfig::default().baudrate(115200_u32.bps()), &mut rcc)

// git main
use stm32g0xx_hal::serial::BasicConfig;
dp.USART2.usart((pa2, pa3), BasicConfig::default().baudrate(115200_u32.bps()), &mut rcc)
```

## Prerequisites

```sh
rustup target add thumbv6m-none-eabi
```

The ST tools must be installed at `/opt/st/` (STM32CubeCLT 1.16 and
STM32CubeProgrammer 2.17 are expected by `.cargo/config.toml`).

## Build

```sh
cargo build --release
```

The first build fetches the git dependency and may take longer than usual.

### Firmware binary location

```
target/thumbv6m-none-eabi/release/blink_button        # ELF (with debug symbols)
```

To produce a flat binary or Intel HEX:

```sh
arm-none-eabi-objcopy -O binary  target/thumbv6m-none-eabi/release/blink_button blink_button.bin
arm-none-eabi-objcopy -O ihex    target/thumbv6m-none-eabi/release/blink_button blink_button.hex
```

## Flash

Connect the NUCLEO board via USB (ST-LINK), then:

```sh
cargo run --release
```

This invokes `STM32_Programmer_CLI -c port=SWD -w <elf> -rst` as configured in
`.cargo/config.toml`.

Alternatively, flash the ELF manually:

```sh
/opt/st/STM32CubeProgrammer-2.17.0/bin/STM32_Programmer_CLI \
    -c port=SWD \
    -w target/thumbv6m-none-eabi/release/blink_button \
    -rst
```

## Serial output

Open the ST-LINK virtual COM port at **115200 baud, 8N1** (typically
`/dev/ttyACM0` on Linux):

```
== NUCLEO-G0B1RE-rs Blink+Button ==
Press USER button to increase blink speed.
[BOOT] speed=0  half-period=1000 ms
[BTN] speed=1  half-period=500 ms
[BTN] speed=2  half-period=250 ms
```

## Size comparison

Measured with `arm-none-eabi-size -A` on release builds.
The C figures are from the equivalent STM32G071RB project (same code, same
peripheral drivers); the binary code sizes are device-independent.

| | Flash | RAM (BSS+DATA) | RAM (stack reservation) |
|-|------:|---------------:|-------------------------:|
| C (STM32 HAL + newlib-nano, G071RB) | 11 116 B | 628 B | 1 540 B (fixed) |
| Rust (this project, G0B1RE) | ~3 356 B | 8 B | ~143 992 B (all remaining) |

The C binary allocates a fixed 512 B heap + 1 024 B stack in the linker script
(`._user_heap_stack`), for a worst-case RAM budget of **2 168 B**.
The Rust binary has no fixed reservation — `cortex-m-rt` leaves all RAM above
`.bss`/`.data` available as stack (~143.9 KB on this device).

### Why Rust Flash is ~3× smaller

**1. No printf / newlib-nano (~3 800 B saved)**

The C project calls `printf` / `HAL_UART_Transmit`, which pulls in newlib-nano's
entire formatted-output subsystem even though only a tiny subset is used:

| Symbol | Size |
|--------|-----:|
| `_vfprintf_r` / `_vfiprintf_r` | 1 136 B |
| `_printf_i` | 540 B |
| `_printf_common` | 222 B |
| `__sflush_r` / `__swsetup_r` | 456 B |
| `_puts_r` | 172 B |
| `_malloc_r` / `_free_r` | 404 B |
| `__udivmoddi4` (64-bit division, pulled in by printf) | 408 B |

Rust uses `core::fmt::Write` — a zero-allocation trait implemented directly on
`Serial`. Only the format specifiers actually used are monomorphised; everything
else is eliminated by the compiler. No heap, no FILE machinery, no C runtime.

**2. HAL: general-purpose vs. focused (~4 000 B saved)**

The STM32 C HAL is designed to handle every chip variant and every peripheral
configuration at runtime. Each driver carries runtime checks, error-state
machines, and callbacks for features this project never uses:

| Symbol | Size |
|--------|-----:|
| `HAL_RCC_OscConfig` | 1 232 B |
| `HAL_UART_Init` + `UART_CheckIdleState` | 1 392 B |
| `HAL_GPIO_Init` | 484 B |
| `HAL_RCC_ClockConfig` | 400 B |
| `HAL_UART_Transmit` | 296 B |

The Rust HAL (`stm32g0xx-hal`) expresses peripheral configuration through the
type system. Choices made at compile time — baud rate, pin mode, PLL factors —
are resolved entirely by the compiler. Only the register writes actually needed
survive into the binary. Link-Time Optimisation (LTO, enabled in `Cargo.toml`)
then eliminates everything else across crate boundaries.

**3. No C runtime startup (~200 B saved)**

The C binary includes `startup_stm32g071xx.s` (zero-init of BSS, copy of DATA,
call to `SystemInit`, call to `main`). `cortex-m-rt` provides an equivalent but
stripped-down reset handler with no SystemInit indirection.

### Why Rust RAM is ~79× smaller (BSS+DATA)

| C symbol | Size | Equivalent in Rust |
|----------|-----:|--------------------|
| `__sf` (stdin/stdout/stderr FILE structs) | 312 B | — (no stdio) |
| `huart2` `UART_HandleTypeDef` | 148 B | zero-size HAL type |
| `_impure_data` newlib reentrant state | 76 B | — |
| `uwTick` HAL tick counter | 4 B | — (SysTick used directly) |
| **Total C BSS** | **628 B** | **8 B** (two `Cell<usize/bool>` statics) |

The two Rust statics (`BLINK_INDEX`, `BUTTON_PRESSED`) occupy exactly 8 bytes —
one `usize` (4 B on Cortex-M0+) and one `bool` padded to 4 B by alignment.
