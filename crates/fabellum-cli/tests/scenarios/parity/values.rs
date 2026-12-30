// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

// Both arms produce output so a dropped conditional cannot pass silently.
macro_rules! branch {
    ($(#[$attr:meta])* $name:ident, $condition:literal) => {
        example!($(#[$attr])* $name, concat!("label start:\n    if ", $condition,
            ":\n        \"yes\"\n    else:\n        \"no\"\n    $ number = 0\n    $ word = \"xyz\"\n    if ", $condition,
            ":\n        \"yes\"\n    else:\n        \"no\"\n    return\n"),
            "default number = 3\ndefault word = \"abc\"\n", ""=>"yes\nno\n");
    };
}

branch!(
    boolean_precedence,
    "number == 3 or number == 1 and number == 2"
);
branch!(negation_precedence, "not number == 0");
branch!(
    #[ignore = "fractional quotient of two integers"]
    true_division,
    "number / 2 == 1.5"
);
branch!(
    #[ignore = "remainder with positive divisor"]
    negative_modulo,
    "(-number) % 2 == 1"
);
branch!(
    #[ignore = "right associative exponentiation"]
    right_associative_power,
    "number ** 2 ** 3 == 6561"
);
branch!(numeric_truth, "number and not 0");
branch!(
    #[ignore = "or must return a string"]
    fallback_value,
    "('' or word) == 'abc'"
);
branch!(
    #[ignore = "and must return an integer"]
    last_operand,
    "(word and number) == 3"
);
branch!(
    #[ignore = "string membership"]
    substring,
    "'bc' in word and 'ac' not in word"
);
branch!(
    #[ignore = "negative slice stride"]
    reverse_slice,
    "word[::-1] == 'cba'"
);
branch!(
    #[ignore = "negative string index"]
    negative_index,
    "word[-1] == 'c'"
);
branch!(
    #[ignore = "string repetition"]
    repetition,
    "word * 2 == 'abcabc'"
);
branch!(
    #[ignore = "conditional expression"]
    conditional_value,
    "(word if number > 0 else 'bad') == 'abc'"
);
branch!(
    #[ignore = "tuple membership"]
    tuple_membership,
    "number in (1, 3, 5)"
);
branch!(numeric_equality, "number == 3.0 and number != 3.5");
branch!(
    #[ignore = "bitwise and"]
    bitmask,
    "number & 2 == 2"
);
