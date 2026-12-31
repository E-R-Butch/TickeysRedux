//! A small playable keyboard. Units and physical positions are shared by
//! rendering and hit testing. No text is generated from Raw Input.
use super::{
    draw::{CENTER, Canvas, Font, Rect},
    theme::Theme,
};

const ESC: u8 = 53;
const ENTER: u8 = 36;
const SPACE: u8 = 49;
type Key = (&'static str, u8, f32);

// ANSI layout with dedicated arrows. The key IDs address the shared sound
// engine directly, so a click and the corresponding physical key sound alike.
const ROWS: [&[Key]; 5] = [
    &[
        ("Esc", ESC, 1.),
        ("1", 18, 1.),
        ("2", 19, 1.),
        ("3", 20, 1.),
        ("4", 21, 1.),
        ("5", 23, 1.),
        ("6", 22, 1.),
        ("7", 26, 1.),
        ("8", 28, 1.),
        ("9", 25, 1.),
        ("0", 29, 1.),
        ("-", 27, 1.),
        ("=", 24, 1.),
        ("⌫", 51, 2.),
    ],
    &[
        ("Tab", 48, 1.5),
        ("Q", 12, 1.),
        ("W", 13, 1.),
        ("E", 14, 1.),
        ("R", 15, 1.),
        ("T", 17, 1.),
        ("Y", 16, 1.),
        ("U", 32, 1.),
        ("I", 34, 1.),
        ("O", 31, 1.),
        ("P", 35, 1.),
        ("[", 33, 1.),
        ("]", 30, 1.),
        ("\\", 42, 1.5),
    ],
    &[
        ("Caps", 57, 1.75),
        ("A", 0, 1.),
        ("S", 1, 1.),
        ("D", 2, 1.),
        ("F", 3, 1.),
        ("G", 5, 1.),
        ("H", 4, 1.),
        ("J", 38, 1.),
        ("K", 40, 1.),
        ("L", 37, 1.),
        (";", 41, 1.),
        ("'", 39, 1.),
        ("Enter", ENTER, 2.25),
    ],
    &[
        ("Shift", 56, 2.25),
        ("Z", 6, 1.),
        ("X", 7, 1.),
        ("C", 8, 1.),
        ("V", 9, 1.),
        ("B", 11, 1.),
        ("N", 45, 1.),
        ("M", 46, 1.),
        (",", 43, 1.),
        (".", 47, 1.),
        ("/", 44, 1.),
        ("Shift", 60, 1.75),
        ("↑", 126, 1.),
    ],
    &[
        ("Ctrl", 59, 1.25),
        ("Win", 55, 1.25),
        ("Alt", 58, 1.25),
        ("", SPACE, 6.25),
        ("Alt", 61, 1.),
        ("Fn", 63, 1.),
        ("←", 123, 1.),
        ("↓", 125, 1.),
        ("→", 124, 1.),
    ],
];

fn keys(bounds: Rect) -> impl Iterator<Item = (Key, Rect)> {
    let unit = (bounds.2 - 20.) / 15.;
    let row = (bounds.3 - 24.) / 5.;
    ROWS.iter().enumerate().flat_map(move |(i, line)| {
        let mut x = 10.;
        line.iter().map(move |&key| {
            let w = key.2 * unit;
            let r = Rect(x + 1., 9. + i as f32 * row, w - 2., row - 1.8);
            x += w;
            (key, r)
        })
    })
}

pub(super) fn hit(bounds: Rect, x: f32, y: f32) -> Option<u8> {
    keys(bounds).find_map(|((_, code, _), r)| {
        (x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3).then_some(code)
    })
}

fn mix(a: u32, b: u32, n: u32) -> u32 {
    let ch = |s: u32| (((a >> s) & 255) * (100 - n) + ((b >> s) & 255) * n) / 100;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

fn ink(color: u32) -> u32 {
    if (color >> 16) * 3 + ((color >> 8) & 255) * 6 + (color & 255) > 1450 {
        0x303039
    } else {
        0xfafafa
    }
}

// Case, letter caps, modifier caps, accent caps.
pub(super) fn finish(id: &str, t: Theme) -> [u32; 4] {
    match id {
        "cream" => [0xc0bbb2, 0xf5f1e6, 0xd0c9bc, mix(t.accent, 0xffcfac, 38)],
        "scissor" => [0x9599a0, 0x35373a, 0x303136, 0x4c525a],
        "mechanical" => [0x585866, 0x454554, 0x30303c, t.accent],
        "typewriter" => [0x53645c, 0xf1e9d4, 0x9daea3, 0xe7a86e],
        "Cherry_G80_3000" => [0x747b86, 0xe7e9ed, 0xabb5c5, 0x95c7ff],
        "Cherry_G80_3494" => [0x41494f, 0x414651, 0x2b2e36, 0x85d6c6],
        "bubble" => [0x7cacc4, 0xe7f5fd, 0x9bd4ee, 0x6db3f3],
        "drum" => [0x754334, 0xffe6ca, 0xd8aa8e, 0xff795d],
        "sword" => [0x545767, 0xc0c9d9, 0x75788b, 0xffbc66],
        _ => [0x565278, 0x383553, 0x605d8b, 0xbab0fb],
    }
}

pub(super) fn keyboard(c: &Canvas, bounds: Rect, t: Theme, id: &str, pressed: Option<u8>) {
    let [case, base, modifiers, accent] = finish(id, t);
    let shell = Rect(1., 0., bounds.2 - 2., bounds.3 - 7.);
    if !t.contrast {
        for i in 0..4 {
            let offset = (4 - i) as f32;
            c.fill(
                Rect(1., 4. + offset, shell.2, shell.3 - 1.),
                12.,
                mix(t.base, 0, if t.dark { 6 + i * 9 } else { 2 + i * 4 }),
            );
        }
        c.shade(
            Rect(1., 3., shell.2, shell.3),
            11.,
            mix(case, 0, 25),
            mix(case, 0, 42),
        );
        c.shade(shell, 11., mix(case, 0xffffff, 27), case);
        c.outline(shell, 11., mix(case, 0xffffff, 42), 0.8);
        c.fill(shell.inset(7.), 5., mix(case, 0, 47));
    }
    for ((label, key, units), r) in keys(bounds) {
        let down = Some(key) == pressed;
        let surface = if matches!(key, ESC | ENTER) {
            accent
        } else if (units > 1. && key != SPACE) || matches!(key, 61 | 63 | 123..=126) {
            modifiers
        } else {
            base
        };
        let color = if down { t.accent } else { surface };
        let depth = if id == "scissor" || down { 1. } else { 3.1 };
        let depth = if t.contrast { 0. } else { depth };
        let face = Rect(
            r.0,
            r.1 + if down { 1.8 } else { 0. },
            r.2,
            r.3 - depth - if down { 1.8 } else { 0. },
        );
        let fg = if t.contrast {
            c.fill(r, 3., if down { t.accent } else { t.card });
            c.outline(r, 3., t.text, 1.);
            if down { t.on_accent } else { t.text }
        } else {
            c.fill(Rect(r.0, r.1 + 1., r.2, r.3), 4., mix(case, 0, 63));
            c.fill(r, 4., mix(color, 0, 31));
            c.shade(face, 3.7, mix(color, 0xffffff, 7), mix(color, 0, 5));
            c.outline(face, 3.7, mix(color, 0xffffff, 24), 0.8);
            if down { t.on_accent } else { ink(color) }
        };
        if key == SPACE {
            let x = face.0 + face.2 / 2.;
            let y = face.1 + face.3 * 0.65;
            c.line(
                (x - 12., y),
                (x + 12., y),
                if t.contrast { fg } else { mix(color, fg, 36) },
                1.,
            );
        } else {
            c.text(face, label, Font::Legend, CENTER, fg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_key_is_reachable_in_both_layouts() {
        for height in [142., 174.] {
            let area = Rect(0., 0., 474., height);
            for row in ROWS {
                assert_eq!(row.iter().map(|k| k.2).sum::<f32>(), 15.);
            }
            for ((_, code, _), r) in keys(area) {
                assert_eq!(hit(area, r.0 + r.2 / 2., r.1 + r.3 / 2.), Some(code));
                assert!(r.0 + r.2 <= area.2 && r.1 + r.3 <= area.3);
            }
            assert_eq!(hit(area, 2., 2.), None);
        }
    }
}
