//! The night look: a fixed warm filter and one step more dimming that come on in the evening and
//! go at seven, and the levels Travel borrows from it.

use slot_gfx::{blue_light_gain, dim_gain, BLUE_LIGHT_MAX};
use slot_store::DIM_MAX;

/// The warm-filter step held at night, about two thirds of the way up.
pub const NIGHT_BLUE: u8 = BLUE_LIGHT_MAX * 2 / 3;

/// The hour the night look ends.
pub const NIGHT_END_HOUR: i64 = 7;

/// How long the look takes to come in or go out.
pub const EASE_SECS: f32 = 3.0;

/// The brightest the backlight may be while Travel is on: the middle step.
pub const TRAVEL_BRIGHTNESS: u8 = 4;

/// What one more step of dimming does to the picture.
const ONE_STEP: f32 = 0.8;

/// Whether `local_secs`, in the owner's time zone, falls between `from_hour` and seven in the morning.
pub fn is_night(local_secs: i64, from_hour: u8) -> bool {
    let hour = local_secs.rem_euclid(86_400) / 3_600;
    hour >= i64::from(from_hour) || hour < NIGHT_END_HOUR
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// The filter gain `mix` of the way from the owner's setting to the night one, which is never
/// weaker than what they chose.
pub fn blue_gain(owner: u8, mix: f32) -> [f32; 3] {
    let day = blue_light_gain(owner);
    let night = blue_light_gain(owner.max(NIGHT_BLUE));
    [0, 1, 2].map(|i| lerp(day[i], night[i], mix))
}

/// The dimming gain `mix` of the way from the owner's setting to one step darker, which stops at
/// the darkest step the owner could have chosen.
pub fn dim_gain_at(owner: u8, mix: f32) -> f32 {
    let day = dim_gain(owner);
    let night = day.min((day * ONE_STEP).max(dim_gain(DIM_MAX)));
    lerp(day, night, mix)
}
