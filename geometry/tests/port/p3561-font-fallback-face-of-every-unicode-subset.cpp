// SPDX-License-Identifier: MIT
// Port patch 3561 (mitcad#3561, follow-up of mitcad#3514): OCCT's FreeType
// font has an entry in its array of fallback faces for every Unicode
// subset, Arabic included.
//
// Font_FTFont takes a character its font lacks from a fallback face of the
// character's subset, kept in myFallbackFaces[Font_UnicodeSubset_NB] and
// indexed by the subset. Font_UnicodeSubset_NB was Font_UnicodeSubset_Arabic
// (three entries for four subsets), so an Arabic letter's entry lay past the
// array, on the font's own FT_Face pointer, which was then used as a
// fallback font: sketch text in the bundled font with an Arabic letter
// crashed on Windows.
//
// The test loads the bundled font (Droid Sans, which has no Arabic letters)
// with OCCT alone and asks it for U+0628 ARABIC LETTER BEH with the fallback
// faces on. Expected: every subset's index inside the array, the array as
// long as the number of subsets; after the letter, the font's own face
// unchanged, the Arabic entry a fallback face of its own (valid where the
// system has an Arabic fallback font, as on Windows), the letter taken from
// it where it has the letter and from the font's own face otherwise, the
// entries of the other subsets not touched, and a Latin letter from the
// font's own face. Without the patch the index check fails (the Arabic
// subset's index is the array's length), and the test stops there rather
// than read past the array.

#include <cstddef>
#include <cstdio>
#include <cstring>

#include <Font_FTFont.hxx>
#include <NCollection_BaseAllocator.hxx>
#include <NCollection_Buffer.hxx>

#include "port_test.hpp"

namespace mitcad::geometry::fonts {
extern const unsigned char droid_sans[];
extern const std::size_t droid_sans_size;
} // namespace mitcad::geometry::fonts

namespace {

constexpr char32_t kBeh = 0x0628; // ARABIC LETTER BEH

// OCCT's font with its fallback faces and glyph loading exposed.
class Probe : public Font_FTFont {
public:
  static constexpr std::size_t kSlots = sizeof(myFallbackFaces) / sizeof(occ::handle<Font_FTFont>);

  bool load(char32_t c) { return loadGlyph(c); }
  FT_Face own_face() const { return myFTFace; }
  FT_Face active_face() const { return myActiveFTFace; }
  // Only for a subset inside the array (checked first).
  const occ::handle<Font_FTFont>& fallback_face(int subset) const { return myFallbackFaces[subset]; }
};

void test_arabic_fallback_face_inside_the_array() {
  // Each subset's index inside the array, which has one entry per subset.
  const char32_t samples[] = {U'O', 0xAC00 /* a Hangul syllable */, 0x4E00 /* a CJK ideograph */, kBeh};
  bool inside = true;
  for (const char32_t c : samples) {
    const int subset = Font_FTFont::CharSubset(c);
    if (subset < 0 || static_cast<std::size_t>(subset) >= Probe::kSlots) {
      std::fprintf(stderr, "U+%04X: subset %d outside the %d fallback faces\n", static_cast<unsigned>(c), subset,
                   static_cast<int>(Probe::kSlots));
      inside = false;
    }
  }
  CHECK(inside);
  CHECK(Font_FTFont::CharSubset(kBeh) == Font_UnicodeSubset_Arabic);
  CHECK(Probe::kSlots == static_cast<std::size_t>(Font_UnicodeSubset_Arabic) + 1);
  if (!inside) {
    return; // the letter's lookup would read past the array
  }

  // The bundled font, which lacks the letter.
  const std::size_t size = mitcad::geometry::fonts::droid_sans_size;
  occ::handle<NCollection_Buffer> buffer =
      new NCollection_Buffer(NCollection_BaseAllocator::CommonBaseAllocator(), size);
  std::memcpy(buffer->ChangeData(), mitcad::geometry::fonts::droid_sans, size);
  occ::handle<Probe> font = new Probe();
  CHECK(font->Init(buffer, "DroidSans.ttf", Font_FTFontParams(72, 72), 0));
  if (!font->IsValid()) {
    return;
  }
  CHECK(font->HasSymbol(U'O'));
  CHECK(!font->HasSymbol(kBeh));
  font->SetUseUnicodeSubsetFallback(true);
  const FT_Face own = font->own_face();

  // The letter: its fallback face looked for, in the Arabic entry.
  CHECK(font->load(kBeh));
  CHECK(font->own_face() == own);
  const occ::handle<Font_FTFont>& arabic = font->fallback_face(Font_UnicodeSubset_Arabic);
  CHECK(!arabic.IsNull());
  if (!arabic.IsNull()) {
    CHECK(arabic.get() != font.get());
    const bool taken = arabic->IsValid() && arabic->HasSymbol(kBeh);
    std::printf("Arabic fallback face: %s\n",
                taken ? "has the letter" : (arabic->IsValid() ? "lacks the letter" : "none on this system"));
    CHECK(taken ? font->active_face() != own : font->active_face() == own);
  }
  CHECK(font->fallback_face(Font_UnicodeSubset_Western).IsNull());
  CHECK(font->fallback_face(Font_UnicodeSubset_Korean).IsNull());
  CHECK(font->fallback_face(Font_UnicodeSubset_CJK).IsNull());
  // The loops over the fallback faces include the Arabic one.
  CHECK(font->GlyphsNumber(true) >= font->GlyphsNumber(false));

  // A Latin letter from the font's own face again.
  CHECK(font->load(U'O'));
  CHECK(font->active_face() == own);
  CHECK(font->own_face() == own);
}

} // namespace

MITCAD_PORT_TEST("3561", test_arabic_fallback_face_inside_the_array);
