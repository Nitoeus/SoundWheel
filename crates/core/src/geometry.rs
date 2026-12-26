//! Wheel geometry: angles are clockwise from the top, in radians.

use std::f32::consts::TAU;

pub fn slice_angle(count: usize) -> f32 {
    TAU / count as f32
}

/// The slice under the pointer offset, or `None` inside the dead zone.
pub fn hit_test(dx: f32, dy: f32, count: usize, dead_zone: f32) -> Option<usize> {
    if count == 0 || !dx.is_finite() || !dy.is_finite() || dx.hypot(dy) < dead_zone {
        return None;
    }
    let slice = slice_angle(count);
    let angle = dx.atan2(-dy).rem_euclid(TAU);
    Some(((angle + slice / 2.0) / slice).floor() as usize % count)
}

pub fn point_on_circle(center: (f32, f32), radius: f32, angle: f32) -> (f32, f32) {
    (
        center.0 + radius * angle.sin(),
        center.1 - radius * angle.cos(),
    )
}

/// Shortens the vector to at most `max` without changing its direction.
pub fn clamp_length(v: (f32, f32), max: f32) -> (f32, f32) {
    let length = v.0.hypot(v.1);
    if length > max && length > 0.0 {
        (v.0 * max / length, v.1 * max / length)
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_finds_slices_clockwise_from_the_top() {
        assert_eq!(hit_test(0.0, -100.0, 4, 28.0), Some(0));
        assert_eq!(hit_test(100.0, 0.0, 4, 28.0), Some(1));
        assert_eq!(hit_test(0.0, 100.0, 4, 28.0), Some(2));
        assert_eq!(hit_test(-100.0, 0.0, 4, 28.0), Some(3));
        assert_eq!(hit_test(-1.0, -100.0, 12, 28.0), Some(0));
    }

    #[test]
    fn hit_test_ignores_the_dead_zone_and_bad_input() {
        assert_eq!(hit_test(10.0, 10.0, 8, 28.0), None);
        assert_eq!(hit_test(100.0, 0.0, 0, 28.0), None);
        assert_eq!(hit_test(f32::NAN, 0.0, 8, 28.0), None);
    }

    #[test]
    fn every_slice_center_hits_its_own_slice() {
        for count in 1..=12 {
            for i in 0..count {
                let (x, y) = point_on_circle((0.0, 0.0), 100.0, slice_angle(count) * i as f32);
                assert_eq!(hit_test(x, y, count, 28.0), Some(i));
            }
        }
    }

    #[test]
    fn clamp_length_keeps_direction() {
        let (x, y) = clamp_length((30.0, 40.0), 5.0);
        assert!((x - 3.0).abs() < 1e-4 && (y - 4.0).abs() < 1e-4);
        assert_eq!(clamp_length((1.0, 1.0), 5.0), (1.0, 1.0));
    }
}
