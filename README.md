# NUCLEO-G071RB — Blink + Button (Rust)

Rust port of the STM32 HAL C demo at [`../NUCLEO-G071RB/`](../NUCLEO-G071RB/).

Pressing the **USER** button cycles the onboard LED through five blink speeds.
Each speed change is reported over the virtual COM port (USART2 via ST-LINK).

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

## Crate dependencies

| Crate | Version | Role |
|-------|---------|------|
| `stm32g0xx-hal` | 0.2 | STM32G0 peripheral HAL |
| `cortex-m` | 0.7 | Core peripherals, critical sections, SysTick delay |
| `cortex-m-rt` | 0.7 | Reset handler, vector table, `#[entry]`, `#[interrupt]` |
| `panic-halt` | 0.2 | Panic handler (infinite loop) |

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
== NUCLEO-G071RB Blink+Button ==
Press USER button to increase blink speed.
[BOOT] speed=0  half-period=1000 ms
[BTN] speed=1  half-period=500 ms
[BTN] speed=2  half-period=250 ms
```

## Size comparison

| | Flash | RAM |
|-|------:|----:|
| C (STM32 HAL + newlib-nano) | 14 224 B | 2 168 B |
| Rust | 3 344 B | 8 B |
