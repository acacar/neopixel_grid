#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use defmt::info;
use esp_hal::clock::CpuClock;
use esp_hal::main;
use esp_hal::rmt::Rmt;
use esp_hal::time::{Duration, Instant, Rate};
use esp_hal_smartled::{smart_led_buffer, SmartLedsAdapter};
use smart_leds::hsv::{hsv2rgb, Hsv};
use smart_leds::{brightness, SmartLedsWrite, RGB8};
use {esp_backtrace as _, esp_println as _};

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

const GRID_WIDTH: usize = 16;
const GRID_HEIGHT: usize = 16;
const NUM_LEDS: usize = GRID_WIDTH * GRID_HEIGHT;

/// Serpentine mapping: even rows L-to-R, odd rows R-to-L.
fn xy_to_index(x: usize, y: usize) -> usize {
    if y.is_multiple_of(2) {
        y * GRID_WIDTH + x
    } else {
        y * GRID_WIDTH + (GRID_WIDTH - 1 - x)
    }
}

fn set_pixel(buf: &mut [RGB8; NUM_LEDS], x: usize, y: usize, color: RGB8) {
    buf[xy_to_index(x, y)] = color;
}

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[main]
fn main() -> ! {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    let rmt = Rmt::new(peripherals.RMT, Rate::from_mhz(80)).unwrap();
    let mut rmt_buffer = smart_led_buffer!(NUM_LEDS);
    let mut led = SmartLedsAdapter::new(rmt.channel0, peripherals.GPIO0, &mut rmt_buffer);

    let mut buf = [RGB8::default(); NUM_LEDS];
    let mut frame: u16 = 0;

    info!("NeoPixel grid initialized, starting animation loop");

    loop {
        let frame_start = Instant::now();

        // Diagonal rainbow wave
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let hue = ((x + y) as u16 + frame) % 256;
                let color = hsv2rgb(Hsv {
                    hue: hue as u8,
                    sat: 255,
                    val: 255,
                });
                set_pixel(&mut buf, x, y, color);
            }
        }

        // Apply brightness limiting and write to LEDs
        led.write(brightness(buf.iter().copied(), 32)).unwrap();

        frame = frame.wrapping_add(1);

        // Target ~50fps (20ms per frame)
        while frame_start.elapsed() < Duration::from_millis(20) {}
    }
}
