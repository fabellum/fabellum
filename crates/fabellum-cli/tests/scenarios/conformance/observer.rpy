# SPDX-License-Identifier: AGPL-3.0-only
# SPDX-FileCopyrightText: 2026 Fabellum <syn.kolbasyn.06@gmail.com>

define config.screen_width = 960
define config.screen_height = 600
define config.save_directory = None
define config.developer = False
define config.window = "hide"

init 999 python:
    import fbl_probe
    fbl_probe.driver.begin(config.basedir, renpy)
    config.label_overrides["start"] = "fbl_reference_start"

label fbl_reference_start:
    $ fbl_probe.driver.enter_story(config.label_overrides)
    call start
    $ fbl_probe.driver.finish()
    $ renpy.quit(relaunch=False, status=0)

screen say(who, what):
    text what id "what" ypos 500
    timer 0.1 action [Function(fbl_probe.driver.say, who, what, _update_screens=False), Return()]

screen choice(items):
    for item in items:
        textbutton item.caption action item.action
    timer 0.1 action Function(fbl_probe.driver.menu, items, _update_screens=False)
