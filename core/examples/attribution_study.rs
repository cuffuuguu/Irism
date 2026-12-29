//! Offline public-ID study. Run with
//! cargo run --release -p irism-core --example attribution_study -- results.csv
//! Every row pools four synthetic fixtures. Controls have exactly the same
//! grain and processing, without either public ID. PSNR uses all RGB samples,
//! never alpha. The clean reference is resized to match each output, without
//! grain, attribution, JPEG or denoising. No model or training is evaluated.
use image::{
    Rgba, RgbaImage,
    imageops::{self, FilterType},
};
use irism_core::{
    Engine, ShowcaseOptions, attribution,
    grain::{self, GrainOptions, GrainStyle},
};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
};

const FIXTURES: [(&str, u32, u32); 4] = [
    ("gradient", 512, 512),
    ("contours", 768, 512),
    ("poster", 512, 640),
    ("stipple", 656, 592),
];

fn fixture(kind: &str, w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        let r = (u - 0.45).hypot(v - 0.47);
        let [a, b, c] = match kind {
            "gradient" => [30. + 195. * u, 54. + 140. * v, 219. - 90. * r],
            "contours" => {
                let wave = (r * 185. + (u * 36.).sin() + 2. * (v * 14.).cos()).rem_euclid(4.);
                if wave < 0.44 {
                    [13., 29., 46.]
                } else {
                    [255., 253., 248.]
                }
            }
            "poster" => {
                if (u - 0.67).hypot(v - 0.29) < 0.17 {
                    [255., 210., 81.]
                } else if v > 0.85 - 0.33 * u {
                    [21., 48., 75.]
                } else if v > 0.46 + 0.09 * (u * 15.).cos() {
                    [205., 68., 54.]
                } else {
                    [110., 189., 187.]
                }
            }
            "stipple" => {
                let speck = ((x * 47 + y * 61 + x * y * 19) % 87) as f32 - 43.;
                [118. + speck, 148. - speck * 0.69, 72. + 132. * u + speck]
            }
            _ => unreachable!(),
        };
        Rgba([a.round() as u8, b.round() as u8, c.round() as u8, 255])
    })
}

fn median(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    RgbaImage::from_fn(w, h, |x, y| {
        let mut values = [[0u8; 9]; 3];
        let mut i = 0;
        for row in [y.saturating_sub(1), y, (y + 1).min(h - 1)] {
            for col in [x.saturating_sub(1), x, (x + 1).min(w - 1)] {
                let p = src.get_pixel(col, row);
                for ch in 0..3 {
                    values[ch][i] = p[ch];
                }
                i += 1;
            }
        }
        let [r, g, b] = values.map(|mut v| *v.select_nth_unstable(4).1);
        Rgba([r, g, b, 255])
    })
}

fn jpeg(src: &RgbaImage, quality: u8) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut data = Vec::new();
    jpeg_encoder::Encoder::new(&mut data, quality)
        .encode(src, w as u16, h as u16, jpeg_encoder::ColorType::Rgba)
        .unwrap();
    image::load_from_memory(&data).unwrap().into_rgba8()
}

#[derive(Clone, Copy)]
enum Process {
    Original,
    Median,
    Blur(f32),
    Jpeg(&'static [u8]),
    Resize(u32),
}
const CASES: [(&str, Process); 10] = [
    ("unchanged", Process::Original),
    ("median_3x3", Process::Median),
    ("gaussian_sigma_0.8px", Process::Blur(0.8)),
    ("gaussian_sigma_2.5px", Process::Blur(2.5)),
    ("jpeg90", Process::Jpeg(&[90])),
    ("jpeg90_x3", Process::Jpeg(&[90, 90, 90])),
    ("jpeg90_75_50", Process::Jpeg(&[90, 75, 50])),
    ("triangle_75pct", Process::Resize(75)),
    ("triangle_50pct", Process::Resize(50)),
    // This is an explicit size-limit control. A side below 256 px is
    // rejected by the reader, independently of the signal quality.
    ("triangle_25pct_below_reader_min", Process::Resize(25)),
];
impl Process {
    fn apply(self, src: &RgbaImage) -> RgbaImage {
        match self {
            Self::Original => src.clone(),
            Self::Median => median(src),
            Self::Blur(sigma) => imageops::blur(src, sigma),
            Self::Jpeg(qualities) => qualities
                .iter()
                .fold(src.clone(), |frame, &q| jpeg(&frame, q)),
            Self::Resize(p) => imageops::resize(
                src,
                src.width() * p / 100,
                src.height() * p / 100,
                FilterType::Triangle,
            ),
        }
    }
}

#[derive(Default)]
struct Stats {
    exact: usize,
    wrong: usize,
    misses: usize,
    false_positives: usize,
    channels: u64,
    paired_error: u64,
    total_error: u64,
    failures: Vec<String>,
    positives: Vec<&'static str>,
}

fn psnr(sse: u64, channels: u64) -> f64 {
    if sse == 0 {
        return f64::INFINITY;
    }
    10. * (255_f64.powi(2) * channels as f64 / sse as f64).log10()
}

fn identify(src: &RgbaImage) -> Option<String> {
    attribution::read(src.width() as usize, src.height() as usize, src)
}

impl Stats {
    fn record(
        &mut self,
        fixture: &'static str,
        id: &str,
        signed: &RgbaImage,
        control: &RgbaImage,
        clean: &RgbaImage,
    ) {
        assert_eq!(signed.dimensions(), control.dimensions());
        assert_eq!(signed.dimensions(), clean.dimensions());
        match identify(signed) {
            Some(found) if found == id => self.exact += 1,
            Some(_) => {
                self.wrong += 1;
                self.failures.push(format!("{fixture}-wrong"));
            }
            None => {
                self.misses += 1;
                self.failures.push(format!("{fixture}-missing"));
            }
        }
        if identify(control).is_some() {
            self.false_positives += 1;
            self.positives.push(fixture);
        }
        self.channels += signed.width() as u64 * signed.height() as u64 * 3;
        for ((s, c), base) in signed.pixels().zip(control.pixels()).zip(clean.pixels()) {
            for i in 0..3 {
                self.paired_error += u64::from(s[i].abs_diff(c[i])).pow(2);
                self.total_error += u64::from(s[i].abs_diff(base[i])).pow(2);
            }
        }
    }
}

fn main() -> io::Result<()> {
    let path = PathBuf::from(env::args_os().nth(1).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a destination CSV path",
        )
    })?);
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("csv"))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Output must end in .csv",
        ));
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut csv = io::BufWriter::new(fs::File::create(&path)?);
    writeln!(
        csv,
        "texture,strength_pct,processing,pairs,exact,missing,wrong_id,read_rate_pct,unmarked_false_positives,false_positive_pct,psnr_db_vs_processed_control,psnr_db_vs_clean_same_size,failed_cases,false_positive_cases"
    )?;
    let mut failures = 0;
    let mut false_positives = 0;
    for (style, strength) in [
        (GrainStyle::Off, 0),
        (GrainStyle::Chroma, 30),
        (GrainStyle::Chroma, 80),
        (GrainStyle::Paper, 30),
        (GrainStyle::Paper, 80),
        (GrainStyle::Screen, 30),
        (GrainStyle::Screen, 80),
    ] {
        let mut rows: [Stats; CASES.len()] = std::array::from_fn(|_| Stats::default());
        for (kind, w, h) in FIXTURES {
            let src = fixture(kind, w, h);
            let id = format!("Demo_{kind}");
            let engine = Engine::from_rgba(w as usize, h as usize, &src).unwrap();
            let grain = GrainOptions {
                style,
                strength,
                seed: 2047,
                ..Default::default()
            };
            // The public exporter mixes the public ID into the texture seed.
            // Match that seed for the control without embedding any ID.
            let render = |marked: bool| {
                let copy = engine
                    .doc()
                    .showcase(&ShowcaseOptions {
                        grain: if marked {
                            grain
                        } else {
                            GrainOptions {
                                seed: grain.seed ^ grain::author_seed(&id),
                                ..grain
                            }
                        },
                        author_id: marked.then(|| id.clone()),
                        resilient: marked,
                        ..Default::default()
                    })
                    .unwrap();
                RgbaImage::from_raw(w, h, copy.rgba().to_vec()).unwrap()
            };
            let (signed, control) = (render(true), render(false));
            for ((_, process), row) in CASES.into_iter().zip(&mut rows) {
                let resized;
                let reference = if matches!(process, Process::Resize(_)) {
                    resized = process.apply(&src);
                    &resized
                } else {
                    &src
                };
                row.record(
                    kind,
                    &id,
                    &process.apply(&signed),
                    &process.apply(&control),
                    reference,
                );
            }
        }
        for ((case, _), row) in CASES.into_iter().zip(rows) {
            let n = FIXTURES.len();
            let rate = |v: usize| 100. * v as f64 / n as f64;
            failures += row.wrong + row.misses;
            false_positives += row.false_positives;
            writeln!(
                csv,
                "{style:?},{strength},{case},{n},{},{},{},{:.2},{},{:.2},{:.2},{:.2},{},{}",
                row.exact,
                row.misses,
                row.wrong,
                rate(row.exact),
                row.false_positives,
                rate(row.false_positives),
                psnr(row.paired_error, row.channels),
                psnr(row.total_error, row.channels),
                row.failures.join("|"),
                row.positives.join("|")
            )?;
        }
        csv.flush()?;
        eprintln!("Completed {style:?} {strength}%");
    }
    eprintln!(
        "{failures} missing or wrong IDs including explicit below-limit checks, {false_positives} false positives. Results in {}",
        path.display()
    );
    Ok(())
}
