//! Sewing patterns in metres. Each point has an independent reference cut
//! and a starting guess on the posed body. Only seam topology, rest metrics
//! and a handful of pins survive into the relaxation step.
use super::*;
use GarmentKind::*;
use Joint::*;
use std::f32::consts::TAU;
mod pleat;
mod trousers;

#[derive(Default)]
struct Pattern {
    nodes: Vec<Node>,
    faces: Vec<[usize; 3]>,
    trim: Vec<[bool; 3]>,
    seams: Vec<[usize; 2]>,
    spans: Vec<[usize; 2]>,
    neckline: Vec<usize>,
    centreline: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Grid {
    start: usize,
    cols: usize,
    rows: usize,
}
impl Grid {
    fn at(self, r: usize, c: usize) -> usize {
        self.start + r * self.cols + c % self.cols
    }
}
impl Pattern {
    fn compact(&mut self) {
        // Drop vertices inside the armholes before building collision data.
        let mut remap = vec![usize::MAX; self.nodes.len()];
        for &i in self.faces.iter().flatten() {
            remap[i] = 0;
        }
        let mut count = 0;
        for (i, index) in remap.iter_mut().enumerate() {
            if *index != usize::MAX {
                *index = count;
                self.nodes[count] = self.nodes[i];
                count += 1;
            }
        }
        self.nodes.truncate(count);
        for i in self
            .faces
            .iter_mut()
            .flatten()
            .chain(self.seams.iter_mut().flatten())
            .chain(self.spans.iter_mut().flatten())
            .chain(&mut self.neckline)
            .chain(&mut self.centreline)
        {
            *i = remap[*i];
        }
    }
    fn panel(
        &mut self,
        part: Part,
        cols: usize,
        rows: usize,
        mut sample: impl FnMut(usize, usize) -> (Vec3, Vec3, bool),
    ) -> Grid {
        let start = self.nodes.len();
        for r in 0..rows {
            for c in 0..cols {
                let (rest, p, pinned) = sample(r, c);
                self.nodes.push(Node {
                    rest,
                    p,
                    pinned,
                    part,
                });
            }
        }
        Grid { start, cols, rows }
    }
    fn stitch(
        &mut self,
        grid: Grid,
        open: bool,
        trim_top: bool,
        hole: impl Fn(usize, usize) -> bool,
    ) {
        for r in 0..grid.rows - 1 {
            for c in 0..grid.cols - usize::from(open) {
                if hole(r, c) {
                    continue;
                }
                let a = grid.at(r, c);
                let b = grid.at(r + 1, c);
                let d = grid.at(r, c + 1);
                let e = grid.at(r + 1, c + 1);
                let triangles = if (r + c) % 2 == 0 {
                    [[a, b, e], [a, e, d]]
                } else {
                    [[a, b, d], [d, b, e]]
                };
                self.faces.extend(triangles);
                self.trim.extend(triangles.map(|tri| {
                    tri.map(|i| {
                        (trim_top && i < grid.start + grid.cols) || i >= grid.at(grid.rows - 1, 0)
                    })
                }));
            }
        }
    }
}
fn ramp(a: f32, b: f32, t: f32) -> f32 {
    let x = ((t - a) / (b - a)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn spine(f: &Figure, t: f32) -> Vec3 {
    if t <= 0.343 {
        f[Pelvis].lerp(f[Chest], t / 0.343)
    } else {
        f[Chest].lerp(f[Neck], (t - 0.343) / 0.221)
    }
}
fn belt(f: &Figure, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    let (_, waist, depth, _, _) = f.torso_profile()[7];
    let fit = asymmetric(f.garment.cut.waist, 0.006, 0.021);
    vec3(
        (waist + 0.011 + fit) * s,
        0.,
        (depth + 0.012 + 0.77 * fit) * c,
    )
}

fn asymmetric(value: f32, negative: f32, positive: f32) -> f32 {
    value * if value < 0. { negative } else { positive }
}

fn cut(f: &Figure, detail: bool, seat: Option<body::Seat>) -> Pattern {
    let mut pattern = Pattern::default();
    let fine = if detail { 2 } else { 1 };
    let (kind, bottom, cape_requested) = f.garment.pieces();
    let dress = matches!(kind, ShortDress | LongDress);
    let shirt = if dress || matches!(kind, ShortSleeve | LongSleeve) {
        Some(bodice(&mut pattern, f, fine, dress))
    } else {
        None
    };
    let lower_start = pattern.nodes.len();
    if dress || bottom == Bottom::Skirt {
        skirt(&mut pattern, f, fine, shirt.filter(|_| dress), seat);
    } else if bottom == Bottom::Trousers {
        trousers::trousers(&mut pattern, f, fine);
    }
    if let Some(top) = shirt.filter(|_| !dress && bottom != Bottom::Off) {
        layer_shirt(&mut pattern, top, lower_start, f);
    }
    if cape_requested {
        cape(&mut pattern, f, fine);
    }
    pattern.compact();
    pattern
}

// At a bent hip a hanging top and a seated skirt can cross before the first
// simulation step. Both lower cuts have the same waistband indexing. Use
// their tangents to start the shirt outside the waistband and lap. Do not
// sew the two hems together or constrain how far they can slide afterwards.
fn layer_shirt(p: &mut Pattern, shirt: Grid, start: usize, f: &Figure) {
    let lower_cols = if f.garment.bottom == Bottom::Skirt {
        pleat::columns(f.garment.pleats, shirt.cols / 20)
    } else {
        shirt.cols
    };
    let lower = Grid {
        start,
        cols: lower_cols,
        rows: p.nodes[start..]
            .iter()
            .take_while(|node| node.part == Part::Skirt)
            .count()
            / lower_cols,
    };
    if lower.rows < 2 {
        return;
    }
    let margin = 0.009 + 0.011 * f.garment.thickness;
    let up = f.axes() * Vec3::Y;
    let front = f.axes() * Vec3::Z;
    let flex = LEGS.map(|[hip, knee, ..]| {
        let direction = (f[knee] - f[hip]).normalize_or_zero();
        ramp(-0.22, 0.76, direction.dot(up)) * ramp(0., 0.43, direction.dot(front))
    });
    let both = flex[0].min(flex[1]);
    for c in 0..shirt.cols {
        let (s, h) = (TAU * c as f32 / shirt.cols as f32).sin_cos();
        let lower_c = (c * lower.cols + shirt.cols / 2) / shirt.cols;
        let local_flex = if s < 0. { flex[0] } else { flex[1] };
        // A raised thigh shortens the free vertical run of the front
        // panel. Start it above the hip crease rather than between the
        // legs. The full warp length remains available to buckle and slide.
        let bridge = both.max(local_flex * s * s) * ramp(-0.27, 0.70, h);
        let mut r = 0;
        let waist_height = p.nodes[lower.at(0, lower_c)].rest.y;
        // Start below the armhole so its sewn edge stays coincident.
        for upper in (6 * shirt.cols / 20 + 1)..shirt.rows {
            let index = shirt.at(upper, c);
            let y = p.nodes[index].rest.y;
            let fold = ramp(0.342, 0.036, y);
            let gather = bridge * fold * (0.174 - y * 0.32).max(0.);
            p.nodes[index].p += up * gather + front * (bridge * fold * 0.015);
            if y + gather > waist_height + 0.02 {
                continue;
            }
            while r + 2 < lower.rows && p.nodes[lower.at(r + 1, lower_c)].rest.y > y + gather {
                r += 1;
            }
            let a = p.nodes[lower.at(r, lower_c)];
            let b = p.nodes[lower.at(r + 1, lower_c)];
            let fraction =
                ((a.rest.y - y - gather) / (a.rest.y - b.rest.y).max(0.0001)).clamp(0., 1.);
            let along = b.p - a.p;
            let across = p.nodes[lower.at(r, lower_c + 1)].p
                - p.nodes[lower.at(r, lower_c + lower.cols - 1)].p;
            let normal = along.cross(across).normalize_or_zero();
            // Follow the silhouette, not the shape of the trouser crotch.
            // On an upright body, offset horizontally so the shirt hem can
            // span the gap between the legs without inheriting either inseam.
            let horizontal = normal
                .reject_from_normalized(up)
                .try_normalize()
                .unwrap_or(normal);
            let normal = horizontal
                .lerp(normal, ramp(0.39, 0.82, normal.dot(up).abs()))
                .normalize_or_zero();
            let lift = (a.p.lerp(b.p, fraction) - p.nodes[index].p).dot(normal) + margin;
            p.nodes[index].p += normal * lift.clamp(0., 0.105);
        }
    }
}
pub(super) fn make(f: &Figure, detail: bool, seat: Option<body::Seat>) -> Panels {
    let Pattern {
        mut nodes,
        faces,
        seams,
        trim,
        spans,
        neckline,
        centreline,
    } = cut(f, detail, seat);
    let mut body = body::Body::new(f);
    body.seat = seat;
    xpbd::relax(&mut nodes, &faces, &seams, &spans, &body, f.garment, detail);
    refine::finish(
        nodes,
        faces,
        seams,
        trim,
        &body,
        detail,
        (f, neckline, centreline),
    )
}

// Approach the torso from the inside of a crossed pair of arms. Starting
// cloth on the wrong side of even one forearm makes contact wrap the chest
// panel over it. The sew lines and material coordinates are unchanged.
fn beneath_arms(f: &Figure, mut point: Vec3, front: Vec3, long: bool) -> Vec3 {
    for [_, e, w, _] in ARMS {
        let span = f[w] - f[e];
        let tangent = span.reject_from_normalized(front);
        let t = ((point - f[e]).dot(tangent) / tangent.length_squared().max(1e-6)).clamp(0., 1.);
        let offset = point - f[e] - t * span;
        let clearance = if long { 0.016 } else { 0.006 };
        let radius = (0.046 - 0.018 * t * t) * f.limb_thickness(1. + t, false) + clearance;
        let inside = radius * radius - offset.reject_from_normalized(front).length_squared();
        if inside > 0. {
            point -= front * (inside.sqrt() + offset.dot(front)).clamp(0., 0.028);
        }
    }
    point
}

fn bodice(pattern: &mut Pattern, f: &Figure, fine: usize, dress: bool) -> Grid {
    let g = f.garment;
    let axis = f.axes();
    let cols = 20 * fine;
    let top = 2 * fine;
    let bottom = top + 4 * fine;
    let (top_kind, lower, _) = g.pieces();
    let buttoned = top_kind == LongSleeve;
    let layered = !dress && lower != Bottom::Off;
    let hem = if dress {
        0.155
    } else {
        let baseline = if buttoned {
            0.127 - 0.164 * g.length
        } else {
            0.164 - 0.155 * g.length
        };
        (baseline - asymmetric(g.cut.top_length, 0.136, 0.177)).clamp(-0.175, 0.224)
    };
    let rows = bottom + ((0.358 - hem) * 24. * fine as f32).round() as usize + 1;
    let depth = f.build.sqrt();
    let profile = f.torso_profile();
    let chest = profile[11].1;
    let ease = 0.010 + g.looseness * 0.030;
    let shoulder = 0.177 * f.shape().shoulders + asymmetric(g.cut.shoulder, 0.022, 0.042);
    let shoulder_drop = 0.019 * f.limb_thickness(0.16, false);
    let neck_width = asymmetric(g.cut.neckline, 0.009, 0.027);
    let collar = (profile[18].1 + 0.014 + neck_width).min(shoulder - 0.022);
    let spine_scale = f.shape().spine();
    let shirt = pattern.panel(Part::Bodice, cols, rows, |r, c| {
        let a = TAU * c as f32 / cols as f32;
        let (s, h) = a.sin_cos();
        let t = if r <= top {
            0.573 - 0.037 * r as f32 / top as f32
        } else if r <= bottom {
            0.536 - 0.178 * (r - top) as f32 / (bottom - top) as f32
        } else {
            0.358 + (hem - 0.358) * (r - bottom) as f32 / (rows - 1 - bottom) as f32
        };
        let yoke = (r as f32 / top as f32).min(1.);
        // Take in the side seam at the waist, letting the lower edge clear
        // the seat. A loose shirt keeps more of the chest width at the waist.
        let under = ramp(0.38, 0.209, t);
        let seat = ramp(0.213, -0.015, t);
        let fitted = if dress { ramp(0.235, hem, t) } else { 0. };
        let dart = (chest - profile[8].1) * (1. - 0.65 * g.looseness);
        let shaping = asymmetric(g.cut.waist, 0.015, 0.040);
        let waist_width = chest - dart + shaping;
        let hip = (profile[4].1 + 0.007).max(waist_width);
        // Blend the side seam toward the actual lower garment, allowing a
        // shirt to hang outside its waistband instead of welding the layers.
        let overlap = if layered { ramp(0.26, 0.052, t) } else { 0. };
        let extra = overlap * (0.014 + 0.006 * g.looseness + 0.006 * g.thickness);
        let sweep = if dress {
            0.
        } else {
            ramp((hem + 0.185).min(0.34), hem, t) * asymmetric(g.cut.hem, 0.021, 0.068)
        };
        let w =
            chest + (shaping - dart) * under + (hip - waist_width) * seat + ease + extra + sweep;
        let d = profile[11].2
            + (profile[8].2 - profile[11].2) * under * (1. - 0.42 * g.looseness)
            + (profile[4].2 - profile[8].2) * seat
            + ease
            + 0.77 * (shaping * under * (1. - seat) + sweep)
            + extra;
        let armscye = ramp(0.414, 0.536, t);
        // Taper the armhole into the upper panel without introducing a
        // square corner where the sleeve head meets the shoulder point.
        let shoulder_arc = ramp(0.36, 0.536, t);
        let top_width = w + (shoulder - w) * shoulder_arc
            - 0.007 * shoulder_arc * (1. - shoulder_arc) * 4. * s * s;
        let collar_d = profile[18].2 + 0.014 + neck_width * 0.82;
        let neckline =
            (0.026 + asymmetric(g.cut.neckline, 0.016, 0.026)) * h.max(0.).powi(2) * (1. - yoke);
        let slope = shoulder_drop * yoke * yoke * armscye * s.abs().powi(2);
        let tail = if buttoned {
            ramp(hem + 0.129, hem, t) * (0.023 * s * s - 0.015 * (-h).max(0.))
        } else {
            0.
        };
        let edge = vec3(
            s * (collar + (top_width - collar) * yoke),
            -slope - neckline + tail,
            h * (collar_d + (d - collar_d) * ramp(0.58, 0.411, t)),
        );
        let edge = edge.lerp(belt(f, a), fitted);
        // A sewn rib band is shorter than the material above. Let the
        // body contact and friction hold it, without pinning the hem.
        let rib = if dress || buttoned {
            0.
        } else {
            ramp(hem + 0.046, hem, t)
        };
        let band = vec3(
            s * (w - 0.004 - 0.004 * g.looseness),
            -0.009 * h * h,
            h * (d - 0.002),
        );
        // Size only the front panel for the chest. Bridge the two crests
        // with ease rather than tracing the groove in the underlying skin.
        let fullness = f.bust_cut(t, 0.47);
        let expansion = f.chest_expansion();
        let front = ramp(0.32, 0.75, h);
        let allowance = front
            * (fullness
                + if buttoned {
                    0.009 * ramp(0.51, 0.36, t)
                } else {
                    0.009 * overlap
                });
        let rest = edge.lerp(band, rib)
            + Vec3::Z * (allowance * (0.78 + 0.145 * expansion))
            + Vec3::X * (s * allowance * 0.19)
            + Vec3::Y * (t * spine_scale + (t - 0.41).min(0.) * (0.014 + 0.059 * g.looseness));
        // Start the panel on the correct side of the shoulder bridge. Its
        // rest length stays unchanged when lifting or rotating an arm.
        let socket = ramp(0.32, 0.43, t) * ramp(0.566, 0.505, t);
        let across = ramp(0., 0.29, h.abs()) * ramp(0.84, 0.34, h.abs());
        let clearance = vec3(
            0.,
            0.,
            0.028 * h.signum() * across * socket * depth
                + allowance
                + front * (f.bust_relief(t, 0.47) - fullness)
                - 0.012 * overlap * ramp(-0.13, -0.72, h),
        );
        let mut p = spine(f, t) + axis * (edge + clearance);
        if f.gesture == Gesture3::Fold && h > 0. && r > top {
            p = beneath_arms(f, p, axis * Vec3::Z, buttoned || top_kind == LongDress);
        }
        let pinned = r == 0 && c % fine == 0;
        (rest, p, pinned)
    });
    pattern.neckline = (0..cols).map(|c| shirt.at(0, c)).collect();
    pattern.centreline = (0..rows).map(|r| shirt.at(r, 0)).collect();
    // Carry the load along the warp as far as the lower hem. Broad diagonal
    // spans across the doubled hem share a pull over several stitches.
    // All of these are maximum lengths; compression can still form folds.
    if !dress {
        for c in 0..cols {
            let hem = shirt.at(rows - 1, c);
            pattern.spans.push([shirt.at(0, c), hem]);
            pattern.spans.push([shirt.at(bottom, c), hem]);
            for offset in [2 * fine, cols - 2 * fine] {
                pattern
                    .spans
                    .push([shirt.at(rows - 1 - 2 * fine, c + offset), hem]);
            }
        }
    }
    let hole_centres = [3 * cols / 4, cols / 4];
    pattern.stitch(shirt, false, true, |r, c| {
        (top..bottom).contains(&r)
            && hole_centres
                .iter()
                .any(|&mid| (mid - fine..mid + fine).contains(&c))
    });
    for (i, mid) in hole_centres.into_iter().enumerate() {
        // Walk the armhole edge from the shoulder seam towards the back
        // on +X (towards the front on -X), then down, across and up.
        let mut rim = Vec::with_capacity(12 * fine);
        for c in mid..mid + fine {
            rim.push(shirt.at(top, c));
        }
        for r in top..bottom {
            rim.push(shirt.at(r, mid + fine));
        }
        for c in (mid - fine + 1..=mid + fine).rev() {
            rim.push(shirt.at(bottom, c));
        }
        for r in (top + 1..=bottom).rev() {
            rim.push(shirt.at(r, mid - fine));
        }
        for c in mid - fine..mid {
            rim.push(shirt.at(top, c));
        }
        sleeve(pattern, f, fine, i, &rim, dress);
    }
    shirt
}

// The rest sleeve is straight with the arm slightly away from the side.
// Its bent counterpart only supplies initial coordinates. The inside elbow
// and outside elbow have equal cut lengths regardless of elbow flexion.
fn sleeve(pattern: &mut Pattern, f: &Figure, fine: usize, i: usize, rim: &[usize], dress: bool) {
    let g = f.garment;
    let buttoned = matches!(g.pieces().0, LongDress | LongSleeve);
    let length = if dress { 0.78 } else { g.length };
    // Nominal IK lengths, independent of the flexion of the posed chain.
    let baseline = if buttoned {
        0.302 + 0.258 * (0.655 + 0.34 * length)
    } else {
        0.302 * (0.535 + 0.355 * length)
    };
    let reach = baseline + asymmetric(g.cut.sleeve_length, baseline - 0.158, 0.558 - baseline);
    let long = reach > 0.40;
    let [shoulder, elbow, wrist, _] = ARMS[i].map(|j| f[j]);
    let upper = (elbow - shoulder).try_normalize().unwrap_or(Vec3::NEG_Y);
    let lower = (wrist - elbow).try_normalize().unwrap_or(upper);
    let pivot = shoulder.distance(elbow);
    let joint = Quat::from_rotation_arc(upper, lower);
    let side = if i == 0 { -1. } else { 1. };
    let outward = Vec3::X * side;
    let axis = f.axes();
    let neutral = (outward * 0.58 - Vec3::Y).normalize();
    let straight = Quat::from_rotation_arc(outward, neutral);
    let posed = Quat::from_rotation_arc(axis * outward, upper) * axis;
    let cols = rim.len();
    let transition = 3 * fine;
    let rows = transition + ((reach - 0.116) * 27. * fine as f32).round() as usize + 1;
    let edges: Vec<_> = rim.iter().map(|&i| pattern.nodes[i]).collect();
    let origin = vec3(
        side * 0.186 * f.shape().shoulders,
        0.49 * f.shape().spine(),
        -0.008,
    );
    let sleeve = pattern.panel(Part::Sleeve(i), cols, rows, |r, c| {
        let a = TAU * c as f32 / cols as f32;
        let (sin, cos) = a.sin_cos();
        let v = Vec3::Y * cos - Vec3::Z * (side * sin);
        let cap_end = 0.106 + 0.028 * (-cos).max(0.);
        let d = cap_end
            + (reach - cap_end) * (r.max(transition) - transition) as f32
                / (rows - 1 - transition) as f32;
        let along = if d < 0.302 {
            d / 0.302
        } else {
            1. + (d - 0.302) / 0.258
        };
        let width = f.limb_thickness(along, false);
        let radius = (0.055 - 0.012 * ramp(0.116, 0.28, d) + 0.004 * ramp(0.30, 0.36, d)
            - 0.019 * ramp(0.365, 0.54, d))
            * width
            + 0.006
            + (0.012 + 0.008 * ramp(0.19, 0.35, d)) * g.looseness;
        let forearm = ramp(0.32, 0.445, reach);
        let radius = radius + ramp(0.054, 0.166, d) * asymmetric(g.cut.sleeve_width, 0.009, 0.034);
        let cuff = ramp(reach - 0.035 - forearm * 0.019, reach - 0.013 * forearm, d);
        let wrist_band = if buttoned {
            0.035 * width + 0.006 * g.looseness
        } else {
            0.039 * width + 0.008 * g.looseness
        };
        let cuff_size =
            radius * (1. - forearm) + wrist_band * forearm + asymmetric(g.cut.cuff, 0.008, 0.027);
        let radius = radius + (cuff_size - radius) * cuff;
        // Reserve warp length above the fitted wrist band. Gravity and
        // elbow shortening determine where that extra length buckles.
        let ease = (d - 0.13).max(0.) * (0.018 + 0.052 * g.looseness);
        let reference = origin + neutral * (d + ease) + straight * v * radius;
        let q = Quat::IDENTITY.slerp(joint, ramp(pivot - 0.062, pivot + 0.062, d)) * posed;
        let centre = if d < pivot {
            shoulder + upper * d
        } else {
            elbow + lower * (d - pivot)
        };
        let mut target = centre + q * v * radius;
        if f.gesture == Gesture3::Fold && d > pivot - 0.045 {
            // Give the two sleeves distinct sides of their common contact
            // plane before cloth/cloth collision takes over.
            let [_, e, w, _] = ARMS[1 - i];
            let span = f[w] - f[e];
            let t = ((centre - f[e]).dot(span) / span.length_squared().max(1e-6)).clamp(0., 1.);
            let gap = centre - f[e] - span * t;
            let n = gap.normalize_or_zero();
            let distance = (target - centre).dot(n);
            target += n * (-0.46 * gap.length() - distance).max(0.);
        }
        let t = (r as f32 / transition as f32).min(1.);
        // The sleeve cap crosses the shoulder from the armhole. A single
        // quadratic curve avoids folding the upper arc through the joint.
        let cap =
            |from: Vec3, handle: Vec3, to: Vec3| from.lerp(handle, t).lerp(handle.lerp(to, t), t);
        let crown = ramp(-0.65, 0.95, cos);
        let control = |root: Vec3, from: Vec3, to: Vec3, rotation: Quat| {
            from.lerp(to, 0.5)
                .lerp(root + rotation * v * radius, 0.16 + 0.49 * crown)
        };
        let rest = cap(
            edges[c].rest,
            control(origin, edges[c].rest, reference, straight),
            reference,
        );
        let p = cap(
            edges[c].p,
            control(shoulder, edges[c].p, target, posed),
            target,
        );
        let tack = if long {
            r + 2 == rows && c % (3 * fine) == 0
        } else {
            // Front and back biceps contacts keep raised sleeves from
            // rolling toward the armpit. Leave the edge free to move.
            r == transition && c % (cols / 2) == cols / 4
        };
        (rest, p, tack)
    });
    pattern.stitch(sleeve, false, false, |_, _| false);
    // Long, taut runs of warp and weft transmit load across a bend
    // without requiring a prohibitive number of nearest-neighbour passes.
    for r in transition..rows {
        for c in 0..cols {
            let a = sleeve.at(r, c);
            if r + 3 * fine < rows {
                pattern.spans.push([a, sleeve.at(r + 3 * fine, c)]);
            }
            if r + 2 >= rows || (long && r % fine == 0) {
                pattern.spans.push([a, sleeve.at(r, c + cols / 4)]);
            }
        }
    }
    for (c, &idx) in rim.iter().enumerate() {
        pattern.seams.push([idx, sleeve.at(0, c)]);
    }
}

// Follow a warp line by *travelled length*, including the turn over a knee
// or chair edge. These paths seed the simulation; none become constraints.
fn along_path(mut d: f32, points: &[Vec3]) -> Vec3 {
    for pair in points.windows(2) {
        let len = pair[0].distance(pair[1]);
        if d < len {
            return pair[0].lerp(pair[1], d / len);
        }
        d -= len;
    }
    points[points.len() - 1] - Vec3::Y * d
}

fn skirt(
    pattern: &mut Pattern,
    f: &Figure,
    fine: usize,
    shirt: Option<Grid>,
    seat: Option<body::Seat>,
) {
    let g = f.garment;
    let axis = f.axes();
    let up = axis * Vec3::Y;
    let side = axis * Vec3::X;
    let front = axis * Vec3::Z;
    let knees = (f[KneeL] + f[KneeR]) * 0.5;
    let down = (knees - f[Pelvis]).try_normalize().unwrap_or(-up);
    let lower = ((f[AnkleL] + f[AnkleR]) * 0.5 - knees)
        .try_normalize()
        .unwrap_or(down);
    let hip_turn = Quat::from_rotation_arc(-up, down);
    let knee_turn = Quat::from_rotation_arc(down, lower);
    let thigh = 0.432 * f.shape().leg();
    let shin = 0.434 * f.shape().leg();
    let belt_height = 0.155 * f.shape().spine();
    let legacy = shirt.is_some();
    let base = if legacy {
        thigh * (0.54 + 0.46 * g.length) + shin * 0.94 * g.length
    } else {
        thigh + shin * (0.77 + 0.46 * (g.length - 0.55))
    };
    let length = belt_height
        + base
        + asymmetric(
            g.cut.lower_length,
            base - thigh * 0.53,
            (thigh + shin * 1.028 - base).max(0.),
        );
    let sitting = ramp(0.46, 0.93, down.dot(front)) * ramp(0.26, 0.88, -lower.y);
    let cols = pleat::columns(g.pleats, fine);
    let rows = (length * 20. * fine as f32).round() as usize + 1;
    let depth = f.build.sqrt();
    let waist = spine(f, 0.155);
    let hip_width = 0.097 * f.shape().hips + 0.094 * f.limb_thickness(0.17, true) + 0.011;
    let hip_depth = 0.134 * depth + 0.011;
    let forward = vec3(down.x, 0., down.z).try_normalize().unwrap_or(Vec3::Z);
    let across = Vec3::Y.cross(forward);
    let deck = seat.map(|s| s.support()).unwrap_or_else(|| {
        let centre = f[Pelvis] - Vec3::Y * (0.105 * depth);
        (centre, centre + forward * thigh * 0.59)
    });
    let clear = Vec3::Y * (0.009 + 0.005 * g.thickness);
    let seat_back = f[Pelvis].with_y(deck.0.y) - forward * (0.098 * depth) + clear;
    // Intersect the forward ray with the front edge of the plank. A bench
    // may carry several figures, none of them sitting on its centreline.
    let edge_normal = (deck.1 - deck.0).try_normalize().unwrap_or(forward);
    let extent = (deck.1 - seat_back).dot(edge_normal) / forward.dot(edge_normal).max(0.35);
    let seat_front = seat_back + forward * extent.clamp(0.055, 0.64);
    let top = waist + axis * belt(f, 0.);
    let rear = waist + axis * belt(f, TAU * 0.5);
    let rise = (f[HipL] + f[HipR]) * 0.5;
    let skirt = pattern.panel(Part::Skirt, cols, rows, |r, c| {
        let a = TAU * c as f32 / cols as f32;
        let (s, h) = a.sin_cos();
        let u = r as f32 / (rows - 1) as f32;
        let travel = u * length;
        let d = travel - belt_height;
        let transition = ramp(0.022, belt_height + 0.032, travel);
        let belt_edge = belt(f, a);
        // A straight waistband takes up the extra width cut into the skirt
        // below it. Flare is measured from the hip line, not the waist.
        let gather = ramp(0.018, 0.091, travel) * (1. - transition) * (0.012 + 0.094 * g.looseness);
        let spread = 0.118 + 0.274 * g.looseness + if g.pleats > 0 { 0.064 } else { 0. };
        let flare = (d + 0.026).max(0.) * (spread + asymmetric(g.cut.flare, spread - 0.025, 0.238));
        let hip = vec3(s * hip_width, 0., h * hip_depth - 0.009);
        let press = pleat::offset(g, cols, c, travel, u, flare);
        let rest = belt_edge.lerp(hip, transition) * (1. + gather)
            + vec3(s * (flare + press), 0., h * (flare * 0.88 + press))
            - Vec3::Y * (travel * (1. + 0.016 * g.looseness) - belt_height);
        let start = waist + axis * belt_edge;
        // Draping about a moving pair of legs leaves a free span between
        // them. Stop following the shin beyond the ankle.
        let turn = Quat::IDENTITY.slerp(knee_turn, ramp(thigh - 0.14, thigh + 0.14, d))
            * Quat::IDENTITY.slerp(hip_turn, ramp(-belt_height, 0.13, d));
        let [right, left] = LEGS.map(|[hip, knee, ankle, _]| {
            let a = f[hip].lerp(f[knee], d.max(0.) / thigh);
            let b = f[knee].lerp(f[ankle], ((d - thigh) / shin).min(1.))
                - Vec3::Y * (d - thigh - shin).max(0.);
            a.lerp(b, ramp(thigh - 0.11, thigh + 0.11, d))
        });
        let factor = 0.5 + 0.5 * s * (1.5 - 0.5 * s * s);
        let leg = right.lerp(left, factor);
        let offset = side * (s * (0.103 * f.build + flare * 0.47))
            + front * (h * (0.135 * depth + flare * 0.36));
        let standing = (start - up * travel).lerp(leg + turn * offset, transition)
            + turn * (side * s + front * h) * press;
        if sitting <= 0. || r == 0 {
            return (rest, standing, r == 0 && c % fine == 0);
        }
        let knee = f[KneeR].lerp(f[KneeL], factor);
        let knee = knee - across * (knee - knees).dot(across);
        let radius = 0.078 * depth + 0.008 * g.looseness;
        let over_lap = along_path(
            travel,
            &[
                top,
                rise.lerp(knee, 0.54) + Vec3::Y * (0.103 * depth),
                knee + Vec3::Y * radius,
                knee + (Vec3::Y + forward) * (radius * 0.73),
                knee + forward * radius,
            ],
        );
        let under_seat = along_path(
            travel,
            &[
                rear,
                seat_back,
                seat_front,
                seat_front + (forward - Vec3::Y) * 0.022,
            ],
        );
        // Front and back have different distances to their free edges. Do
        // not pull the back through the plank by rotating the whole skirt
        // about the knees. The unused length can fall over the chair edge.
        let front_weight = 0.5 + 0.5 * h * (1.5 - 0.5 * h * h);
        let mid = under_seat.lerp(over_lap, front_weight);
        let spread = (f[KneeL] - f[KneeR]).dot(across).abs() * 0.5;
        let width = (hip_width + 0.008).max(spread + 0.083 * depth) + flare * 0.49;
        let around = mid + across * (s * width);
        // Press the inside of a seated fold flat against the board. On
        // the lap and beyond the knees the fabric can open again.
        let drape = Vec3::Y.lerp(forward, ramp(thigh - 0.15, thigh + 0.06, d));
        let seated = (start - Vec3::Y * travel).lerp(around, ramp(0.015, 0.151, travel))
            + (across * s + drape * h.max(0.)) * press;
        (rest, standing.lerp(seated, sitting), false)
    });
    let adapt = shirt.is_some_and(|top| top.cols != cols);
    pattern.stitch(skirt, false, true, |r, _| adapt && r == 0);
    if let Some(top) = shirt {
        if adapt {
            pleat::join(pattern, top, skirt);
            return;
        }
        for c in 0..cols {
            pattern
                .seams
                .push([top.at(top.rows - 1, c), skirt.at(0, c)]);
        }
    }
}

fn cape(pattern: &mut Pattern, f: &Figure, fine: usize) {
    let g = f.garment;
    let axis = f.axes();
    let side = axis * Vec3::X;
    let front = axis * Vec3::Z;
    let up = axis * Vec3::Y;
    let cols = 16 * fine + 1;
    let length = 0.42 * f.shape().spine() + g.length * (0.10 + 0.866 * f.shape().leg());
    let rows = (16. * length * fine as f32).round() as usize + 1;
    // A flared sector gives the outer and centre grain lines equal length.
    // The outer tips fall a little higher and are free to swing apart.
    let half_width = 0.186 * f.shape().shoulders + 0.012;
    let spread = 0.23 + 0.36 * g.looseness;
    let cape = pattern.panel(Part::Cape, cols, rows, |r, c| {
        let u = c as f32 / (cols - 1) as f32;
        let v = r as f32 / (rows - 1) as f32;
        let x = 2. * u - 1.;
        let drop = length * v;
        let (s, h) = (spread * x).sin_cos();
        let shoulder = f[ShoulderR].lerp(f[ShoulderL], u) + up * (0.073 - 0.035 * x * x)
            - front * ((0.092 - 0.038 * x * x) * f.build.sqrt());
        let rest = vec3(x * half_width + s * drop, -drop * h - 0.035 * x * x, 0.);
        let drape = (-up).lerp(Vec3::NEG_Y, ramp(0., 0.45, drop));
        let p = shoulder + side * (s * drop * 0.66) + drape * (drop * h)
            - front * (0.089 * ramp(0., 0.31, drop));
        (rest, p, r == 0 && c % (4 * fine) == 0)
    });
    pattern.stitch(cape, true, true, |_, _| false);
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stylised_fit_retains_the_default_and_uses_the_same_cut_in_gravity() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        f.set_shape(BodyBase::Female.shape());
        f.garment.kind = ShortSleeve;
        let baseline = f.bust_relief(0.37, 0.47);
        f.style = ModelStyle::Anime;
        assert_eq!(baseline, f.bust_relief(0.37, 0.47));
        let mut peaks = vec![];
        for bust in [0., 0.25, 0.5, 0.75, 1.] {
            f.bust = bust;
            let apex = (230..490)
                .map(|i| f.bust_relief(i as f32 * 0.001, 0.47))
                .fold(0., f32::max);
            peaks.push(apex);
        }
        assert!(peaks.windows(2).all(|w| w[0] < w[1]));
        assert!(peaks[4] > 0.115);
        let standing = cut(&f, true, None);
        f.set_pose(Pose::Recline, Gesture3::Relax);
        assert!(f.bust_relief(0.33, 0.47) < f.bust_cut(0.33, 0.47));
        let reclined = cut(&f, true, None);
        for (a, b) in standing.nodes.iter().zip(reclined.nodes) {
            assert_eq!(a.rest, b.rest);
        }
    }

    #[test]
    fn extreme_front_panel_clears_the_rendered_rib_cage() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        f.set_shape(BodyBase::Female.shape());
        f.style = ModelStyle::Anime;
        f.bust = 1.;
        f.garment.kind = ShortSleeve;
        let shirt = make(&f, true, None);
        let (skin, faces, trunk) = crate::reference::mesh::collision_surface(&f);
        let dir = f.axes() * Vec3::Z;
        for station in [0.315, 0.342, 0.37, 0.403] {
            for x in [-0.061, 0., 0.061] {
                let origin = spine(&f, station) + f.axes() * Vec3::X * x;
                let depth = |p: &[Vec3], triangles: &[[usize; 3]]| {
                    let mut far = 0_f32;
                    for &[a, b, c] in triangles {
                        let (e, h, t) = (p[b] - p[a], p[c] - p[a], origin - p[a]);
                        let d = dir.cross(h);
                        let det = e.dot(d);
                        if det.abs() < 1e-10 {
                            continue;
                        }
                        let u = t.dot(d) / det;
                        let v = dir.dot(t.cross(e)) / det;
                        if u >= -0.00001 && v >= -0.00001 && u + v <= 1.00001 {
                            far = far.max(h.dot(t.cross(e)) / det);
                        }
                    }
                    far
                };
                let skin_depth = depth(&skin, &faces[..trunk]);
                let cloth_depth = depth(&shirt.points, &shirt.faces);
                assert!(
                    skin_depth > 0.075 && cloth_depth > skin_depth,
                    "station {station} x {x}: skin {skin_depth}, shirt {cloth_depth}"
                );
            }
        }
    }

    #[test]
    fn folding_the_arms_leaves_the_front_panel_behind_the_forearms() {
        for base in BodyBase::ALL {
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            f.set_shape(base.shape());
            f.garment.kind = LongSleeve;
            let original = cut(&f, true, None);
            f.set_gesture(Gesture3::Fold);
            let folded = cut(&f, true, None);
            let frame = f.axes();
            let x = frame * Vec3::X;
            let z = frame * Vec3::Z;
            let up = frame * Vec3::Y;
            for [_, elbow, wrist, _] in ARMS {
                let u = (f[Pelvis] - f[elbow]).dot(x) / (f[wrist] - f[elbow]).dot(x);
                let crossing = f[elbow].lerp(f[wrist], u);
                let distance = |&k: &usize| (folded.nodes[k].p - crossing).dot(up).abs();
                let &mid = folded
                    .centreline
                    .iter()
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                    .unwrap();
                assert!((crossing - folded.nodes[mid].p).dot(z) > 0.026);
            }
            assert_eq!(original.faces, folded.faces);
            for (a, b) in original.nodes.iter().zip(folded.nodes) {
                assert_eq!(a.rest, b.rest);
            }
        }
    }

    #[test]
    fn separate_pieces_share_the_simulation_but_not_their_seams() {
        for top in [ShortSleeve, LongSleeve] {
            for lower in [Bottom::Skirt, Bottom::Trousers] {
                let mut f = Figure::new(Pose::Sit, Gesture3::Read);
                f.garment = Garment::default().with_clothes(top, lower, false);
                let p = cut(&f, true, None);
                assert_eq!(p.neckline.len(), 40);
                assert_eq!(p.neckline[0], p.centreline[0]);
                assert!(
                    p.neckline
                        .iter()
                        .chain(&p.centreline)
                        .all(|&i| p.nodes[i].part == Part::Bodice)
                );
                assert!(p.nodes.iter().any(|n| n.part == Part::Skirt && n.pinned));
                let is_top = |i: usize| matches!(p.nodes[i].part, Part::Bodice | Part::Sleeve(_));
                for [a, b] in p.seams {
                    assert_eq!(is_top(a), is_top(b));
                    assert!(p.nodes[a].p.distance(p.nodes[b].p) < 1e-5);
                }
                assert!(
                    p.nodes
                        .iter()
                        .all(|n| n.p.is_finite() && n.rest.is_finite())
                );
            }
        }
    }

    #[test]
    fn every_pattern_measurement_changes_the_cut_without_moving_the_rig() {
        for index in 0..GarmentCut::LEN {
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            let lower = if index == 10 {
                Bottom::Trousers
            } else {
                Bottom::Skirt
            };
            f.garment = Garment::default().with_clothes(LongSleeve, lower, false);
            let mut variant = |amount: f32| {
                f.garment.cut[index] = amount;
                let p = cut(&f, true, None);
                p.nodes.into_iter().map(|n| n.rest).collect::<Vec<_>>()
            };
            let small = variant(-1.);
            let large = variant(1.);
            assert!(
                small.len() != large.len()
                    || small.iter().zip(large).any(|(a, b)| a.distance(b) > 0.005),
                "control {index}"
            );
        }
    }

    #[test]
    fn both_tops_allow_short_and_wrist_length_sleeves() {
        for top in [ShortSleeve, LongSleeve] {
            let mut f = Figure::new(Pose::Stand, Gesture3::Open);
            f.garment.kind = top;
            for (offset, target) in [(-1., 0.158), (1., 0.558)] {
                f.garment.cut.sleeve_length = offset;
                let p = cut(&f, true, None);
                let mid = p
                    .nodes
                    .iter()
                    .rev()
                    .filter(|n| n.part == Part::Sleeve(0))
                    .take(24)
                    .map(|n| n.p)
                    .sum::<Vec3>()
                    / 24.;
                let joint = if offset < 0. { ShoulderR } else { ElbowR };
                let reach = mid.distance(f[joint]) + if offset < 0. { 0. } else { 0.302 };
                assert!((reach - target).abs() < 0.002);
            }
        }
    }

    #[test]
    fn shoulder_seam_slopes_from_neck_and_wrist_edge_is_free() {
        for base in BodyBase::ALL {
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            f.set_shape(base.shape());
            f.garment.kind = LongSleeve;
            let mut p = Pattern::default();
            let grid = bodice(&mut p, &f, 2, false);
            let shoulder = p.nodes[grid.at(4, 10)].p;
            let neck = p.nodes[grid.at(0, 10)].p;
            let up = f.axes() * Vec3::Y;
            assert!((neck - shoulder).dot(up) > 0.035);
            assert!((shoulder - f[ShoulderL]).dot(up) < 0.047);
            for i in 0..2 {
                let sleeve: Vec<_> = p
                    .nodes
                    .iter()
                    .filter(|n| n.part == Part::Sleeve(i))
                    .collect();
                assert!(sleeve.iter().rev().take(24).all(|n| !n.pinned));
                let end = sleeve.len() - 24;
                let width = |row: usize| sleeve[row].rest.distance(sleeve[row + 12].rest);
                assert!(width(end) < width(end - 4 * 24));
            }
        }
    }

    #[test]
    fn seated_back_panel_reaches_the_board_edge_before_dropping() {
        let mut f = Figure::new(Pose::Sit, Gesture3::Relax);
        f.garment.kind = Skirt;
        f.garment.length = 1.;
        f.position.x = 0.32;
        let prop = Prop::new(PropKind::Bench, vec3(0., 0., 0.078));
        let seat = body::Seat::nearest(&f, &[prop]).unwrap();
        let (centre, edge) = seat.support();
        let p = cut(&f, true, Some(seat));
        let back: Vec<_> = p
            .nodes
            .as_chunks::<40>()
            .0
            .iter()
            .map(|row| row[20])
            .collect();
        assert!(back.iter().skip(1).all(|n| !n.pinned));
        for n in &back {
            assert!(n.p.x.abs() < 0.07, "pulled across bench {:?}", n.p);
            assert!(
                n.p.z >= edge.z - 0.02 || n.p.y >= centre.y - 0.001,
                "plank crossing {:?}",
                n.p
            );
        }
        assert!(back.last().unwrap().p.y < centre.y - 0.10);
    }

    #[test]
    fn front_allowance_changes_without_resizing_the_back_or_sleeves() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Hips);
        f.set_shape(BodyBase::Female.shape());
        f.garment.kind = LongDress;
        f.bust = 0.;
        let a = cut(&f, true, None);
        f.bust = 1.;
        let b = cut(&f, true, None);
        assert_eq!(a.faces, b.faces);
        let mut gain = 0_f32;
        for (p, q) in a.nodes.iter().zip(&b.nodes) {
            if p.part != Part::Bodice || p.rest.z < -0.001 {
                assert_eq!(p.rest, q.rest);
            } else {
                gain = gain.max(q.rest.z - p.rest.z);
            }
        }
        assert!(gain > 0.025);
    }

    #[test]
    fn refined_dress_has_shared_seams_and_four_times_the_faces() {
        let mut f = Figure::new(Pose::Sit, Gesture3::Read);
        f.garment.kind = LongDress;
        let Pattern {
            nodes,
            faces,
            seams,
            trim,
            ..
        } = cut(&f, true, None);
        let count = faces.len();
        let mesh = refine::finish(
            nodes,
            faces,
            seams,
            trim,
            &body::Body::new(&f),
            true,
            (&f, vec![], vec![]),
        );
        assert_eq!(mesh.faces.len(), 4 * count);
        assert_eq!(mesh.trim.len(), mesh.faces.len());
        assert!(mesh.points.iter().all(|p| p.is_finite()));
        let mut edges = std::collections::HashSet::new();
        for [a, b, c] in mesh.faces {
            for ij in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(ij), "reversed seam {ij:?}");
            }
        }
        // Only the collar, skirt hem and both sleeve ends remain open.
        let border = edges
            .iter()
            .filter(|&&(a, b)| !edges.contains(&(b, a)))
            .count();
        assert_eq!(border, 2 * (40 + 40 + 24 + 24));
    }

    #[test]
    fn standing_and_seated_share_the_same_cut_and_attachments() {
        for kind in GarmentKind::ALL.into_iter().skip(1) {
            let mut f = Figure::new(Pose::Stand, Gesture3::Open);
            f.garment.kind = kind;
            let flat = cut(&f, true, None);
            f.set_pose(Pose::Sit, Gesture3::Cup);
            let bent = cut(&f, true, None);
            assert_eq!(flat.faces, bent.faces);
            assert_eq!(flat.seams, bent.seams);
            assert_eq!(flat.nodes.len(), bent.nodes.len());
            let mut pins = 0;
            for (a, b) in flat.nodes.iter().zip(&bent.nodes) {
                assert_eq!(a.rest, b.rest);
                assert_eq!(a.pinned, b.pinned);
                pins += usize::from(a.pinned);
            }
            assert!(pins > 0 && pins * 8 < flat.nodes.len());
            assert!(
                flat.nodes
                    .iter()
                    .zip(&bent.nodes)
                    .any(|(a, b)| a.p.distance(b.p) > 0.3)
            );
            for &[i, j] in &bent.seams {
                assert!(bent.nodes[i].p.distance(bent.nodes[j].p) < 1e-5);
            }
            for &[i, j, k] in &flat.faces {
                let [a, b, c] = [i, j, k].map(|n| flat.nodes[n].rest);
                assert!((b - a).cross(c - a).length() > 1e-8);
            }
        }
    }
}
