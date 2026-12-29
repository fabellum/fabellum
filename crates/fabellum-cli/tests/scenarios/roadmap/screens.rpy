screen badge():
    add "badge.png" xpos 40 ypos 40
screen routes(enabled, destination):
    if enabled:
        textbutton "Secret" xpos 80 ypos 250 action Return(destination)
    textbutton "Exit" xpos 80 ypos 310 action Return("exit")
label start:
    scene studio
    show screen badge
    "Visible"
    hide screen badge
    "Hidden"
    call screen routes(False, "wrong")
    if _return == "exit":
        "First exit"
    call screen routes(True, "garden")
    if _return == "garden":
        "Garden selected"
    else:
        "Exit selected"
    return
