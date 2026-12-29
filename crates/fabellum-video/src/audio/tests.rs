// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use super::{decode, fade};
use kira::{Frame, info::MockInfoBuilder, sound::SoundData};
use std::io::Cursor;
use std::time::Duration;

fn wav(samples: &[i16]) -> Vec<u8> {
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
    wav.into_inner()
}

fn check_loop(samples: &[i16], frames: usize, callbacks: usize) {
    let source = decode(wav(samples)).unwrap().loop_region(..);
    let (mut sound, _handle) = source.into_sound().unwrap();
    let info = MockInfoBuilder::default().build();
    let mut buffer = vec![Frame::ZERO; frames];
    let mut expected = samples.iter().cycle();
    for callback in 0..callbacks {
        sound.on_start_processing();
        sound.process(&mut buffer, 1.0 / 44_100.0, &info);
        for (index, actual) in buffer
            .iter()
            .flat_map(|frame| [frame.left, frame.right])
            .enumerate()
        {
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
fn empty_or_corrupt_audio_never_enters_the_mixer() {
    assert!(decode(wav(&[])).is_none());
    assert!(decode(vec![0; 24]).is_none());
}

#[test]
fn fades_preserve_duration_and_stop_immediately_for_invalid_values() {
    assert_eq!(fade(Some(0.5)).duration, Duration::from_millis(500));
    for seconds in [None, Some(0.0), Some(-1.0), Some(f32::NAN), Some(f32::MAX)] {
        assert_eq!(fade(seconds).duration, Duration::ZERO);
    }
}

#[test]
fn fading_music_does_not_stop_ambient_playing_the_same_clip() {
    use super::{LoopChannel, Playing};

    let data = decode(wav(&[1000, -1000, 1000, -1000]))
        .unwrap()
        .loop_region(..);
    let (mut music, music_handle) = data.clone().into_sound().unwrap();
    let (mut ambient, _ambient_handle) = data.into_sound().unwrap();
    let mut channel = LoopChannel {
        current: Some(("same.wav".into(), Playing::Clip(music_handle))),
    };
    let info = MockInfoBuilder::default().build();
    let mut buffer = [Frame::ZERO; 128];
    channel.stop(Some(0.01));
    for _ in 0..8 {
        music.on_start_processing();
        music.process(&mut buffer, 1.0 / 44_100.0, &info);
    }
    assert!(buffer.iter().all(|f| f.left.abs() < 0.000_001));
    ambient.on_start_processing();
    ambient.process(&mut buffer, 1.0 / 44_100.0, &info);
    assert!(buffer.iter().all(|f| f.left > 0.02));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn long_music_streams_from_disk_without_an_audio_device() {
    use kira::backend::mock::{MockBackend, MockBackendSettings};
    use kira::{AudioManager, AudioManagerSettings};
    use std::{fs, time::Instant};

    let file = std::env::temp_dir().join(format!("fbl-stream-{}.wav", std::process::id()));
    fs::write(&file, wav(&[1, -1])).unwrap();
    assert!(super::stream(&file).is_none());
    fs::write(&file, wav(&vec![1000; 11 * 44_100 * 2])).unwrap();
    {
        let data = super::stream(&file).expect("long music");
        let mut manager = AudioManager::<MockBackend>::new(AudioManagerSettings {
            backend_settings: MockBackendSettings {
                sample_rate: 44_100,
            },
            ..AudioManagerSettings::default()
        })
        .unwrap();
        let mut track = manager.play(data).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while track.position() == 0.0 {
            assert!(track.pop_error().is_none());
            assert!(Instant::now() < deadline, "stream never advanced");
            manager.backend_mut().on_start_processing();
            manager.backend_mut().process();
            std::thread::sleep(Duration::from_millis(1));
        }
        track.stop(fade(None));
        manager.backend_mut().on_start_processing();
        manager.backend_mut().process();
        assert_eq!(track.state(), kira::sound::PlaybackState::Stopped);
    }
    fs::remove_file(file).unwrap();
}

#[test]
fn fadein_ramps_a_loop_to_normal_gain_without_delaying_playback() {
    let clip = decode(wav(&[16384, 16384])).unwrap();
    let info = MockInfoBuilder::default().build();
    for seconds in [None, Some(0.0), Some(0.1)] {
        let (mut sound, _handle) = super::loop_clip(&clip, seconds).into_sound().unwrap();
        let mut buffer = [Frame::ZERO; 441];
        let mut levels = Vec::new();
        for _ in 0..12 {
            sound.on_start_processing();
            sound.process(&mut buffer, 1.0 / 44_100.0, &info);
            levels.push(buffer[440].left);
        }
        if seconds == Some(0.1) {
            assert!(
                levels[0] < 0.01 && levels[0] < levels[4] && levels[4] < levels[9],
                "{levels:?}"
            );
        } else {
            assert!((levels[0] - 0.4).abs() < 0.001);
        }
        assert!((levels[11] - 0.4).abs() < 0.001, "{levels:?}");
    }
}

#[test]
fn stop_targets_only_current_effects_even_when_voice_uses_the_same_clip() {
    use super::{OneShot, SoundBook};

    let data = decode(wav(&vec![16384; 4096])).unwrap();
    let info = MockInfoBuilder::default().build();
    for seconds in [None, Some(0.01)] {
        let mut book = SoundBook::new(false);
        book.stop_effects(None);
        let mut start = |kind| {
            let (sound, handle) = data.clone().into_sound().unwrap();
            book.register(kind, handle);
            sound
        };
        let mut effects = [start(OneShot::Effect), start(OneShot::Effect)];
        let mut voice = start(OneShot::Voice);
        book.stop_effects(seconds);
        let (mut next, handle) = data.clone().into_sound().unwrap();
        book.register(OneShot::Effect, handle);
        let mut buffer = [Frame::ZERO; 64];
        for sound in &mut effects {
            for block in 0..10 {
                sound.on_start_processing();
                sound.process(&mut buffer, 1.0 / 44_100.0, &info);
                if block == 0 && seconds.is_some() {
                    assert!(buffer[0].left > 0.1);
                }
            }
            assert!(buffer.iter().all(|f| f.left.abs() < 0.000_001));
        }
        for sound in [&mut voice, &mut next] {
            sound.on_start_processing();
            sound.process(&mut buffer, 1.0 / 44_100.0, &info);
            assert!(buffer.iter().all(|f| f.left > 0.4));
        }
    }
}
