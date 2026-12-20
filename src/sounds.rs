// Offline synthetic Piper voices. The models stay out of the game.
// Sources and the clip layout are documented in VOICES.md.
use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::{
        mpsc::{sync_channel, SyncSender},
        Mutex, OnceLock,
    },
};
const BANKS: [&[u8]; 4] = [
    include_bytes!("joe.pcm"),
    include_bytes!("kathleen.pcm"),
    include_bytes!("thorsten.pcm"),
    include_bytes!("kerstin.pcm"),
];
const VOICES: [(usize, f32); 5] = [(0, 1.0), (0, 0.935), (1, 1.04), (0, 1.077), (1, 0.96)];
type Stereo = [f32; 2];
static GAIN: Mutex<Stereo> = Mutex::new([0.0; 2]);

fn clip(bank: usize, line: usize) -> &'static [u8] {
    let mut data = BANKS[bank];
    for i in 0..=line {
        let size = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
        if i == line {
            return &data[4..4 + size];
        }
        data = &data[4 + size..];
    }
    unreachable!()
}
// Equal-power stereo with a small amount of crossfeed at the extremes.
fn spatial(distance: f32, right: f32, behind: bool) -> Stereo {
    let pan = (right * 0.88).clamp(-0.88, 0.88);
    let level = 1.5 / (1. + 0.081 * (distance - 2.).max(0.)) * if behind { 0.79 } else { 1. };
    [
        level * ((1. - pan) * 0.5).sqrt(),
        level * ((1. + pan) * 0.5).sqrt(),
    ]
}
pub fn position(distance: f32, right: f32, behind: bool) {
    *GAIN.lock().unwrap() = spatial(distance, right, behind);
}
enum Cue {
    Fx(u8),
    Say(usize, usize, f32),
    Quiet,
}
pub fn say(actor: usize, de: bool, line: usize) {
    let (bank, rate) = VOICES[actor];
    send(Cue::Say(bank + 2 * de as usize, line, rate));
}
pub fn quiet() {
    send(Cue::Quiet)
}
pub fn play(k: u8) {
    send(Cue::Fx(k))
}
fn send(cue: Cue) {
    static TX: OnceLock<SyncSender<Cue>> = OnceLock::new();
    let _ = TX
        .get_or_init(|| {
            let (tx, rx) = sync_channel(32);
            std::thread::spawn(move || {
                let mut seed = 17u32;
                let samples: Vec<Vec<f32>> = (0..5)
                    .map(|k| {
                        (0..4800)
                            .map(|i| {
                                let t = i as f32 / 24000.;
                                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                                let n = seed as f32 / u32::MAX as f32 * 2. - 1.;
                                let (f, vol, decay) = [
                                    (120., 0.31, 32.),
                                    (92., 0.39, 26.),
                                    (820., 0.11, 100.),
                                    (165., 0.14, 25.),
                                    (1570., 0.09, 36.),
                                ][k];
                                let tone = (std::f32::consts::TAU * f * t).sin();
                                vol * (-decay * t).exp()
                                    * (if k == 4 { tone } else { 0.6 * tone + n })
                            })
                            .collect()
                    })
                    .collect();
                let mut backend = 0;
                while let Ok(first) = rx.recv() {
                    if matches!(first, Cue::Quiet) {
                        continue;
                    }
                    let mut child = match output(&mut backend) {
                        Some(v) => v,
                        None => return,
                    };
                    let mut pending = Some(first);
                    let mut effects = vec![];
                    let mut speech = None;
                    let mut idle = 0;
                    let mut gain = *GAIN.lock().unwrap();
                    while idle < 180 {
                        for cue in pending.take().into_iter().chain(rx.try_iter()) {
                            match cue {
                                Cue::Fx(k) => effects.push((k, 0usize)),
                                Cue::Say(bank, line, rate) => {
                                    speech = Some(Voice {
                                        data: clip(bank, line),
                                        cursor: 0.,
                                        rate,
                                    });
                                    gain = *GAIN.lock().unwrap();
                                }
                                Cue::Quiet => speech = None,
                            }
                        }
                        if effects.is_empty() && speech.is_none() {
                            idle += 1
                        } else {
                            idle = 0
                        }
                        let target = *GAIN.lock().unwrap();
                        let mut chunk = [0u8; 960];
                        for dst in chunk.chunks_exact_mut(4) {
                            let mut fx = 0.0_f32;
                            for (k, i) in &mut effects {
                                fx += samples[*k as usize][*i];
                                *i += 1;
                            }
                            let mut voice = 0.;
                            if let Some(v) = speech.as_mut() {
                                if let Some(value) = v.next() {
                                    voice = value;
                                    fx *= 0.52
                                } else {
                                    speech = None
                                }
                            }
                            for (channel, out) in dst.chunks_exact_mut(2).enumerate() {
                                gain[channel] += (target[channel] - gain[channel]) * 0.008;
                                let x = (fx + voice * gain[channel]).clamp(-1., 1.);
                                out.copy_from_slice(&((x * 29000.) as i16).to_le_bytes());
                            }
                        }
                        effects.retain(|v| v.1 < 4800);
                        if child.stdin.as_mut().unwrap().write_all(&chunk).is_err() {
                            break;
                        }
                    }
                    drop(child.stdin.take());
                    if !child.wait().is_ok_and(|s| s.success()) {
                        backend = (backend + 1) % 3;
                    }
                }
            });
            tx
        })
        .try_send(cue);
}
struct Voice {
    data: &'static [u8],
    cursor: f32,
    rate: f32,
}
impl Voice {
    fn next(&mut self) -> Option<f32> {
        let j = self.cursor as usize * 2;
        let v = self.data.get(j..j + 4)?;
        let a = i16::from_le_bytes([v[0], v[1]]) as f32;
        let b = i16::from_le_bytes([v[2], v[3]]) as f32;
        let sample = a + (b - a) * self.cursor.fract();
        self.cursor += self.rate;
        Some(sample / 32768.)
    }
}
fn output(index: &mut usize) -> Option<Child> {
    let outputs: [(&str, &[&str]); 3] = [
        (
            "pacat",
            &[
                "--playback",
                "--raw",
                "--format=s16le",
                "--rate=24000",
                "--channels=2",
                "--latency-msec=35",
            ],
        ),
        (
            "pw-cat",
            &[
                "--playback",
                "--raw",
                "--rate=24000",
                "--channels=2",
                "--format=s16",
                "-",
            ],
        ),
        (
            "aplay",
            &["-q", "-t", "raw", "-f", "S16_LE", "-r", "24000", "-c", "2"],
        ),
    ];
    for _ in 0..outputs.len() {
        let (cmd, args) = outputs[*index];
        if let Ok(child) = Command::new(cmd)
            .args(args)
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            return Some(child);
        }
        *index = (*index + 1) % outputs.len();
    }
    eprintln!("No stereo output available (pacat, pw-cat or aplay).");
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_tracks_direction_and_range() {
        let left = spatial(3., -1., false);
        let right = spatial(3., 1., false);
        assert_eq!(left, [right[1], right[0]]);
        assert!(left[0] > left[1] * 3.);
        assert!(spatial(15., 0., false)[0] < spatial(3., 0., false)[0]);
        assert!(spatial(3., 0., true)[0] < spatial(3., 0., false)[0]);
    }
    #[test]
    fn dialogue_banks() {
        for bank in 0..4 {
            for line in 0..5 {
                let data = clip(bank, line);
                assert_eq!(data.len() % 2, 0);
                assert!(data.len() > 20000 && data.len() < 125000);
                let mut v = Voice {
                    data,
                    cursor: 0.,
                    rate: 1.,
                };
                let mut energy = 0.;
                while let Some(x) = v.next() {
                    energy += x * x;
                }
                assert!(energy > 20.);
            }
        }
    }
}
