"""Regenerate the offline fixtures with Python 3.10+ and fonttools 4.69.1.

Run `python generate.py <ucd>` with Blocks.txt and extracted/DerivedGeneralCategory.txt
from https://www.unicode.org/Public/18.0.0/ucd/ under <ucd>. Keep LICENSE.txt
from https://www.unicode.org/license.txt with the derived data. Sources listed in
fonts.sha256 are cached under <ucd>. Keep OFL.txt with the subset font.
"""

from hashlib import sha256
from pathlib import Path
import sys
from urllib.parse import unquote
from urllib.request import urlopen

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib import SVGPath
from fontTools.ttLib import TTFont


HERE = Path(__file__).parent


def records(path):
    lines = path.read_text(encoding="utf-8").splitlines()
    assert lines[0] == f"# {path.stem}-18.0.0.txt"
    for line in lines:
        data = line.partition("#")[0].strip()
        if data:
            span, value = map(str.strip, data.split(";"))
            bounds = span.split("..")
            yield int(bounds[0], 16), int(bounds[-1], 16), value


def samples(ucd):
    categories = ["Cn"] * 0x110000
    for start, end, category in records(ucd / "extracted/DerivedGeneralCategory.txt"):
        categories[start : end + 1] = [category] * (end - start + 1)

    for start, end, name in records(ucd / "Blocks.txt"):
        # Prefer letters, numbers, symbols and punctuation over marks and controls.
        candidates = (c for c in range(start, end + 1)
                      if categories[c] not in ("Cn", "Cc") and not categories[c].startswith("Z"))
        sample = min(candidates, key=lambda c: "LNSPMC".index(categories[c][0]))
        # Choose visible representatives covered by the source fonts.
        sample = {
            0x2800: 0x2801,    # Avoid the blank braille pattern.
            0xFFF0: 0xFFFD,    # The replacement character itself in Specials.
            0x11000: 0x11005,  # Brahmi letter A
            0x11F00: 0x11F04,  # Kawi letter A
            0x13430: 0x13443,  # Egyptian hieroglyph lost sign, not full blank
            0x2A700: 0x2A736,
            0x2B820: 0x2B823,
            0x2CEB0: 0x2CF65,
            0x31350: 0x313BC,
            0xE0000: 0xE0061,  # Tag Latin small letter A
            0xF0000: 0xF1900,  # UCSUR sitelen pona
            0x100000: 0x100391,  # SignWriting fill S10930
        }.get(start, sample)
        yield start, end, name, sample, categories[sample]


def source_files(cache):
    # Tests use only the checked-in subset. Regeneration downloads missing
    # font sources into the UCD cache and checks every input before parsing.
    for line in (HERE / "fonts.sha256").read_text(encoding="utf-8").splitlines():
        digest, url = line.split()
        path = cache / unquote(url.rsplit("/", 1)[1])
        if path.exists():
            data = path.read_bytes()
        else:
            with urlopen(url, timeout=120) as response:
                data = response.read()
        if sha256(data).hexdigest() != digest:
            raise ValueError(f"Unexpected font source: {path}")
        if not path.exists():
            path.write_bytes(data)
        yield path


def source_for(cp):
    # Pick by provenance, not first cmap hit. Some fonts have diagnostic
    # boxes even for assigned characters in blocks they don't support.
    special = {
        0x12000: "NotoSansCuneiform-Regular",
        0x12400: "NotoSansCuneiform-Regular",
        0x12480: "NotoSansCuneiform-Regular",
        0x12550: "PCSL",
        0x13000: "UniHieroglyphica",
        0x13460: "UniHieroglyphica",
        0x14400: "NotoSansAnatolianHieroglyphs-Regular",
        0x16800: "NotoSansBamum[wght]",
        0x17000: "NotoSerifTangut-Regular",
        0x18800: "NotoSerifTangut-Regular",
        0x18D00: "NotoSerifTangut-Regular",
        0x18D80: "u18d80",
        0xE000: "unifont_csur-18.0.02",
        0xF1900: "unifont_csur-18.0.02",
        0x100391: "SuttonSignWritingFill",
    }
    return special.get(cp, "unifont-18.0.02" if cp < 0x10000 else "unifont_upper-18.0.02")


def outline(src, cp):
    pen = TTGlyphPen(None)
    if isinstance(src, SVGPath):
        src.draw(pen)
        return pen.glyph(), 1024

    # Decompose before rescaling so no references to donor glyph IDs remain.
    glyphs = src.getGlyphSet()
    name = src.getBestCmap()[cp]
    recording = DecomposingRecordingPen(glyphs)
    glyphs[name].draw(recording)
    scale = 1024 / src["head"].unitsPerEm
    # Sutton stores its signs below the origin. Move them into the text line.
    offset = 768 if cp == 0x100391 else 0
    if "CFF " in src:
        pen_out = Cu2QuPen(pen, 1, reverse_direction=True)
    else:
        pen_out = pen
    recording.replay(TransformPen(pen_out, (scale, 0, 0, scale, 0, offset)))
    return pen.glyph(), round(glyphs[name].width * scale)


def fallback_font(cache, rows):
    sources = {
        path.stem: (SVGPath(path, transform=(5, 0, 0, -5, 0, 850))
                    if path.suffix == ".svg" else TTFont(path))
        for path in source_files(cache)
    }
    # A hollow frame is reserved for genuinely missing characters.
    pen = TTGlyphPen(None)
    for contour in (((64, 0), (64, 768), (576, 768), (576, 0)),
                    ((128, 64), (512, 64), (512, 704), (128, 704))):
        pen.moveTo(contour[0])
        for point in contour[1:]:
            pen.lineTo(point)
        pen.closePath()
    glyphs = {".notdef": pen.glyph()}
    metrics = {".notdef": (640, 64)}
    cmap = {}
    # Keep ASCII for test delimiters, combining bases and font previews.
    samples = {cp for _, _, _, cp, cat in rows if cat != "Cs"}
    for cp in sorted(samples | set(range(0x20, 0x7F))):
        name = f"uni{cp:04X}" if cp <= 0xFFFF else f"u{cp:05X}"
        if cp in (0xFE00, 0xE0100, 0x1BCA0, 0xE0061):
            # Variation selectors, shorthand controls and tags have no ink.
            glyph, width = TTGlyphPen(None).glyph(), 0
        else:
            glyph, width = outline(sources[source_for(cp)], cp)
            assert glyph.numberOfContours > 0 or cp == 0x20, hex(cp)
        glyph.recalcBounds(None)
        glyphs[name] = glyph
        metrics[name] = (width, glyph.xMin)
        cmap[cp] = name

    font = FontBuilder(1024, isTTF=True)
    font.font.recalcTimestamp = False
    font.font["head"].created = font.font["head"].modified = 3865881600
    font.setupGlyphOrder(list(glyphs))
    font.setupCharacterMap(cmap)
    font.setupGlyf(glyphs)
    font.setupHorizontalMetrics(metrics)
    font.setupHorizontalHeader(ascent=896, descent=-128)
    font.setupNameTable({
        "familyName": "Tdector Highlight Test",
        "styleName": "Regular",
        "uniqueFontIdentifier": "1.000;NONE;TdectorHighlightTest-Regular",
        "fullName": "Tdector Highlight Test Regular",
        "version": "Version 1.000",
        "psName": "TdectorHighlightTest-Regular",
        "description": "Unicode 18.0 block samples for tdector highlight tests.",
        "licenseDescription": "SIL Open Font License 1.1. See OFL.txt for credits.",
        "licenseInfoURL": "https://openfontlicense.org/",
    })
    font.setupOS2(sTypoAscender=896, sTypoDescender=-128, fsSelection=0x40, fsType=0,
                  usWinAscent=max(g.yMax for g in glyphs.values()),
                  usWinDescent=-min(g.yMin for g in glyphs.values()))
    font.setupPost()
    font.save(HERE / "fallback.ttf")


if __name__ == "__main__":
    rows = list(samples(Path(sys.argv[1])))
    assert len(rows) == 353
    with (HERE / "blocks.tsv").open("w", encoding="utf-8", newline="\n") as out:
        out.write("# Unicode 18.0.0, derived from Blocks.txt and DerivedGeneralCategory.txt\n")
        out.write("# Start\tEnd\tSample\tGeneral_Category\tBlock\n")
        for start, end, name, sample, category in rows:
            out.write(f"{start:04X}\t{end:04X}\t{sample:04X}\t{category}\t{name}\n")
    fallback_font(Path(sys.argv[1]), rows)

