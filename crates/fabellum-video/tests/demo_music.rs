// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

#[test]
fn demo_music_has_silent_endpoints() {
    let theme = include_bytes!("../../../examples/demo-vn/assets/audio/theme.wav");
    let mut wav = hound::WavReader::new(&theme[..]).expect("read demo music");
    assert_eq!(wav.spec().sample_rate, 44_100);
    assert_eq!(wav.spec().channels, 1);
    assert!(wav.duration() > 0);
    let mut samples = wav.samples::<i16>();
    assert_eq!(samples.next().unwrap().unwrap(), 0);
    assert!(samples.any(|sample| sample.unwrap() != 0));
    assert_eq!(samples.last().unwrap().unwrap(), 0);
}
