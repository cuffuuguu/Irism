//! Fixed, unscaled rotation only. Editing does not infer a replacement quad.
use super::*;
use glam::{DMat2, DMat3, DVec2};

pub(super) fn fixed(attrs: &Attributes, at: [f32; 2], w: i32, h: i32, top: i32) -> Option<DMat3> {
    let q = attrs.quad()?.map(f64::from);
    let corner = |i: usize| DVec2::new(q[i * 2], q[i * 2 + 1]);
    let width = corner(1) - corner(0);
    if width.y == 0. && width.x >= 0. {
        return None;
    }
    let direction = width.try_normalize()?;
    let linear = DMat2::from_cols(direction, DVec2::new(-direction.y, direction.x));
    let size = DVec2::new(f64::from(w), f64::from(h));
    // Every corner, including the top inset, must agree with a rigid
    // rotation to within two quantized hundredths of a pixel. Reject
    // displacement, skew, perspective, rescaling and mirrored lettering.
    let origin = DVec2::new(0., f64::from(top));
    let points = [
        DVec2::ZERO,
        DVec2::new(size.x, 0.),
        size,
        DVec2::new(0., size.y),
    ];
    for (i, point) in points.into_iter().enumerate() {
        let expected = linear * (origin + point) * 100.;
        if (expected - corner(i)).abs().max_element() > 2. {
            return None;
        }
    }
    // CSP centres the diagonal in the untransformed text rectangle. Match
    // cache_shift's integral pixel offset exactly, including negative deltas.
    let at = DVec2::new(f64::from(at[0]), f64::from(at[1]));
    let delta = ((size * 100. - (corner(2) - corner(0))) / 200.).round();
    let translate = at + delta - linear * at;
    Some(DMat3::from_cols(
        linear.x_axis.extend(0.),
        linear.y_axis.extend(0.),
        translate.extend(1.),
    ))
}

pub(super) fn replacement(
    item: &Lettering,
    original: &TextBlock,
    matrix: DMat3,
) -> Option<(TextBlock, [f32; 4])> {
    let ComicObject::Text(text) = item.object() else {
        return None;
    };
    let bounds = item.text_bounds()?;
    // The fixed frame is not a reflow implementation. Keep both the
    // character budget and measured local ink inside the original frame.
    if item.transform() != matrix
        || text.at != original.at
        || text.size != original.size
        || text.leading != original.leading
        || text.content.contains(['\r', '\n', '\t'])
        || text.content.encode_utf16().count() > original.content.encode_utf16().count()
        || bounds[0] < text.at[0]
        || bounds[1] < text.at[1]
    {
        return None;
    }
    Some((text.clone(), bounds))
}
