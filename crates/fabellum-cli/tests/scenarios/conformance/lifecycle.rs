// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

branch!(
    slot_lifecycle,
    "",
    r"    $ before = renpy.can_load('fbl-one')
    $ renpy.save('fbl-one', extra_info='chapter', include_screenshot=False)
    $ ready = renpy.can_load('fbl-one')
    $ title = renpy.slot_json('fbl-one')['_save_name']
    $ renpy.unlink_save('fbl-one')
",
    "not before and ready and title == 'chapter' and not renpy.can_load('fbl-one')"
);

branch!(
    missing_slot,
    "",
    "",
    "not renpy.can_load('fbl-missing') and renpy.slot_json('fbl-missing') is None"
);
branch!(
    slot_overwrite,
    "",
    r"    $ renpy.save('fbl-one', 'old', include_screenshot=False)
    $ renpy.save('fbl-two', 'other', include_screenshot=False)
    $ renpy.save('fbl-one', 'new', include_screenshot=False)
",
    "renpy.slot_json('fbl-one')['_save_name'] == 'new' and renpy.slot_json('fbl-two')['_save_name'] == 'other'"
);

branch!(
    saved_alias,
    "default bag = [1]\n",
    r"    $ alias = bag
    python:
        if not renpy.can_load('fbl-alias'):
            renpy.save('fbl-alias', include_screenshot=False)
            alias.append(2)
            renpy.load('fbl-alias')
",
    "alias is bag and bag == [1]"
);

branch!(
    saved_class,
    r"init python:
    class Wallet:
        def __init__(self):
            self.coins = 10
        def value(self):
            return self.coins
default wallet = Wallet()
",
    r"    python:
        if not renpy.can_load('fbl-wallet'):
            renpy.save('fbl-wallet', include_screenshot=False)
            wallet.coins = 99
            renpy.load('fbl-wallet')
",
    "isinstance(wallet, Wallet) and wallet.value() == 10"
);
branch!(
    saved_store,
    "default ledger.coins = 7\ndefault coins = 2\n",
    r"    python:
        if not renpy.can_load('fbl-store'):
            renpy.save('fbl-store', include_screenshot=False)
            ledger.coins = 20
            coins = 44
            renpy.load('fbl-store')
",
    "ledger.coins == 7 and coins == 2"
);
branch!(
    after_load_callback,
    r"init python:
    def note_load():
        global loads
        loads += 1
    config.after_load_callbacks.append(note_load)
default loads = 0
",
    r"    python:
        if not renpy.can_load('fbl-hook'):
            renpy.save('fbl-hook', include_screenshot=False)
            loads = 30
            renpy.load('fbl-hook')
",
    "loads == 1"
);

example!(return_from_python,r#"label start:
    call sub
    if _return == 6:
        "six"
    return
label sub:
    $ renpy.return_statement(6)
    "wrong"
    return
"#,"",""=>"six\n");

example!(save_during_call,r#"label start:
    call sub
    if _return == 9:
        "back"
    return
label sub:
    python:
        if not renpy.can_load("fbl-nested"):
            renpy.save("fbl-nested", include_screenshot=False)
            total = 90
            renpy.load("fbl-nested")
    return total
"#,"default total = 9\n",""=>"back\n");

example!(rollback_collection,r#"label start:
    $ alias = bag
    $ renpy.checkpoint()
    if not persistent.fbl_rewound:
        $ persistent.fbl_rewound = True
        $ alias.append(2)
        $ renpy.rollback(force=True, checkpoints=1, greedy=False)
    if bag == [1] and bag is alias and persistent.fbl_rewound:
        "restored"
    else:
        "wrong"
    return
"#,"default bag = [1]\n",""=>"restored\n");
