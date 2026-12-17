"""Fit the AI's position evaluation from self-play positions (examples/coach.rs collect).

Logistic regression: P(win) = sigmoid(w . features). The weights are rescaled so one point is
worth 40, like the hand-set evaluation, and printed as a Rust array for ai.rs EVAL_LEARNED.
Usage: python3 -I tools/fit_eval.py /tmp/positions.csv
"""
import sys
import numpy as np

HAND = np.array([40.0, 3.0, 18.0, 2.0, 1.0, 1.5, 3.0, 3.0, 0.0, 0.0])
NAMES = ["points", "points^2", "held", "might", "unit value", "cards", "runes", "gear", "might at bfs", "to move"]

d = np.genfromtxt(sys.argv[1], delimiter=",", skip_header=1)
y, X = d[:, 0], d[:, 2:]
n = len(y)
# hold out the last 20% (rows are grouped by game, so this is mostly whole games)
cut = int(n * 0.8)
Xt, yt, Xv, yv = X[:cut], y[:cut], X[cut:], y[cut:]
sd = Xt.std(axis=0) + 1e-9

def loss(w, X, y):
    z = X @ w
    return np.mean(np.logaddexp(0, z) - y * z)

def fit(X, y, l2=1e-3, iters=3000, lr=0.5):
    Z = X / sd
    w = np.zeros(X.shape[1])
    for _ in range(iters):
        p = 1 / (1 + np.exp(-(Z @ w)))
        g = Z.T @ (p - y) / len(y) + l2 * w
        w -= lr * g
    return w / sd

def fit_scale(base, X, y):
    # best single multiplier for a fixed weight vector
    best = None
    for k in np.geomspace(1e-4, 1, 400):
        l = loss(base * k, X, y)
        if best is None or l < best[0]: best = (l, k)
    return best

w = fit(Xt, yt)
lh, kh = fit_scale(HAND, Xt, yt)
print(f"positions: {n}  (train {cut}, held out {n - cut})")
print(f"log-loss on held-out positions: hand-set {loss(HAND * kh, Xv, yv):.4f}   learned {loss(w, Xv, yv):.4f}   (coin flip 0.6931)")
acc = lambda w: np.mean(((Xv @ w) > 0) == (yv > 0.5))
print(f"predicts the winner: hand-set {acc(HAND * kh) * 100:.1f}%   learned {acc(w) * 100:.1f}%")
scale = 40.0 / w[0] if w[0] > 0 else 1.0
ws = w * scale
print("\nfeature          hand   learned")
for nm, a, b in zip(NAMES, HAND, ws): print(f"  {nm:<14} {a:6.1f}  {b:7.2f}")
print("\npub const EVAL_LEARNED: [f64; N_FEAT] = [" + ", ".join(f"{x:.2f}" for x in ws) + "];")
