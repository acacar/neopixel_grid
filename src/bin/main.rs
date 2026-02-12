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

const PHASE_DURATION: Duration = Duration::from_secs(10);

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

fn xorshift(state: &mut u32) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

/// Map a heat value (0–255) to a fire-palette RGB color.
/// Black → red → orange → yellow → white.
fn heat_color(heat: u8) -> RGB8 {
    let t = heat as u16;
    if t < 86 {
        RGB8 { r: (t * 3) as u8, g: 0, b: 0 }
    } else if t < 171 {
        RGB8 { r: 255, g: ((t - 86) * 3) as u8, b: 0 }
    } else {
        RGB8 { r: 255, g: 255, b: ((t - 171) * 3) as u8 }
    }
}

fn render_rainbow(buf: &mut [RGB8; NUM_LEDS], frame: u16) {
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let hue = ((x + y) as u16 + frame) % 256;
            let color = hsv2rgb(Hsv {
                hue: hue as u8,
                sat: 255,
                val: 255,
            });
            set_pixel(buf, x, y, color);
        }
    }
}

/// Fire2012-style simulation, run independently per column.
/// `heat` is a column-major [GRID_WIDTH][GRID_HEIGHT] buffer where
/// index 0 within each column is the bottom (heat source).
fn render_fire(
    buf: &mut [RGB8; NUM_LEDS],
    heat: &mut [u8; NUM_LEDS],
    rng: &mut u32,
) {
    const COOLING: u32 = 55;
    const SPARKING: u32 = 120;

    for col in 0..GRID_WIDTH {
        let base = col * GRID_HEIGHT;

        // Step 1: Cool down every cell a little
        for row in 0..GRID_HEIGHT {
            let cool = (xorshift(rng) % ((COOLING * 10) / GRID_HEIGHT as u32 + 2)) as u8;
            heat[base + row] = heat[base + row].saturating_sub(cool);
        }

        // Step 2: Heat diffuses upward
        for row in (2..GRID_HEIGHT).rev() {
            heat[base + row] = ((heat[base + row - 1] as u16
                + heat[base + row - 2] as u16
                + heat[base + row - 2] as u16)
                / 3) as u8;
        }

        // Step 3: Random sparks near the bottom
        if xorshift(rng) % 256 < SPARKING {
            let row = (xorshift(rng) % 3) as usize;
            heat[base + row] =
                heat[base + row].saturating_add(160u8 + (xorshift(rng) % 96) as u8);
        }

        // Step 4: Map heat to colors, bottom-up
        for row in 0..GRID_HEIGHT {
            let display_y = GRID_HEIGHT - 1 - row;
            set_pixel(buf, col, display_y, heat_color(heat[base + row]));
        }
    }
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
    let mut heat = [0u8; NUM_LEDS];
    let mut rng: u32 = 48_879;
    let mut fire_active = false;
    let mut phase_start = Instant::now();

    info!("NeoPixel grid initialized, starting animation loop");

    loop {
        let frame_start = Instant::now();

        // Switch animation every 10 seconds
        if phase_start.elapsed() >= PHASE_DURATION {
            fire_active = !fire_active;
            phase_start = Instant::now();
            if fire_active {
                heat = [0u8; NUM_LEDS];
            }
            info!(
                "Switching to {}",
                if fire_active { "fire" } else { "rainbow" }
            );
        }

        if fire_active {
            render_fire(&mut buf, &mut heat, &mut rng);
        } else {
            render_rainbow(&mut buf, frame);
        }

        // Apply brightness limiting and write to LEDs
        led.write(brightness(buf.iter().copied(), 32)).unwrap();

        frame = frame.wrapping_add(1);

        // Target ~50fps (20ms per frame)
        while frame_start.elapsed() < Duration::from_millis(20) {}
    }
}
