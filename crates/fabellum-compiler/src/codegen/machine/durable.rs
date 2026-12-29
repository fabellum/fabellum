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
        // Rebuild a pending conditional menu from stored availability. This
        // is emitted after the revision hash: it follows the graph, and the
        // graph itself is already fingerprinted above.
        // Plain strings, not format strings: braces are literal here.
        let mut state_cue = String::from(
            "fn state_cue(&self,site:(usize,usize))->Option<(Action,usize,usize)>{\nmatch site{",
        );
        for (page, chunk) in self.edges.chunks(GROUP).enumerate() {
            for (index, edge) in chunk.iter().enumerate() {
                if let Edge::CondMenu {
                    prompts,
                    caption,
                    select,
                    ..
                } = edge
                {
                    let id = page * GROUP + index + 1;
                    write!(
                        state_cue,
                        "({id},0)=>Some((Action::Menu({caption},{{let all=&[{}];let mut shown:Vec<&'static str>=Vec::new();for i in self.menu_avail.iter(){{shown.push(all[*i]);}}shown}}),{select},0)),",
                        prompts.join(",")
                    )
                    .unwrap();
                }
            }
        }
        state_cue.push_str("_=>Self::cue(site),}}\n");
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
