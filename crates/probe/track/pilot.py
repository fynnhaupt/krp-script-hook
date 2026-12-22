"""Drives laps of the test track through the probe; `probe.ps1 lap` runs it.

pilot.py <krpprobe folder> <seconds> <speed in m/s>
"""
import math, os, re, sys, time

from loop import LENGTH, center

WHEELBASE, FULL_LOCK = 1.05, math.radians(25)  # estimates; good enough to hold the line
STATE = re.compile(r"STATE .* x=(\S+) y=\S+ z=(\S+) data=\[\S+ ([\d.]+)")


def main(folder, seconds, speed):
    commands, draft = os.path.join(folder, "commands.txt"), os.path.join(folder, "pilot.tmp")

    def send(*lines):
        if os.path.exists(commands):
            return  # the probe has not read the last ones yet
        with open(draft, "w") as f:
            f.write("\n".join(lines) + "\n")
        try:
            os.replace(draft, commands)
        except OSError:
            pass

    points = [center(s)[:2] for s in range(int(LENGTH))]
    at, v, worst, last, heading, rest = 0, 0.0, 0.0, None, None, ""
    with open(os.path.join(folder, "log.txt")) as log:
        log.seek(0, 2)
        send("watch 40", "steer 0", "throttle 0.5", "brake 0")
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            time.sleep(.01)
            *lines, rest = (rest + log.read()).split("\n")
            state = None
            for line in lines:
                if "CALLBACK" in line or "REFUSED" in line or "SHUTDOWN" in line:
                    print(line, "at %d m" % at, flush=True)
                state = STATE.search(line) or state
            if not state:
                continue
            x, z, v = map(float, state.groups())
            if last is None:
                last = x, z
            if math.dist(last, (x, z)) > .15:
                heading, last = math.atan2(x - last[0], z - last[1]), (x, z)
            if heading is None:
                send("steer 0", "throttle 0.5")
                continue
            at = min(range(len(points)), key=lambda i: math.dist(points[i], (x, z)))
            worst = max(worst, math.dist(points[at], (x, z)))
            # pure pursuit: the arc that leads to a point ahead on the centre line
            ahead = 4 + .4 * v
            tx, tz, _ = center(at + ahead)
            angle = math.remainder(math.atan2(tx - x, tz - z) - heading, 2 * math.pi)
            steer = 2 * math.sin(angle) / ahead * WHEELBASE / FULL_LOCK  # positive is right
            send("steer %.3f" % max(-1, min(1, steer)),
                 "throttle %.2f" % max(0, min(1, .35 + .25 * (speed - v))),
                 "brake %.2f" % max(0, min(.4, .2 * (v - speed - 1))))
    print("END at %d m, %.1f m/s, at most %.2f m off the centre line" % (at, v, worst))
    time.sleep(.2)
    send("throttle 0", "steer 0", "brake 1", "watch 0")


if __name__ == "__main__":
    main(sys.argv[1], float(sys.argv[2]), float(sys.argv[3]))
