// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
branch!(
    #[ignore = "Ren'Py collections: list copy"]
    list_copy,
    "default bag = [1, 2]\n",
    r"    $ other = bag[:]
    $ other.append(3)
    $ bag[0] = 9
",
    "bag == [9, 2] and other == [1, 2, 3]"
);

branch!(
    #[ignore = "Ren'Py collections: slice replacement"]
    slice_replacement,
    "default chain = [1, 2, 3, 4]\n",
    "    $ chain[1:3] = [7]\n",
    "chain == [1, 7, 4]"
);

branch!(
    #[ignore = "Ren'Py collections: unpack and swap"]
    unpack_and_swap,
    "default a = 1\ndefault b = 2\n",
    "    $ a, b = b, a\n",
    "a == 2 and b == 1"
);

branch!(
    #[ignore = "Ren'Py collections: list comprehension"]
    list_comprehension,
    "default scores = [2, 5, 1, 3]\n",
    "    $ rewards = [n * 2 for n in scores if n >= 3]\n",
    "rewards == [10, 6]"
);

branch!(
    #[ignore = "Ren'Py collections: map default"]
    map_default,
    r#"default stock = {"tea": 0}
"#,
    r#"    $ tea = stock.get("tea", 7)
    $ milk = stock.get("milk", 3)
"#,
    r#"tea == 0 and milk == 3 and "milk" not in stock"#
);

branch!(
    #[ignore = "Ren'Py collections: map update"]
    map_update,
    r#"default goods = {"tea": 1}
"#,
    r#"    $ goods.update({"tea": 3, "milk": 2})
    $ taken = goods.pop("tea")
"#,
    r#"taken == 3 and goods == {"milk": 2}"#
);

branch!(
    #[ignore = "Ren'Py collections: set mutation"]
    set_mutation,
    "default seen = set()\n",
    r#"    $ seen.add("a")
    $ seen.add("a")
    $ seen.add("b")
    $ seen.discard("missing")
    $ seen.remove("b")
"#,
    r#"len(seen) == 1 and "a" in seen"#
);

branch!(
    #[ignore = "Ren'Py collections: stable sort"]
    stable_sort,
    r#"default players = [("B", 2), ("A", 2), ("C", 1)]
"#,
    "    $ ordered = sorted(players, key=lambda row: row[1])\n",
    r#"ordered == [("C", 1), ("B", 2), ("A", 2)] and players[0][0] == "B""#
);

branch!(
    #[ignore = "Ren'Py collections: collection truth"]
    collection_truth,
    "default queue_items = []\n",
    "    $ empty = not queue_items\n    $ queue_items.append(0)\n",
    "empty and bool(queue_items)"
);

branch!(
    #[ignore = "Ren'Py collections: iterated sum"]
    iterated_sum,
    "default values_list = [1, 2, 3, 4]\n",
    "    $ result = sum(n for n in values_list if n % 2 == 0)\n",
    "result == 6"
);

example!(#[ignore = "Ren'Py collections: inventory gate"]
    inventory_gate,r#"label start:
    menu:
        "Key":
            $ bag.append("key")
        "Map":
            $ bag.append("map")
    menu:
        "Open" if "key" in bag:
            "opened"
        "Read" if "map" in bag:
            "read"
        "Leave":
            "left"
    return
"#,"default bag = []\n",
"1\n1\n"=>"1. Key\n2. Map\n> 1. Open\n2. Leave\n> opened\n",
"2\n1\n"=>"1. Key\n2. Map\n> 1. Read\n2. Leave\n> read\n",
"2\n2\n"=>"1. Key\n2. Map\n> 1. Read\n2. Leave\n> left\n");
