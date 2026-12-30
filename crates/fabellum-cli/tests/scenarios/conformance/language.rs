// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    nested_tags,
    "",
    "",
    "renpy.check_text_tags('{b}{i}x{/i}{/b}', check_unclosed=True) is None"
);
branch!(
    mismatched_tags,
    "",
    "",
    "renpy.check_text_tags('{b}x{/i}') is not None"
);
branch!(
    orphan_end,
    "",
    "",
    "renpy.check_text_tags('{/b}') is not None"
);
branch!(
    unknown_tag,
    "",
    "",
    "renpy.check_text_tags('{fbl_nonexistent_tag}') is not None"
);
branch!(
    unclosed_option,
    "",
    "",
    "renpy.check_text_tags('{b}x') is None and renpy.check_text_tags('{b}x', check_unclosed=True) is not None"
);
branch!(
    tag_argument,
    "",
    "",
    "renpy.check_text_tags('{color=#123456}x{/color}', check_unclosed=True) is None"
);
branch!(
    tag_whitelist,
    "",
    "",
    "renpy.filter_text_tags('{b}{i}Z{/i}{/b}', allow={'i'}) == '{i}Z{/i}'"
);
branch!(
    tag_blacklist,
    "",
    "",
    "renpy.filter_text_tags('{color=#fff}X{/color}{b}Y{/b}', deny={'color'}) == 'X{b}Y{/b}'"
);
branch!(
    filter_collision,
    "",
    r"    python:
        try:
            renpy.filter_text_tags('X', allow={'i'}, deny={'b'})
            rejected = False
        except Exception:
            rejected = True
",
    "rejected"
);
branch!(
    local_scope_override,
    "default city = 'Paris'\n",
    "",
    "renpy.substitute('[city]', scope={'city':'Oslo'}) == 'Oslo' and city == 'Paris'"
);
branch!(
    number_format,
    "default coins = 7\n",
    "",
    "renpy.substitute('x[coins:03d]') == 'x007'"
);
branch!(
    escaped_bracket,
    "",
    "",
    "renpy.substitute('[[name]') == '[name]'"
);
branch!(
    translated_key,
    r#"translate french strings:
    old "Wait"
    new "Attendre"
"#,
    "",
    "renpy.translate_string('Wait', language='french') == 'Attendre' and renpy.translate_string('Wait', language=None) == 'Wait'"
);
branch!(
    translation_fallback,
    "",
    "",
    "renpy.translate_string('未登録', language='french') == '未登録'"
);
branch!(
    translation_seen_flag,
    "",
    r"    $ renpy.mark_translation_seen('fbl_line')
    $ read_line = renpy.seen_translation('fbl_line')
    $ renpy.mark_translation_unseen('fbl_line')
",
    "read_line and not renpy.seen_translation('fbl_line')"
);
