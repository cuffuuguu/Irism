use super::*;

impl Studio {
    pub(super) fn symmetry_menu(&self) -> Menu {
        let lang = self.lang();
        let tr = |zh, ja, en| lang.text(zh, ja, en);
        let s = self.view.symmetry;
        let size = [self.doc().width() as f32, self.doc().height() as f32];
        let [x, y] = s.origin(size);
        let mut m = Menu::new("view.symmetry", tr("對稱尺", "対称定規", "Symmetry ruler"));
        m.mark(
            "view.sym.enable",
            tr("啟用對稱繪製", "対称描画を有効にする", "Draw with symmetry"),
            s.enabled,
        );
        m.mark(
            "view.sym.axes",
            tr("顯示對稱軸", "対称軸を表示", "Show symmetry axes"),
            s.show_axes,
        );
        m.mark(
            "view.sym.mirror",
            tr(
                "依目前角度鏡射",
                "現在の角度で線対称",
                "Mirror at current angle",
            ),
            s.mode == SymmetryMode::Mirror,
        )
        .divider = true;
        m.add(
            "view.sym.vertical",
            tr("左右對稱", "左右対称", "Mirror left and right"),
        );
        m.add(
            "view.sym.horizontal",
            tr("上下對稱", "上下対称", "Mirror top and bottom"),
        );
        m.field(
            "view.sym.radial",
            tr(
                "放射對稱　分割數 (2–12)",
                "回転対称　分割数 (2–12)",
                "Radial symmetry · sectors (2–12)",
            ),
            s.sectors,
        )
        .checked = s.mode == SymmetryMode::Radial;
        m.field(
            "view.sym.kaleido",
            tr(
                "交替鏡射　偶數分割 (2–12)",
                "交互に反転　偶数の分割数 (2–12)",
                "Alternating mirrors · even sectors (2–12)",
            ),
            s.sectors.next_multiple_of(2),
        )
        .checked = s.mode == SymmetryMode::Kaleidoscope;
        m.field(
            "view.sym.center",
            tr(
                "對稱中心 X、Y (px)",
                "対称の中心 X・Y (px)",
                "Centre X, Y (px)",
            ),
            format!("{x} {y}"),
        )
        .divider = true;
        m.field(
            "view.sym.angle",
            tr("對稱軸角度 (°)", "対称軸の角度 (°)", "Axis angle (°)"),
            s.angle,
        );
        m.add(
            "view.sym.reset",
            tr("移到畫布中心", "キャンバスの中央に戻す", "Centre on canvas"),
        );
        m
    }

    pub(super) fn symmetry_command(&mut self, id: &str, arg: &str) -> Option<()> {
        let size = [self.doc().width() as f32, self.doc().height() as f32];
        let mut s = self.view.symmetry;
        match id {
            "view.sym.enable" => s.enabled = !s.enabled,
            "view.sym.axes" => s.show_axes = !s.show_axes,
            "view.sym.mirror" | "view.sym.vertical" | "view.sym.horizontal" => {
                s.mode = SymmetryMode::Mirror;
                s.enabled = true;
                s.angle = match id {
                    "view.sym.vertical" => 90.,
                    "view.sym.horizontal" => 0.,
                    _ => s.angle,
                }
            }
            "view.sym.radial" | "view.sym.kaleido" => {
                let [sectors] = numbers::<1>(arg)?;
                if sectors.fract() != 0. || !(2.0..=12.).contains(&sectors) {
                    return None;
                }
                s.mode = if id == "view.sym.radial" {
                    SymmetryMode::Radial
                } else {
                    SymmetryMode::Kaleidoscope
                };
                s.sectors = sectors as u8;
                s.enabled = true;
            }
            "view.sym.center" => {
                let p = numbers::<2>(arg)?;
                if (0..2).any(|i| !(0.0..=size[i]).contains(&p[i])) {
                    return None;
                }
                s.center = Some(p);
                s.enabled = true;
            }
            "view.sym.angle" => {
                let [value] = numbers::<1>(arg)?;
                if value.abs() > 3600. {
                    return None;
                }
                s.angle = (value + 180.).rem_euclid(360.) - 180.;
                s.enabled = true;
            }
            "view.sym.reset" => s.center = None,
            _ => return None,
        }
        if !s.valid() {
            return None;
        }
        self.view.symmetry = s;
        Some(())
    }
}
