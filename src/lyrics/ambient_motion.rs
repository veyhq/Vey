//! Bounded texture sampling shared by the native backdrop and its regression tests.
pub(crate) fn compose(
    target: &[u8],
    from: &[u8],
    shown: &mut Vec<u8>,
    size: (usize, usize),
    phase: f32,
    warp: f32,
    reduced: bool,
    mix: f32,
) {
    let (width, height) = size;
    shown.resize(target.len(), 0);
    if width == 0 || height == 0 {
        return;
    }
    let w_max = (width - 1) as f32;
    let h_max = (height - 1) as f32;
    let inv_w = 1.0 / width as f32;
    let inv_h = 1.0 / height as f32;
    let blend = from.len() == target.len() && mix < 1.;
    // A normalized square crop covers every angle without transparent corners.
    let angle = if reduced {
        0.
    } else {
        phase * 0.12 * warp.min(1.)
    };
    let (sin, cos) = angle.sin_cos();
    let scale = if reduced || warp == 0. { 1. } else { 0.68 };
    let sw = scale * width as f32;
    let sh = scale * height as f32;
    for y in 0..height {
        let v = (y as f32 + 0.5) * inv_h - 0.5;
        let shift = if reduced {
            0.
        } else {
            (y as f32 / 24. + phase).sin() * warp * 10.
        };
        let u_y_term = (-v * sin) * scale + 0.5;
        let v_y_term = (v * cos) * scale + 0.5;
        let sy = (v_y_term * height as f32 - 0.5).clamp(0., h_max);
        let row_base = y * width;
        for x in 0..width {
            let u = (x as f32 + 0.5) * inv_w - 0.5;
            let sx = ((u * cos + u_y_term) * width as f32 - 0.5 + shift).clamp(0., w_max);
            let sy = if angle == 0. {
                sy
            } else {
                ((u * sin + v_y_term) * height as f32 - 0.5).clamp(0., h_max)
            };
            let _ = (sw, sh);
            let x0 = sx as usize;
            let y0 = sy as usize;
            let x1 = (x0 + 1).min(width - 1);
            let y1 = (y0 + 1).min(height - 1);
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let w00 = (1. - fx) * (1. - fy);
            let w10 = fx * (1. - fy);
            let w01 = (1. - fx) * fy;
            let w11 = fx * fy;
            let i00 = (y0 * width + x0) * 4;
            let i10 = (y0 * width + x1) * 4;
            let i01 = (y1 * width + x0) * 4;
            let i11 = (y1 * width + x1) * 4;
            let out_i = (row_base + x) * 4;
            for c in 0..3 {
                let value = target[i00 + c] as f32 * w00
                    + target[i10 + c] as f32 * w10
                    + target[i01 + c] as f32 * w01
                    + target[i11 + c] as f32 * w11;
                shown[out_i + c] = if blend {
                    (from[out_i + c] as f32 + (value - from[out_i + c] as f32) * mix).round()
                        as u8
                } else {
                    value.round() as u8
                };
            }
            shown[out_i + 3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotating_texture_stays_opaque_and_frozen_motion_is_stable() {
        let source: Vec<u8> = (0..32 * 18)
            .flat_map(|i| [(i % 32 * 8) as u8, (i / 32 * 14) as u8, 80, 255])
            .collect();
        let render = |phase, reduced| {
            let mut result = vec![];
            compose(&source, &[], &mut result, (32, 18), phase, 1., reduced, 1.);
            result
        };
        let first = render(0., false);
        assert_ne!(first, render(8., false));
        assert_eq!(first, render(0., false));
        assert_eq!(render(0., true), render(8., true));
        for phase in [0., 8., 16., 32., 50.] {
            assert!(render(phase, false).chunks_exact(4).all(|p| p[3] == 255));
        }
        let mut mixed = vec![];
        compose(&source, &first, &mut mixed, (32, 18), 8., 1., false, 0.);
        assert_eq!(mixed, first, "artwork changes start at the displayed frame");
    }
}
