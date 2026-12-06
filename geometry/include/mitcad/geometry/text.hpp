// SPDX-License-Identifier: MIT
#pragma once

// Glyph outlines for sketch text (P3): the characters of a text in a font,
// through OCCT's font manager (Font_FontMgr) and its FreeType font
// (Font_FTFont). The bundled font (Droid Sans, third_party/fonts/) is
// embedded in the library: it is the default and the fallback for a family
// that is not installed, so that outlines do not depend on the machine.

#include <string>
#include <vector>

#include <gp_Pnt2d.hxx>

namespace mitcad::geometry {

// The bundled font's family name.
extern const char* const kBundledFont;

// One character: closed contours of Bezier pieces (2 control points for a
// line, 3 for a quadratic and 4 for a cubic curve), each piece starting
// where the one before ends and the last ending where the first starts.
// Units are ems (the font size is 1), the pen at the origin on the
// baseline, y up.
struct GlyphOutline {
  // To the next character's pen, kerning with it included.
  double advance = 0.0;
  std::vector<std::vector<std::vector<gp_Pnt2d>>> contours;
};

struct TextOutlines {
  std::string family; // the family the outlines come from
  bool fallback = false; // the requested family was not found
  double ascender = 0.0;
  double descender = 0.0; // negative below the baseline
  double line_spacing = 0.0;
  std::vector<GlyphOutline> glyphs; // one per character (code point) of the text
};

// The outlines of a UTF-8 text's characters in a font family (empty for the
// bundled font); a newline is a glyph without contours or advance. Italic
// is synthesized for a family without it; bold falls back to the regular
// face. Throws std::invalid_argument for text that is not UTF-8.
TextOutlines text_outlines(const std::string& family, bool bold, bool italic, const std::string& text);

// The families of the installed fonts and the bundled one, sorted.
std::vector<std::string> font_families();

// The file of an installed font family and style (mitcad#473), which the
// model reads itself to shape text that needs it (right-to-left and joined
// scripts). `found` is false for a family that is not installed and for
// the bundled font, which has no file.
struct FontFile {
  bool found = false;
  std::string family;
  std::string path;
  int index = 0;              // the face in a collection
  bool synthetic_italic = false; // italic asked of a family without it
};
FontFile font_file(const std::string& family, bool bold, bool italic);

// A family is found by the name the system's font list shows (mitcad#3514):
// besides OCCT's own name of it, a family whose faces carry a style other
// than regular, bold or italic in their only style name ("osifont" in
// "Medium", which OCCT names "osifont Medium") is found by its name without
// that style; text_outlines and font_file then name the family OCCT's way.

// Installed fonts the system's font list of OCCT leaves out (mitcad#3488):
// the fonts installed for the current user only (on Windows the user's
// registry list, on macOS ~/Library/Fonts) are added by themselves before
// the first lookup above, for the outlines, font_file and font_families
// alike. This adds more font files (UTF-8 paths) to the installed fonts:
// a family and style already installed keeps its file. Returns the
// families of the faces added; a family that fell back to the bundled
// font before is looked up again.
std::vector<std::string> add_installed_font_files(const std::vector<std::string>& paths);

// The font file an entry of a Windows font list names, or "" for a file
// that is not TrueType or OpenType (a font or a collection): an absolute
// entry as it is, a relative one in `folder` ("" when `folder` is empty).
std::string font_list_entry_path(const std::string& entry, const std::string& folder);

} // namespace mitcad::geometry
