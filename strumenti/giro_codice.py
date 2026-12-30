#!/usr/bin/env python3
"""Disegna ciò che la fotocamera vede nel filmato della ricerca: un telefono sul tavolo col brano e il suo codice.

  giro_codice.py CARTELLA USCITA     serve numpy e opencv
In CARTELLA ci sono cover.jpg, la copertina, e code.png, il codice vero del brano (scannables.scdn.co, bianco su nero).
"""
import math, os, sys
import cv2, numpy as np
da, a = sys.argv[1:]
os.makedirs(a, exist_ok=True)
k = cv2.imread(f"{da}/cover.jpg"); c = cv2.imread(f"{da}/code.png")
W, H = 620, 1240                       # il telefono, di fronte
t = np.zeros((H, W, 3), np.uint8); t[:] = (28, 18, 20)
for y in range(H): t[y] = np.array((52, 26, 60)) * (1 - y / H) + np.array((16, 12, 14)) * (y / H)
t[190:190+540, 40:580] = cv2.resize(k, (540, 540), interpolation=cv2.INTER_AREA)
t[730:730+135, 40:580] = cv2.resize(c, (540, 135), interpolation=cv2.INTER_AREA)
for x, y, w in ((40, 910, 330), (40, 950, 200)): cv2.rectangle(t, (x, y), (x + w, y + 16), (150, 140, 150), -1)
m = np.zeros((H, W), np.uint8); r = 70
cv2.rectangle(m, (r, 0), (W - r, H), 255, -1); cv2.rectangle(m, (0, r), (W, H - r), 255, -1)
for x in (r, W - r):
    for y in (r, H - r): cv2.circle(m, (x, y), r, 255, -1, cv2.LINE_AA)
S = 960
rng = np.random.default_rng(3)
tavolo = cv2.GaussianBlur(rng.normal(0, 1, (S, S)).astype(np.float32), (0, 0), 90, sigmaY=3)
tavolo = tavolo / np.abs(tavolo).max()
fondo = np.clip(np.array((58, 82, 112)) * (1 + 0.28 * tavolo[..., None]), 0, 255).astype(np.uint8)
n = 90
for i in range(n):
    u = i / n * math.tau
    z = 0.83 + 0.012 * math.sin(u); g = math.radians(-7 + 1.1 * math.sin(u + 1)); p = (5 * math.sin(u * 2), 6 * math.cos(u))
    R = np.array([[math.cos(g), -math.sin(g)], [math.sin(g), math.cos(g)]]) * z
    o = np.array([S / 2 + p[0], S / 2 + p[1]]) - R @ np.array([W / 2, 640])
    M = np.float32(np.c_[R, o])
    tela = cv2.warpAffine(t, M, (S, S), flags=cv2.INTER_AREA); al = cv2.warpAffine(m, M, (S, S))[..., None] / 255
    om = cv2.GaussianBlur(cv2.warpAffine(m, M + np.float32([[0, 0, 14], [0, 0, 22]]), (S, S)), (0, 0), 22)[..., None] / 255
    q = fondo * (1 - .6 * om); q = q * (1 - al) + tela * al
    q = np.clip(cv2.GaussianBlur(q.astype(np.float32), (0, 0), .8) + rng.normal(0, 2.2, (S, S, 1)), 0, 255)
    cv2.imwrite(f"{a}/{i:03}.jpg", q.astype(np.uint8), [1, 92])
