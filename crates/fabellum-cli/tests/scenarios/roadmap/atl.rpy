image hero = "red.png"
transform travel:
    subpixel True
    xalign 0.0
    linear 1.0 xalign 1.0
    ease 1.0 xalign 0.0
    repeat
label start:
    scene studio
    show hero at travel
    pause 0.5
    pause 0.5
    pause 1.0
    pause 0.5
    "Repeat"
    return
