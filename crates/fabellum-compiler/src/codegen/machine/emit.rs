// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Emit synchronous native control flow. Static slices contain only
//! presentation requests and cannot alter variables or branch.

use super::{CodegenError, Edge, GROUP, Graph, action};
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
                    writeln!(data, "Action::{},", action(stmt)?).unwrap();
                }
                format!(
                    "static ITEMS:&[Action]=&[\n{data}]; let item=ITEMS[self.offset]; self.offset+=1; if self.offset==ITEMS.len() {{self.offset=0; self.pc={next};}} Ok(Some(item))"
                )
            }
            Edge::Jump(name) => format!("self.pc={}; Ok(None)", self.target(name)?),
            Edge::Write(code, next) => format!("{code}; self.pc={next}; Ok(None)"),
            Edge::Branch(condition, yes, no) => {
                format!("self.pc=if {condition} {{ {yes} }} else {{ {no} }}; Ok(None)")
            }
            Edge::Select(targets) => format!(
                "let Event::Choice(i) = event else {{ return Err(StoryError::UnexpectedEvent) }}; self.pc=*{targets:?}.get(i).ok_or(StoryError::UnexpectedEvent)?; Ok(None)"
            ),
        })
    }

    pub(super) fn emit(&self, entry: usize) -> Result<String, CodegenError> {
        let mut out = String::from(
            "use fabellum_runtime::machine::{Action,Event,StoryError};\n#[derive(Clone)]\nstruct Story {pc:usize,",
        );
        let has_series = self.edges.iter().any(|e| matches!(e, Edge::Present(..)));
        if has_series {
            out.push_str("offset:usize,");
        }
        for i in 0..self.variables.len() {
            write!(out, "v{i}:i64,").unwrap();
        }
        write!(
            out,
            "}}\nimpl Default for Story {{fn default()->Self {{Self {{pc:{entry},"
        )
        .unwrap();
        if has_series {
            out.push_str("offset:0,");
        }
        for i in 0..self.variables.len() {
            write!(out, "v{i}:0,").unwrap();
        }
        out.push_str("}}}\nimpl Story {\n");
        let mut dispatch = String::new();
        for (page, chunk) in self.edges.chunks(GROUP).enumerate() {
            writeln!(dispatch, "{page} => self.page{page}(event)?,").unwrap();
            writeln!(out,"fn page{page}(&mut self,event:Event)->Result<Option<Action>,StoryError>{{ let _ = event; match self.pc {{").unwrap();
            for (offset, edge) in chunk.iter().enumerate() {
                writeln!(
                    out,
                    "{} => {{ {} }}",
                    page * GROUP + offset + 1,
                    self.arm(edge)?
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
            if self.pc==0 {{ return Ok(Action::Finished); }}
            let action = match (self.pc-1)/{GROUP} {{
                {dispatch}
                _ => return Err(StoryError::InvalidPosition),
            }};
            if let Some(action)=action {{ return Ok(action); }}
        }}
        Ok(Action::Yield)
    }}
}}
fn main()->Result<(),StoryError>{{
    fabellum_runtime::block_on(fabellum_runtime::machine::play(Story::default()))
}}"
        )
        .unwrap();
        Ok(out)
    }
}
