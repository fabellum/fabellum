// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>
branch!(
    #[ignore = "Ren'Py objects: separate instances"]
    separate_instances,
    r"init python:
    class Wallet:
        def __init__(self, value=1):
            self.value = value
        def add(self, amount):
            self.value += amount
default first = Wallet()
default second = Wallet(3)
",
    "    $ first.add(8)\n",
    "first.value == 9 and second.value == 3"
);

branch!(
    #[ignore = "Ren'Py objects: shared instance"]
    shared_instance,
    r"init python:
    class Counter:
        def __init__(self):
            self.total = 0
default counter = Counter()
",
    r"    $ alias = counter
    $ alias.total += 5
    $ counter.total += 2
",
    "alias is counter and alias.total == 7"
);

branch!(
    #[ignore = "Ren'Py objects: property read"]
    property_read,
    r"init python:
    class Door:
        def __init__(self):
            self.keys = 0
        @property
        def unlocked(self):
            return self.keys >= 2
default door = Door()
",
    "    $ before = door.unlocked\n    $ door.keys = 2\n",
    "not before and door.unlocked"
);

branch!(
    #[ignore = "Ren'Py objects: subclass dispatch"]
    subclass_dispatch,
    r"init python:
    class Prize:
        def value(self):
            return 3
    class Rare(Prize):
        def value(self):
            return super().value() * 4
default prize = Rare()
",
    "    $ amount = prize.value()\n",
    "amount == 12 and isinstance(prize, Prize)"
);

branch!(
    #[ignore = "Ren'Py objects: object truth"]
    object_truth,
    r"init python:
    class Pouch:
        def __init__(self):
            self.items = []
        def __bool__(self):
            return bool(self.items)
default pouch = Pouch()
",
    "    $ empty = not pouch\n    $ pouch.items.append(1)\n",
    "empty and bool(pouch)"
);

branch!(
    #[ignore = "Ren'Py objects: callable instance"]
    callable_instance,
    r"init python:
    class Multiplier:
        def __init__(self, factor):
            self.factor = factor
        def __call__(self, amount):
            return amount * self.factor
default double = Multiplier(2)
",
    "    $ result = double(6)\n",
    "result == 12"
);

branch!(
    #[ignore = "Ren'Py objects: bound method"]
    bound_method,
    r"init python:
    class Meter:
        def __init__(self):
            self.level = 0
        def raise_level(self):
            self.level += 1
default meter = Meter()
",
    r"    $ increase = meter.raise_level
    $ increase()
    $ increase()
",
    "meter.level == 2"
);

example!(#[ignore = "Ren'Py objects: object menu"]
    object_menu,r#"label start:
    menu:
        "Spend" if wallet.can_pay(4):
            $ wallet.pay(4)
        "Skip":
            pass
    if wallet.coins == 1:
        "spent"
    elif wallet.coins == 5:
        "kept"
    else:
        "wrong"
    return
"#,r"init python:
    class Wallet:
        def __init__(self, coins):
            self.coins = coins
        def can_pay(self, price):
            return self.coins >= price
        def pay(self, price):
            self.coins -= price
default wallet = Wallet(5)
","1\n"=>"1. Spend\n2. Skip\n> spent\n","2\n"=>"1. Spend\n2. Skip\n> kept\n");
