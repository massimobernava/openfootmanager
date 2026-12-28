use rand::{Rng, RngExt};
use serde::Serialize;
use std::ops::{Add, Mul, Sub};

/// A point or a displacement on the pitch, in metres. The attack goes towards larger `x`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

/// To two decimals.
pub(crate) fn rounded(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// To the centimetre, which is all the viewer shows.
    pub(crate) fn rounded(self) -> Self {
        Self::new(rounded(self.x), rounded(self.y))
    }

    pub fn length(self) -> f64 {
        // Not `hypot`: it guards against overflows a pitch cannot cause, at several times the cost.
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn distance(self, other: Self) -> f64 {
        (self - other).length()
    }

    /// The unit vector, or zero for a vector too short to have a direction.
    pub fn unit(self) -> Self {
        let length = self.length();
        if length < 1e-6 {
            Self::default()
        } else {
            self * (1.0 / length)
        }
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub fn rotated(self, radians: f64) -> Self {
        let (sin, cos) = radians.sin_cos();
        Self::new(self.x * cos - self.y * sin, self.x * sin + self.y * cos)
    }

    pub fn capped(self, longest: f64) -> Self {
        if self.length() > longest {
            self.unit() * longest
        } else {
            self
        }
    }

    /// The angle to `other`, from 0 (same way) to pi (opposite).
    pub fn angle_to(self, other: Self) -> f64 {
        self.unit().dot(other.unit()).clamp(-1.0, 1.0).acos()
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;
    fn mul(self, by: f64) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}

/// The point of the segment `from`-`to` closest to `point`.
pub fn closest_on_segment(from: Vec2, to: Vec2, point: Vec2) -> Vec2 {
    let along = to - from;
    let length_squared = along.dot(along);
    if length_squared < 1e-9 {
        return from;
    }
    let share = ((point - from).dot(along) / length_squared).clamp(0.0, 1.0);
    from + along * share
}

pub fn logistic(value: f64) -> f64 {
    1.0 / (1.0 + (-value).exp())
}

pub fn chance(rng: &mut impl Rng, probability: f64) -> bool {
    rng.random_range(0.0..1.0f64) < probability
}

/// A draw from the standard normal distribution (Box-Muller).
pub fn normal(rng: &mut impl Rng) -> f64 {
    let radius = (-2.0 * rng.random_range(1e-12..1.0f64).ln()).sqrt();
    radius * (std::f64::consts::TAU * rng.random_range(0.0..1.0f64)).cos()
}
