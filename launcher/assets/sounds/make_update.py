"""Makes update.wav: the launcher's only sound, two soft notes going up a fifth (no samples used).

Run: python3 make_update.py (standard library only).
"""

import math
import struct
import wave

RATE = 44100
LENGTH = 0.75
PEAK = 0.16  # about -16 dBFS: under a game's menu music, over a quiet room


def note(t, start, hz, gain):
    """A struck, wooden tone: a quick but not clicking attack, a little of the fourth harmonic."""
    t -= start
    if t < 0:
        return 0.0
    attack = min(t / 0.006, 1.0)
    return gain * attack * (
        math.sin(2 * math.pi * hz * t) * math.exp(-t * 9)
        + 0.12 * math.sin(2 * math.pi * hz * 4 * t) * math.exp(-t * 28)
    )


count = int(RATE * LENGTH)
samples = [note(i / RATE, 0.0, 523.25, 0.8) + note(i / RATE, 0.11, 783.99, 1.0) for i in range(count)]
fade = int(RATE * 0.08)
for i in range(fade):
    samples[-1 - i] *= i / fade
top = max(abs(s) for s in samples)

with wave.open("update.wav", "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(RATE)
    out.writeframes(b"".join(struct.pack("<h", round(s / top * PEAK * 32767)) for s in samples))
