image hero = "red.png"
transform place(side):
    xalign side
transform fade_to(opacity):
    alpha opacity
label start:
    scene studio
    show hero at place(0.0), fade_to(0.5)
    "Left"
    show hero at place(1.0), fade_to(1.0)
    "Right"
    return
