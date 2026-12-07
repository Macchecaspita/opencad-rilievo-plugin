# SPDX-License-Identifier: GPL-3.0-only
"""Genera i manuali di rilievo di Room Survey, uno per lingua:
docs/Manuale_rilievo.pdf (italiano) e docs/manual_<lingua>.pdf per le altre
22 lingue di Open CAD Studio. I testi sono in docs/manual/<lingua>.py.
Esegui:  python docs/manuale.py [lingua …]   (serve reportlab; per ja, ko,
zh-CN, zh-TW, ar, hi e lo serve anche Chrome, con i font Noto CJK e FreeSans).

I PDF vengono anche incorporati nel plugin (comando RV_MANUALE)."""

import importlib.util
import math
import os
import re
import sys

from reportlab.graphics.shapes import Circle, Drawing, Line, PolyLine, Polygon, String, Wedge
from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (KeepTogether, PageBreak, Paragraph, SimpleDocTemplate, Spacer, Table,
                                TableStyle)

HERE = os.path.dirname(os.path.abspath(__file__))
LANGS = ["it", "en", "es", "fr", "tr", "pt", "pl", "bg", "cs", "de", "el", "fi", "hu", "nl", "ru", "vi",
         "ja", "ko", "zh-CN", "zh-TW", "ar", "hi", "lo"]

# Testi della lingua in corso (impostati da build()).
T = {}
DEC = ","


def num(s):
    """Numero d'esempio con il separatore decimale della lingua."""
    return s.replace(",", DEC)


def load(lang):
    spec = importlib.util.spec_from_file_location(f"manual_{lang}", os.path.join(HERE, "manual", f"{lang}.py"))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m

FONT_DIR = "/usr/share/fonts/truetype/dejavu"
for name, file in [("DV", "DejaVuSans.ttf"), ("DV-B", "DejaVuSans-Bold.ttf"), ("DV-I", "DejaVuSans-Oblique.ttf")]:
    pdfmetrics.registerFont(TTFont(name, os.path.join(FONT_DIR, file)))
pdfmetrics.registerFontFamily("DV", normal="DV", bold="DV-B", italic="DV-I", boldItalic="DV-B")

INK = colors.HexColor("#222222")
GREY = colors.HexColor("#8a8a8a")
LIGHT = colors.HexColor("#f2f2f2")
ACCENT = colors.HexColor("#d4471f")      # arancio tendente al rosso
SIDE = colors.HexColor("#1f6fb4")        # lati
DIAG = colors.HexColor("#e08a00")        # diagonali
CHECK = colors.HexColor("#2e9a3e")       # misura di controllo
WALL = colors.HexColor("#555555")

base = ParagraphStyle("base", fontName="DV", fontSize=9.6, leading=13.6, textColor=INK, spaceAfter=5)
small = ParagraphStyle("small", parent=base, fontSize=8.2, leading=11, textColor=GREY)
h1 = ParagraphStyle("h1", parent=base, fontName="DV-B", fontSize=15, leading=19, spaceBefore=6, spaceAfter=8, textColor=ACCENT)
h2 = ParagraphStyle("h2", parent=base, fontName="DV-B", fontSize=11.5, leading=15, spaceBefore=8, spaceAfter=4)
cap = ParagraphStyle("cap", parent=small, alignment=TA_CENTER, spaceBefore=2, spaceAfter=10)
bullet = ParagraphStyle("bullet", parent=base, leftIndent=12, bulletIndent=2, spaceAfter=3)
title = ParagraphStyle("title", parent=base, fontName="DV-B", fontSize=24, leading=30, textColor=INK, spaceAfter=6)
subtitle = ParagraphStyle("subtitle", parent=base, fontSize=13, leading=18, textColor=ACCENT, spaceAfter=18)
note = ParagraphStyle("note", parent=base, backColor=LIGHT, borderPadding=(6, 8, 6, 8), spaceBefore=6, spaceAfter=10)


def fix_glyphs(text):
    """DejaVu non ha il «＋» a larghezza piena dei pulsanti: usa il + normale."""
    return text.replace("＋", "+")


def P(text, style=base):
    return Paragraph(fix_glyphs(text), style)


def bullets(items):
    return [Paragraph(fix_glyphs(t), bullet, bulletText="•") for t in items]


# ── Disegni ────────────────────────────────────────────────────────────────

class Plan:
    """Un disegno in coordinate metriche, scalato in una Drawing."""

    def __init__(self, width_mm, bbox, pad=6):
        (x0, y0, x1, y1) = bbox
        self.s = (width_mm * mm - 2 * pad) / (x1 - x0)
        self.h = (y1 - y0) * self.s + 2 * pad
        self.x0, self.y0, self.pad = x0, y0, pad
        self.d = Drawing(width_mm * mm, self.h)

    def p(self, x, y):
        return (self.pad + (x - self.x0) * self.s, self.pad + (y - self.y0) * self.s)

    def poly(self, pts, color=INK, width=1.0, fill=None, dash=None, closed=True):
        flat = [c for q in pts for c in self.p(*q)]
        if closed:
            shape = Polygon(flat, strokeColor=color, strokeWidth=width, fillColor=fill)
        else:
            shape = PolyLine(flat, strokeColor=color, strokeWidth=width)
        if dash:
            shape.strokeDashArray = dash
        self.d.add(shape)

    def line(self, a, b, color=INK, width=1.0, dash=None):
        ln = Line(*self.p(*a), *self.p(*b), strokeColor=color, strokeWidth=width)
        if dash:
            ln.strokeDashArray = dash
        self.d.add(ln)

    def text(self, xy, s, size=7, color=INK, anchor="middle", bold=False):
        x, y = self.p(*xy)
        self.d.add(String(x, y - size * 0.35, s, fontName="DV-B" if bold else "DV", fontSize=size,
                          fillColor=color, textAnchor=anchor))

    def dot(self, xy, r=1.6, color=INK):
        x, y = self.p(*xy)
        self.d.add(Circle(x, y, r, fillColor=color, strokeColor=color))

    def door(self, hinge, other, inward, color=INK):
        """Porta: anta da `hinge` verso l'interno, arco fino a `other`."""
        w = math.dist(hinge, other)
        tip = (hinge[0] + inward[0] * w, hinge[1] + inward[1] * w)
        self.line(hinge, tip, color, 0.8)
        a0 = math.degrees(math.atan2(inward[1], inward[0]))
        a1 = math.degrees(math.atan2(other[1] - hinge[1], other[0] - hinge[0]))
        if (a1 - a0) % 360 > 180:
            a0, a1 = a1, a0
        cx, cy = self.p(*hinge)
        wd = Wedge(cx, cy, w * self.s, a0, a1, strokeColor=color, strokeWidth=0.5, fillColor=None)
        wd.strokeDashArray = [1.5, 1.5]
        self.d.add(wd)


def inside_offset(pts, i, k):
    """Punto spostato verso l'interno dello spigolo i di k metri."""
    n = len(pts)
    a, b, c = pts[i - 1], pts[i], pts[(i + 1) % n]
    area = sum(pts[j][0] * pts[(j + 1) % n][1] - pts[(j + 1) % n][0] * pts[j][1] for j in range(n))
    ccw = area > 0

    def nrm(p, q):
        dx, dy = q[0] - p[0], q[1] - p[1]
        l = math.hypot(dx, dy)
        return (-dy / l, dx / l) if ccw else (dy / l, -dx / l)

    n1, n2 = nrm(a, b), nrm(b, c)
    d = (n1[0] + n2[0], n1[1] + n2[1])
    l = math.hypot(*d) or 1
    return (b[0] + d[0] / l * k, b[1] + d[1] / l * k)


# L'appartamento d'esempio, simile a quello della domanda: muro esterno
# fuori squadra a sinistra, un corridoio centrale, sei vani.
OUTER = [(1.0, 0.0), (13.2, 0.0), (13.0, 12.0), (-0.6, 11.9)]
ROOMS = {
    1: [(0.75, 6.5), (5.4, 6.5), (5.4, 11.45), (-0.05, 11.45)],          # soggiorno
    2: [(1.3, 2.8), (5.4, 2.8), (5.4, 6.1), (0.8, 6.1)],                 # camera
    3: [(1.55, 0.45), (4.9, 0.45), (4.9, 2.4), (3.1, 2.4), (3.1, 2.05), (1.75, 2.05)],  # bagno con risega
    4: [(5.8, 0.45), (7.0, 0.45), (7.0, 11.45), (5.8, 11.45)],          # corridoio
    5: [(7.4, 6.4), (12.6, 6.4), (12.55, 11.5), (7.4, 11.5)],           # cucina
    6: [(7.4, 0.45), (12.75, 0.45), (12.65, 6.0), (7.4, 6.0)],          # camera 2
}


def plan_overview():
    pl = Plan(160, (-1.2, -0.8, 13.8, 12.6))
    pl.poly(OUTER, WALL, 1.6, fill=colors.HexColor("#e6e6e6"))
    for pts in ROOMS.values():
        pl.poly(pts, INK, 0.9, fill=colors.white)
    for r, pts in ROOMS.items():
        cx = sum(p[0] for p in pts) / len(pts)
        cy = sum(p[1] for p in pts) / len(pts)
        pl.text((cx, cy), str(r), 14, ACCENT, bold=True)
        for i in range(len(pts)):
            q = inside_offset(pts, i, 0.42)
            pl.text(q, chr(65 + i), 5.6, INK)
    # porte (schematiche)
    pl.door((5.4, 8.0), (5.4, 8.9), (-1, 0))
    pl.door((5.4, 3.6), (5.4, 4.5), (-1, 0))
    pl.door((4.9, 1.0), (4.9, 1.8), (-1, 0))
    pl.door((7.4, 8.2), (7.4, 9.1), (1, 0))
    pl.door((7.4, 2.4), (7.4, 3.3), (1, 0))
    # finestre (doppia linea nel muro esterno)
    for a, b in [((1.6, 11.45), (3.4, 11.45)), ((8.6, 11.5), (10.6, 11.5)), ((13.0, 2.0), (13.0, 4.0))]:
        pl.line(a, b, SIDE, 2.2)
    pl.text((6.4, -0.45), T["d_sketch"], 6.5, GREY)
    return pl.d


def plan_room(check=True):
    pts = [(0.0, 0.0), (5.0, 0.0), (5.15, 4.0), (-0.1, 4.05)]
    pl = Plan(78, (-1.0, -0.9, 6.2, 4.9))
    pl.poly(pts, INK, 1.2)
    names = "ABCD"
    for i, q in enumerate(pts):
        pl.dot(q)
        o = inside_offset(pts, i, -0.32)
        pl.text(o, names[i], 8, INK, bold=True)
    labels = [num(x) for x in ["5,00", "4,00", "5,25", "4,05"]]
    for i in range(4):
        a, b = pts[i], pts[(i + 1) % 4]
        m = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        o = inside_offset([a, m, b], 1, 0.25)
        pl.text(o, labels[i], 6.5, SIDE)
        pl.line(a, b, SIDE, 2.0)
    pl.line(pts[0], pts[2], DIAG, 1.0, [3, 2])
    pl.text((2.2, 2.25), "A–C", 6.5, DIAG)
    if check:
        pl.line(pts[1], pts[3], CHECK, 1.0, [1, 2])
        pl.text((3.0, 1.35), T["d_check"], 6.5, CHECK)
    return pl.d


def plan_l():
    pts = [(0, 0), (6, 0), (6, 2.5), (3, 2.5), (3, 5), (0, 5)]
    pl = Plan(78, (-0.9, -0.9, 6.9, 5.8))
    pl.poly(pts, INK, 1.2)
    for i, q in enumerate(pts):
        pl.dot(q)
        pl.text(inside_offset(pts, i, -0.35), "ABCDEF"[i], 8, INK, bold=True)
    for a, b in [(0, 2), (0, 3), (3, 5)]:
        pl.line(pts[a], pts[b], DIAG, 1.0, [3, 2])
    pl.line(pts[2], pts[4], ACCENT, 0.9, [1, 1.5])
    pl.text((4.9, 3.9), T["d_out1"], 6, ACCENT)
    pl.text((4.9, 3.5), T["d_out2"], 6, ACCENT)
    pl.text((1.6, 1.1), "A–C, A–D, D–F", 6.5, DIAG)
    return pl.d


def plan_door():
    # muro verticale tra vano 1 (sinistra) e vano 2 (destra)
    t = 0.30
    pl = Plan(160, (-2.2, -0.4, 4.6, 4.2))
    pl.poly([(0, 0), (t, 0), (t, 4.0), (0, 4.0)], WALL, 0.8, fill=colors.HexColor("#d9d9d9"))
    pl.poly([(0, 1.0), (t, 1.0), (t, 1.9), (0, 1.9)], colors.white, 0.1, fill=colors.white)
    pl.line((0, 0), (0, 1.0), INK, 1.4)
    pl.line((0, 1.9), (0, 4.0), INK, 1.4)
    pl.line((t, 0), (t, 1.0), INK, 1.4)
    pl.line((t, 1.9), (t, 4.0), INK, 1.4)
    pl.line((0, 1.0), (t, 1.0), INK, 0.8)
    pl.line((0, 1.9), (t, 1.9), INK, 0.8)
    pl.door((0, 1.0), (0, 1.9), (-1, 0))
    pl.dot((0, 0)); pl.text((-0.25, -0.2), "1B", 7, INK, bold=True)
    pl.dot((0, 4.0)); pl.text((-0.25, 4.1), "1C", 7, INK, bold=True)
    pl.dot((t, 4.0)); pl.text((t + 0.25, 4.1), "2D", 7, INK, bold=True)
    pl.dot((t, 0)); pl.text((t + 0.25, -0.2), "2A", 7, INK, bold=True)
    # quote
    pl.line((-0.6, 0), (-0.6, 1.0), SIDE, 1.0)
    pl.text((-0.75, 0.5), num("1,00"), 6.5, SIDE, anchor="end")
    pl.text((-0.75, 0.2), T["d_from1b"], 5.5, GREY, anchor="end")
    pl.line((-1.4, 1.0), (-1.4, 1.9), DIAG, 1.4)
    pl.text((-1.55, 1.45), T["d_width"], 6.5, DIAG, anchor="end")
    pl.line((0, 1.45), (t, 1.45), CHECK, 1.2)
    pl.text((t + 0.15, 1.45), T["d_thick"], 6.5, CHECK, anchor="start")
    pl.line((t + 0.6, 4.0), (t + 0.6, 1.9), SIDE, 1.0)
    pl.text((t + 0.75, 3.0), T["d_from2d"], 6.5, SIDE, anchor="start")
    pl.text((-1.0, 3.4), T["d_room"].format(r=1), 9, ACCENT, bold=True)
    pl.text((2.6, 3.4), T["d_room"].format(r=2), 9, ACCENT, bold=True)
    return pl.d


def plan_obstacle():
    pts = [(0, 0), (5, 0), (5, 4), (0, 4)]
    pl = Plan(78, (-0.9, -0.9, 6.0, 4.9))
    pl.poly(pts, INK, 1.2)
    for i, q in enumerate(pts):
        pl.dot(q)
        pl.text(inside_offset(pts, i, -0.32), "ABCD"[i], 8, INK, bold=True)
    pl.poly([(1.8, 1.4), (3.4, 1.4), (3.4, 2.6), (1.8, 2.6)], GREY, 0.6, fill=colors.HexColor("#e8e8e8"))
    pl.text((2.6, 2.0), T["d_furn"], 6.5, GREY)
    pl.line(pts[0], pts[2], ACCENT, 0.8, [1, 1.5])
    x, y = pl.p(0, 0)
    pl.d.add(Line(x + 10, y, x + 10, y + 10, strokeColor=CHECK, strokeWidth=1))
    pl.d.add(Line(x, y + 10, x + 10, y + 10, strokeColor=CHECK, strokeWidth=1))
    pl.text((0.85, 0.75), "A: 90°", 7, CHECK, bold=True)
    pl.text((3.9, 3.1), T["d_blocked"], 6.5, ACCENT)
    return pl.d


# ── Testo ──────────────────────────────────────────────────────────────────

# ── Esempio completo: sette vani dentro un perimetro rilevato ───────────────
EX_OUTER = [(0.8, 0.0), (15.0, 0.0), (15.0, 8.0), (13.4, 8.0), (13.4, 11.6), (10.8, 14.0), (0.0, 14.0)]
EX_ROOMS = {
    1: [(0.898, 5.3), (5.0, 5.3), (5.0, 13.6), (0.424, 13.6)],
    2: [(5.3, 8.3), (9.4, 8.3), (9.4, 13.6), (5.3, 13.6)],
    3: [(9.7, 7.9), (13.0, 7.9), (13.0, 11.425), (10.644, 13.6), (9.7, 13.6)],
    4: [(1.178, 0.4), (5.0, 0.4), (5.0, 5.0), (0.915, 5.0)],
    5: [(5.3, 0.4), (9.4, 0.4), (9.4, 8.0), (5.3, 8.0)],
    6: [(9.7, 4.3), (14.6, 4.3), (14.6, 7.6), (9.7, 7.6)],
    7: [(9.7, 0.4), (14.6, 0.4), (14.6, 4.0), (9.7, 4.0)],
}
HATCH = colors.HexColor("#f3e27a")
# Porte: nome, rettangolo del varco nel muro, cerniera, battuta, verso l'apertura.
EX_DOORS = [
    ("P1", [(5.0, 2.0), (5.3, 2.0), (5.3, 2.9), (5.0, 2.9)], (5.3, 2.0), (5.3, 2.9), (1, 0)),
    ("P2", [(6.6, 8.0), (7.5, 8.0), (7.5, 8.3), (6.6, 8.3)], (6.6, 8.3), (7.5, 8.3), (0, 1)),
    ("P3", [(9.4, 5.4), (9.7, 5.4), (9.7, 6.3), (9.4, 6.3)], (9.7, 5.4), (9.7, 6.3), (1, 0)),
    ("P4", [(9.4, 1.4), (9.7, 1.4), (9.7, 2.3), (9.4, 2.3)], (9.7, 1.4), (9.7, 2.3), (1, 0)),
    ("P5", [(3.0, 5.0), (3.9, 5.0), (3.9, 5.3), (3.0, 5.3)], (3.0, 5.3), (3.9, 5.3), (0, 1)),
    ("P6", [(11.0, 7.6), (11.8, 7.6), (11.8, 7.9), (11.0, 7.9)], (11.0, 7.9), (11.8, 7.9), (0, 1)),
]
EX_WINDOWS = [((2.0, 13.8), (3.4, 13.8)), ((6.6, 13.8), (8.0, 13.8)), ((11.6, 12.75), (12.6, 11.83)),
              ((2.4, 0.2), (3.6, 0.2)), ((6.6, 0.2), (7.8, 0.2)), ((14.8, 5.4), (14.8, 6.6)),
              ((11.4, 0.2), (12.8, 0.2)), ((14.8, 1.6), (14.8, 2.8)), ((0.36, 9.0), (0.27, 10.6))]


def plan_holes():
    # muro esterno orizzontale: fuori sotto (y < 0), vano 1 sopra
    t = 0.30
    cyan = colors.HexColor("#1aa3b8")
    magenta = colors.HexColor("#b0279b")
    red = colors.HexColor("#d22d2d")
    pl = Plan(150, (-0.6, -1.25, 5.2, 1.35))
    fill = colors.HexColor("#d9d9d9")
    pl.poly([(0, 0), (1.5, 0), (1.5, t), (0, t)], WALL, 0.1, fill=fill)
    pl.poly([(2.7, 0), (5.0, 0), (5.0, t), (2.7, t)], WALL, 0.1, fill=fill)
    for (a, b) in [((0, 0), (1.5, 0)), ((2.7, 0), (5.0, 0)), ((0, t), (1.5, t)), ((2.7, t), (5.0, t))]:
        pl.line(a, b, INK, 1.4)
    pl.line((0, 0), (0, 1.3), INK, 1.4)
    pl.line((1.5, 0), (1.5, t), INK, 0.8)
    pl.line((2.7, 0), (2.7, t), INK, 0.8)
    # telaio della finestra sul filo interno, montante centrale
    pl.poly([(1.5, t - 0.08), (2.7, t - 0.08), (2.7, t), (1.5, t)], cyan, 0.9)
    pl.line((2.1, t - 0.08), (2.1, t), cyan, 0.9)
    # spigolo di partenza e distanza
    pl.dot((0, t)); pl.text((0.18, t + 0.12), "1A", 7, INK, bold=True, anchor="start")
    pl.line((0, t + 0.45), (1.5, t + 0.45), SIDE, 1.0)
    pl.text((0.75, t + 0.55), num("1,50"), 6.5, SIDE)
    pl.text((3.9, 0.95), T["d_room"].format(r=1), 9, ACCENT, bold=True)
    # fuori: parentesi grigia, linea rossa, larghezza sopra l'altezza in cm
    pl.poly([(1.5, -0.08), (1.5, -0.2), (2.7, -0.2), (2.7, -0.08)], GREY, 0.9, closed=False)
    pl.line((1.85, -0.72), (2.35, -0.72), red, 0.9)
    pl.text((2.1, -0.62), "120", 8, magenta)
    pl.text((2.1, -1.0), "140", 8, magenta)
    return pl.d


def plan_example():
    pl = Plan(164, (-0.6, -0.9, 15.8, 14.9))
    pl.poly(EX_OUTER, WALL, 1.4, fill=HATCH)
    for pts in EX_ROOMS.values():
        pl.poly(pts, INK, 0.8, fill=colors.white)
    for name, gap, hinge, other, inward in EX_DOORS:
        pl.poly(gap, colors.white, 0.1, fill=colors.white)
        pl.door(hinge, other, inward, SIDE)
        cx = sum(p[0] for p in gap) / 4
        cy = sum(p[1] for p in gap) / 4
        pl.text((cx - 0.55 * inward[0] + 0.0, cy - 0.55 * inward[1] + (0.0 if inward[1] else 0.0)), name, 5.5, SIDE, bold=True)
    for a, b in EX_WINDOWS:
        pl.line(a, b, SIDE, 2.4)
    for r, pts in EX_ROOMS.items():
        cx = sum(p[0] for p in pts) / len(pts)
        cy = sum(p[1] for p in pts) / len(pts)
        pl.text((cx, cy), str(r), 15, ACCENT, bold=True)
        for i in range(len(pts)):
            pl.text(inside_offset(pts, i, 0.38), chr(65 + i), 6, INK)
    for k, q in enumerate(EX_OUTER):
        pl.dot(q, 1.6, ACCENT)
        dx = -0.35 if q[0] < 7 else 0.35
        dy = -0.35 if q[1] < 7 else 0.35
        pl.text((q[0] + dx, q[1] + dy), f"E{k + 1}", 6, ACCENT, bold=True)
    pl.text((7.6, -0.7), T["ex_fig"], 6.5, GREY)
    return pl.d


def ex_rows(t):
    """Come rows(), con anche l'intestazione che va a capo."""
    out = rows(t)
    out[0] = [cell(f"<b>{c}</b>") for c in t[0]]
    return out


def ex_section():
    s = [PageBreak(), P(T["ex_h"], h1), P(T["ex_p"]), plan_example(), P(T["ex_cap"], cap)]
    s += [table(ex_rows(T["ex_ties"]), [16, 48, 58, 42]), Spacer(1, 3 * mm), P(T["ex_ties_note"])]
    for k, (title, text) in enumerate(T["ex_steps"], 1):
        s += [P(f"{k}. {title}", h2), P(text)]
        if k == T["ex_room_step"]:
            s += [table(ex_rows(T["ex_room1"]), [60, 30, 74]), Spacer(1, 2 * mm)]
        if k == T["ex_door_step"]:
            s += [table(ex_rows(T["ex_doors"]), [14, 50, 50, 24, 26]), Spacer(1, 2 * mm)]
    s += [P(T["ex_end"])]
    return s


def table(rows, widths, head=True):
    t = Table(rows, colWidths=[w * mm for w in widths])
    st = [
        ("FONT", (0, 0), (-1, -1), "DV", 8.2),
        ("VALIGN", (0, 0), (-1, -1), "TOP"),
        ("GRID", (0, 0), (-1, -1), 0.3, colors.HexColor("#c8c8c8")),
        ("TOPPADDING", (0, 0), (-1, -1), 3),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 3),
    ]
    if head:
        st += [("FONT", (0, 0), (-1, 0), "DV-B", 8.2), ("BACKGROUND", (0, 0), (-1, 0), LIGHT)]
    t.setStyle(TableStyle(st))
    return t


def cell(s):
    return Paragraph(fix_glyphs(s), ParagraphStyle("c", parent=base, fontSize=8.2, leading=10.5, spaceAfter=0))


def footer(canvas, doc):
    canvas.saveState()
    canvas.setFont("DV", 7.5)
    canvas.setFillColor(GREY)
    canvas.drawString(18 * mm, 10 * mm, T["foot"])
    canvas.drawRightString(A4[0] - 18 * mm, 10 * mm, str(doc.page))
    canvas.restoreState()


def rows(t):
    """Tabella: ogni cella come paragrafo, così il testo va a capo."""
    out = [t[0]]
    for r in t[1:]:
        out.append([cell(c) for c in r])
    return out


def build(lang):
    global T, DEC
    m = load(lang)
    T, DEC = m.S, m.DEC
    out = os.path.join(HERE, m.OUT)
    s = []
    s += [Spacer(1, 30 * mm), P("Room Survey", title),
          P(T["subtitle"], subtitle),
          plan_overview(),
          Spacer(1, 6 * mm),
          P(T["warn"], note),
          PageBreak()]

    s += [P(T["h1"], h1),
          P(T["p1"]),
          table(rows(T["t1"]), [10, 30, 124]),
          Spacer(1, 4 * mm),
          P(T["h_tools"], h2)]
    s += bullets(T["tools"])

    s += [P(T["h2"], h1),
          P(T["p2a"]),
          P(T["p2b"]),
          table(rows(T["t2"]), [62, 102]),
          PageBreak()]

    s += [P(T["h3"], h1),
          P(T["p3a"]),
          P(T["p3b"]),
          Table([[plan_room(), plan_l()]], colWidths=[82 * mm, 82 * mm]),
          P(T["cap3"], cap),
          P(T["h_check"], h2),
          P(T["p_check"]),
          P(T["h_obst"], h2),
          Table([[plan_obstacle(), [P(x) for x in T["obst"]]]], colWidths=[82 * mm, 82 * mm],
                style=[("VALIGN", (0, 0), (-1, -1), "TOP")]),
          PageBreak()]

    s += [P(T["h4"], h1),
          P(T["p4a"]),
          plan_door(),
          P(T["cap4"], cap),
          P(T["p4b"]),
          table(rows(T["t4"]), [110, 30]),
          Spacer(1, 3 * mm),
          P(T["p4c"]),
          P(T["p4d"])]
    s += bullets(T["links"])
    s += [P(T["h_order"], h2),
          P(T["p_order"]),
          P(T["h_fix"], h2),
          P(T["p_fix"])]
    s += bullets(T["fix"])
    s += [P(T["p_thick"]),
          P(T["h_hatch"], h2),
          P(T["p_hatch"])]
    s += bullets(T["hatch"])
    s += [P(T["p_hatch2"]),
          P(T["h_part"], h2),
          P(T["p_part"])]
    s += bullets(T["part"])

    s += [P(T["h5"], h1),
          P(T["h_dw"], h2),
          P(T["p_dw"]),
          P(T["h_holes"], h2),
          P(T["p_holes"]),
          plan_holes(),
          P(T["cap_holes"], cap)]
    s += bullets(T["holes"])
    s += [P(T["p_holes2"]),
          P(T["h_ext"], h2),
          P(T["p_ext"]),
          P(T["h6"], h1)]
    s += bullets(T["calc"])
    s += [P(T["h_mouse"], h2),
          P(T["p_mouse"])]
    s += bullets(T["mouse"])
    s += [P(T["p_mouse2"])]
    s += [P(T["h_edit"], h2),
          P(T["p_edit"]),
          P(T["h_sketch"], h2),
          P(T["p_sketch"]),
          P(T["h_areas"], h2),
          P(T["p_areas"])]
    s += [P(T["h_vals"], h2),
          table(rows(T["t6"]), [56, 36, 72]),
          Spacer(1, 4 * mm),
          P(T["h_list"], h2)]
    s += bullets(T["list"])
    s += ex_section()
    s += [Spacer(1, 6 * mm), P(T["end"], small)]

    doc = SimpleDocTemplate(out, pagesize=A4, leftMargin=18 * mm, rightMargin=18 * mm, topMargin=16 * mm,
                            bottomMargin=18 * mm, title=T["doc_title"], author="Macchecaspita", lang=lang)
    doc.build(s, onFirstPage=footer, onLaterPages=footer)
    print(out)


# ── Lingue con scritture complesse: HTML stampato in PDF da Chrome ─────────
# reportlab non sa comporre l'arabo, il devanagari e il lao né usare i font
# CJK: per queste lingue il manuale si scrive in HTML (stessi testi e stessi
# disegni, in SVG) e Chrome headless lo stampa in PDF.

HTML_FONTS = {
    "ja": "'Noto Sans CJK JP'", "ko": "'Noto Sans CJK KR'", "zh-CN": "'Noto Sans CJK SC'",
    "zh-TW": "'Noto Sans CJK TC'", "ar": "'DejaVu Sans'", "hi": "'FreeSans', 'FreeSerif'",
    "lo": "'DejaVu Sans'",
}
RTL = {"ar"}


def _svg_text_anchor():
    """Fa scrivere a renderSVG l'attributo text-anchor invece di spostare il
    testo con le misure di DejaVu, sbagliate per i glifi che DejaVu non ha."""
    from reportlab.graphics import renderSVG
    orig = renderSVG.SVGCanvas.drawString
    if getattr(orig, "_anchor", False):
        return

    def draw(self, s, x, y, angle=0, link_info=None, text_anchor="left", textRenderMode=0, **attrs):
        a = {"end": "end", "middle": "middle"}.get(text_anchor)
        if a:
            attrs["text-anchor"] = a
        return orig(self, s, x, y, angle, link_info, "start", textRenderMode, **attrs)

    draw._anchor = True
    renderSVG.SVGCanvas.drawString = draw


def svg(d, family):
    from reportlab.graphics import renderSVG
    _svg_text_anchor()
    s = renderSVG.drawToString(d)
    s = s[s.index("<svg"):]
    # le misure di reportlab sono in punti, quelle dell'SVG in pixel CSS
    s = re.sub(r'(<svg[^>]*?) width="([\d.]+)" height="([\d.]+)"',
               lambda g: f'{g[1]} width="{float(g[2]) * 4 / 3:.1f}" height="{float(g[3]) * 4 / 3:.1f}"', s, count=1)
    s = s.replace("font-family: DV-B;", f"font-family: {family}; font-weight: bold;")
    s = s.replace("font-family: DV;", f"font-family: {family};")
    return f'<div class="fig">{s}</div>'


def h_table(rows_, widths, head=True):
    out = ['<table>', "<colgroup>" + "".join(f'<col style="width:{w}mm">' for w in widths) + "</colgroup>"]
    for i, r in enumerate(rows_):
        tag = "th" if head and i == 0 else "td"
        out.append("<tr>" + "".join(f"<{tag}>{c}</{tag}>" for c in r) + "</tr>")
    out.append("</table>")
    return "".join(out)


def h_bullets(items):
    return "<ul>" + "".join(f"<li>{t}</li>" for t in items) + "</ul>"


def build_html(lang):
    import subprocess
    import tempfile
    global T, DEC
    m = load(lang)
    T, DEC = m.S, m.DEC
    fam = HTML_FONTS[lang] + ", 'DejaVu Sans', sans-serif"
    out = os.path.join(HERE, m.OUT)
    p = lambda t, c="": f'<p class="{c}">{t}</p>'
    h = []
    h += ['<div class="cover">', '<div class="title">Room Survey</div>', p(T["subtitle"], "subtitle"),
          svg(plan_overview(), fam), p(T["warn"], "note"), "</div>", '<div class="pb"></div>']
    h += [f'<h1>{T["h1"]}</h1>', p(T["p1"]), h_table(T["t1"], [10, 30, 124]), f'<h2>{T["h_tools"]}</h2>',
          h_bullets(T["tools"])]
    h += [f'<h1>{T["h2"]}</h1>', p(T["p2a"]), p(T["p2b"]), h_table(T["t2"], [62, 102]), '<div class="pb"></div>']
    h += [f'<h1>{T["h3"]}</h1>', p(T["p3a"]), p(T["p3b"]),
          f'<div class="two">{svg(plan_room(), fam)}{svg(plan_l(), fam)}</div>', p(T["cap3"], "cap"),
          f'<h2>{T["h_check"]}</h2>', p(T["p_check"]), f'<h2>{T["h_obst"]}</h2>',
          f'<div class="two"><div>{svg(plan_obstacle(), fam)}</div><div>{"".join(p(x) for x in T["obst"])}</div></div>',
          '<div class="pb"></div>']
    h += [f'<h1>{T["h4"]}</h1>', p(T["p4a"]), svg(plan_door(), fam), p(T["cap4"], "cap"), p(T["p4b"]),
          h_table(T["t4"], [110, 30]), p(T["p4c"]), p(T["p4d"]), h_bullets(T["links"]),
          f'<h2>{T["h_order"]}</h2>', p(T["p_order"]), f'<h2>{T["h_fix"]}</h2>', p(T["p_fix"]),
          h_bullets(T["fix"]), p(T["p_thick"]), f'<h2>{T["h_hatch"]}</h2>', p(T["p_hatch"]), h_bullets(T["hatch"]),
          p(T["p_hatch2"]), f'<h2>{T["h_part"]}</h2>', p(T["p_part"]), h_bullets(T["part"])]
    h += [f'<h1>{T["h5"]}</h1>', f'<h2>{T["h_dw"]}</h2>', p(T["p_dw"]), f'<h2>{T["h_holes"]}</h2>', p(T["p_holes"]),
          svg(plan_holes(), fam), p(T["cap_holes"], "cap"), h_bullets(T["holes"]), p(T["p_holes2"]), f'<h2>{T["h_ext"]}</h2>', p(T["p_ext"]),
          f'<h1>{T["h6"]}</h1>', h_bullets(T["calc"]), f'<h2>{T["h_mouse"]}</h2>', p(T["p_mouse"]),
          h_bullets(T["mouse"]), p(T["p_mouse2"]), f'<h2>{T["h_edit"]}</h2>', p(T["p_edit"]), f'<h2>{T["h_sketch"]}</h2>', p(T["p_sketch"]), f'<h2>{T["h_areas"]}</h2>', p(T["p_areas"]), f'<h2>{T["h_vals"]}</h2>', h_table(T["t6"], [56, 36, 72]),
          f'<h2>{T["h_list"]}</h2>', h_bullets(T["list"])]
    h += ['<div class="pb"></div>', f'<h1>{T["ex_h"]}</h1>', p(T["ex_p"]), svg(plan_example(), fam),
          p(T["ex_cap"], "cap"), h_table(T["ex_ties"], [16, 48, 58, 42]), p(T["ex_ties_note"])]
    for k, (title_, text) in enumerate(T["ex_steps"], 1):
        h += [f"<h2>{k}. {title_}</h2>", p(text)]
        if k == T["ex_room_step"]:
            h.append(h_table(T["ex_room1"], [60, 30, 74]))
        if k == T["ex_door_step"]:
            h.append(h_table(T["ex_doors"], [14, 50, 50, 24, 26]))
    h += [p(T["ex_end"]), p(T["end"], "small")]
    foot = T["foot"].replace('"', "'")
    side = ("right", "left") if lang in RTL else ("left", "right")
    css = f"""
@page {{ size: A4; margin: 16mm 18mm 18mm 18mm;
  @bottom-{side[0]} {{ content: "{foot}"; font-family: {fam}; font-size: 7.5pt; color: #8a8a8a; }}
  @bottom-{side[1]} {{ content: counter(page); font-family: {fam}; font-size: 7.5pt; color: #8a8a8a; }} }}
body {{ font-family: {fam}; font-size: 9.6pt; line-height: 1.42; color: #222; margin: 0; }}
h1 {{ font-size: 15pt; color: #d4471f; margin: 8pt 0 8pt; break-after: avoid; }}
h2 {{ font-size: 11.5pt; margin: 10pt 0 4pt; break-after: avoid; }}
p {{ margin: 0 0 5pt; }}
.cover {{ padding-top: 30mm; }}
.title {{ font-size: 24pt; font-weight: bold; margin-bottom: 6pt; }}
.subtitle {{ font-size: 13pt; color: #d4471f; margin-bottom: 18pt; line-height: 1.4; }}
.note {{ background: #f2f2f2; padding: 6pt 8pt; margin: 10pt 0; }}
.cap {{ font-size: 8.2pt; color: #8a8a8a; text-align: center; margin: 2pt 0 10pt; }}
.small {{ font-size: 8.2pt; color: #8a8a8a; margin-top: 16pt; }}
.pb {{ break-after: page; }}
.fig {{ direction: ltr; text-align: center; break-inside: avoid; }}
.fig svg {{ max-width: 100%; height: auto; }}
.two {{ display: flex; gap: 6mm; align-items: flex-start; break-inside: avoid; direction: ltr; }}
html[dir=rtl] .two > * {{ direction: rtl; }}
.two > * {{ flex: 1; }}
table {{ border-collapse: collapse; margin: 4pt 0 8pt; font-size: 8.2pt; table-layout: fixed; }}
th, td {{ border: 0.3pt solid #c8c8c8; padding: 3pt 4pt; vertical-align: top; text-align: start; }}
th {{ background: #f2f2f2; }}
tr {{ break-inside: avoid; }}
ul {{ margin: 0 0 6pt; padding-inline-start: 14pt; }}
li {{ margin-bottom: 3pt; }}
"""
    html = (f'<!DOCTYPE html><html lang="{lang}" dir="{"rtl" if lang in RTL else "ltr"}"><head><meta charset="utf-8">'
            f'<title>{T["doc_title"]}</title><style>{css}</style></head><body>{"".join(h)}</body></html>')
    with tempfile.TemporaryDirectory() as tmp:
        src = os.path.join(tmp, "manual.html")
        with open(src, "w", encoding="utf-8") as f:
            f.write(html)
        subprocess.run([os.environ.get("CHROME", "google-chrome"), "--headless", "--no-sandbox", "--disable-gpu",
                        "--no-pdf-header-footer", f"--print-to-pdf={out}", "file://" + src],
                       check=True, capture_output=True)
    print(out)


if __name__ == "__main__":
    for lang in sys.argv[1:] or LANGS:
        (build_html if lang in HTML_FONTS else build)(lang)
