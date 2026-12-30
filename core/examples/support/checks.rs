//! Predeclared structural checks shared by the ordinary survey and ablation.
use irism_core::reference::*;
pub(super) fn matches_field(s: &Scene, field: &str, w: usize, h: usize) -> bool {
    if let Some(name) = field.strip_prefix('!') {
        return !matches_field(s, name, w, h);
    }
    let (idx, field) = if let Some((a, b)) = field.split_once('.')
        && let Ok(k) = a.parse::<usize>()
    {
        (Some(k.saturating_sub(1)), b)
    } else {
        (None, field)
    };
    let (key, val) = field.split_once('=').unwrap_or((field, ""));
    let c = s.camera;
    let yaw = (c.yaw + 180.).rem_euclid(360.) - 180.;
    let a = c.yaw.to_radians();
    let rel = s.light.position - s.light.aim;
    let forward = rel.x * a.sin() + rel.z * a.cos();
    let side = rel.x * a.cos() - rel.z * a.sin();
    let found = |test: &dyn Fn(&Figure) -> bool| match idx {
        Some(k) => s.figures.get(k).is_some_and(test),
        None => s.figures.iter().any(test),
    };
    match key {
        "n" => s.figures.len().to_string() == val,
        "env" => format!("{:?}", s.environment) == val,
        "pose" => found(&|f| format!("{:?}", f.pose) == val),
        "arms" => found(&|f| format!("{:?}", f.gesture) == val),
        "base" => found(&|f| format!("{:?}", f.base) == val),
        "style" => found(&|f| format!("{:?}", f.style) == val),
        "top" => found(&|f| format!("{:?}", f.garment.pieces().0) == val),
        "bottom" => found(&|f| format!("{:?}", f.garment.pieces().1) == val),
        "short" => found(&|f| f.garment.short_bottom()),
        "prop" => s
            .props
            .iter()
            .any(|p| format!("{:?}", p.kind) == if val == "Cube" { "Box" } else { val }),
        "yaw" => match val {
            "front" => yaw.abs() < 12.,
            "side" => (yaw.abs() - 90.).abs() < 12.,
            "back" => yaw.abs() > 165.,
            "three" => yaw.abs() > 26. && yaw.abs() < 64.,
            _ => false,
        },
        "pitch" => match val {
            "up" => c.pitch < -1.,
            "down" => c.pitch > 1.,
            "level" => c.pitch.abs() < 1.,
            _ => false,
        },
        "dynamic" => c.roll.abs() >= 5. || c.fov >= 56.,
        "tilt" => c.roll.abs() > 4.,
        "wide" => c.fov >= 52.,
        "mono" => s.monochrome,
        "rain" => s.rain,
        "lines" => s.construction,
        "grid" => s.grid,
        "warm" => s.light.warmth > 0.3,
        "cool" => s.light.warmth < -0.3,
        "dark" => s.light.ambient < 0.22,
        "backlight" => forward < -0.55,
        "frontlight" => forward > 1.,
        "leftlight" => side < -0.8,
        "rightlight" => side > 0.8,
        "full" => {
            !s.figures.is_empty()
                && s.figures.iter().all(|f| {
                    Joint::ALL.into_iter().all(|j| {
                        c.project(f.world(f[j]), w, h).is_some_and(|[x, y, _]| {
                            x >= 0. && x < w as f32 && y >= 0. && y < h as f32
                        })
                    })
                })
        }
        "backlook" => found(&|f| f.gaze.abs() > 45.),
        "faceoff" => s.figures.len() == 2 && s.figures[0].yaw > 30. && s.figures[1].yaw < -30.,
        "rows" => {
            s.figures.len() >= 2 && (s.figures[0].position.z - s.figures[1].position.z).abs() > 0.50
        }
        "need" => match val {
            "車子前座" => {
                s.props.iter().filter(|p| p.kind == PropKind::Chair).count() == 2
                    && s.props.iter().filter(|p| p.kind == PropKind::Box).count() >= 12
                    && s.figures.iter().all(|f| {
                        s.props.iter().any(|p| {
                            p.kind == PropKind::Chair && (p.position.x - f.position.x).abs() < 0.05
                        })
                    })
            }
            "街道" | "街角" => {
                s.props
                    .iter()
                    .filter(|p| p.kind == PropKind::Box && p.scale.y > 4.)
                    .count()
                    >= 3
                    && s.props.iter().any(|p| p.kind == PropKind::Plane)
            }
            "三種姿勢" => {
                s.figures.len() == 3
                    && s.figures
                        .iter()
                        .enumerate()
                        .all(|(i, a)| s.figures.iter().take(i).all(|b| a.pose != b.pose))
            }
            "互相攻擊" => {
                s.figures.len() == 2
                    && s.figures.iter().all(|f| {
                        matches!(format!("{:?}", f.gesture).as_str(), "Strike" | "Counter")
                    })
            }
            "抬頭望月" => s.figures.first().is_some_and(|f| {
                f[Joint::Head].z < f[Joint::Neck].z - 0.01
                    && s.light.warmth < 0.
                    && s.light.position.y > f.world(f[Joint::Head]).y
            }),
            "牽手" => {
                s.figures.len() >= 2
                    && s.figures.windows(2).all(|a| {
                        let l = &a[0];
                        let r = &a[1];
                        l.world(l[Joint::HandL]).distance(r.world(r[Joint::HandR])) < 0.1
                    })
            }
            "左側留白" => s.figures.first().is_some_and(|f| {
                c.project(f.world(f[Joint::Chest]), w, h)
                    .is_some_and(|v| v[0] > w as f32 * 0.6)
            }),
            "貼地機位" => c.eye().y >= 0.0 && c.eye().y < 0.26,
            "特寫" | "大頭照" => s.figures.first().is_some_and(|f| {
                let head = c.project(f.world(f[Joint::Head]), w, h);
                let waist = c.project(f.world(f[Joint::Pelvis]), w, h);
                head.is_some_and(|[x, y, z]| {
                    (x / w as f32 - 0.5).abs() < 0.32
                        && (0.16..0.7).contains(&(y / h as f32))
                        && 0.21 * f.scale / (2. * z * (c.fov.to_radians() * 0.5).tan()) > 0.33
                        && waist.is_none_or(|p| p[1] > h as f32)
                })
            }),
            _ => false,
        },
        "reject" => false,
        _ => false,
    }
}
