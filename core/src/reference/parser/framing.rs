//! Resolve explicit lens choices and apply the three initial framing recipes.
//! Secondary cameras and view scoring remain in views.
use super::*;
use direction::Direction;
use staging::Layout;

pub(super) struct Framing {
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub framing: Option<usize>,
    pub free: CameraFreedom,
    no_yaw: Vec<f32>,
    no_pitch: Vec<f32>,
    no_framing: Vec<usize>,
}

impl Framing {
    pub(super) fn read(
        t: &Words,
        direction: Direction,
        no_yaw: Vec<f32>,
        no_pitch: Vec<f32>,
        no_framing: Vec<usize>,
    ) -> Result<Self, CompositionIssue> {
        let yaw = allowed(
            one(t, YAW, CompositionIssue::Camera)?,
            &no_yaw,
            &[0., 42., 90., 180.],
            CompositionIssue::Camera,
        )?;
        let pitch = allowed(
            one(t, PITCH, CompositionIssue::Camera)?,
            &no_pitch,
            &[25., 0., -14.],
            CompositionIssue::Camera,
        )?;
        let framing = allowed(
            one(t, FRAMING, CompositionIssue::Camera)?,
            &no_framing,
            &[0, 1, 2],
            CompositionIssue::Camera,
        )?;
        if direction.low
            && (direction.bird || pitch.is_some_and(|a| a >= 0.) || no_pitch.contains(&-14.))
            || direction.bird && (pitch.is_some_and(|a| a <= 0.) || no_pitch.contains(&25.))
            || direction.tele && direction.wide
            || direction.full && (direction.portrait || direction.waist)
            || direction.level && direction.rolled
            || direction.portrait && direction.waist
        {
            return Err(CompositionIssue::Camera);
        }
        let free = CameraFreedom {
            direction: yaw.is_none() && no_yaw.is_empty() && !direction.shoulder,
            elevation: pitch.is_none()
                && no_pitch.is_empty()
                && !direction.low
                && !direction.bird
                && !direction.shoulder,
            distance: framing.is_none()
                && !direction.portrait
                && !direction.full
                && !direction.waist
                && !direction.tele
                && !direction.shoulder,
            roll: !direction.rolled && !direction.level,
        };

        Ok(Self {
            yaw,
            pitch,
            framing,
            free,
            no_yaw,
            no_pitch,
            no_framing,
        })
    }

    pub(super) fn camera(&self, layout: &Layout, i: usize) -> Camera {
        let Self {
            yaw,
            pitch,
            framing,
            free,
            ref no_yaw,
            ref no_pitch,
            ref no_framing,
        } = *self;
        let Layout {
            ref base,
            direction,
            spread,
            sit,
            shelter,
            subject,
            ..
        } = *layout;
        let n = base.figures.len();
        let shot = choose(framing, no_framing, &[0, 1, 2], i);
        let heading = if no_yaw.is_empty() {
            yaw.unwrap_or([27., 77., -23.][i]) // Group alternatives are scored after framing.
        } else {
            choose(yaw, no_yaw, &[42., 90., 0., 180.], i)
        };
        let elevation = if no_pitch.is_empty() {
            pitch.unwrap_or([23., 0., -12.][i])
        } else {
            choose(pitch, no_pitch, &[25., 0., -14.], i)
        };
        let mut focus = vec3(0., subject, if sit { 0.173 } else { 0. });
        let mut distance = match shot {
            0 => {
                if shelter {
                    focus.y = 0.941;
                    5.27
                } else {
                    4.354
                }
            }
            1 => {
                if sit {
                    2.861
                } else {
                    3.213
                }
            }
            _ => {
                focus.y += if shelter { 0.062 } else { 0.227 };
                if sit && shelter {
                    2.284
                } else if sit {
                    1.729
                } else {
                    1.97
                }
            }
        };
        if n > 1 {
            distance += spread * 0.927
        }
        if n == 0 && !shelter {
            distance *= 0.728
        }
        let mut cam = Camera {
            focus,
            yaw: heading,
            pitch: elevation,
            distance,
            fov: if shot == 0 { 44. } else { 39. },
            roll: 0.,
        };
        if n > 1 && yaw.is_none() && no_yaw.is_empty() {
            cam.yaw = blocking::heading(&base.figures, cam, i);
        }
        direction.frame(base, &mut cam, i, free);
        if cam.eye().y < 0.064 {
            cam.focus.y += 0.064 - cam.eye().y
        }

        cam
    }
}
