//! NUCLEO-G071RB — Blink + Button demo (Rust port of the C HAL project)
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
// `#[cortex_m_rt::interrupt]` proc-macro can validate the handler name.
use stm32g0xx_hal::{
    interrupt,
    prelude::*,
    rcc::{self, PllConfig, PLLSrc},
    serial::FullConfig,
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
//
// STM32G0 EXTI register offsets (RM0444 §19.4):
//   FPR1 @ base+0x10 — Falling-edge Pending Register (write-1-to-clear)
// ---------------------------------------------------------------------------
#[interrupt]
fn EXTI4_15() {
    // Clear the falling-edge pending flag for EXTI line 13 (write-1-to-clear).
    unsafe {
        core::ptr::write_volatile(
            (stm32::EXTI::ptr() as usize + 0x10) as *mut u32,
            1 << 13,
        );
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
    // PC13 USER button: board has an external pull-up; no internal pull needed.
    let _btn = gpioc.pc13.into_floating_input();

    // -----------------------------------------------------------------------
    // USART2: PA2 = TX (AF1), PA3 = RX (AF1), 115200 baud 8N1.
    // The HAL configures the alternate function internally via TxPin/RxPin setup().
    // Pins are passed as a tuple; Serial<USART2, FullConfig> implements fmt::Write.
    // -----------------------------------------------------------------------
    let mut serial = dp
        .USART2
        .usart(
            (gpioa.pa2, gpioa.pa3),
            FullConfig::default().baudrate(115200_u32.bps()),
            &mut rcc,
        )
        .unwrap();

    // -----------------------------------------------------------------------
    // Configure EXTI line 13 for falling-edge interrupt on PC13 (USER button).
    //
    // STM32G0 EXTI register offsets (RM0444 §19.4):
    //   FTSR1   @ base+0x04 — Falling Trigger Selection Register
    //   EXTICR4 @ base+0x6C — GPIO port selection for lines 12–15
    //   IMR1    @ base+0x80 — Interrupt Mask Register
    //
    // Note: in STM32G0 the EXTICR registers live inside the EXTI peripheral
    // (not in SYSCFG as on older STM32 families).
    // -----------------------------------------------------------------------
    unsafe {
        let base = stm32::EXTI::ptr() as usize;

        // EXTICR4 bits [7:4] = EXTI13 source: Port C = 0b0010
        let exticr4 = (base + 0x6C) as *mut u32;
        core::ptr::write_volatile(
            exticr4,
            (core::ptr::read_volatile(exticr4) & !(0xF << 4)) | (0b0010 << 4),
        );

        // FTSR1 bit 13: enable falling-edge trigger for line 13
        let ftsr1 = (base + 0x04) as *mut u32;
        core::ptr::write_volatile(ftsr1, core::ptr::read_volatile(ftsr1) | (1 << 13));

        // IMR1 bit 13: unmask EXTI line 13
        let imr1 = (base + 0x80) as *mut u32;
        core::ptr::write_volatile(imr1, core::ptr::read_volatile(imr1) | (1 << 13));

        // Enable EXTI4_15 in the NVIC
        NVIC::unmask(Interrupt::EXTI4_15);
    }

    // -----------------------------------------------------------------------
    // SysTick-based delay (64 MHz system clock)
    // -----------------------------------------------------------------------
    let mut delay = Delay::new(cp.SYST, 64_000_000);

    writeln!(serial, "== NUCLEO-G071RB-rs Blink+Button ==").ok();
    writeln!(serial, "Press USER button to increase blink speed.").ok();
    writeln!(serial, "[BOOT] speed=0  half-period=1000 ms").ok();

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
            writeln!(
                serial,
                "[BTN] speed={}  half-period={} ms",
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
