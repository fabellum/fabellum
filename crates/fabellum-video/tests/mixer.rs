// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

#![cfg(not(target_arch = "wasm32"))]

use quad_snd::{Mixer, PlaySoundParams};
use std::io::Cursor;

fn looping(samples: &[i16]) -> Mixer {
    let mut wav = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut wav,
        hound::WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for &sample in samples {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    let (builder, control) = Mixer::new();
    let track = control.load(wav.get_ref());
    control.play(
        track,
        PlaySoundParams {
            looped: true,
            volume: 1.0,
        },
    );
    builder.build()
}

fn check_loop(samples: &[i16], frames: usize, callbacks: usize) {
    let mut mixer = looping(samples);
    let mut buffer = vec![0.0; frames * 2];
    let mut expected = samples.iter().cycle();
    for callback in 0..callbacks {
        mixer.fill_audio_buffer(&mut buffer, frames);
        for (index, &actual) in buffer.iter().enumerate() {
            let sample = f32::from(*expected.next().unwrap()) / 32768.0;
            assert!(
                (actual - sample).abs() < 0.000_001,
                "callback {callback}, sample {index}: {actual} vs {sample}"
            );
        }
    }
}

#[test]
fn stereo_loop_across_coreaudio_callbacks() {
    let samples: Vec<_> = (1_i16..=1009)
        .flat_map(|i| [i, -i])
        .cycle()
        .take(88_200 * 2)
        .collect();
    check_loop(&samples, 4096, 66);
}

#[test]
fn multiple_wraps_per_callback() {
    check_loop(&[1, 2, 3, 4], 7, 3);
}

#[test]
fn empty_loop_returns_silence() {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut mixer = looping(&[]);
        let mut buffer = [1.0; 8];
        mixer.fill_audio_buffer(&mut buffer, 4);
        send.send(buffer).unwrap();
    });
    let buffer = receive
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    assert!(buffer.iter().all(|&sample| sample == 0.0));
}
