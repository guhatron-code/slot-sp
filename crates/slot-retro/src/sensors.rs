use std::ffi::c_uint;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use crate::ffi::{SENSOR_ACCELEROMETER_X, SENSOR_ACCELEROMETER_Y, SENSOR_GYROSCOPE_Z};

/// Turn rate in radians a second that a stick pushed all the way over gives a game that reads a
/// gyroscope.
const GYRO_FULL: f32 = 2.0;

/// What a cartridge's tilt and turn sensors read, shared between the core that asks and the host that
/// answers. The host sets one tilt, stick-shaped from -1 to 1 on each side; the core reads it as an
/// accelerometer in g and as a gyroscope turn rate.
#[derive(Clone, Default)]
pub struct Sensors(Arc<Inner>);

#[derive(Default)]
struct Inner {
    wanted: AtomicBool,
    x: AtomicU32,
    y: AtomicU32,
}

impl Sensors {
    pub fn set_wanted(&self, on: bool) {
        self.0.wanted.store(on, Ordering::Relaxed);
    }

    /// The core has switched a sensor on, so a game here is waiting for tilt.
    pub fn wanted(&self) -> bool {
        self.0.wanted.load(Ordering::Relaxed)
    }

    pub fn set_tilt(&self, x: f32, y: f32) {
        self.0.x.store(x.to_bits(), Ordering::Relaxed);
        self.0.y.store(y.to_bits(), Ordering::Relaxed);
    }

    pub fn tilt(&self) -> (f32, f32) {
        (
            f32::from_bits(self.0.x.load(Ordering::Relaxed)),
            f32::from_bits(self.0.y.load(Ordering::Relaxed)),
        )
    }

    /// The value a core gets for one of libretro's sensor ids.
    pub fn read(&self, id: c_uint) -> f32 {
        let (x, y) = self.tilt();
        match id {
            SENSOR_ACCELEROMETER_X => x,
            SENSOR_ACCELEROMETER_Y => y,
            SENSOR_GYROSCOPE_Z => x * GYRO_FULL,
            _ => 0.0,
        }
    }
}
