use std::f32::consts::{FRAC_PI_2, TAU};

/// Shape of the change in speed. Back and Elastic can overshoot the endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Quad,
    Cubic,
    Quart,
    Quint,
    Sine,
    Expo,
    Circ,
    Back,
    Elastic,
    Bounce,
}

impl Curve {
    fn ease_in(self, t: f32) -> f32 {
        match self {
            Self::Quad => t * t,
            Self::Cubic => t.powi(3),
            Self::Quart => t.powi(4),
            Self::Quint => t.powi(5),
            Self::Sine => 1. - (t * FRAC_PI_2).cos(),
            Self::Expo => (10. * (t - 1.)).exp2(),
            Self::Circ => 1. - (1. - t * t).sqrt(),
            Self::Back => t * t * (2.70158 * t - 1.70158),
            Self::Elastic => (10. * (t - 1.)).exp2() * ((t - 1.) * TAU / 0.3).cos(),
            Self::Bounce => {
                let x = (1. - t) * 2.75;
                if x < 1. {
                    1. - x * x
                } else if x < 2. {
                    0.25 - (x - 1.5).powi(2)
                } else if x < 2.5 {
                    0.0625 - (x - 2.25).powi(2)
                } else {
                    0.015625 - (x - 2.625).powi(2)
                }
            }
        }
    }
}

/// Apply a curve at the start, the end, or both halves of each iteration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ease {
    #[default]
    Linear,
    In(Curve),
    Out(Curve),
    InOut(Curve),
}

impl Ease {
    pub(super) fn sample(self, t: f32) -> f32 {
        if t == 0. || t == 1. {
            return t;
        }
        match self {
            Self::Linear => t,
            Self::In(curve) => curve.ease_in(t),
            Self::Out(curve) => 1. - curve.ease_in(1. - t),
            Self::InOut(curve) if t < 0.5 => curve.ease_in(2. * t) * 0.5,
            Self::InOut(curve) => 1. - curve.ease_in(2. * (1. - t)) * 0.5,
        }
    }
}
