// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Keep prompt data out of control flow. Live presentation and durable
//! restoration share the same bounds-checked projection.
use super::{Edge, GROUP, value};
use std::fmt::Write as _;

pub(super) fn restore(edges: &[Edge<'_>], out: &mut String) -> &'static str {
    if !edges.iter().any(|e| matches!(e, Edge::CondMenu { .. })) {
        return "fn state_cue(&self,site:(usize,usize))->Option<(Action,usize,usize)>{Self::cue(site)}";
    }
    // Sorted by site. Include this immutable data in the revision hash.
    out.push_str(
        "const MENUS:&'static [(usize,Option<&'static str>,&'static [&'static str],usize)]=&[\n",
    );
    for (index, edge) in edges.iter().enumerate() {
        if let Edge::CondMenu {
            prompts,
            caption,
            select,
            ..
        } = edge
        {
            writeln!(
                out,
                "({},{caption},&[{}],{select}),",
                index + 1,
                prompts.join(",")
            )
            .unwrap();
        }
    }
    out.push_str(
        r"];
    fn display_menu(&mut self,avail:Vec<usize>,skip:usize)->Result<Option<Action>,StoryError>{
        if avail.is_empty(){ self.pc=skip; return Ok(None); }
        self.menu_avail=avail;
        self.site=(self.pc,self.offset);
        let (action,pc,offset)=self.state_cue(self.site).ok_or(StoryError::InvalidPosition)?;
        self.pc=pc; self.offset=offset; Ok(Some(action))
    }
    ",
    );
    r"fn state_cue(&self,site:(usize,usize))->Option<(Action,usize,usize)>{
        if let Some(cue)=Self::cue(site) {return Some(cue);}
        if site.1!=0 || self.menu_avail.is_empty() {return None;}
        let idx=Self::MENUS.binary_search_by_key(&site.0,|m|m.0).ok()?;
        let (_,caption,all,select)=Self::MENUS[idx];
        if self.menu_avail.len()>all.len() {return None;}
        let mut shown=Vec::with_capacity(self.menu_avail.len());
        let mut previous=None;
        for &i in &self.menu_avail {
            if previous.is_some_and(|last|last>=i) {return None;}
            shown.push(*all.get(i)?);
            previous=Some(i);
        }
        Some((Action::Menu(caption,shown),select,0))
    }"
}

pub(super) fn display(
    id: usize,
    conditions: &[Option<String>],
    skip: usize,
    helpers: &mut String,
) -> String {
    let mut body = String::from("let mut avail=Vec::new();");
    for (page, chunk) in conditions.chunks(GROUP).enumerate() {
        let mut checks = String::new();
        for (offset, condition) in chunk.iter().enumerate() {
            let i = page * GROUP + offset;
            if let Some(code) = condition {
                write!(
                    checks,
                    "if {} {{avail.push({i});}}",
                    value::standalone(code)
                )
                .unwrap();
            } else {
                write!(checks, "avail.push({i});").unwrap();
            }
        }
        // Every conditional menu occupies at least two adjacent edges
        // (select and display), so at most GROUP checks remain inline.
        if conditions.len() <= 2 {
            body.push_str(&checks);
        } else {
            // Queries resume with a single iterator across all chunks.
            writeln!(helpers,"impl Story {{fn choices{id}_{page}(&self,answers:&mut std::slice::Iter<'_,bool>,avail:&mut Vec<usize>)->Result<Option<Action>,StoryError>{{let _=&answers;{checks} Ok(None)}}}}").unwrap();
            write!(body,"if let Some(action)=self.choices{id}_{page}(&mut answers,&mut avail)?{{return Ok(Some(action));}}").unwrap();
        }
    }
    write!(body, "self.display_menu(avail,{skip})").unwrap();
    body
}
