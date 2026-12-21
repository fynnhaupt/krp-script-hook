"""The test track's loop: two straights along x, joined by two half circles, driven anticlockwise."""
import math

STRAIGHT, RADIUS = 200.0, 30.0
ARC = math.pi * RADIUS
LENGTH = 2 * (STRAIGHT + ARC)


def center(s):
    """Point and heading of the loop at s metres; it runs +x on the south straight, then turns left."""
    s %= LENGTH
    h = STRAIGHT / 2
    if s < STRAIGHT:
        return -h + s, -RADIUS, 0.0
    s -= STRAIGHT
    if s < ARC:
        a = s / RADIUS
        return h + RADIUS * math.sin(a), -RADIUS * math.cos(a), a
    s -= ARC
    if s < STRAIGHT:
        return h - s, RADIUS, math.pi
    a = (s - STRAIGHT) / RADIUS
    return -h - RADIUS * math.sin(a), RADIUS * math.cos(a), math.pi + a
