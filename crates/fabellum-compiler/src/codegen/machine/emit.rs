// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Emit synchronous native control flow. Static slices contain only
//! presentation requests and cannot alter variables or branch.

use super::{CodegenError, Edge, GROUP, Graph, Statement, error, option_literal, rust_string};
use std::fmt::Write as _;

impl Graph<'_> {
    fn arm(&self, edge: &Edge<'_>) -> Result<String, CodegenError> {
        Ok(match edge {
            Edge::Wait(action, next) => {
                format!("self.pc={next}; Ok(Some(Action::{action}))")
            }
            Edge::Present(stmts, next) => {
                let mut data = String::new();
                for stmt in *stmts {
                    writeln!(
                        data,
                        "Action::{},",
                        action(stmt, &self.transforms)
                            .map_err(|e| super::source::at(e, self.source.line(stmt)))?
                    )
                    .unwrap();
                }
                format!(
                    "static ITEMS:&[Action]=&[\n{data}]; let item=ITEMS[self.offset].clone(); self.offset+=1; if self.offset==ITEMS.len() {{self.offset=0; self.pc={next};}} Ok(Some(item))"
                )
            }
            Edge::Jump(name) => self.transfer(name, &[], None)?,
            Edge::Call(name, args, next) => self.transfer(name, args, Some(*next))?,
            Edge::Goto(next) => format!("self.pc={next}; Ok(None)"),
            Edge::Reply(yes, no) => format!(
                "let Event::Answer(value)=event else {{return Err(StoryError::UnexpectedEvent)}}; self.pc=if value {{{yes}}} else {{{no}}}; Ok(None)"
            ),
            Edge::Write(code, next) => format!("{code}; self.pc={next}; Ok(None)"),
            Edge::Branch(condition, yes, no) => {
                let condition = super::value::standalone(condition);
                format!("self.pc=if {condition} {{ {yes} }} else {{ {no} }}; Ok(None)")
            }
            Edge::Select(targets) => format!(
                "let Event::Choice(i) = event else {{ return Err(StoryError::UnexpectedEvent) }}; self.pc=*{targets:?}.get(i).ok_or(StoryError::UnexpectedEvent)?; Ok(None)"
            ),
        })
    }

    pub(super) fn emit(
        &self,
        entry: usize,
        flavor: super::Flavor,
        setup: &str,
    ) -> Result<String, CodegenError> {
        let (main, game, run) = match flavor {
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
        };
        let (frames, restore) = if self.frames.is_empty() {
            (String::new(), "return Ok(Action::Finished);".to_string())
        } else {
            self.frames_source()?
        };
        let mut out = frames
            + "use fabellum_runtime::machine::{Action,Event,StoryError};\n#[derive(Clone)]\nstruct Story {pc:usize,";
        if !self.frames.is_empty() {
            out.push_str("stack:Vec<Frame>,");
        }
        let has_series = self.edges.iter().any(|e| matches!(e, Edge::Present(..)));
        if has_series {
            out.push_str("offset:usize,");
        }
        for (i, kind) in self.kinds.iter().enumerate() {
            write!(out, "v{i}:{},", kind.name()).unwrap();
        }
        write!(
            out,
            "}}\nimpl Default for Story {{fn default()->Self {{Self {{pc:{entry},"
        )
        .unwrap();
        if has_series {
            out.push_str("offset:0,");
        }
        if !self.frames.is_empty() {
            out.push_str("stack:Vec::new(),");
        }
        for (i, kind) in self.kinds.iter().enumerate() {
            write!(out, "v{i}:{},", kind.zero()).unwrap();
        }
        out.push_str("}}}\nimpl Story {\n");
        let mut dispatch = String::new();
        for (page, chunk) in self.edges.chunks(GROUP).enumerate() {
            writeln!(dispatch, "{page} => self.page{page}(event)?,").unwrap();
            writeln!(out,"fn page{page}(&mut self,event:Event)->Result<Option<Action>,StoryError>{{ let _ = event; match self.pc {{").unwrap();
            for (offset, edge) in chunk.iter().enumerate() {
                writeln!(
                    out,
                    "{} => {{ let _site=\"story.fbl:{}\"; {} }}",
                    page * GROUP + offset + 1,
                    self.positions[page * GROUP + offset],
                    self.arm(edge)
                        .map_err(|e| super::source::at(e, self.positions[page * GROUP + offset]))?
                )
                .unwrap();
            }
            out.push_str("_ => Err(StoryError::InvalidPosition),\n} }\n");
        }
        if dispatch.is_empty() {
            dispatch.push_str("0 => { let _ = event; None::<Action> },");
        }
        writeln!(
            out,
            r"}}
impl fabellum_runtime::machine::Story for Story {{
    fn transition(&mut self,event:Event)->Result<Action,StoryError>{{
        for _ in 0..1024 {{
            if self.pc==0 {{ {restore} }}
            let action = match (self.pc-1)/{GROUP} {{
                {dispatch}
                _ => return Err(StoryError::InvalidPosition),
            }};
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
fn action(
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
                "Show({}, {}, {}, {}, {zorder:?})",
                rust_string(character),
                option_literal(expression.as_deref()),
                option_literal(transform.as_deref()),
                option_literal(with.as_deref())
            )
        }
        Statement::Music { track, fadeout } | Statement::Ambient { track, fadeout } => {
            let channel = if matches!(stmt, Statement::Music { .. }) {
                "Music"
            } else {
                "Ambient"
            };
            let fade = fadeout.map_or_else(
                || "None".to_owned(),
                |seconds| format!("Some({}f32)", super::super::expr::rust_float(seconds)),
            );
            format!("{channel}({},{fade})", option_literal(track.as_deref()))
        }
        Statement::Sound { path } => format!("Sound({})", rust_string(path)),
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
