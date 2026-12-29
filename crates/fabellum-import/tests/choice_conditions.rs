// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

use fabellum_import::import;

#[test]
fn adjacent_parentheses_and_unsupported_choice_conditions() {
    let result = import(
        r#"default flag = True
label start:
    menu:
        "A" if(flag==True):
            pass
        "B" if flag is False:
            pass
"#,
    )
    .unwrap();
    assert!(
        result.script.contains("\"A\" if (flag==true):"),
        "{}",
        result.script
    );
    assert!(result.script.contains("\"B\" if false:"));
    assert_eq!(result.warnings.len(), 1);
}
