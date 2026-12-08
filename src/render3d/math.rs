//! Small vector helpers.

use super::*;

pub(super) fn sub(a: Point3, b: Point3) -> Point3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn dot(a: Point3, b: Point3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross(a: Point3, b: Point3) -> Point3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn normalize(value: Point3) -> Option<Point3> {
    let length = dot(value, value).sqrt();
    if length.is_finite() && length > 0.0001 {
        Some([value[0] / length, value[1] / length, value[2] / length])
    } else {
        None
    }
}
