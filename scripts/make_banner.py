"""Render assets/banner.png (and docs/img/banner.png) from the logo and a real screenshot.

Requires PySide6 (pip install PySide6-Essentials). Run after capturing screenshots:
    python scripts/make_banner.py
"""

import sys
from pathlib import Path

from PySide6.QtCore import QByteArray, QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QGuiApplication, QImage, QLinearGradient, QPainter, QPainterPath, QRadialGradient
from PySide6.QtSvg import QSvgRenderer

ROOT = Path(__file__).resolve().parent.parent


def font(px, weight=QFont.Weight.Bold):
    f = QFont()
    f.setFamilies(["Segoe UI Variable Display", "Segoe UI", "Inter", "Arial"])
    f.setPixelSize(px)
    f.setWeight(weight)
    return f


def main():
    app = QGuiApplication.instance() or QGuiApplication(sys.argv[:1])  # noqa: F841
    w, h = 1280, 640
    img = QImage(w, h, QImage.Format_ARGB32)
    p = QPainter(img)
    p.setRenderHint(QPainter.Antialiasing)
    p.setRenderHint(QPainter.SmoothPixmapTransform)
    g = QLinearGradient(0, 0, w, h)
    g.setColorAt(0, QColor("#141c30"))
    g.setColorAt(1, QColor("#090c13"))
    p.fillRect(0, 0, w, h, g)
    for cx, cy, col in ((0.82, 0.25, QColor(102, 192, 244, 70)), (0.15, 0.9, QColor(62, 224, 143, 40))):
        r = QRadialGradient(QPointF(w * cx, h * cy), w * 0.45)
        r.setColorAt(0, col)
        r.setColorAt(1, QColor(0, 0, 0, 0))
        p.fillRect(0, 0, w, h, r)

    QSvgRenderer(QByteArray((ROOT / "assets" / "logo.svg").read_bytes())).render(p, QRectF(60, 70, 104, 104))
    p.setPen(QColor("#FFFFFF"))
    p.setFont(font(60))
    p.drawText(QRectF(60, 196, 640, 80), Qt.AlignLeft | Qt.AlignVCenter, "ModCheckpoint")
    p.setFont(font(28, QFont.Weight.DemiBold))
    p.setPen(QColor("#cfe9fb"))
    p.drawText(QRectF(60, 280, 560, 90), Qt.AlignLeft | Qt.TextWordWrap, "Save points for your game mods. Break things, roll back in one click.")
    x = 60
    p.setFont(font(17, QFont.Weight.DemiBold))
    for label, col in (("Snapshots", "#66c0f4"), ("Visual timeline", "#a78bfa"), ("Safe restore", "#3ee08f"), ("Diffs", "#f5b041")):
        tw = p.fontMetrics().horizontalAdvance(label) + 30
        path = QPainterPath()
        path.addRoundedRect(QRectF(x, 400, tw, 38), 19, 19)
        c = QColor(col)
        c.setAlpha(36)
        p.fillPath(path, c)
        p.setPen(QColor(col))
        p.drawText(QRectF(x, 400, tw, 38), Qt.AlignCenter, label)
        x += tw + 10
    p.setPen(QColor("#8b95a7"))
    p.setFont(font(18, QFont.Weight.Normal))
    p.drawText(QRectF(60, 470, 600, 30), Qt.AlignLeft | Qt.AlignVCenter, "Free & open source · Offline · No accounts · Windows")

    shot = QImage(str(ROOT / "docs" / "img" / "timeline.png"))
    if not shot.isNull():
        s = shot.scaledToWidth(760, Qt.SmoothTransformation)
        sx, sy = 640, 110
        for i in range(20, 0, -2):
            sh = QPainterPath()
            sh.addRoundedRect(QRectF(sx - i, sy - i + 14, s.width() + 2 * i, s.height() + 2 * i), 16 + i, 16 + i)
            p.fillPath(sh, QColor(0, 0, 0, 12))
        clip = QPainterPath()
        clip.addRoundedRect(QRectF(sx, sy, s.width(), s.height()), 14, 14)
        p.save()
        p.setClipPath(clip)
        p.drawImage(sx, sy, s)
        p.restore()
        p.setPen(QColor(255, 255, 255, 36))
        p.drawPath(clip)
    p.end()
    for out in (ROOT / "assets" / "banner.png", ROOT / "docs" / "img" / "banner.png"):
        img.save(str(out))
    print("banner written")


if __name__ == "__main__":
    main()
