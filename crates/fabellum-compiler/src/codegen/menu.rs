// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

//! Menu emission: a `menu` statement → a Rust match over the player's
//! choice, optionally wrapped in a re-display loop (spec §4.5).

use super::expr::rust_string;
use super::stmt::{Ctx, generate_block};
use super::{CodegenError, line, rust_ident, save};
use crate::ast::Statement;

pub(super) fn generate_menu(
    out: &mut String,
    stmt: &Statement,
    depth: usize,
    ctx: &Ctx,
) -> Result<(), CodegenError> {
    let Statement::Menu {
        label,
        caption,
        say,
        choices,
    } = stmt
    else {
        return Ok(());
    };
    let pad = "    ".repeat(depth);
    if let Some(label) = label {
        line(out, &format!("{pad}'{}: loop {{", rust_ident(label)));
    }
    let inner = depth + usize::from(label.is_some());
    let inner_pad = "    ".repeat(inner);
    // Inside a labeled menu, jumps to the label become `continue`; an
    // unlabeled menu keeps the enclosing menu's label, so a jump to an
    // outer menu still resolves from nested choices.
    let ctx = match label {
        Some(label) => Ctx {
            menu_label: Some(label),
            ..*ctx
        },
        None => *ctx,
    };
    if let Some((speaker, text)) = say {
        line(
            out,
            &format!(
                "{inner_pad}game.say({}, {}).await;",
                rust_string(speaker),
                rust_string(text)
            ),
        );
    }
    let caption = match caption {
        Some(caption) => format!("Some({})", rust_string(caption)),
        None => "None".to_owned(),
    };
    let mut call = format!("{inner_pad}let fbl_choice = game.menu({caption}, &[");
    for (index, choice) in choices.iter().enumerate() {
        if index > 0 {
            call.push_str(", ");
        }
        call.push_str(&rust_string(&choice.prompt));
    }
    call.push_str("]).await;");
    line(out, &call);
    // The overlay guard runs after the await but before the arms, so a load
    // jumps away instead of executing the chosen branch.
    save::generate_overlay_check(out, &inner_pad, &ctx);
    line(out, &format!("{inner_pad}match fbl_choice {{"));
    let last = choices.len().saturating_sub(1);
    for (index, choice) in choices.iter().enumerate() {
        let pattern = if index == last {
            "_".to_string()
        } else {
            index.to_string()
        };
        line(out, &format!("{inner_pad}    {pattern} => {{"));
        generate_block(out, &choice.body, inner + 2, &ctx)?;
        line(out, &format!("{inner_pad}    }}"));
    }
    line(out, &format!("{inner_pad}}}"));
    if let Some(label) = label {
        // Falling off the end of the match means the choice is done with the
        // menu; `break` leaves the loop and the story continues past it.
        line(out, &format!("{inner_pad}break '{};", rust_ident(label)));
        line(out, &format!("{pad}}}"));
    }
    Ok(())
}
