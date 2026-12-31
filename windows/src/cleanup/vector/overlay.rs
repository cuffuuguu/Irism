use super::*;

impl App {
    pub(crate) unsafe fn vector_overlay(&self, dc: HDC) {
        let d = self.work.doc();
        let Some(drawing) = d.vector(d.active()) else {
            return;
        };
        if !d.visible(d.active())
            || self.transform_ui.is_some()
            || self.work.e.target() != Target::Pixels
            || self.work.e.quick_mask()
        {
            return;
        }
        let state = &self.vector_editor;
        let projection = self.projection();
        let zoom = projection.scale;
        let current = state.stamp == stamp(d);
        let pending = state.pending.as_ref().filter(|_| current);
        if let Some(VectorEdit::Brush(mode, trace, radius)) = pending {
            let color = match mode {
                VectorBrush::Erase => 0xc64923,
                VectorBrush::Thicken | VectorBrush::Thin => 0x156ca9,
                _ => 0x008154,
            };
            for pair in trace.windows(2) {
                let (x, y) = projection.project(pair[0]);
                let (u, v) = projection.project(pair[1]);
                paint::line(dc, x, y, u, v, 0xffffff, 3);
                paint::line(dc, x, y, u, v, color, 1);
            }
            if let Some(&p) = trace.last() {
                let (x, y) = projection.project(p);
                let r = (*radius * zoom).round().clamp(1., 8192.) as i32;
                let bounds = rect(x - r, y - r, r * 2 + 1, r * 2 + 1);
                paint::ring(dc, bounds, 0xffffff, 3);
                paint::ring(dc, bounds, color, 1);
            }
            return;
        }
        if let Some(VectorEdit::Correct(op)) = pending {
            let path = drawing.preview_correction(op);
            let nodes = if let Some(line) = &path {
                &line.nodes
            } else if let VectorCorrection::Retrace { samples, .. } = op {
                samples
            } else {
                &drawing.paths[op.path()].nodes
            };
            let color = if path.is_some() { 0x008154 } else { 0xc64923 };
            for edge in nodes.windows(2) {
                let (x, y) = projection.project(edge[0].point);
                let (u, v) = projection.project(edge[1].point);
                let width = (zoom * (edge[0].width + edge[1].width) * 0.5).round().clamp(1., 2048.) as i32;
                paint::line(dc, x, y, u, v, color, width);
            }
            if let VectorCorrection::Simplify { .. } = op {
                for node in nodes {
                    let (x, y) = projection.project(node.point);
                    if hit(projection.area, x, y) {
                        paint::ring(dc, rect(x - 3, y - 3, 7, 7), 0xffffff, 2);
                    }
                }
            }
            if let VectorCorrection::Pinch { radius, .. } = op {
                let (x, y) = projection.project(state.origin);
                let r = (*radius * zoom).round().clamp(1., 8192.) as i32;
                let bounds = rect(x - r, y - r, r * 2 + 1, r * 2 + 1);
                paint::ring(dc, bounds, 0xffffff, 3);
                paint::ring(dc, bounds, color, 1);
            }
            return;
        }
        if let Some(VectorEdit::TrimSweep(trace, _)) = pending {
            for pair in trace.windows(2) {
                let (x, y) = projection.project(pair[0]);
                let (u, v) = projection.project(pair[1]);
                paint::line(dc, x, y, u, v, 0xffffff, 3);
                paint::line(dc, x, y, u, v, 0xcb482c, 1);
            }
            return;
        }
        let preview = match pending {
            Some(VectorEdit::Add(path)) => {
                let [r, g, b, _] = path.color;
                Some((path, [r, g, b], Some(&state.last)))
            }
            Some(VectorEdit::Recolor(i, rgb)) => Some((drawing.paths[*i].as_ref(), *rgb, None)),
            _ => None,
        };
        if let Some((path, rgb, end)) = preview {
            let copies = state.guide.as_ref().map_or(&[][..], VectorGuide::copies);
            for copy in std::iter::once(None).chain(copies.iter().copied().map(Some)) {
                let project = |p| projection.project(copy.map_or(p, |tr| tr.point(p)));
                let mut start = path.nodes[0];
                for end in path.nodes.iter().skip(1).chain(end) {
                    let (x, y) = project(start.point);
                    let (u, v) = project(end.point);
                    paint::line(
                        dc,
                        x,
                        y,
                        u,
                        v,
                        paint::hex(rgb),
                        (zoom * (start.width + end.width) * 0.5).clamp(1., 2048.) as i32,
                    );
                    start = *end;
                }
            }
            return;
        }
        let whole = matches!(state.mode, MOVE_STROKE | WIDTH_STROKE | refine::PINCH);
        if !(matches!(state.mode, MOVE | INSERT | REMOVE | WIDTH | JOIN) || whole)
            || !self.work.tool.paints() || self.work.tool == Tool::Erase || self.transparent
        {
            return;
        }
        let area = projection.area;
        let marquee = state.marquee.as_ref().filter(|_| current);
        if state.mode == JOIN {
            let active = if let Some(VectorEdit::Join(a, b)) = pending {
                let (x, y) = projection.project(drawing.paths[a.0].nodes[a.1].point);
                let point = if a == b { state.last.point } else { drawing.paths[b.0].nodes[b.1].point };
                let (u, v) = projection.project(point);
                let color = if a == b { 0x156ca9 } else if drawing.can_join(*a, *b) {
                    0x008154
                } else {
                    0xc13a2e
                };
                paint::line(dc, x, y, u, v, 0xffffff, 4);
                paint::line(dc, x, y, u, v, color, 2);
                Some((*a, *b, color))
            } else {
                None
            };
            for (i, path) in drawing.paths.iter().enumerate() {
                if !drawing.can_join_endpoint((i, 0)) {
                    continue;
                }
                for j in [0, path.nodes.len() - 1] {
                    let (x, y) = projection.project(path.nodes[j].point);
                    if hit(area, x, y) {
                        let color = match active {
                            Some((a, b, c)) if a == (i, j) || b == (i, j) => c,
                            _ => 0x156ca9,
                        };
                        paint::ring(dc, rect(x - 5, y - 5, 11, 11), 0xffffff, 4);
                        paint::ring(dc, rect(x - 5, y - 5, 11, 11), color, 2);
                    }
                }
            }
            return;
        }
        if let Some(m) = marquee && m.toggle.is_none() {
            let ((x, y), (u, v)) = (m.start, m.tip);
            for (color, size) in [(0xffffff, 3), (0x156ca9, 1)] {
                paint::line(dc, x, y, u, y, color, size);
                paint::line(dc, u, y, u, v, color, size);
                paint::line(dc, u, v, x, v, color, size);
                paint::line(dc, x, v, x, y, color, size);
            }
        }
        for (i, path) in drawing.paths.iter().enumerate() {
            if whole && !matches!(pending,
                Some(VectorEdit::MoveNodes(nodes, _) | VectorEdit::ScaleWidths(nodes, _))
                if nodes.contains(&(i, 0)))
            {
                // A whole stroke can be moved completely off the paper.
                // Show its centerline in the margin so it can be grabbed again.
                let outside = |[x, y]: [f32; 2]| {
                    x < 0. || y < 0. || x >= d.width() as f32 || y >= d.height() as f32
                };
                for pair in path.nodes.windows(2) {
                    if outside(pair[0].point) || outside(pair[1].point) {
                        let (x, y) = projection.project(pair[0].point);
                        let (u, v) = projection.project(pair[1].point);
                        if x.max(u) >= area.left && x.min(u) < area.right
                            && y.max(v) >= area.top && y.min(v) < area.bottom
                        {
                            paint::line(dc, x, y, u, v, 0x368dcc, 1);
                        }
                    }
                }
                continue;
            }
            let mut prev = None;
            for (j, node) in path.nodes.iter().enumerate() {
                let mut point = node.point;
                let mut radius = 3;
                let k = key(drawing, i, j);
                let selected = match pending {
                    Some(VectorEdit::MoveNodes(nodes, delta)) => {
                        let active = nodes.contains(&k);
                        if active {
                            point = [point[0] + delta[0], point[1] + delta[1]];
                        }
                        active
                    }
                    Some(VectorEdit::ScaleWidths(nodes, factor)) => {
                        let active = nodes.contains(&k);
                        if active {
                            radius = (node.width * *factor * zoom * 0.5).round().clamp(4., 2000.) as i32;
                        }
                        active
                    }
                    _ if let Some(m) = marquee => m.selected(k, projection.project(point), &state.selected),
                    _ => current && state.selected.contains(&k),
                };
                let (x, y) = projection.project(point);
                if let Some((u, v)) = prev
                    && x.max(u) >= area.left && x.min(u) < area.right
                    && y.max(v) >= area.top && y.min(v) < area.bottom
                {
                    paint::line(dc, x, y, u, v, if selected { 0xda5008 } else { 0x368dcc }, 1);
                }
                prev = Some((x, y));
                if hit(area, x, y) {
                    if selected {
                        paint::fill(dc, rect(x - 2, y - 2, 5, 5), 0xda5008);
                        radius = radius.max(5);
                    }
                    paint::ring(
                        dc,
                        rect(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1),
                        0xffffff,
                        3,
                    );
                    paint::ring(
                        dc,
                        rect(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1),
                        if selected { 0xb13a00 } else { 0x156ca9 },
                        1,
                    );
                }
            }
        }
    }
}
