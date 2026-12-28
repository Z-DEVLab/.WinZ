//! The four marks of Start. They stand still until the pointer comes or Start opens.
use crate::core::bar::StartMark;
use crate::core::look::Look;
use smooth_compose::{Ink, Painter};
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::f32::consts::TAU;
use windows_numerics::Matrix3x2;

const FOLD_BACK: &str =
    "M17.8 20H5.6C4.1 20 3.3 18.1 4.4 17L11.4 10L14 12.6L10.8 15.8H17.8a2.1 2.1 0 0 1 0 4.2Z";
const FOLD_FRONT: &str =
    "M6.2 4H18.4C19.9 4 20.7 5.9 19.6 7L12.6 14L10 11.4L13.2 8.2H6.2a2.1 2.1 0 0 1 0-4.2Z";
const ORBIT: &str = "M12 3.2a8.8 8.8 0 0 1 8.8 8.8M12 20.8a8.8 8.8 0 0 1-8.8-8.8";
const PETAL: &str = "M12 12C6.8 9.6 7.2 3 10.3 1.9L12 3.5L13.7 1.9C16.8 3 17.2 9.6 12 12Z";
const FACETS: [&str; 6] = [
    "M12 12L12 2.5L20.2 7.25Z",
    "M12 12L20.2 7.25L20.2 16.75Z",
    "M12 12L20.2 16.75L12 21.5Z",
    "M12 12L12 21.5L3.8 16.75Z",
    "M12 12L3.8 16.75L3.8 7.25Z",
    "M12 12L3.8 7.25L12 2.5Z",
];
const SHINE: [f32; 6] = [1.0, 0.78, 0.5, 0.34, 0.52, 0.8];
const PATH_OF_LIGHT: [(f32, f32); 4] = [(6.2, 6.1), (17.5, 6.1), (6.5, 17.9), (17.8, 17.9)];

/// After this long the mark looks as at rest again.
pub fn period(mark: StartMark) -> f32 {
    match mark {
        StartMark::Fold => 1.5,
        StartMark::Orbit => 2.4,
        StartMark::Gem => 1.92,
        StartMark::Bloom => 2.6,
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Away and back again within one round.
fn swing(t: f32) -> f32 {
    if t < 0.45 {
        smooth(t / 0.45)
    } else {
        smooth((1.0 - t) / 0.55)
    }
}

fn around(angle: f32, k: f32, dx: f32, dy: f32) -> Matrix3x2 {
    let (sin, cos) = angle.sin_cos();
    let (m11, m12, m21, m22) = (cos * k, sin * k, -sin * k, cos * k);
    Matrix3x2 {
        M11: m11,
        M12: m12,
        M21: m21,
        M22: m22,
        M31: 12.0 - 12.0 * m11 - 12.0 * m21 + dx,
        M32: 12.0 - 12.0 * m12 - 12.0 * m22 + dy,
    }
}

/// The part of the path between two distances from its start.
fn stretch(path: &[(f32, f32)], from: f32, to: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut gone = 0.0;
    for pair in path.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let at = |d: f32| {
            let k = ((d - gone) / long).clamp(0.0, 1.0);
            (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
        };
        if to > gone && from < gone + long {
            if out.is_empty() {
                out.push(at(from));
            }
            out.push(at(to));
        }
        gone += long;
    }
    out
}

/// `t` is the place in the round, 0 to 1; 0 is the mark at rest.
pub fn draw(p: &Painter, mark: StartMark, area: Rect, size: f32, t: f32, look: &Look) {
    let k = size / 24.0;
    let field = Matrix3x2 {
        M11: k,
        M12: 0.0,
        M21: 0.0,
        M22: k,
        M31: area.cx() - size / 2.0,
        M32: area.cy() - size / 2.0,
    };
    let (a, b) = (look.accent, look.second);
    let gap = look.tint;
    match mark {
        StartMark::Fold => {
            let s = swing(t);
            let back = around(0.0, 1.0, -1.3 * s, 1.1 * s) * field;
            let front = around(0.0, 1.0, 1.3 * s, -1.1 * s) * field;
            p.vector(FOLD_BACK, back, &[Ink::Fill(b.alpha(0.82))]);
            p.vector(FOLD_FRONT, front, &[Ink::Line(gap, 1.8), Ink::Fill(a)]);
            if (0.02..0.84).contains(&t) {
                let head = smooth(t / 0.78) * 46.0;
                let shown = smooth(t / 0.12) * smooth((0.84 - t) / 0.12);
                let light = stretch(&PATH_OF_LIGHT, (head - 7.0).max(0.0), head);
                let light: Vec<_> = light
                    .iter()
                    .map(|q| (field.M31 + q.0 * k, field.M32 + q.1 * k))
                    .collect();
                p.trail(&light, 1.5 * k, Color::WHITE.alpha(0.95 * shown));
            }
        }
        StartMark::Orbit => {
            let turn = around(t * TAU, 1.0, 0.0, 0.0) * field;
            p.vector(ORBIT, turn, &[Ink::Line(b.alpha(0.6), 1.9)]);
            let dot = |x: f32, y: f32, r: f32, color: Color| {
                let at =
                    |m: &Matrix3x2| (x * m.M11 + y * m.M21 + m.M31, x * m.M12 + y * m.M22 + m.M32);
                let (x, y) = at(&turn);
                p.circle(x, y, r * k, color);
            };
            dot(20.8, 12.0, 2.2, b);
            dot(3.2, 12.0, 2.2, a);
            let beat = 1.0 + 0.18 * (0.5 - 0.5 * (t * TAU * 2.0).cos());
            dot(12.0, 12.0, 4.0 * beat, a);
        }
        StartMark::Gem => {
            let moving = smooth(t / 0.15) * smooth((1.0 - t) / 0.15);
            for (i, facet) in FACETS.into_iter().enumerate() {
                let wave = 0.66 + 0.34 * ((t - i as f32 / 6.0) * TAU).cos();
                let shine = SHINE[i] + (wave - SHINE[i]) * moving;
                let color = if i % 2 == 0 { a } else { b };
                p.vector(
                    facet,
                    field,
                    &[Ink::Fill(color.alpha(shine)), Ink::Line(gap, 0.7)],
                );
            }
        }
        StartMark::Bloom => {
            let (scale, angle) = if t < 0.3 {
                let s = smooth(t / 0.3);
                (1.0 - 0.4 * s, 14.0 * s)
            } else {
                let s = smooth((t - 0.3) / 0.4);
                (0.6 + 0.4 * s, 14.0 + 58.0 * s)
            };
            for i in 0..5 {
                let turn = (72.0 * i as f32 + angle).to_radians();
                let m = around(turn, scale, 0.0, 0.0) * field;
                let color = if i % 2 == 0 { a } else { b };
                p.vector(PETAL, m, &[Ink::Fill(color), Ink::Line(gap, 0.7)]);
            }
            p.circle(area.cx(), area.cy(), 2.0 * k, look.on_accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_of_a_path_goes_around_its_corners() {
        let path = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(stretch(&path, 2.0, 5.0), [(2.0, 0.0), (5.0, 0.0)]);
        assert_eq!(
            stretch(&path, 8.0, 13.0),
            [(8.0, 0.0), (10.0, 0.0), (10.0, 3.0)]
        );
        assert!(stretch(&path, 25.0, 30.0).is_empty());
    }

    #[test]
    fn every_round_ends_where_it_began() {
        assert!(swing(0.0) < 1e-3 && swing(1.0) < 1e-3);
        assert!((swing(0.45) - 1.0).abs() < 1e-3);
        let m = around(1.0, 0.5, 0.0, 0.0);
        let x = 12.0 * m.M11 + 12.0 * m.M21 + m.M31;
        assert!((x - 12.0).abs() < 1e-4, "turns around the middle");
    }
}
