//! Key selection, ambient illumination, special rigs and warmth constraints.
use super::*;
use staging::Layout;

pub(super) struct Lighting {
    pub key: Option<usize>,
    pub warmth: Option<f32>,
    no_key: Vec<usize>,
    no_warmth: Vec<f32>,
    environment: Environment,
}

impl Lighting {
    pub(super) fn read(
        t: &Words,
        environment: Environment,
        no_key: Vec<usize>,
        no_warmth: Vec<f32>,
    ) -> Result<Self, CompositionIssue> {
        let key_words = Words::new(
            t.plain
                .replace("側逆光", "輪廓光")
                .replace("後ろからの光", "背後打光"),
        );
        for (_, aliases) in KEY_ALIASES {
            phrase(t, aliases);
        }
        let key = allowed(
            one(&key_words, KEY_ALIASES, CompositionIssue::Lighting)?,
            &no_key,
            &[0, 1, 2, 3, 4, 5],
            CompositionIssue::Lighting,
        )?;
        let warmth = allowed(
            one(t, WARMTH, CompositionIssue::Lighting)?,
            &no_warmth,
            &[0.86, -0.76, 0.],
            CompositionIssue::Lighting,
        )?;

        Ok(Self {
            key,
            warmth,
            no_key,
            no_warmth,
            environment,
        })
    }

    pub(super) fn apply(&self, s: &mut Scene, layout: &Layout, moods: &[Mood], i: usize) {
        let Self {
            key,
            warmth,
            environment,
            ref no_key,
            ref no_warmth,
        } = *self;
        let Layout {
            direction,
            sit,
            shelter,
            subject,
            ..
        } = *layout;
        let cam = s.camera;
        let dark = environment == Environment::Night;
        let aim = vec3(0., subject, if sit { 0.23 } else { 0. });
        let lamp = choose(key, no_key, &[0, 1, 2, 3, 4, 5], i);
        let r = Quat::from_rotation_y(cam.yaw.to_radians());
        let (position, cone, power, warm) = match lamp {
            // The cue selects a light, without requiring a physical shelter.
            0 if shelter => (vec3(-0.117, 2.109, 0.309), 59., 1.335, 0.736),
            0 if dark => (vec3(-0.356, 2.65, 0.536), 63., 1.2, 0.628),
            0 => (vec3(-1.416, 2.938, 1.335), 95., 1.416, 0.171),
            1 => (
                aim + r * vec3(-1.612, 0.821, -1.264),
                59.,
                2.144,
                if dark { 0.627 } else { -0.332 },
            ),
            2 => (
                aim + r * vec3(0.71, 0.744, -1.2),
                74.,
                2.821,
                if dark { -0.49 } else { 0.471 },
            ),
            3 => (aim + r * vec3(0., 0.291, 1.931), 82., 1.175, 0.18),
            4 => (aim + r * vec3(-1.944, 0.871, 0.269), 77., 1.422, 0.25),
            _ => (aim + r * vec3(1.944, 0.871, 0.269), 77., 1.422, 0.25),
        };
        let ambient = match environment {
            Environment::Night => 0.172,
            Environment::Sun => 0.338,
            Environment::Overcast => 0.427,
            Environment::Forest => 0.289,
            Environment::Sunset => 0.257,
            Environment::Studio => 0.281,
        };
        s.light = Light {
            position,
            aim,
            power,
            ambient,
            warmth: warmth.unwrap_or(if moods.contains(&Mood::Warm) {
                0.72
            } else if environment == Environment::Sunset {
                0.823
            } else {
                warm
            }),
            cone,
        };
        if direction.moon && key.is_none() && no_key.is_empty() {
            s.light.aim = s
                .figures
                .first()
                .map(|f| f.world(f[Joint::Head]))
                .unwrap_or(aim);
            s.light.position = s.light.aim + vec3(-1.91, 1.01, 0.07);
            s.light.power = 1.49;
            s.light.warmth = warmth.unwrap_or(-0.61);
            s.light.ambient = 0.14;
        } else if direction.portrait && key.is_none() && no_key.is_empty() {
            s.light.aim = cam.focus;
            s.light.position = cam.focus + vec3([-0.98, 1.27, -1.65][i], 1.35, 1.62);
            s.light.warmth = warmth.unwrap_or(0.05);
            s.light.power = 1.12;
        }
        if no_warmth.contains(&0.86) && s.light.warmth > 0.
            || no_warmth.contains(&-0.76) && s.light.warmth < 0.
        {
            s.light.warmth = 0.
        }
    }
}
