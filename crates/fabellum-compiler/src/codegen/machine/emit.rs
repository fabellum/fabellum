// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Emit synchronous native control flow. Static slices contain only
//! presentation requests and cannot alter variables or branch.

use super::audio::{fade, static_track, track_literal};
use super::{
    AudioChannel, CodegenError, Edge, GROUP, Graph, Statement, error, option_literal, rust_string,
};
use std::fmt::Write as _;

impl Graph<'_> {
    fn arm(
        &self,
        edge: &Edge<'_>,
        id: usize,
        helpers: &mut String,
    ) -> Result<String, CodegenError> {
        Ok(match edge {
            Edge::Wait(..) | Edge::Present(..) => "self.present()".into(),
            Edge::Screen { cue, layout, next } => format!(
                "{layout} self.site=(self.pc,0);self.pc={next};Ok(Some(Action::ShowScreen({cue},positions)))"
            ),
            Edge::Audio {
                code,
                channel,
                fadein,
                fadeout,
                next,
            } => {
                let action = match channel {
                    AudioChannel::Music => format!(
                        "Music(Some(Track::Dynamic(name)),fabellum_runtime::render::Fades{{fadein:{},fadeout:{}}})",
                        fade(*fadein),
                        fade(*fadeout)
                    ),
                    AudioChannel::Ambient => format!(
                        "Ambient(Some(Track::Dynamic(name)),fabellum_runtime::render::Fades{{fadein:{},fadeout:{}}})",
                        fade(*fadein),
                        fade(*fadeout)
                    ),
                    AudioChannel::Sound => "Sound(Track::Dynamic(name))".to_owned(),
                };
                format!(
                    "let name={code};self.site=(self.pc,self.offset);self.pc={next};Ok(Some(Action::{action}))"
                )
            }
            Edge::Jump(name) => self.transfer(name, &[], None)?,
            Edge::Call(name, args, next) => self.transfer(name, args, Some(*next))?,
            Edge::Goto(next) => format!("self.pc={next}; Ok(None)"),
            Edge::Unlock(key, next) => {
                format!("let key={key}; self.pc={next}; Ok(Some(Action::Unlock(key)))")
            }
            Edge::Write(code, next) => format!("{code}; self.pc={next}; Ok(None)"),
            Edge::Branch(condition, yes, no) => {
                let condition = super::value::standalone(condition);
                format!("self.pc=if {condition} {{ {yes} }} else {{ {no} }}; Ok(None)")
            }
            Edge::Select(targets) => format!(
                "let Event::Choice(i) = event else {{ return Err(StoryError::UnexpectedEvent) }}; self.pc=*{targets:?}.get(i).ok_or(StoryError::UnexpectedEvent)?; Ok(None)"
            ),
            Edge::CondMenu {
                conditions, skip, ..
            } => super::menu::display(id, conditions, *skip, helpers),
            Edge::CondSelect(targets) => format!(
                "let Event::Choice(i) = event else {{ return Err(StoryError::UnexpectedEvent) }}; let i=*self.menu_avail.get(i).ok_or(StoryError::UnexpectedEvent)?; self.pc=*{targets:?}.get(i).ok_or(StoryError::UnexpectedEvent)?; Ok(None)"
            ),
            Edge::Transfer(code) => code.clone(),
        })
    }

    /// The `Story` struct and its `Default` impl: program counter, site,
    /// answers, optional call stack, conditional-menu availability and the
    /// typed variable slots.
    fn story_source(&self, entry: usize, conditional: bool) -> String {
        let mut out = String::from(
            "\nstruct Story {pc:usize,offset:usize,site:(usize,usize),#[serde(skip)] answers:Vec<bool>,",
        );
        if conditional {
            out.push_str("menu_avail:Vec<usize>,");
        }
        if !self.frames.is_empty() {
            out.push_str("stack:Vec<Frame>,");
        }
        for (i, kind) in self.kinds.iter().enumerate() {
            write!(out, "v{i}:{},", kind.name()).unwrap();
        }
        write!(
            out,
            "}}\nimpl Default for Story {{fn default()->Self {{Self {{pc:{entry},offset:0,site:(0,0),answers:Vec::new(),"
        )
        .unwrap();
        if conditional {
            out.push_str("menu_avail:Vec::new(),");
        }
        if !self.frames.is_empty() {
            out.push_str("stack:Vec::new(),");
        }
        for (i, kind) in self.kinds.iter().enumerate() {
            write!(out, "v{i}:{},", kind.zero()).unwrap();
        }
        out.push_str("}}}\nimpl Story {\n");
        out
    }

    pub(super) fn emit(
        &self,
        entry: usize,
        flavor: super::Flavor,
        setup: &str,
    ) -> Result<String, CodegenError> {
        let (main, game, run) = entry_point(flavor);
        let (frames, restore) = if self.frames.is_empty() {
            (String::new(), "return Ok(Action::Finished);".to_string())
        } else {
            self.frames_source()?
        };
        // Conditional menus persist the availability computed at display
        // time so a loaded save can rebuild the filtered prompt list.
        let conditional = self
            .edges
            .iter()
            .any(|e| matches!(e, Edge::CondMenu { .. }));
        let mut out = frames
            + "\nuse fabellum_runtime::machine::{Action,Event,StoryError,Durable};\n"
            + super::durable::DERIVE;
        out.push_str(&self.story_source(entry, conditional));
        if self
            .edges
            .iter()
            .any(|e| matches!(e, Edge::Wait(..) | Edge::Present(..)))
        {
            out.push_str(
                "fn present(&mut self)->Result<Option<Action>,StoryError>{
                self.site=(self.pc,self.offset);
                let (action,pc,offset)=Self::cue(self.site).ok_or(StoryError::InvalidPosition)?;
                self.pc=pc; self.offset=offset; Ok(Some(action))
            }\n",
            );
        }
        let mut helpers = String::new();
        let mut dispatch = String::new();
        for (page, chunk) in self.edges.chunks(GROUP).enumerate() {
            writeln!(dispatch, "{page} => self.page{page}(event)?,").unwrap();
            writeln!(out,"fn page{page}(&mut self,event:Event)->Result<Option<Action>,StoryError>{{ let mut answers=self.answers.iter(); let _ = (event,&mut answers); match self.pc {{").unwrap();
            for (offset, edge) in chunk.iter().enumerate() {
                writeln!(
                    out,
                    "{} => {{ let _site=\"story.fbl:{}\"; {} }}",
                    page * GROUP + offset + 1,
                    self.positions[page * GROUP + offset],
                    self.arm(edge, page * GROUP + offset + 1, &mut helpers)
                        .map_err(|e| super::source::at(e, self.positions[page * GROUP + offset]))?
                )
                .unwrap();
            }
            out.push_str("_ => Err(StoryError::InvalidPosition),\n} }\n");
        }
        out.push_str("}\n");
        out.push_str(&helpers);
        self.emit_durable(&mut out, setup)?;
        if dispatch.is_empty() {
            dispatch.push_str("0 => { let _ = event; None::<Action> },");
        }
        writeln!(
            out,
            r"impl fabellum_runtime::machine::Story for Story {{
    fn transition(&mut self,event:Event)->Result<Action,StoryError>{{
        if let Event::Answer(value)=event {{ self.answers.push(value); }}
        for _ in 0..1024 {{
            if self.pc==0 {{ {restore} }}
            let action = match (self.pc-1)/{GROUP} {{
                {dispatch}
                _ => return Err(StoryError::InvalidPosition),
            }};
            if !matches!(action,Some(Action::HasSave(_) | Action::IsUnlocked(_))) {{
                self.answers.clear();
            }}
            if let Some(action)=action {{ return Ok(action); }}
        }}
        Ok(Action::Yield)
    }}
}}
use fabellum_runtime::prelude::*;
{main} {{
    let game={game};
    {mutable}
    {setup}
    let play=fabellum_runtime::machine::play(game,Story::default());
    {run}
}}",
            mutable = if setup.is_empty() {
                ""
            } else {
                "let mut game=game;"
            }
        )
        .unwrap();
        Ok(out)
    }
}
pub(super) fn action(
    stmt: &Statement,
    transforms: &std::collections::HashSet<&str>,
) -> Result<String, CodegenError> {
    Ok(match stmt {
        Statement::Scene { image, at, with } => format!(
            "Scene({}, {}, {})",
            rust_string(image),
            option_literal(at.as_deref()),
            option_literal(with.as_deref())
        ),
        Statement::Pause { seconds: None } => "Pause(None)".to_owned(),
        Statement::Pause {
            seconds: Some(seconds),
        } => {
            let duration = std::time::Duration::try_from_secs_f64(*seconds)
                .map_err(|_| error("pause duration is out of range"))?;
            format!(
                "Pause(Some(std::time::Duration::new({},{})))",
                duration.as_secs(),
                duration.subsec_nanos()
            )
        }
        Statement::Show {
            character,
            tag,
            expression,
            transform,
            with,
            zorder,
        } => {
            if let Some(name) = transform
                && !name.contains('(')
                && !transforms.contains(name.as_str())
            {
                return Err(error(format!("unknown transform `{name}`")));
            }
            format!(
                "Show({}, {}, {}, {}, {}, {zorder:?})",
                rust_string(character),
                option_literal(tag.as_deref()),
                option_literal(expression.as_deref()),
                option_literal(transform.as_deref()),
                option_literal(with.as_deref())
            )
        }
        Statement::Music {
            track,
            fadein,
            fadeout,
        }
        | Statement::Ambient {
            track,
            fadein,
            fadeout,
        } => {
            let channel = if matches!(stmt, Statement::Music { .. }) {
                "Music"
            } else {
                "Ambient"
            };
            format!(
                "{channel}({},fabellum_runtime::render::Fades{{fadein:{},fadeout:{}}})",
                track_literal(track.as_ref())?,
                fade(*fadein),
                fade(*fadeout)
            )
        }
        Statement::StopSound { fadeout } => format!("StopSound({})", fade(*fadeout)),
        Statement::Sound { path } => format!("Sound({})", static_track(path)?),
        Statement::Voice { path } => format!("Voice({})", rust_string(path)),
        Statement::Hide { character, with } => format!(
            "Hide({},{})",
            rust_string(character),
            option_literal(with.as_deref())
        ),
        Statement::Language { lang } => format!("Language({})", rust_string(lang)),
        Statement::Window { show } => format!("Window({show})"),
        Statement::PreloadScene { name, variant } => format!(
            "PreloadScene({},{})",
            rust_string(name),
            option_literal(variant.as_deref())
        ),
        Statement::PreloadCharacter { name, expression } => format!(
            "PreloadCharacter({},{})",
            rust_string(name),
            option_literal(expression.as_deref())
        ),
        Statement::Narrator { text } => format!("Say(None,{})", rust_string(text)),
        Statement::Say { speaker, text } => {
            format!("Say(Some({}),{})", rust_string(speaker), rust_string(text))
        }
        _ => return Err(error(format!("unsupported FSM statement: {stmt:?}"))),
    })
}

fn entry_point(flavor: super::Flavor) -> (&'static str, &'static str, &'static str) {
    match flavor {
        super::Flavor::Terminal => (
            "fn main()->Result<(),StoryError>",
            "Game::new()",
            "fabellum_runtime::block_on(play)",
        ),
        super::Flavor::Graphics => (
            "use fabellum_video::window_conf; #[fabellum_video::quad_main(window_conf)] async fn main()",
            "Game::with_renderer(fabellum_video::Gpu::new())",
            r#"if let Err(err)=play.await {eprintln!("Story error: {err:?}");std::process::exit(1);}"#,
        ),
    }
}
