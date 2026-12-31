//! Small vector illustrations for the eight built-in sound schemes.
//! The asset ID, not the localized label or grid position, determines the art.
use super::draw::{Canvas, Rect};

pub(super) fn pack(c: &Canvas, id: &str, center: f32, top: f32) {
    let left = center - 16.;
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect(left + x, top + y, w, h);
    let line = |x: f32, y: f32, u: f32, v: f32, color: u32, width: f32| {
        c.line((left + x, top + y), (left + u, top + v), color, width)
    };
    let dot = |x: f32, y: f32, d: f32, color: u32| c.dot(left + x, top + y, d, color);
    match id {
        "bubble" => {
            for (x, y, d, from, to) in [
                (18., 2., 10., 0xbefaff, 0x3194ff),
                (1., 7., 21., 0x94ecff, 0x006ce1),
                (19., 17., 12., 0x97faff, 0x00a4cb),
            ] {
                c.shade(rect(x, y, d, d), d / 2., from, to);
                dot(x + d * 0.31, y + d * 0.28, d * 0.18, 0xedfcff);
            }
        }
        "typewriter" => {
            c.fill(rect(4., 10., 24., 9.), 2., 0x185c60);
            c.shade(rect(8., 1., 16., 14.), 2., 0xffffff, 0xc7e2ed);
            for (y, w) in [(5., 9.), (8., 6.)] {
                c.fill(rect(11., y, w, 1.35), 0.6, 0x68879a);
            }
            c.shade(rect(2., 13., 28., 17.), 4., 0x45e0be, 0x037c84);
            c.fill(rect(5., 16., 22., 11.), 2., 0x105a67);
            for row in 0..2 {
                for col in 0..5 {
                    dot(8. + col as f32 * 4., 18.6 + row as f32 * 3.2, 1.9, 0xe9fffa);
                }
            }
            c.fill(rect(11., 24., 10., 1.6), 0.7, 0xe9fffa);
        }
        "mechanical" => {
            c.fill(rect(0., 6., 32., 22.), 4., 0x354d8f);
            c.shade(rect(0., 5., 32., 20.5), 4., 0x91baff, 0x405acf);
            for row in 0..2 {
                for col in 0..6 {
                    c.fill(
                        rect(3. + col as f32 * 4.5, 8.7 + row as f32 * 5., 3., 3.1),
                        0.8,
                        0xf3f6ff,
                    );
                }
            }
            for (x, w) in [(3., 3.), (7.5, 17.), (26., 3.)] {
                c.fill(rect(x, 19., w, 3.), 0.9, 0xf3f6ff);
            }
        }
        "sword" => {
            for flip in [false, true] {
                let x = |a: f32| if flip { 32. - a } else { a };
                let steel = if flip { 0xa495fc } else { 0x768dff };
                line(x(5.), 4., x(22.), 21., steel, 5.);
                line(x(4.), 3., x(21.), 20., 0xe7eaff, 2.);
                line(x(23.), 22., x(28.), 27., 0xbe6b2d, 4.);
                line(x(18.), 25., x(26.), 17., 0xffc145, 3.5);
                dot(x(28.), 27., 5., 0xffda73);
            }
        }
        "Cherry_G80_3000" => {
            for (x, y) in [(5., 4.), (16., 1.5), (27., 4.)] {
                line(x, y, (x + 16.) / 2., 8., 0xffad39, 2.4);
            }
            c.shade(rect(3., 12., 26., 18.), 4., 0xffaf36, 0xd15f05);
            c.shade(rect(5., 10., 22., 13.), 3., 0xffed98, 0xffae25);
            c.fill(rect(11., 15., 10., 2.5), 1.2, 0xb85804);
        }
        "Cherry_G80_3494" => {
            c.shade(rect(2., 7., 28., 17.), 4., 0xbd89ff, 0x7a32cd);
            c.shade(rect(4., 4., 24., 13.), 3., 0xecd2ff, 0xb889fe);
            line(12., 9., 16., 12., 0x7225b3, 2.);
            line(16., 12., 20., 9., 0x7225b3, 2.);
            line(6., 28., 26., 28., 0xc49afd, 2.5);
        }
        "drum" => {
            c.shade(rect(2., 11., 28., 18.), 4., 0xff8171, 0xc52b40);
            for i in 0..5 {
                let x = 4. + i as f32 * 4.8;
                let (a, b) = if i % 2 == 0 { (17., 26.) } else { (26., 17.) };
                line(x, a, x + 4.8, b, 0xffcf81, 1.7);
            }
            c.fill(rect(2., 26., 28., 3.5), 1.7, 0xb04842);
            c.shade(rect(1., 9., 30., 8.), 4., 0xfffbdf, 0xffad81);
            for (x, u) in [(6., 13.), (27., 19.)] {
                line(x, 2., u, 11., 0xea8a38, 2.5);
                dot(u, 11., 4., 0xffb451);
            }
        }
        _ => {
            line(2., 22., 30., 10., 0x9a7bea, 3.8);
            c.shade(rect(5., 5., 22., 22.), 11., 0xff99da, 0x7644da);
            line(2., 23., 10., 22., 0x93ceff, 2.4);
            line(10., 22., 23., 16.5, 0xbce7ff, 2.5);
            line(23., 16.5, 30., 11., 0x91cbff, 2.5);
            line(26., 1., 26., 6., 0xffbc4f, 1.7);
            line(23.5, 3.5, 28.5, 3.5, 0xffbc4f, 1.7);
            dot(5., 7., 2.5, 0x859bff);
        }
    }
}
