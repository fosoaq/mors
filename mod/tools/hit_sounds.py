"""Hit Sound's sounds, synthesized (Mors' own): python mod/tools/hit_sounds.py mod/assets/mors/sounds/hit (needs numpy, soundfile)."""
import sys, numpy as np, soundfile as sf

RATE = 44100
rng = np.random.default_rng(7)

def t(sec):
    return np.arange(int(RATE * sec)) / RATE

def env(x, attack, decay):
    n = np.arange(len(x)) / RATE
    a = np.clip(n / max(attack, 1e-4), 0, 1)
    return x * a * np.exp(-n / decay)

def lowpass(x, cut):
    a = np.exp(-2 * np.pi * cut / RATE)
    y = np.zeros_like(x); s = 0.0
    for i, v in enumerate(x):
        s = (1 - a) * v + a * s; y[i] = s
    return y

def highpass(x, cut):
    return x - lowpass(x, cut)

def sweep(f0, f1, sec, curve=4.0):
    n = t(sec)
    f = f1 + (f0 - f1) * np.exp(-curve * n / sec)
    return np.sin(2 * np.pi * np.cumsum(f) / RATE)

def click():
    n = t(0.06)
    noise = highpass(rng.standard_normal(len(n)), 2500)
    return env(noise, 0.0005, 0.006) * 0.6 + env(np.sin(2 * np.pi * 3100 * n), 0.0005, 0.012) * 0.5

def tap():
    body = env(sweep(260, 140, 0.12), 0.001, 0.035)
    knock = env(lowpass(rng.standard_normal(len(t(0.12))), 1800), 0.0005, 0.008) * 0.5
    return body + knock

def pop():
    return env(sweep(1100, 380, 0.07, 6.0), 0.001, 0.018)

def glass():
    n = t(0.5)
    x = sum(g * np.sin(2 * np.pi * f * n + p) * np.exp(-n / d)
            for f, g, d, p in [(2093, 0.5, 0.22, 0), (3363, 0.3, 0.14, 1), (5277, 0.18, 0.08, 2), (7810, 0.08, 0.04, 3)])
    return env(x, 0.0008, 10.0)

def wood():
    n = t(0.15)
    x = np.sin(2 * np.pi * 620 * n) * np.exp(-n / 0.03) + 0.45 * np.sin(2 * np.pi * 1490 * n) * np.exp(-n / 0.015)
    knock = env(highpass(rng.standard_normal(len(n)), 1200), 0.0003, 0.004) * 0.4
    return env(x, 0.0007, 10.0) + knock

def morse():
    # One dit, as the title's Morse line sounds.
    n = t(0.09)
    x = np.sin(2 * np.pi * 700 * n) + 0.18 * np.sin(2 * np.pi * 1400 * n)
    fade = np.minimum(1, np.minimum(n / 0.004, (0.07 - n) / 0.012).clip(0))
    return x * fade

out = sys.argv[1]
for name, make in [("click", click), ("tap", tap), ("pop", pop), ("glass", glass), ("wood", wood), ("morse", morse)]:
    x = make()
    x = x / np.max(np.abs(x)) * 0.7
    tail = np.zeros(int(RATE * 0.02))
    sf.write(f"{out}/{name}.ogg", np.concatenate([x, tail]).astype(np.float32), RATE, format="OGG", subtype="VORBIS")
    print(name, len(x) / RATE)
