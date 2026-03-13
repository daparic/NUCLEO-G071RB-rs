//! NUCLEO-G0B1RE — Blink + Button demo (Rust port of the C HAL project)
//!
//! Hardware:
//!   LED4  : PA5  — green LED, push-pull output
//!   UART  : PA2 (TX) / PA3 (RX) — USART2, 115200 8N1
//!   BTN   : PC13 — USER button, active-low (external pull-up on board)
//!
//! Behaviour:
//!   The LED blinks at a configurable speed.  Pressing USER cycles through
//!   five speeds (1 Hz → ~8 Hz).  Each speed change is printed over UART.
//!
//! Clocks: HSI 16 MHz → PLL (×8, ÷2) → 64 MHz SYSCLK

#![no_std]
#![no_main]

use core::{cell::Cell, fmt::Write};

use cortex_m::{
    delay::Delay,
    interrupt::{free, Mutex},
    peripheral::NVIC,
};
use cortex_m_rt::entry;
use panic_halt as _;

// `stm32g0xx_hal::interrupt` is the device-specific interrupt module (re-exported
// from the stm32g0 PAC).  It must be in scope as `interrupt` so that the
// `#[interrupt]` proc-macro can validate the handler name at compile time.
use stm32g0xx_hal::{
    gpio::SignalEdge,
    interrupt,
    prelude::*,
    rcc::{self, PllConfig, PLLSrc},
    serial::BasicConfig,
    stm32::{self, Interrupt},
};

// ---------------------------------------------------------------------------
// Shared state between the main loop and the EXTI ISR.
// Mutex<Cell<T>> is safe: single-core, accessed only inside critical sections.
// ---------------------------------------------------------------------------
static BLINK_INDEX: Mutex<Cell<usize>> = Mutex::new(Cell::new(0));
static BUTTON_PRESSED: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

/// LED half-period in milliseconds for each speed level.
const BLINK_PERIODS_MS: [u32; 5] = [1000, 500, 250, 125, 62];

// ---------------------------------------------------------------------------
// EXTI4_15 interrupt — fires on the falling edge of PC13 (USER button press).
// ---------------------------------------------------------------------------
#[interrupt]
fn EXTI4_15() {
    // Clear the falling-edge pending flag for EXTI line 13.
    // FPR1 is write-1-to-clear; accessing via raw PAC pointer is the standard
    // pattern when the peripheral is owned by main() and inaccessible here.
    unsafe {
        (*stm32::EXTI::ptr())
            .fpr1()
            .modify(|_, w| unsafe { w.bits(1 << 13) });
    }

    free(|cs| {
        let idx = BLINK_INDEX.borrow(cs).get();
        BLINK_INDEX.borrow(cs).set((idx + 1) % BLINK_PERIODS_MS.len());
        BUTTON_PRESSED.borrow(cs).set(true);
    });
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------
#[entry]
fn main() -> ! {
    let dp = stm32::Peripherals::take().unwrap();
    let cp = cortex_m::Peripherals::take().unwrap();

    // -----------------------------------------------------------------------
    // System clock: HSI (16 MHz) → PLL → 64 MHz
    //   VCO    = HSI / M × N = 16 / 1 × 8 = 128 MHz
    //   SYSCLK = VCO / R     = 128 / 2    =  64 MHz
    // -----------------------------------------------------------------------
    let mut rcc = dp.RCC.freeze(rcc::Config::pll().pll_cfg(PllConfig {
        mux: PLLSrc::HSI,
        m: 1,
        n: 8,
        r: 2,
        q: None,
        p: None,
    }));

    // -----------------------------------------------------------------------
    // GPIO
    // -----------------------------------------------------------------------
    let gpioa = dp.GPIOA.split(&mut rcc);
    let gpioc = dp.GPIOC.split(&mut rcc);

    let mut led = gpioa.pa5.into_push_pull_output();

    // -----------------------------------------------------------------------
    // USART2: PA2 = TX (AF1), PA3 = RX (AF1), 115200 baud 8N1.
    // The HAL configures the alternate function internally via TxPin/RxPin setup().
    // Pins are passed as a tuple; Serial<USART2, FullConfig> implements fmt::Write.
    // -----------------------------------------------------------------------
    let mut serial = dp
        .USART2
        .usart(
            (gpioa.pa2, gpioa.pa3),
            BasicConfig::default().baudrate(115200_u32.bps()),
            &mut rcc,
        )
        .unwrap();

    // -----------------------------------------------------------------------
    // Configure PC13 (USER button) as falling-edge EXTI interrupt.
    //
    // gpio.listen() is used instead of raw register writes because the STM32G0
    // EXTICR field layout differs from older STM32 families: each EXTI line
    // occupies 8 bits (not 4), so the field for line 13 is at EXTICR4[15:8].
    // gpio.listen() computes `(pin % 4) * 8` correctly; raw writes with a
    // 4-bit mask land on the wrong bits and silently leave the routing as PA.
    // -----------------------------------------------------------------------
    let mut exti = dp.EXTI;
    let _btn = gpioc.pc13.listen(SignalEdge::Falling, &mut exti);

    // Enable EXTI4_15 in the NVIC (covers GPIO lines 4–15, including PC13).
    unsafe { NVIC::unmask(Interrupt::EXTI4_15) };

    // -----------------------------------------------------------------------
    // SysTick-based delay (64 MHz system clock)
    // -----------------------------------------------------------------------
    let mut delay = Delay::new(cp.SYST, 64_000_000);

    // Use \r\n line endings: picocom (and most terminals) need CR+LF.
    write!(serial, "== NUCLEO-G0B1RE-rs Blink+Button ==\r\n").ok();
    write!(serial, "Press USER button to increase blink speed.\r\n").ok();
    write!(serial, "[BOOT] speed=0  half-period=1000 ms\r\n").ok();

    // -----------------------------------------------------------------------
    // Main loop
    // -----------------------------------------------------------------------
    loop {
        // Read shared state atomically; clear the button flag if it was set.
        let (idx, pressed) = free(|cs| {
            let was_pressed = BUTTON_PRESSED.borrow(cs).get();
            if was_pressed {
                BUTTON_PRESSED.borrow(cs).set(false);
            }
            (BLINK_INDEX.borrow(cs).get(), was_pressed)
        });

        if pressed {
            write!(
                serial,
                "[BTN] speed={}  half-period={} ms\r\n",
                idx, BLINK_PERIODS_MS[idx]
            )
            .ok();
        }

        led.set_high().unwrap();
        delay.delay_ms(BLINK_PERIODS_MS[idx]);
        led.set_low().unwrap();
        delay.delay_ms(BLINK_PERIODS_MS[idx]);
    }
}
