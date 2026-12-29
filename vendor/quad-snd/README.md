# quad-snd 0.2.8 for Fabellum

Source: crates.io quad-snd 0.2.8, upstream revision
5043a949ce02bc2119cfb7fb804ebec75ff71447, by Fedor Logachev.
Distributed under the MIT option of the upstream dual license. See LICENSE.

The native mixer writes each wrap at the next free sample and retires
empty tracks. The offline-mixer feature exposes the same mixer for tests.
The platform sources omit unused imports and lint overrides. The Android
OpenSL ES module lives in a separate file. The CoreAudio
bindings retain the declarations used by the backend with Rust naming.
WebAudio uses its own playback implementation.

Keep the workspace patch and the graphics game manifest in sync. Before
removing the fork, run the stereo, short and empty loop regressions in
crates/fabellum-video/tests/mixer.rs against the replacement.
