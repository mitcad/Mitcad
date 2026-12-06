// SPDX-License-Identifier: MIT
// Glyph outlines of sketch text: the bundled font, fallback, styles.

#include <cmath>
#include <string>
#include <vector>

#include "check.hpp"
#include "mitcad/geometry/text.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The signed area of a contour of Bezier pieces (Green's theorem on dense
// samples), in ems squared.
double contour_area(const std::vector<std::vector<gp_Pnt2d>>& contour) {
  double area = 0.0;
  for (const auto& piece : contour) {
    gp_Pnt2d previous = piece.front();
    for (int k = 1; k <= 64; ++k) {
      const double t = k / 64.0;
      // De Casteljau.
      std::vector<gp_Pnt2d> p = piece;
      for (std::size_t n = p.size(); n > 1; --n) {
        for (std::size_t i = 0; i + 1 < n; ++i) {
          p[i] = gp_Pnt2d((1 - t) * p[i].X() + t * p[i + 1].X(), (1 - t) * p[i].Y() + t * p[i + 1].Y());
        }
      }
      area += previous.X() * p[0].Y() - p[0].X() * previous.Y();
      previous = p[0];
    }
  }
  return area / 2;
}

void test_bundled_font_outlines() {
  const TextOutlines text = text_outlines("", false, false, "AO l\n1");
  CHECK(text.family == kBundledFont);
  CHECK(!text.fallback);
  CHECK(text.glyphs.size() == 6);
  CHECK(text.ascender > 0.7 && text.ascender < 1.2);
  CHECK(text.descender < 0.0 && text.descender > -0.4);
  CHECK(text.line_spacing > text.ascender - text.descender - 1e-9);
  // A and O have a counter; the space and the newline have none.
  CHECK(text.glyphs[0].contours.size() == 2);
  CHECK(text.glyphs[1].contours.size() == 2);
  CHECK(text.glyphs[2].contours.empty() && text.glyphs[2].advance > 0.1);
  CHECK(text.glyphs[4].contours.empty() && text.glyphs[4].advance == 0.0);
  CHECK(text.glyphs[5].contours.size() == 1);
  // Closed contours of lines and quadratics, outer and inner turning
  // opposite ways.
  for (const auto& glyph : text.glyphs) {
    for (const auto& contour : glyph.contours) {
      CHECK(contour.front().front().IsEqual(contour.back().back(), 0.0));
      for (std::size_t i = 1; i < contour.size(); ++i) {
        CHECK(contour[i].front().IsEqual(contour[i - 1].back(), 1e-12));
      }
      for (const auto& piece : contour) {
        CHECK(piece.size() == 2 || piece.size() == 3);
      }
    }
  }
  const double outer = contour_area(text.glyphs[1].contours[0]);
  const double inner = contour_area(text.glyphs[1].contours[1]);
  CHECK(outer * inner < 0.0);
  CHECK(std::abs(outer) > std::abs(inner) && std::abs(outer) > 0.1);
  // The same request gives the same outlines.
  const TextOutlines again = text_outlines("Droid Sans", false, false, "AO l\n1");
  const auto& a = again.glyphs[1].contours[1];
  const auto& b = text.glyphs[1].contours[1];
  bool same = a.size() == b.size();
  for (std::size_t i = 0; same && i < a.size(); ++i) {
    same = a[i].size() == b[i].size();
    for (std::size_t k = 0; same && k < a[i].size(); ++k) {
      same = a[i][k].IsEqual(b[i][k], 0.0);
    }
  }
  CHECK(same);
}

void test_fallback_and_styles() {
  const TextOutlines missing = text_outlines("No Such Font Family", false, false, "O");
  CHECK(missing.fallback);
  CHECK(missing.family == kBundledFont);
  const TextOutlines regular = text_outlines("", false, false, "l");
  const TextOutlines bold = text_outlines("", true, false, "l");
  const TextOutlines italic = text_outlines("", false, true, "l");
  // Bold strokes are wider; italic leans right at the top.
  const double regular_area = std::abs(contour_area(regular.glyphs[0].contours[0]));
  CHECK(std::abs(contour_area(bold.glyphs[0].contours[0])) > 1.2 * regular_area);
  // The rightmost point above half an em.
  const auto top = [](const TextOutlines& text) {
    double x = -1e9;
    for (const auto& piece : text.glyphs[0].contours[0]) {
      if (piece.front().Y() > 0.5) {
        x = std::max(x, piece.front().X());
      }
    }
    return x;
  };
  CHECK(top(italic) > top(regular) + 0.05);
  CHECK(!font_families().empty());
  CHECK(throws_with([] { text_outlines("", false, false, std::string("a\xff", 2)); }, "UTF-8"));
  // Files of installed fonts (mitcad#473): none for the bundled font or a
  // family that is not installed; an installed one's file is there.
  CHECK(!font_file("", false, false).found);
  CHECK(!font_file("No Such Font Family", false, false).found);
  for (const std::string& family : font_families()) {
    if (family != kBundledFont) {
      const FontFile file = font_file(family, false, false);
      CHECK(file.found && !file.path.empty() && !file.family.empty());
      break;
    }
  }
}

// Entries of a Windows font list (mitcad#3488): the user's list names
// absolute files, the machine's list names files in its folder.
void test_font_list_entries() {
  const std::string folder = "C:\\Users\\someone\\AppData\\Local\\Microsoft\\Windows\\Fonts";
  CHECK(font_list_entry_path(folder + "\\Sans-Regular.ttf", "") == folder + "\\Sans-Regular.ttf");
  CHECK(font_list_entry_path("Sans-Black.TTF", folder) == folder + "\\Sans-Black.TTF");
  CHECK(font_list_entry_path("Sans.otf", folder + "\\") == folder + "\\Sans.otf");
  CHECK(font_list_entry_path("D:/fonts/Sans.ttc", folder) == "D:/fonts/Sans.ttc");
  CHECK(font_list_entry_path("/home/someone/Library/Fonts/Sans.ttf", "") == "/home/someone/Library/Fonts/Sans.ttf");
  // Not a file the outlines read, or not to be found.
  CHECK(font_list_entry_path("Sans.fon", folder).empty());
  CHECK(font_list_entry_path("C:\\fonts.d\\Sans", folder).empty());
  CHECK(font_list_entry_path("Sans.ttf", "").empty());
  CHECK(font_list_entry_path("", folder).empty());
}

// A font installed for the current user only is found like one of the
// machine (mitcad#3488): the outlines, the file the shaping reads and the
// family list all take the same file and face.
void test_added_installed_font() {
  const std::string family = "Liberation Sans";
  const std::string file = std::string(MITCAD_TEST_FONT_DIR) + "/LiberationSans-Regular.ttf";
  const FontFile before = font_file(family, false, false);
  const TextOutlines first = text_outlines(family, false, false, "O");
  CHECK(first.fallback == !before.found);
  // A file that is not a font, or not there, adds nothing.
  CHECK(add_installed_font_files({std::string(MITCAD_TEST_FONT_DIR) + "/README.md"}).empty());
  CHECK(add_installed_font_files({std::string(MITCAD_TEST_FONT_DIR) + "/missing.ttf"}).empty());
  const std::vector<std::string> added = add_installed_font_files({file});
  const FontFile after = font_file(family, false, false);
  CHECK(after.found);
  if (before.found) {
    // The machine's font of the same family and style keeps its file.
    CHECK((after.path == before.path && after.index == before.index) || (!added.empty() && after.path == file));
  } else {
    CHECK(added.size() == 1 && added.front() == family);
    CHECK(after.path == file && after.index == 0 && after.family == family);
    // Bold of a family with only the regular face: the regular file.
    const FontFile bold = font_file(family, true, false);
    CHECK(bold.found && bold.path == file);
  }
  // The same family as found for the outlines; the fallback asked for
  // before is not kept.
  const TextOutlines outlines = text_outlines(family, false, false, "O");
  CHECK(!outlines.fallback && outlines.family == after.family);
  CHECK(outlines.glyphs.size() == 1 && outlines.glyphs[0].contours.size() == 2);
  bool listed = false;
  for (const std::string& name : font_families()) {
    listed = listed || name == family;
  }
  CHECK(listed);
  // A family that is installed nowhere still falls back.
  CHECK(text_outlines("No Such Font Family", false, false, "O").fallback);
  CHECK(!font_file("No Such Font Family", false, false).found);
}

// A family the system lists without the style its face carries in its
// only style name (mitcad#3514): the lettering font is "osifont" in
// "Medium", which OCCT's font manager keys "osifont Medium". The system's
// name finds it, and so does the manager's key (the exact key comes first,
// which keeps a family the system lists with its style, "Roboto Black",
// found as before); a family whose own name only starts with the
// requested one ("Liberation Sans" for "Liberation") is not taken for it.
void test_family_named_without_its_style() {
  const std::string file = MITCAD_TEST_LETTERING_FONT;
  add_installed_font_files({file}); // an installed osifont keeps its file
  const FontFile found = font_file("osifont", false, false);
  CHECK(found.found);
  if (found.path == file) {
    CHECK(found.family == "osifont Medium");
    CHECK(font_file("OSIFONT", false, false).path == file);
    // Bold of a family with only one face: the same file.
    CHECK(font_file("osifont", true, false).path == file);
    // The manager's own key still finds it.
    const FontFile keyed = font_file("osifont Medium", false, false);
    CHECK(keyed.found && keyed.path == file);
  }
  const TextOutlines outlines = text_outlines("osifont", false, false, "O");
  CHECK(!outlines.fallback);
  CHECK(outlines.family == found.family);
  CHECK(outlines.glyphs.size() == 1 && !outlines.glyphs[0].contours.empty());
  // Not another family that starts with the name, nor a style the family
  // does not have.
  add_installed_font_files({std::string(MITCAD_TEST_FONT_DIR) + "/LiberationSans-Regular.ttf"});
  CHECK(!font_file("Liberation", false, false).found);
  CHECK(text_outlines("Liberation", false, false, "O").fallback);
  CHECK(!font_file("osifont Light", false, false).found);
}

} // namespace

void text_tests() {
  guarded("bundled font", test_bundled_font_outlines);
  guarded("fallback and styles", test_fallback_and_styles);
  guarded("font list entries", test_font_list_entries);
  guarded("added installed font", test_added_installed_font);
  guarded("family named without its style", test_family_named_without_its_style);
}

} // namespace test
