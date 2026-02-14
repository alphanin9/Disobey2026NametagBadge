#![no_std]
#![no_main]

use core::cmp::{max, min};
use core::sync::atomic::{AtomicU32, Ordering};

use defmt::info;
#[allow(clippy::wildcard_imports)]
use disobey2026badge::*;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use embedded_graphics::{pixelcolor::Rgb565, prelude::*, primitives::Rectangle};
use esp_backtrace as _;
use esp_hal::timer::timg::TimerGroup;
use esp_println as _;
use palette::Srgb;

esp_bootloader_esp_idf::esp_app_desc!();

const W: u32 = 320;
const H: u32 = 170;
const FRAME_MS: u64 = 40;

const NAME: &str = "alphanine";
const NAME_COLOR: Rgb565 = Rgb565::BLACK;
const NAME_COLOR_LINE_EFFECT: Rgb565 = Rgb565::WHITE;
const BG_YELLOW: Rgb565 = Rgb565::new(30, 57, 0); // #F3E600

const BOTTOM_TEXTS: [&str; 7] = [
    "d1s0b3y",
    "mov cr3,0xDEADBEEF",
    "I made an anime girl play CP2077",
    "mvm",
    "oops vibedriving timeout 2 big",
    "disobey 2026 ctf mvps: claude, codex and chatgpt",
    "please wish trixter happy birthday!",
];
const BOTTOM_TEXT_HOLD_FRAMES: u32 = 110;

const LINE_EFFECT_PERIOD_FRAMES: u32 = 360;
const LINE_EFFECT_DURATION_FRAMES: u32 = 70;

const GLYPH_W: u32 = 5;
const GLYPH_H: u32 = 7;
const GLYPH_GAP: u32 = 1;

static FRAME_COUNTER: AtomicU32 = AtomicU32::new(0);
static BOTTOM_TEXT_ADVANCE: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy)]
struct TextLayout {
    scale: u32,
    x: i32,
    y: i32,
    char_count: u32,
}

fn text_width(chars: u32) -> u32 {
    if chars == 0 {
        0
    } else {
        chars * GLYPH_W + (chars - 1) * GLYPH_GAP
    }
}

fn centered_layout(text: &str, area_x: u32, area_y: u32, area_w: u32, area_h: u32) -> TextLayout {
    let char_count = text.chars().count() as u32;
    if char_count == 0 {
        return TextLayout {
            scale: 1,
            x: area_x as i32,
            y: area_y as i32,
            char_count: 0,
        };
    }

    let base_w = text_width(char_count);
    let scale = max(1, min(area_w / base_w, area_h / GLYPH_H));
    let w = base_w * scale;
    let h = GLYPH_H * scale;

    TextLayout {
        scale,
        x: (area_x + (area_w - w) / 2) as i32,
        y: (area_y + (area_h - h) / 2) as i32,
        char_count,
    }
}

fn bottom_layout(text: &str) -> TextLayout {
    let char_count = text.chars().count() as u32;
    if char_count == 0 {
        return TextLayout {
            scale: 1,
            x: 0,
            y: 0,
            char_count: 0,
        };
    }

    let base_w = text_width(char_count);
    let max_w = W - 12;
    let fit_scale = if base_w == 0 { 1 } else { max_w / base_w };
    let scale = max(1, min(2, fit_scale));
    let w = base_w * scale;
    let h = GLYPH_H * scale;

    TextLayout {
        scale,
        x: ((W - w) / 2) as i32,
        y: (H - h - 6) as i32,
        char_count,
    }
}

fn bottom_text(frame: u32) -> &'static str {
    let time_idx = frame / BOTTOM_TEXT_HOLD_FRAMES;
    let click_idx = BOTTOM_TEXT_ADVANCE.load(Ordering::Relaxed);
    let idx = ((time_idx.wrapping_add(click_idx)) as usize) % BOTTOM_TEXTS.len();
    BOTTOM_TEXTS[idx]
}

fn line_effect_enabled(frame: u32) -> bool {
    let phase = frame % LINE_EFFECT_PERIOD_FRAMES;
    phase >= LINE_EFFECT_PERIOD_FRAMES - LINE_EFFECT_DURATION_FRAMES
}

fn hash_u32(mut x: u32) -> u32 {
    x = x.wrapping_mul(2654435761);
    x ^= x >> 16;
    x = x.wrapping_mul(2246822519);
    x ^= x >> 13;
    x
}

fn row_jitter_x(frame: u32, row: u32) -> i32 {
    let step = frame / 2;
    let seed = step.wrapping_mul(911).wrapping_add(row.wrapping_mul(37));
    (hash_u32(seed) % 5) as i32 - 2
}

fn row_jitter_x_small(frame: u32, row: u32) -> i32 {
    let step = frame / 3;
    let seed = step
        .wrapping_mul(577)
        .wrapping_add(row.wrapping_mul(29))
        .wrapping_add(0xBEEF);
    (hash_u32(seed) % 3) as i32 - 1
}

fn line_effect_pixel(px: i32, py: i32, frame: u32) -> Rgb565 {
    let t = frame as i32;

    if (py + t / 2) % 13 == 0 {
        return Rgb565::BLACK;
    }

    let stripe = (px * 3 + py * 5 + t * 4) & 31;
    if stripe < 5 {
        Rgb565::new(31, 0, 0)
    } else if stripe < 10 {
        Rgb565::new(16, 0, 0)
    } else {
        Rgb565::BLACK
    }
}

fn glyph(ch: char) -> Option<[u8; 7]> {
    match ch {
        'A' | 'a' => Some([
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ]),
        'B' | 'b' => Some([
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ]),
        'C' | 'c' => Some([
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ]),
        'D' | 'd' => Some([
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ]),
        'E' | 'e' => Some([
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ]),
        'F' | 'f' => Some([
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ]),
        'G' | 'g' => Some([
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ]),
        'H' | 'h' => Some([
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ]),
        'I' | 'i' => Some([
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ]),
        'J' | 'j' => Some([
            0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
        ]),
        'K' | 'k' => Some([
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ]),
        'L' | 'l' => Some([
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ]),
        'M' | 'm' => Some([
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ]),
        'N' | 'n' => Some([
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ]),
        'O' | 'o' => Some([
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ]),
        'P' | 'p' => Some([
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ]),
        'Q' | 'q' => Some([
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ]),
        'R' | 'r' => Some([
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ]),
        'S' | 's' => Some([
            0b01110, 0b10001, 0b10000, 0b01110, 0b00001, 0b10001, 0b01110,
        ]),
        'T' | 't' => Some([
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ]),
        'U' | 'u' => Some([
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ]),
        'V' | 'v' => Some([
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ]),
        'W' | 'w' => Some([
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ]),
        'X' | 'x' => Some([
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ]),
        'Y' | 'y' => Some([
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ]),
        'Z' | 'z' => Some([
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ]),
        '0' => Some([
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ]),
        '1' => Some([
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ]),
        '2' => Some([
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ]),
        '3' => Some([
            0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110,
        ]),
        '4' => Some([
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ]),
        '5' => Some([
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ]),
        '6' => Some([
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ]),
        '7' => Some([
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ]),
        '8' => Some([
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ]),
        '9' => Some([
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ]),
        ' ' => Some([
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000,
        ]),
        '-' => Some([
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ]),
        ':' => Some([
            0b00000, 0b00100, 0b00000, 0b00000, 0b00000, 0b00100, 0b00000,
        ]),
        ',' => Some([
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b01000,
        ]),
        '.' => Some([
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00000,
        ]),
        '!' => Some([
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ]),

        _ => None,
    }
}

fn is_text_pixel_row_jitter(layout: TextLayout, text: &str, px: i32, py: i32, frame: u32) -> bool {
    if layout.char_count == 0 {
        return false;
    }

    let ry = py - layout.y;
    if ry < 0 {
        return false;
    }
    let ry = ry as u32;
    let h = GLYPH_H * layout.scale;
    if ry >= h {
        return false;
    }

    let jitter_x = row_jitter_x_small(frame, ry);
    let rx = px - (layout.x + jitter_x);
    if rx < 0 {
        return false;
    }
    let rx = rx as u32;

    let char_stride = (GLYPH_W + GLYPH_GAP) * layout.scale;
    let char_idx = rx / char_stride;
    if char_idx >= layout.char_count {
        return false;
    }

    let within_char = rx % char_stride;
    if within_char >= GLYPH_W * layout.scale {
        return false;
    }

    let glyph_row = ry / layout.scale;
    let glyph_col = within_char / layout.scale;

    if let Some(ch) = text.chars().nth(char_idx as usize) {
        if let Some(rows) = glyph(ch) {
            return ((rows[glyph_row as usize] >> (GLYPH_W - 1 - glyph_col)) & 1) == 1;
        }
    }
    false
}

fn is_name_pixel(layout: TextLayout, px: i32, py: i32, frame: u32) -> bool {
    if layout.char_count == 0 {
        return false;
    }

    let ry = py - layout.y;
    if ry < 0 {
        return false;
    }
    let ry = ry as u32;
    let h = GLYPH_H * layout.scale;
    if ry >= h {
        return false;
    }

    let jitter_x = row_jitter_x(frame, ry);
    let rx = px - (layout.x + jitter_x);
    if rx < 0 {
        return false;
    }
    let rx = rx as u32;

    let char_stride = (GLYPH_W + GLYPH_GAP) * layout.scale;
    let char_idx = rx / char_stride;
    if char_idx >= layout.char_count {
        return false;
    }

    let within_char = rx % char_stride;
    if within_char >= GLYPH_W * layout.scale {
        return false;
    }

    let glyph_row = ry / layout.scale;
    let glyph_col = within_char / layout.scale;

    if let Some(ch) = NAME.chars().nth(char_idx as usize) {
        if let Some(rows) = glyph(ch) {
            return ((rows[glyph_row as usize] >> (GLYPH_W - 1 - glyph_col)) & 1) == 1;
        }
    }
    false
}

fn led_color(frame: u32, idx: usize, red_phase: bool) -> Srgb<u8> {
    let seed = hash_u32(
        frame
            .wrapping_mul(131)
            .wrapping_add((idx as u32).wrapping_mul(19)),
    );
    if red_phase {
        let flicker = (seed & 0x7F) as u8;
        let blink = ((seed >> 8) & 0x0F) < 3;
        let r = if blink {
            12
        } else {
            110u8.saturating_add(flicker)
        };
        let g = r / 14;
        Srgb::new(r, g, 0)
    } else {
        let flicker = (seed & 0x1F) as u8;
        let r = 150u8.saturating_add(flicker / 2);
        let g = 135u8.saturating_add(flicker / 3);
        Srgb::new(r, g, 0)
    }
}

fn draw_frame(display: &mut Display, frame: u32, name_layout: TextLayout) {
    let active_line_effect = line_effect_enabled(frame);
    let bottom = bottom_text(frame);
    let bottom_layout = bottom_layout(bottom);

    let area = Rectangle::new(Point::zero(), Size::new(W, H));
    let pixels = (0u32..(W * H)).map(|i| {
        let px = (i % W) as i32;
        let py = (i / W) as i32;

        if is_name_pixel(name_layout, px, py, frame) {
            if active_line_effect {
                NAME_COLOR_LINE_EFFECT
            } else {
                NAME_COLOR
            }
        } else if is_text_pixel_row_jitter(bottom_layout, bottom, px, py, frame) {
            if active_line_effect {
                Rgb565::new(31, 0, 0)
            } else {
                Rgb565::BLACK
            }
        } else if active_line_effect {
            line_effect_pixel(px, py, frame)
        } else {
            BG_YELLOW
        }
    });
    display.fill_contiguous(&area, pixels).unwrap();
}

#[embassy_executor::task]
async fn display_task(display: &'static mut Display<'static>, backlight: &'static mut Backlight) {
    info!("alphanine badge app started");
    backlight.on();

    let margin = 10;
    let reserved_bottom = 30;
    let name_layout = centered_layout(
        NAME,
        margin,
        margin,
        W - margin * 2,
        H - margin * 2 - reserved_bottom,
    );

    let mut frame = 0u32;
    loop {
        FRAME_COUNTER.store(frame, Ordering::Relaxed);
        draw_frame(display, frame, name_layout);
        frame = frame.wrapping_add(1);
        Timer::after(Duration::from_millis(FRAME_MS)).await;
    }
}

#[embassy_executor::task]
async fn led_task(leds: &'static mut Leds<'static>) {
    info!("led sync task started");
    loop {
        let frame = FRAME_COUNTER.load(Ordering::Relaxed);
        let red_phase = line_effect_enabled(frame);
        for i in 0..leds.len() {
            leds.set(i, led_color(frame, i, red_phase));
        }
        leds.update().await;
        Timer::after(Duration::from_millis(FRAME_MS)).await;
    }
}

#[embassy_executor::task]
async fn button_task(buttons: &'static mut Buttons) {
    info!("button task started (A button advances bottom text)");
    loop {
        Buttons::debounce_press_and_release(&mut buttons.a).await;
        BOTTOM_TEXT_ADVANCE.fetch_add(1, Ordering::Relaxed);
    }
}

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    let peripherals = disobey2026badge::init();
    let resources = split_resources!(peripherals);

    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);

    let display = mk_static!(Display<'static>, resources.display.into());
    let backlight = mk_static!(Backlight, resources.backlight.into());
    let leds = mk_static!(Leds<'static>, resources.leds.into());
    let buttons = mk_static!(Buttons, resources.buttons.into());
    spawner.must_spawn(display_task(display, backlight));
    spawner.must_spawn(led_task(leds));
    spawner.must_spawn(button_task(buttons));

    loop {
        Timer::after(Duration::from_secs(600)).await;
    }
}
