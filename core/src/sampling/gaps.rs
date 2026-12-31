//! A square nib can leave two broad, flat ends with no isolated tip for
//! the normal tangent detector. Connect only the middle row of matching
//! short end caps, never every narrow channel between parallel contours.
pub(crate) fn seal_sample_gaps(
    mask: Vec<u8>,
    w: usize,
    h: usize,
    gap: usize,
    narrow: bool,
) -> Vec<u8> {
    let mut map = crate::flats::seal_sample_gaps(mask, w, h, gap, true);
    for i in 0..map.len() {
        if map[i] != 0 {
            continue;
        }
        let x = i % w;
        let y = i / w;
        if x >= 2 && x + 4 < w && map[i + 1] == 1 {
            try_caps(&mut map, i, 1, w, [x, w - x - 1, y, h - y - 1], gap);
        }
        if y >= 2 && y + 4 < h && map[i + w] == 1 {
            try_caps(&mut map, i, w, 1, [y, h - y - 1, x, w - x - 1], gap);
        }
    }
    if !narrow {
        for v in &mut map {
            if *v == 2 {
                *v = 0;
            }
        }
    }
    map
}

fn try_caps(
    map: &mut [u8],
    a: usize,
    along: usize,
    across: usize,
    [left, right, top, bottom]: [usize; 4],
    gap: usize,
) {
    if map[a - along] != 0 || top == 0 || bottom == 0 {
        return;
    }
    let Some(length) =
        (2..=right.saturating_sub(2).min(gap + 1)).find(|&d| map[a + d * along] != 1)
    else {
        return;
    };
    let b = a + length * along;
    if map[b] != 0 || map[b + along] != 0 {
        return;
    }
    let edge = |limit: usize, step: isize| -> Option<usize> {
        for m in 1..=limit.min(7) {
            let delta = m as isize * step;
            let p = a.wrapping_add_signed(delta);
            let q = b.wrapping_add_signed(delta);
            if map[p] == 1 && map[q] == 1 {
                return Some(m);
            }
            if map[p] != 0 || map[q] != 0 || map[p + along] == 0 || map[q - along] == 0 {
                return None;
            }
        }
        None
    };
    let (Some(up), Some(down)) = (edge(top, -(across as isize)), edge(bottom, across as isize))
    else {
        return;
    };
    let thickness = up + down - 1;
    if thickness < 2
        || !(up == down || up + 1 == down)
        || thickness > left + 1
        || length + thickness > right + 1
    {
        return;
    }
    if (1..thickness).any(|k| map[a - k * along] != 0 || map[b + k * along] != 0) {
        return;
    }
    for k in 1..length {
        map[a + k * along] = 2;
    }
}
