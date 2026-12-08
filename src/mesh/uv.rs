//! GTA2 packed-face orientation and tile-local UV generation.
//!
//! This mirrors GTA2-RE `renderer::mesh::FACE_FLAGS`, `tile_corners`,
//! `face_uv`, `triangle_uv`, and `FaceKind`; no renderer or style file is
//! required to produce UVs.

use super::FaceKind;

pub const FACE_FLAGS: [[u8; 8]; 8] = [
    // Left
    [0x23, 0x33, 0x43, 0x53, 0x63, 0x73, 0x03, 0x13],
    // Right
    [0x64, 0x74, 0x04, 0x14, 0x24, 0x34, 0x44, 0x54],
    // Top
    [0x41, 0x49, 0x61, 0x69, 0x01, 0x09, 0x21, 0x29],
    // Bottom
    [0x02, 0x0A, 0x22, 0x2A, 0x42, 0x4A, 0x62, 0x6A],
    // Lid
    [0x00, 0x08, 0x20, 0x28, 0x40, 0x48, 0x60, 0x68],
    // DiagonalLeft
    [0x25, 0x35, 0x45, 0x55, 0x65, 0x75, 0x05, 0x15],
    // DiagonalRight
    [0x65, 0x75, 0x05, 0x15, 0x25, 0x35, 0x45, 0x55],
    // DiagonalLid
    [0x05, 0x0D, 0x25, 0x2D, 0x45, 0x4D, 0x65, 0x6D],
];

pub fn face_kind_index(kind: FaceKind) -> usize {
    match kind {
        FaceKind::Left => 0,
        FaceKind::Right => 1,
        FaceKind::Top => 2,
        FaceKind::Bottom => 3,
        FaceKind::Lid => 4,
        FaceKind::DiagonalLeft => 5,
        FaceKind::DiagonalRight => 6,
        FaceKind::DiagonalLid => 7,
    }
}

pub fn tile_corners(mut flags: u8) -> [(f32, f32); 4] {
    let mut corners = match flags & 0x60 {
        0x20 => [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        0x60 => [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        _ => {
            if (flags & 0x60) == 0x40 {
                flags ^= 0x18;
            }
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        }
    };
    if flags & 0x08 != 0 {
        corners.swap(0, 1);
        corners.swap(2, 3);
    }
    if flags & 0x10 != 0 {
        corners.swap(0, 3);
        corners.swap(1, 2);
    }
    corners
}

pub fn face_uv(face: u16, kind: FaceKind, a: f32, b: f32) -> (f32, f32) {
    let index = usize::from((face >> 13) & 7);
    let corners = tile_corners(FACE_FLAGS[face_kind_index(kind)][index]);
    let e1 = (corners[1].0 - corners[0].0, corners[1].1 - corners[0].1);
    let e3 = (corners[3].0 - corners[0].0, corners[3].1 - corners[0].1);
    (
        corners[0].0 + e1.0 * a + e3.0 * b,
        corners[0].1 + e1.1 * a + e3.1 * b,
    )
}

pub fn triangle_uv(face: u16, mut u: f32, mut v: f32) -> (f32, f32) {
    if face & 0x2000 != 0 {
        u = 1.0 - u;
    }
    match (face >> 14) & 3 {
        1 => {
            let was = u;
            u = v;
            v = 1.0 - was;
        }
        2 => {
            u = 1.0 - u;
            v = 1.0 - v;
        }
        3 => {
            let was = u;
            u = 1.0 - v;
            v = was;
        }
        _ => {}
    }
    (u, v)
}

pub fn full_quad_ab() -> [(f32, f32); 4] {
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrotated_lid_uses_identity_corners() {
        assert_eq!(face_uv(1, FaceKind::Lid, 0.0, 0.0).0, 0.0);
        assert_eq!(face_uv(1, FaceKind::Lid, 1.0, 0.0), (1.0, 0.0));
        assert_eq!(face_uv(1, FaceKind::Lid, 1.0, 1.0), (1.0, 1.0));
    }

    #[test]
    fn triangle_rotation_and_flip_are_preserved() {
        assert_eq!(triangle_uv(0, 0.5, 0.0), (0.5, 0.0));
        assert_eq!(triangle_uv(0x2000, 0.25, 0.75), (0.75, 0.75));
        assert_eq!(triangle_uv(0x4000, 0.25, 0.75), (0.75, 0.75));
    }
}
