//! Arithmetic on `[f64; 3]`.

/// A point or a direction, as `[x, y, z]`.
pub type Vec3 = [f64; 3];

/// `a + b`.
pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a` made longer or shorter.
pub fn scale(a: Vec3, by: f64) -> Vec3 {
    a.map(|axis| axis * by)
}

/// How far one point is from another.
pub fn distance(a: Vec3, b: Vec3) -> f64 {
    length(sub(a, b))
}

pub(crate) fn length([x, y, z]: Vec3) -> f64 {
    x.hypot(y).hypot(z)
}

pub(crate) fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
