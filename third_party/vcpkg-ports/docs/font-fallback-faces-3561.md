<!-- SPDX-License-Identifier: MIT -->
# A fallback face for every Unicode subset of a font: 3561

mitcad#3561, follow-up of mitcad#3514: sketch text in a font without
Arabic letters, the bundled font among them, crashed on Windows when the
text had an Arabic letter.
Back to the [port's README](../README.md).

## Overview

- **3561** gives OCCT's FreeType font an entry in its array of fallback
  faces for every Unicode subset. The array had one entry too few, and the
  fallback face of an Arabic letter was read past its end, from the font's
  own FreeType face pointer.

## 3561-font-fallback-face-of-every-unicode-subset

`Font_FTFont` takes a character its font lacks from a fallback face of the
character's Unicode subset (`CharSubset`: Western, Korean, CJK or Arabic),
found once per subset with `Font_FontMgr::FindFallbackFont` and kept in
`myFallbackFaces[Font_UnicodeSubset_NB]`, indexed by the subset. OCCT
defined `Font_UnicodeSubset_NB` as `Font_UnicodeSubset_Arabic`, the last
subset rather than the number of subsets, so the array had three entries
for four subsets. For an Arabic letter the font lacks, `loadGlyph` and
`RenderGlyph` (through `findAndInitFallback`) read the fourth entry, past
the end of the array: the member that follows it, the font's own `FT_Face`
pointer, taken as a handle to a `Font_FTFont`. It was never null, so no
fallback face was looked for; the FreeType face was used as a font, and its
bytes as that font's face pointer.

The patch defines `Font_UnicodeSubset_NB` as the number of subsets,
`Font_UnicodeSubset_Arabic + 1`. The array gets its fourth entry, the
Arabic letter's fallback face is looked for through the "arabic" aliases
like those of the other subsets (OCCT's aliases name Times New Roman on
Windows and DecoType Naskh on macOS, none on Linux: where no alias is
installed the letter keeps the font's own missing-glyph shape), and the loops over the fallback faces
(`GlyphMaxSizeX`, `GlyphMaxSizeY`, `GlyphsNumber`) see it as well. The
other subsets' faces are as before. The class's layout changes (one handle
more); MitCad and every OCCT library are built against the patched header.

### The case

Sketch Text in the bundled font with an Arabic letter, on Windows: the
outlines crashed in `FT_Get_Char_Index` under `Font_FTFont::loadGlyph`
(the stack taken with dbghelp in the Windows test machine, ctest
`geometry.text_bundled_missing_letter`). mitcad#3514 worked round it in
`geometry/src/text.cpp` by not asking OCCT for a fallback face for an
Arabic letter, so the letter took the bundled font's missing-glyph shape;
with the patch that workaround is gone, and on Windows the letter has the
outlines of the system's Arabic fallback face.

## Reports and tests

The test and its before/after proof:
[opencascade-patch-tests.md, 3561](opencascade-patch-tests.md#3561).
MitCad: `geometry.text_bundled_missing_letter` (Windows) checks that the
bundled font's Arabic letter now has the outlines of the system's fallback
face.
