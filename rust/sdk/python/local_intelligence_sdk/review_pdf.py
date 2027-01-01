"""Reflow approved text into fresh PDF pages without opening the original."""

from io import BytesIO
from pathlib import Path

import reportlab
from reportlab.lib.pagesizes import A4
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas


def render(pages):
    """Render plain text only. Fail visibly on unsupported glyphs or excessive output."""
    font = TTFont("ReviewVera", str(Path(reportlab.__file__).parent / "fonts" / "Vera.ttf"))
    pdfmetrics.registerFont(font)
    output = BytesIO()
    canvas = Canvas(output, pagesize=A4)
    canvas.setTitle("Reviewed text")
    width, height = A4
    left, right = 48, width - 48

    def begin(number):
        if canvas.getPageNumber() > 512:
            raise ValueError("Reviewed export exceeds 512 sheets")
        canvas.setFillColorRGB(0.04, 0.36, 0.34)
        canvas.setFont("Helvetica-Bold", 11)
        canvas.drawString(left, height - 52, "REVIEWED TEXT")
        canvas.drawRightString(right, height - 52, f"Source page {number}")
        canvas.setStrokeColorRGB(0.76, 0.83, 0.83)
        canvas.line(left, height - 66, right, height - 66)
        canvas.setFont("Helvetica", 9)
        canvas.drawRightString(right, 32, f"Sheet {canvas.getPageNumber()}")
        canvas.setFillColorRGB(0.08, 0.14, 0.21)
        canvas.setFont(font.fontName, 11)
        return height - 96

    for number, page in enumerate(pages, 1):
        y = begin(number)
        for line in page.expandtabs(4).splitlines():
            if any(not font.face.charToGlyph.get(ord(c)) for c in line):
                raise ValueError("Unsupported PDF character in approved text")
            start = 0
            while True:
                if y < 54:
                    canvas.showPage()
                    y = begin(number)
                size = 0
                end = start
                while end < len(line):
                    size += font.stringWidth(line[end], 11)
                    if size > right - left:
                        break
                    end += 1
                if end < len(line):
                    end = line.rfind(" ", start, end) + 1 or end
                canvas.drawString(left, y, line[start:end])
                y -= 16
                if end == len(line):
                    break
                start = end
        canvas.showPage()
    canvas.save()
    return output.getvalue()
