#![cfg(all(feature = "snes", target_os = "macos"))]

mod common;

use std::collections::VecDeque;

use common::{clocked, tmp_root_with_carts};
use slot::frontend::Frontend;
use slot_gfx::{Compositor, HeadlessSurface, OUT_H, OUT_W};
use slot_input::{InputSource, Millis, RawEvent};
use slot_power::{Battery, Charge, SimPlatform};
use slot_store::{read_slot_state, write_slot_state, BatteryShows};

/// Set SCRATCH_PNG_DIR to write battery-<name>.png.
struct Quiet(VecDeque<Vec<RawEvent>>);

impl InputSource for Quiet {
    fn poll(&mut self, _now: Millis) -> Vec<RawEvent> {
        self.0.pop_front().unwrap_or_default()
    }
}

/// The shelf with the battery at 84 percent and, if `fallen`, half an hour of it falling.
fn shelf(c: &mut Compositor, shows: BatteryShows, fallen: bool, name: &str) -> Vec<u8> {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    clocked(d.path());
    let mut s = read_slot_state(d.path());
    s.battery_shows = shows;
    write_slot_state(d.path(), &s).unwrap();
    let mut f = Frontend::boot(Box::new(SimPlatform::at(d.path().to_path_buf())));
    f.upload_faces(c);
    f.advance(&mut Quiet(VecDeque::new()));
    let seconds = if fallen { 30 } else { 1 };
    for i in 0..=seconds {
        f.app_mut().note_battery(
            Battery {
                percent: 90 - (i / 5) as u8,
                charge: Charge::Discharging,
            },
            i as f64 * 60.0,
        );
    }
    f.advance(&mut Quiet(VecDeque::new()));
    f.compose(c);
    f.compose(c);
    let px = c.read_frame();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let file = std::fs::File::create(format!("{dir}/battery-{name}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
    px
}

/// The status bar's left half, where the battery is.
fn bar(px: &[u8]) -> Vec<u8> {
    let row = OUT_W as usize * 4;
    let top = (OUT_H - slot_ui::BAR_H as u32) as usize;
    (top..OUT_H as usize)
        .flat_map(|y| px[y * row..y * row + row / 2].to_vec())
        .collect()
}

#[test]
fn the_bar_prints_the_percentage_or_the_time_left_as_the_setting_says() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let percent = bar(&shelf(&mut c, BatteryShows::Percent, true, "percent"));
    let time = bar(&shelf(&mut c, BatteryShows::TimeLeft, true, "time"));
    assert_ne!(percent, time, "the bar printed the same for both settings");
}

#[test]
fn time_left_prints_the_percentage_while_there_is_no_estimate() {
    let Ok(surface) = HeadlessSurface::new() else {
        return;
    };
    let Ok(mut c) = Compositor::new(&surface) else {
        return;
    };
    let percent = bar(&shelf(
        &mut c,
        BatteryShows::Percent,
        false,
        "young-percent",
    ));
    let time = bar(&shelf(&mut c, BatteryShows::TimeLeft, false, "young-time"));
    assert_eq!(
        percent, time,
        "with no estimate the bar must show the percentage"
    );
}
