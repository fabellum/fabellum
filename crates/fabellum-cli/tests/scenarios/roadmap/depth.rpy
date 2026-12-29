image front = "red.png"
image rear = "green.png"
default level = 1
label start:
    scene studio
    show front at center zorder 2 * level
    show rear at center zorder 1
    "Above"
    $ level = 0
    show front at center zorder 2 * level
    "Below"
    return
