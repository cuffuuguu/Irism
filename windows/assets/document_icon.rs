// File Explorer's small icon: folded paper, a miniature landscape and IRSP tab.
// Render each size separately, supersampling the outline and the type.
fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0., 1.)).round() as u8
    })
}
fn rounded(x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, rad: f32) -> bool {
    (x - x.clamp(l + rad, r - rad)).hypot(y - y.clamp(t + rad, b - rad)) <= rad
}
fn ink(x: f32, y: f32, n: u32) -> Option<[u8; 3]> {
    let dark = [29, 42, 58];
    let paper = [243, 249, 253];
    if n >= 40 && rounded(x, y, 6., 68., 81., 91., 4.) {
        const MARK: [[u8; 7]; 4] = [
            [31, 4, 4, 4, 4, 4, 31],
            [30, 17, 17, 30, 20, 18, 17],
            [15, 16, 16, 14, 1, 1, 30],
            [30, 17, 17, 30, 16, 16, 16],
        ];
        let (a, b) = (x - 14.5, y - 71.1);
        if a >= 0. && b >= 0. {
            let i = (a / 15.) as usize;
            let col = ((a % 15.) / 2.4) as u32;
            let row = (b / 2.4) as usize;
            if i < 4 && row < 7 && col < 5 && MARK[i][row] & (16 >> col) != 0 {
                return Some(paper);
            }
        }
        return Some(dark);
    }
    let rim = if n < 32 { 3.5 } else { 1.8 };
    if !rounded(x, y, 13., 2., 89., 98., 7.) || x - y > 64. {
        return None;
    }
    if !rounded(x, y, 13. + rim, 2. + rim, 89. - rim, 98. - rim, 6.) || x - y > 64. - rim {
        return Some(dark);
    }
    if x > 62. && y < 29. {
        if x < 62. + rim || y > 29. - rim {
            return Some(dark);
        }
        return Some(mix([132, 218, 227], [126, 166, 231], y / 30.));
    }
    let bottom = if n >= 40 { 80. } else { 87. };
    if rounded(x, y, 21., 34., 81., bottom, 4.) {
        let v = (y - 34.) / (bottom - 34.);
        if v > 0.38 + (x - 39.).abs() * 0.016 {
            return Some(mix([9, 196, 181], [15, 94, 157], v * 1.45 - 0.45));
        }
        if v > 0.33 + (x - 68.).abs() * 0.020 {
            return Some(mix([123, 97, 205], [53, 65, 154], v));
        }
        if (x - 53.).hypot(y - 46.) < 6.8 {
            return Some([255, 226, 135]);
        }
        return Some(mix([228, 92, 137], [255, 178, 105], v * 1.65));
    }
    if n >= 32 && x > 22. && x < 51. && y > 18. && y < 23. {
        return Some(mix([16, 187, 176], [103, 102, 206], (x - 22.) / 29.));
    }
    Some(mix(paper, [192, 211, 227], (y - 35.) / 100.))
}
pub fn create() -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut offset = 6 + 16 * sizes.len() as u32;
    let mut output = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = vec![];
    for n in sizes {
        let stride = n.div_ceil(32) * 4;
        let bytes = 40 + n * n * 4 + stride * n;
        output.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        output.extend(bytes.to_le_bytes());
        output.extend(offset.to_le_bytes());
        offset += bytes;
        for k in [40, n, n * 2, 1 + (32 << 16), 0, n * n * 4, 0, 0, 0, 0] {
            images.extend(k.to_le_bytes());
        }
        let mut mask = vec![0u8; (stride * n) as usize];
        for y in 0..n {
            for x in 0..n {
                let mut sum = [0u32; 3];
                let mut count = 0;
                let steps = if n <= 48 { 6 } else { 3 };
                for j in 0..steps {
                    for i in 0..steps {
                        let p = |v, s| ((v * steps + s) as f32 + 0.5) * 100. / (n * steps) as f32;
                        if let Some(rgb) = ink(p(x, i), p(n - y - 1, j), n) {
                            for k in 0..3 {
                                sum[k] += rgb[k] as u32;
                            }
                            count += 1u32;
                        }
                    }
                }
                if count == 0 {
                    mask[(stride * y + x / 8) as usize] |= 128 >> (x % 8);
                }
                for c in sum.iter().rev() {
                    images.push((*c / count.max(1)) as u8);
                }
                images.push((255 * count / (steps * steps)) as u8);
            }
        }
        images.extend(mask);
    }
    output.extend(images);
    output
}
