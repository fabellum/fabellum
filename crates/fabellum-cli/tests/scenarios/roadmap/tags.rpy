image hero happy = "red.png"
image hero sad = "green.png"
label start:
    scene studio
    show hero happy as first at left
    show hero sad as second at right
    "Together"
    show hero sad as first at left
    "Replaced"
    hide first
    "Alone"
    hide second
    "Gone"
    return
