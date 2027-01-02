//! Synthetic transform cost only. Excludes browser IPC and rendering.
use lorica_sdk::media::lorica_audio_floats;
use std::{hint::black_box, time::Instant};

fn main() {
    let input: Vec<_> = (0..48_000)
        .map(|i| (i as f32 * std::f32::consts::TAU * 440.0 / 48000.0).sin())
        .collect();
    for choices in [0, 0x357a_593a_72c1_d112] {
        let mut data = input.clone();
        let mut timings = Vec::new();
        for _ in 0..301 {
            data.copy_from_slice(&input);
            let now = Instant::now();
            // SAFETY: exclusive initialized samples remain live for the call.
            unsafe { lorica_audio_floats(black_box(choices), data.as_mut_ptr(), data.len()) };
            timings.push(now.elapsed().as_nanos());
            black_box(&data);
        }
        timings.sort_unstable();
        let error: Vec<_> = input
            .iter()
            .zip(&data)
            .map(|(a, b)| f64::from(a - b))
            .collect();
        let peak = error.iter().map(|x| x.abs()).fold(0.0, f64::max);
        let rms = (error.iter().map(|x| x * x).sum::<f64>() / error.len() as f64).sqrt();
        println!(
            "enabled={} frames={} median_ns={} peak={peak:.3e} rms={rms:.3e}",
            choices != 0,
            input.len(),
            timings[150]
        );
    }
}
