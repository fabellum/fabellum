image hero idle = Composite((180, 380), (0, 0), "red.png", (60, 140), "badge.png")
image hero awake = Composite((180, 380), (0, 0), "red.png", (60, 40), "badge.png")
label start:
    scene studio
    show hero idle at center
    "Idle"
    show hero awake at center
    "Awake"
    return
