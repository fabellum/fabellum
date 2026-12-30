// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Bind saved display references and return addresses to this compiled graph.

use super::{CodegenError, Edge, GROUP, Graph, emit, source};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};

pub(super) const DERIVE: &str = r#"#[derive(Clone,fabellum_runtime::serde::Serialize,fabellum_runtime::serde::Deserialize)]
#[serde(crate="fabellum_runtime::serde",deny_unknown_fields)]"#;

impl Graph<'_> {
    pub(super) fn emit_durable(&self, out: &mut String, setup: &str) -> Result<(), CodegenError> {
        let mut pages = String::new();
        out.push_str("impl Story {\n");
        for (page, chunk) in self.edges.chunks(GROUP).enumerate() {
            let mut arms = String::new();
            for (index, edge) in chunk.iter().enumerate() {
                let id = page * GROUP + index + 1;
                match edge {
                    Edge::Screen { cue, next, .. } => {
                        writeln!(
                            arms,
                            "({id},0)=>Some((Action::ShowScreen({cue},Vec::new()),{next},0)),"
                        )
                        .unwrap();
                    }
                    Edge::Wait(action, next) => {
                        writeln!(arms, "({id},0)=>Some((Action::{action},{next},0)),").unwrap();
                    }
                    Edge::Present(stmts, next) => {
                        writeln!(arms, "({id},i)=>{{static ITEMS:&[Action]=&[").unwrap();
                        for stmt in *stmts {
                            let item = emit::action(stmt, &self.transforms)
                                .map_err(|e| source::at(e, self.source.line(stmt)))?;
                            writeln!(arms, "Action::{item},").unwrap();
                        }
                        writeln!(arms,"];let item=ITEMS.get(i)?.clone();Some(if i+1==ITEMS.len(){{(item,{next},0)}}else{{(item,{id},i+1)}})}} ,").unwrap();
                    }
                    _ => {}
                }
            }
            if !arms.is_empty() {
                writeln!(pages, "{page}=>Self::cue{page}(site),").unwrap();
                writeln!(out,"fn cue{page}(site:(usize,usize))->Option<(Action,usize,usize)>{{match site{{{arms}_=>None}}}}").unwrap();
            }
        }
        let state_cue = super::menu::restore(&self.edges, out);
        let frames = self.validation();
        // Compatibility fingerprint, not a signature. Exclude the renderer
        // entry point so terminal and GPU builds can exchange checkpoints.
        let mut hash = DefaultHasher::new();
        hash.write(out.as_bytes());
        hash.write(setup.as_bytes());
        let revision = hash.finish();
        writeln!(out,r#"}}
impl Durable for Story {{
    const GAME:&'static str=match option_env!("CARGO_PKG_NAME"){{Some(name)=>name,None=>"standalone"}};
    const REVISION:u64=0x{revision:016x};
    fn cue(site:(usize,usize))->Option<(Action,usize,usize)>{{
        match site.0.checked_sub(1)?/{GROUP}{{{pages}_=>None}}
    }}
    fn site(&self)->(usize,usize){{self.site}}
    {state_cue}
    fn valid(&self,pc:usize,offset:usize)->bool{{
        self.pc==pc && self.offset==offset && {frames}
    }}
}}"#, state_cue = state_cue.trim_end()).unwrap();
        Ok(())
    }

    fn validation(&self) -> String {
        if self.frames.is_empty() {
            return "true".into();
        }
        let mut targets = std::collections::BTreeMap::new();
        for edge in &self.edges {
            if let Edge::Call(label, _, next) = edge {
                targets
                    .entry(self.frames[label])
                    .or_insert_with(Vec::new)
                    .push(*next);
            }
        }
        // Dynamic screen `Call` arms push frames from generated code the
        // edge scan cannot see; their resume pcs join the same table.
        for (id, pcs) in &self.dynamic_frames {
            targets
                .entry(*id)
                .or_insert_with(Vec::new)
                .extend_from_slice(pcs);
        }
        let mut code = String::from("self.stack.len()<=1024 && self.stack.iter().all(|f|match f{");
        for (id, mut pcs) in targets {
            pcs.sort_unstable();
            pcs.dedup();
            write!(
                code,
                "Frame::F{id}(pc,..)=>{pcs:?}.binary_search(pc).is_ok(),"
            )
            .unwrap();
        }
        code.push_str("})");
        code
    }
}
