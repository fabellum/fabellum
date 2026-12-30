// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! A 180 × 380 solid sprite on a 960 × 600 blue scene. Sample well inside
//! edges and above the dialogue box. Each project has an independent slot.
use super::{BLUE, Batch, GREEN, HALF, RED, slots};
use std::fmt::Write as _;

pub(super) fn batch(name: &str) -> Batch {
    let mut b = Batch::new("stage");
    let centre = |colour| vec![(480, 300, colour)];
    match name {
        "scene_reset" => b.add(
            "show ruby at left\nshow jade at right\n\"Pair\"\nscene studio\n\"Empty\"".into(),
            vec![vec![(90,300,RED),(870,300,GREEN)], slots(480,BLUE)],
        ),
        "same_tag" => b.add(
            "show ruby as actor at left\n\"Red\"\nshow jade as actor at right\n\"Green\"\nhide actor\n\"Empty\"".into(),
            vec![slots(90,RED),slots(870,GREEN),slots(480,BLUE)],
        ),
        "keep_position" => {
            b.declarations.push_str("image actor red = \"red.png\"\nimage actor green = \"green.png\"\n");
            for (at,x) in [("left",90),("right",870)] {
                b.add(format!("show actor red at {at}\n\"First\"\nshow actor green\n\"Second\""),
                    vec![slots(x,RED),slots(x,GREEN)]);
            }
        }
        "depth_reveal" => {
            for (front,back,a,z) in [("ruby","jade",RED,GREEN),("jade","ruby",GREEN,RED)] {
                b.add(format!("show {front} at truecenter zorder 9\nshow {back} at truecenter zorder 1\n\"Stack\"\nhide {front}\n\"Revealed\""),
                    vec![centre(a),centre(z)]);
            }
        }
        "overlay_survives_scene" => {
            b.declarations.push_str("screen badge():\n    add \"badge.png\" xpos 40 ypos 40\n");
            b.add("show screen badge\nshow ruby at truecenter\n\"Both\"\nscene studio\n\"Overlay\"\nhide screen badge\n\"Empty\"".into(),
                vec![vec![(70,80,GREEN),(480,300,RED)],vec![(70,80,GREEN),(480,300,BLUE)],vec![(70,80,BLUE)]]);
        }
        "layer_isolation" => {
            b.declarations.push_str("init python:\n    renpy.add_layer(\"front\", above=\"master\")\n");
            b.add("show ruby as actor at truecenter\nshow jade as actor at truecenter onlayer front\n\"Top\"\nhide actor onlayer front\n\"Base\"".into(),
                vec![centre(GREEN),centre(RED)]);
        }
        "transition_end" => b.add(
            "show ruby at truecenter with dissolve\n\"Here\"\nhide ruby with dissolve\n\"Gone\"".into(),
            vec![centre(RED),centre(BLUE)],
        ),
        "grouped_transition" => b.add(
            "show ruby at left\nshow jade at right\nwith dissolve\n\"Together\"\nhide jade\nhide ruby\nwith fade\n\"Gone\"".into(),
            vec![vec![(90,300,RED),(870,300,GREEN)],slots(480,BLUE)],
        ),
        "zoom_bounds" => geometry(&mut b,"zoom 0.5",45,95),
        "rotated_bounds" => geometry(&mut b,"rotate 90",190,90),
        "crop_bounds" => geometry(&mut b,"crop (20, 30, 80, 120)",40,60),
        "offset_bounds" => {
            for (dx,dy) in [(-200,-60),(200,60)] {
                let x = usize::try_from(480 + dx).unwrap();
                let y = usize::try_from(300 + dy).unwrap();
                b.still(format!("show ruby:\n    align (0.5, 0.5)\n    xoffset {dx}\n    yoffset {dy}"),
                    vec![(x,y,RED),(x,y-170,RED),(x,y-210,BLUE),(480,300,BLUE)]);
            }
        }
        "linear_alpha" => {
            b.declarations.push_str("transform reveal:\n    align (0.5, 0.5)\n    alpha 0.0\n    linear 1.0 alpha 1.0\n");
            for (t,c) in [("0.001",BLUE),("0.5",HALF),("1.2",RED)] {
                b.add(format!("show ruby at reveal\npause {t}"),vec![centre(c)]);
            }
        }
        "delayed_motion" => movement(&mut b,"pause 0.5\n    linear 1.0 xalign 1.0",
            &[("0.25",90),("1.0",480),("1.75",870)]),
        "interrupted_motion" => movement(&mut b,"linear 2.0 xalign 1.0\n    time 1.0\n    xalign 0.0",
            &[("0.5",285),("1.25",90),("2.25",90)]),
        "finite_repeat" => movement(&mut b,"block:\n        linear 1.0 xalign 1.0\n        linear 1.0 xalign 0.0\n        repeat 2\n    xalign 0.5",
            &[("0.25",285),("2.75",675),("4.25",480)]),
        _ => panic!("unknown visual contract {name}"),
    }
    b
}

fn geometry(b: &mut Batch, property: &str, w: usize, h: usize) {
    b.still(
        format!("show ruby:\n    align (0.5, 0.5)\n    {property}"),
        vec![
            (480, 300, RED),
            (480 - w + 10, 300, RED),
            (480 + w + 10, 300, BLUE),
            (480, 300 - h + 10, RED),
            (480, 300 - h - 10, BLUE),
        ],
    );
}

fn movement(b: &mut Batch, body: &str, samples: &[(&str, usize)]) {
    writeln!(
        b.declarations,
        "transform move_sprite:\n    align (0.0, 0.5)\n    {body}"
    )
    .unwrap();
    for &(t, x) in samples {
        b.add(
            format!("show ruby at move_sprite\npause {t}"),
            vec![vec![
                (x, 300, RED),
                (x - 75, 300, RED),
                (x + 75, 300, RED),
                (if x < 480 { 870 } else { 90 }, 300, BLUE),
            ]],
        );
    }
}
