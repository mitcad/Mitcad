// SPDX-License-Identifier: MIT
#pragma once

// Names written as raw bytes of a code page other than UTF-8 in STEP files
// (mitcad#1002, mitcad#5274). STEP's own escapes (\X2\...\X0\) say what they
// encode, but many writers put a name's bytes into the file as they are, in
// the code page of the machine that wrote it (GBK on a Chinese Windows,
// Shift-JIS on a Japanese one, CP1250 on a Central European one), and OCCT
// reads such bytes as UTF-8.

#include <cstddef>
#include <string>
#include <string_view>

namespace mitcad::io::detail {

// What recode_step_names found in a file and did.
struct StepNameRecoding {
  // The text literals of the file that are not empty (names, ids,
  // descriptions, the header's texts).
  std::size_t names = 0;
  // Those with bytes outside ASCII written as they are.
  std::size_t not_ascii = 0;
  // Of those, the ones in valid UTF-8, kept as they are.
  std::size_t utf8 = 0;
  // The ones decoded with code_page and rewritten as \X2\ escapes.
  std::size_t decoded = 0;
  // The code page of the names that are not UTF-8: "GBK", "Shift-JIS",
  // "CP1252", "CP1250", "ISO-8859-2", "CP1251", "CP1253", "CP1254",
  // "CP1257", or "UTF-8" when all are UTF-8 (or there are none), "none"
  // when no code page decodes any of them.
  std::string code_page = "UTF-8";
};

// Rewrites, in the text of a STEP file, each text literal whose raw bytes
// are not valid UTF-8, decoded with one code page for the file, with its
// characters outside ASCII written as STEP's \X2\ escapes, which every code
// page reads alike. The code page (mitcad#5274), each tried on every such
// literal of the file:
// 1. the legacy code page of `language` (a locale name, "hu_HU" or
//    "sr-Latn"; see set_step_name_language in mitcad/io/step.hpp) when it
//    decodes every literal and its text looks right (below, no point);
// 2. else GBK or Shift-JIS, the first that decodes every literal. A
//    double-byte character between two ASCII letters ("Zs" 0xE1 "moly",
//    CP1250's "Zsámoly", is no GBK) or, in GBK, one whose second byte is an
//    ASCII letter next to an ASCII letter does not decode;
// 3. else the single-byte page (CP1252, CP1250, ISO-8859-2, CP1251, CP1253,
//    CP1254, CP1257) that decodes every literal with the fewest points
//    against it: each letter outside ASCII foreign to the page's language
//    closest to the file's letters (á, õ and û are no one language of
//    CP1252, á, ő and ű are Hungarian in CP1250), each symbol outside ASCII
//    between two letters or next to another character outside ASCII, each
//    Greek or Cyrillic letter next to an ASCII letter. A tie goes to the
//    language's page, else to the earlier;
// 4. else the page that decodes the most literals (the earlier on a tie).
// Literals in UTF-8, in ASCII, and those the chosen code page cannot decode
// are left as they are; so is everything outside the literals (comments
// included).
StepNameRecoding recode_step_names(std::string& text, std::string_view language = {});

// The log line of a recoding: "STEP names: GBK (12 of 40 names not ASCII)",
// with the names in UTF-8 and those left undecoded after a semicolon when
// there are any.
std::string describe(const StepNameRecoding& recoding);

} // namespace mitcad::io::detail
