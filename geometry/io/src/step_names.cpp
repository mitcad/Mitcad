// SPDX-License-Identifier: MIT
#include "step_names.hpp"

#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdlib>
#include <initializer_list>
#include <mutex>
#include <optional>
#include <string_view>
#include <utility>
#include <vector>

#include <Resource_FormatType.hxx>
#include <Resource_Unicode.hxx>
#include <TCollection_ExtendedString.hxx>

#include "mitcad/io/step.hpp"

namespace mitcad::io::detail {

namespace {

// The bytes between a text literal's apostrophes.
struct Literal {
  std::size_t begin = 0;
  std::size_t end = 0;
};

bool is_space(char c) {
  return c == ' ' || c == '\n' || c == '\r';
}

// The text literals of a STEP file, outside comments. A literal ends, as
// OCCT's scanner has it, at an apostrophe followed (after spaces and line
// breaks) by a comma or a closing parenthesis; any other apostrophe (a
// doubled one among them) belongs to the text.
std::vector<Literal> text_literals(const std::string& text) {
  std::vector<Literal> literals;
  const std::size_t size = text.size();
  std::size_t at = 0;
  while (at < size) {
    at = text.find_first_of("'/", at);
    if (at == std::string::npos) {
      break;
    }
    if (text[at] == '/') {
      if (at + 1 < size && text[at + 1] == '*') {
        const std::size_t close = text.find("*/", at + 2);
        at = close == std::string::npos ? size : close + 2;
      } else {
        ++at;
      }
      continue;
    }
    const std::size_t begin = at + 1;
    std::size_t quote = begin;
    std::size_t end = std::string::npos;
    while ((quote = text.find('\'', quote)) != std::string::npos) {
      std::size_t next = quote + 1;
      while (next < size && is_space(text[next])) {
        ++next;
      }
      if (next < size && (text[next] == ',' || text[next] == ')')) {
        end = quote;
        break;
      }
      ++quote;
    }
    if (end == std::string::npos) {
      break; // not closed: the scanner refuses the file anyway
    }
    literals.push_back(Literal{begin, end});
    at = end + 1;
  }
  return literals;
}

bool has_byte_outside_ascii(std::string_view bytes) {
  for (const char c : bytes) {
    if (static_cast<unsigned char>(c) >= 0x80) {
      return true;
    }
  }
  return false;
}

// Strict UTF-8: no overlong forms, no surrogates, nothing past U+10FFFF.
bool valid_utf8(std::string_view bytes) {
  const std::size_t size = bytes.size();
  std::size_t at = 0;
  while (at < size) {
    const unsigned char lead = static_cast<unsigned char>(bytes[at]);
    if (lead < 0x80) {
      ++at;
      continue;
    }
    std::size_t count = 0;
    unsigned char low = 0x80;
    unsigned char high = 0xBF;
    if (lead >= 0xC2 && lead <= 0xDF) {
      count = 1;
    } else if (lead >= 0xE0 && lead <= 0xEF) {
      count = 2;
      if (lead == 0xE0) {
        low = 0xA0;
      } else if (lead == 0xED) {
        high = 0x9F;
      }
    } else if (lead >= 0xF0 && lead <= 0xF4) {
      count = 3;
      if (lead == 0xF0) {
        low = 0x90;
      } else if (lead == 0xF4) {
        high = 0x8F;
      }
    } else {
      return false;
    }
    if (count > size - at - 1) {
      return false; // cut off at the end
    }
    for (std::size_t i = 1; i <= count; ++i) {
      const unsigned char next = static_cast<unsigned char>(bytes[at + i]);
      // Only the second byte has the narrower ranges.
      const unsigned char lowest = i == 1 ? low : static_cast<unsigned char>(0x80);
      const unsigned char highest = i == 1 ? high : static_cast<unsigned char>(0xBF);
      if (next < lowest || next > highest) {
        return false;
      }
    }
    at += count + 1;
  }
  return true;
}

// The code pages in the order they are tried (code_pages lists them in the
// enumeration's order).
enum class CodePage { Gbk, ShiftJis, Cp1252, Cp1250, Iso8859_2, Cp1251, Cp1253, Cp1254, Cp1257 };

constexpr std::array<CodePage, 9> code_pages{{CodePage::Gbk, CodePage::ShiftJis, CodePage::Cp1252, CodePage::Cp1250,
                                              CodePage::Iso8859_2, CodePage::Cp1251, CodePage::Cp1253,
                                              CodePage::Cp1254, CodePage::Cp1257}};

const char* code_page_name(CodePage page) {
  switch (page) {
  case CodePage::Gbk:
    return "GBK";
  case CodePage::ShiftJis:
    return "Shift-JIS";
  case CodePage::Cp1252:
    return "CP1252";
  case CodePage::Cp1250:
    return "CP1250";
  case CodePage::Iso8859_2:
    return "ISO-8859-2";
  case CodePage::Cp1251:
    return "CP1251";
  case CodePage::Cp1253:
    return "CP1253";
  case CodePage::Cp1254:
    return "CP1254";
  case CodePage::Cp1257:
    return "CP1257";
  }
  return "";
}

bool double_byte(CodePage page) {
  return page == CodePage::Gbk || page == CodePage::ShiftJis;
}

// OCCT's table of a single-byte page.
Resource_FormatType format_of(CodePage page) {
  switch (page) {
  case CodePage::Cp1250:
    return Resource_FormatType_CP1250;
  case CodePage::Iso8859_2:
    return Resource_FormatType_iso8859_2;
  case CodePage::Cp1251:
    return Resource_FormatType_CP1251;
  case CodePage::Cp1253:
    return Resource_FormatType_CP1253;
  case CodePage::Cp1254:
    return Resource_FormatType_CP1254;
  case CodePage::Cp1257:
    return Resource_FormatType_CP1257;
  case CodePage::Gbk:
  case CodePage::ShiftJis:
  case CodePage::Cp1252:
    break;
  }
  return Resource_FormatType_CP1252;
}

// The legacy (Windows) code page of a language, from a locale name such as
// "hu_HU.UTF-8", "hu-HU", "sr-Latn-RS", "sr_RS@latin" or "zh_CN"; nothing
// for a language without one MitCad reads (Chinese in traditional
// characters among them: Big5 is not read).
std::optional<CodePage> language_code_page(std::string_view locale) {
  std::vector<std::string> parts;
  std::string part;
  for (const char c : locale) {
    if (c == '_' || c == '-' || c == '.' || c == '@') {
      parts.push_back(part);
      part.clear();
    } else if (c >= 'A' && c <= 'Z') {
      part.push_back(static_cast<char>(c - 'A' + 'a'));
    } else {
      part.push_back(c);
    }
  }
  parts.push_back(part);
  const std::string& language = parts.front();
  const auto has_part = [&parts](std::string_view wanted) {
    return std::find(parts.begin() + 1, parts.end(), wanted) != parts.end();
  };
  const auto one_of = [&language](std::initializer_list<std::string_view> names) {
    return std::find(names.begin(), names.end(), language) != names.end();
  };
  if (language == "sr") {
    return has_part("latn") || has_part("latin") ? CodePage::Cp1250 : CodePage::Cp1251;
  }
  if (one_of({"hu", "cs", "pl", "sk", "sl", "hr", "ro", "bs", "sq"})) {
    return CodePage::Cp1250;
  }
  if (one_of({"ru", "uk", "be", "bg", "mk", "kk", "ky", "mn", "tt"})) {
    return CodePage::Cp1251;
  }
  if (language == "el") {
    return CodePage::Cp1253;
  }
  if (one_of({"tr", "az"})) {
    return CodePage::Cp1254;
  }
  if (one_of({"lt", "lv", "et"})) {
    return CodePage::Cp1257;
  }
  if (language == "zh") {
    if (has_part("hant") || has_part("tw") || has_part("hk") || has_part("mo")) {
      return std::nullopt;
    }
    return CodePage::Gbk;
  }
  if (language == "ja") {
    return CodePage::ShiftJis;
  }
  if (one_of({"en", "de", "fr", "es", "it", "nl", "pt", "da", "sv", "nb", "nn", "no", "fi", "is", "ca", "gl", "eu",
              "af", "ga", "id", "ms", "sw", "fo", "lb", "rm"})) {
    return CodePage::Cp1252;
  }
  return std::nullopt;
}

bool ascii_letter(char16_t c) {
  return (c >= u'A' && c <= u'Z') || (c >= u'a' && c <= u'z');
}

// A Greek or Cyrillic letter.
bool non_latin_letter(char16_t c) {
  return c == 0x386 || (c >= 0x388 && c <= 0x38A) || c == 0x38C || (c >= 0x38E && c <= 0x3A1) ||
         (c >= 0x3A3 && c <= 0x3CE) || (c >= 0x400 && c <= 0x52F);
}

// A letter of the characters the single-byte pages have: ASCII's, Latin
// ones with marks, Greek and Cyrillic; signs (ª, µ, º, ×, ÷ among them),
// punctuation and spaces are none.
bool letter(char16_t c) {
  return ascii_letter(c) || (c >= 0xC0 && c <= 0x24F && c != 0xD7 && c != 0xF7) || non_latin_letter(c);
}

// The small letter of a capital the single-byte pages have.
char16_t small_letter(char16_t c) {
  const auto plus = [c](int offset) { return static_cast<char16_t>(c + offset); };
  if (c >= 0xC0 && c <= 0xDE && c != 0xD7) {
    return plus(0x20);
  }
  // Latin Extended-A: capitals at even code points, but from Ĺ to Ň and
  // from Ź to Ž at odd ones; Ș and Ț of Latin Extended-B at even ones.
  if ((c >= 0x100 && c <= 0x137) || (c >= 0x14A && c <= 0x177) || (c >= 0x218 && c <= 0x21B)) {
    return static_cast<char16_t>(c | 1U);
  }
  if ((c >= 0x139 && c <= 0x148) || (c >= 0x179 && c <= 0x17E)) {
    return (c & 1U) != 0 ? plus(1) : c;
  }
  if (c == 0x178) {
    return 0xFF;
  }
  if (c == 0x386) {
    return 0x3AC;
  }
  if (c >= 0x388 && c <= 0x38A) {
    return plus(0x25);
  }
  if (c == 0x38C) {
    return 0x3CC;
  }
  if (c == 0x38E || c == 0x38F) {
    return plus(0x3F);
  }
  if (c >= 0x391 && c <= 0x3AB) {
    return plus(0x20);
  }
  if (c >= 0x410 && c <= 0x42F) {
    return plus(0x20);
  }
  if (c >= 0x400 && c <= 0x40F) {
    return plus(0x50);
  }
  if (c == 0x490) {
    return 0x491;
  }
  return c;
}

// The small letters outside ASCII a language writes with: those listed,
// and those from `first` to `last` when it has a range.
struct Language {
  std::u16string_view letters;
  char16_t first = 0;
  char16_t last = 0;

  bool has(char16_t c) const {
    return letters.find(c) != std::u16string_view::npos || (first != 0 && c >= first && c <= last);
  }
};

constexpr Language kGerman{u"äöüß"};
constexpr Language kFrench{u"àâæçèéêëîïôœùû"
                           u"üÿ"};
constexpr Language kSpanish{u"áéíñóúü"};
constexpr Language kPortuguese{u"àáâãçéêíóôõúü"};
constexpr Language kItalian{u"àèéìíîòóùú"};
constexpr Language kDutch{u"àáèéëíïóöúü"};
constexpr Language kDanishNorwegian{u"åæøé"};
constexpr Language kSwedishFinnish{u"åäöéšž"};
constexpr Language kIcelandicFaroese{u"áðéíóúýþæöø"};
constexpr Language kCatalan{u"àçèéíïòóúü"};
constexpr Language kEstonian{u"äõöüšž"};
constexpr Language kHungarian{u"áéíóöőúüű"};
constexpr Language kCzech{u"áčďéěíňóřšťúůý"
                          u"ž"};
constexpr Language kSlovak{u"áäčďéíĺľňóôŕšť"
                           u"úýž"};
constexpr Language kPolish{u"ąćęłńóśźż"};
constexpr Language kSouthSlavic{u"čćđšž"};
constexpr Language kRomanian{u"ăâîşţ"};
constexpr Language kAlbanian{u"çë"};
constexpr Language kCyrillic{u"ґ", 0x430, 0x45F};
constexpr Language kGreek{u"ΐ", 0x3AC, 0x3CE};
constexpr Language kTurkish{u"âçğıîöşûü"};
constexpr Language kLithuanian{u"ąčęėįšųūž"};
constexpr Language kLatvian{u"āčēģīķļņšūž"};

// The languages written in a single-byte page.
const std::vector<Language>& languages_of(CodePage page) {
  static const std::vector<Language> western{kGerman,          kFrench,          kSpanish,          kPortuguese,
                                             kItalian,         kDutch,           kDanishNorwegian,  kSwedishFinnish,
                                             kIcelandicFaroese, kCatalan,        kEstonian};
  static const std::vector<Language> central{kGerman, kHungarian,   kCzech,    kSlovak,
                                             kPolish, kSouthSlavic, kRomanian, kAlbanian};
  static const std::vector<Language> cyrillic{kCyrillic};
  static const std::vector<Language> greek{kGreek};
  static const std::vector<Language> turkish{kTurkish};
  static const std::vector<Language> baltic{kLithuanian, kLatvian, kEstonian};
  static const std::vector<Language> none;
  switch (page) {
  case CodePage::Cp1252:
    return western;
  case CodePage::Cp1250:
  case CodePage::Iso8859_2:
    return central;
  case CodePage::Cp1251:
    return cyrillic;
  case CodePage::Cp1253:
    return greek;
  case CodePage::Cp1254:
    return turkish;
  case CodePage::Cp1257:
    return baltic;
  case CodePage::Gbk:
  case CodePage::ShiftJis:
    break;
  }
  return none;
}

// A character OCCT decoded from one character's bytes: exactly one, and
// neither a null, a C1 control (what OCCT gives for CP1252's undefined
// bytes) nor a replacement character.
std::optional<char16_t> one_character(const TCollection_ExtendedString& decoded) {
  if (decoded.Length() != 1) {
    return std::nullopt;
  }
  const char16_t c = decoded.Value(1);
  if (c == 0 || (c >= 0x80 && c <= 0x9F) || c == 0xFFFD) {
    return std::nullopt;
  }
  return c;
}

std::optional<char16_t> decode_pair(CodePage page, unsigned char lead, unsigned char trail) {
  const char bytes[3] = {static_cast<char>(lead), static_cast<char>(trail), '\0'};
  TCollection_ExtendedString decoded;
  if (page == CodePage::Gbk) {
    if (!Resource_Unicode::ConvertGBKToUnicode(bytes, decoded)) {
      return std::nullopt;
    }
  } else {
    Resource_Unicode::ConvertSJISToUnicode(bytes, decoded);
  }
  return one_character(decoded);
}

// GBK (CP936): ASCII, 0x80 for the euro sign, and pairs of a lead byte
// 0x81-0xFE and a trail byte 0x40-0x7E or 0x80-0xFE. GB18030's four-byte
// sequences are no GBK.
bool decode_gbk(std::string_view bytes, std::u16string& out) {
  const std::size_t size = bytes.size();
  for (std::size_t at = 0; at < size; ++at) {
    const unsigned char lead = static_cast<unsigned char>(bytes[at]);
    if (lead < 0x80) {
      out.push_back(static_cast<char16_t>(lead));
      continue;
    }
    if (lead == 0x80) {
      out.push_back(u'\x20AC');
      continue;
    }
    if (lead == 0xFF || at + 1 >= size) {
      return false;
    }
    const unsigned char trail = static_cast<unsigned char>(bytes[at + 1]);
    if (trail < 0x40 || trail == 0x7F || trail == 0xFF) {
      return false;
    }
    // A second byte that is an ASCII letter next to an ASCII letter is a
    // Latin word's letter after one with a mark of a single-byte page
    // (mitcad#5274); GB2312's characters, those of Chinese names, have no
    // such second byte.
    if (ascii_letter(trail) && ((!out.empty() && ascii_letter(out.back())) ||
                                (at + 2 < size && ascii_letter(static_cast<unsigned char>(bytes[at + 2]))))) {
      return false;
    }
    const std::optional<char16_t> c = decode_pair(CodePage::Gbk, lead, trail);
    if (!c) {
      return false;
    }
    out.push_back(*c);
    ++at;
  }
  return true;
}

// Shift-JIS: ASCII, half-width katakana 0xA1-0xDF, and JIS X 0208 pairs of
// a lead byte 0x81-0x9F or 0xE0-0xEF (OCCT's table) and a trail byte
// 0x40-0x7E or 0x80-0xFC.
bool decode_shift_jis(std::string_view bytes, std::u16string& out) {
  const std::size_t size = bytes.size();
  for (std::size_t at = 0; at < size; ++at) {
    const unsigned char lead = static_cast<unsigned char>(bytes[at]);
    if (lead < 0x80) {
      out.push_back(static_cast<char16_t>(lead));
      continue;
    }
    if (lead >= 0xA1 && lead <= 0xDF) {
      out.push_back(static_cast<char16_t>(0xFF61 + (lead - 0xA1)));
      continue;
    }
    const bool lead_byte = (lead >= 0x81 && lead <= 0x9F) || (lead >= 0xE0 && lead <= 0xEF);
    if (!lead_byte || at + 1 >= size) {
      return false;
    }
    const unsigned char trail = static_cast<unsigned char>(bytes[at + 1]);
    if (trail < 0x40 || trail == 0x7F || trail > 0xFC) {
      return false;
    }
    const std::optional<char16_t> c = decode_pair(CodePage::ShiftJis, lead, trail);
    if (!c) {
      return false;
    }
    out.push_back(*c);
    ++at;
  }
  return true;
}

// The characters of a single-byte page's bytes 0x80-0xFF, 0 for those it
// leaves undefined (CP1252's 0x81, 0x8D, 0x8F, 0x90 and 0x9D among them:
// OCCT gives a C1 control or a question mark for them).
using ByteTable = std::array<char16_t, 128>;

ByteTable byte_table(Resource_FormatType format) {
  ByteTable table{};
  for (std::size_t i = 0; i < table.size(); ++i) {
    const char single[2] = {static_cast<char>(0x80 + i), '\0'};
    TCollection_ExtendedString decoded;
    Resource_Unicode::ConvertFormatToUnicode(format, single, decoded);
    const std::optional<char16_t> c = one_character(decoded);
    table[i] = c && *c != u'?' ? *c : u'\0';
  }
  return table;
}

const ByteTable& table_of(CodePage page) {
  static const std::array<ByteTable, code_pages.size()> tables = [] {
    std::array<ByteTable, code_pages.size()> all{};
    for (std::size_t i = 0; i < code_pages.size(); ++i) {
      if (!double_byte(code_pages[i])) {
        all[i] = byte_table(format_of(code_pages[i]));
      }
    }
    return all;
  }();
  return tables[static_cast<std::size_t>(page)];
}

// A single-byte page: every byte one character, but for those it leaves
// undefined.
bool decode_single_byte(CodePage page, std::string_view bytes, std::u16string& out) {
  const ByteTable& table = table_of(page);
  for (const char byte : bytes) {
    const unsigned char b = static_cast<unsigned char>(byte);
    if (b < 0x80) {
      out.push_back(static_cast<char16_t>(b));
      continue;
    }
    const char16_t c = table[b - 0x80U];
    if (c == 0) {
      return false;
    }
    out.push_back(c);
  }
  return true;
}

// Whether a character outside ASCII stands between two ASCII letters: a
// double-byte page's character inside a Latin word ("Zs" 0xE1 "moly" read
// as GBK) is a single-byte page's letter with a mark (mitcad#5274).
bool between_ascii_letters(const std::u16string& text) {
  for (std::size_t i = 1; i + 1 < text.size(); ++i) {
    if (text[i] >= 0x80 && ascii_letter(text[i - 1]) && ascii_letter(text[i + 1])) {
      return true;
    }
  }
  return false;
}

std::optional<std::u16string> decode(CodePage page, std::string_view bytes) {
  std::u16string out;
  out.reserve(bytes.size());
  bool decoded = false;
  switch (page) {
  case CodePage::Gbk:
    decoded = decode_gbk(bytes, out) && !between_ascii_letters(out);
    break;
  case CodePage::ShiftJis:
    decoded = decode_shift_jis(bytes, out) && !between_ascii_letters(out);
    break;
  case CodePage::Cp1252:
  case CodePage::Cp1250:
  case CodePage::Iso8859_2:
  case CodePage::Cp1251:
  case CodePage::Cp1253:
  case CodePage::Cp1254:
  case CodePage::Cp1257:
    decoded = decode_single_byte(page, bytes, out);
    break;
  }
  if (!decoded) {
    return std::nullopt;
  }
  return out;
}

// The points against a single-byte page's reading of a text: each symbol
// outside ASCII between two letters or next to another character outside
// ASCII ("Œl¹sk" for CP1250's "Śląsk" read as CP1252, "´óÍ·µæ" for a GBK
// name), each Greek or Cyrillic letter next to an ASCII letter.
std::size_t misplaced_characters(const std::u16string& text) {
  std::size_t points = 0;
  for (std::size_t i = 0; i < text.size(); ++i) {
    const char16_t c = text[i];
    if (c < 0x80) {
      continue;
    }
    const char16_t before = i > 0 ? text[i - 1] : u'\0';
    const char16_t after = i + 1 < text.size() ? text[i + 1] : u'\0';
    if (!letter(c)) {
      if ((letter(before) && letter(after)) || before >= 0x80 || after >= 0x80) {
        ++points;
      }
    } else if (non_latin_letter(c) && (ascii_letter(before) || ascii_letter(after))) {
      ++points;
    }
  }
  return points;
}

// The letters outside ASCII of a single-byte page's reading that the
// page's language closest to them does not write with.
std::size_t foreign_letters(const std::vector<char16_t>& letters, CodePage page) {
  const std::vector<Language>& languages = languages_of(page);
  if (letters.empty() || languages.empty()) {
    return letters.size();
  }
  std::size_t fewest = letters.size();
  for (const Language& language : languages) {
    const std::size_t foreign = static_cast<std::size_t>(
        std::count_if(letters.begin(), letters.end(), [&language](char16_t c) { return !language.has(c); }));
    fewest = std::min(fewest, foreign);
  }
  return fewest;
}

// A code page's reading of the file's literals that are not UTF-8.
struct Reading {
  CodePage page = CodePage::Gbk;
  std::vector<std::optional<std::u16string>> results;
  // The literals it decodes.
  std::size_t count = 0;
  // The points against it (a single-byte page's; none for a double-byte
  // one, whose doubtful characters do not decode).
  std::size_t points = 0;
};

// The text in ASCII: characters outside it as \X2\ escapes (UTF-16, four
// hexadecimal digits each), one escape per run of them.
std::string escaped(const std::u16string& text) {
  static const char digits[] = "0123456789ABCDEF";
  std::string out;
  out.reserve(text.size() * 2);
  bool in_escape = false;
  for (const char16_t c : text) {
    if (c < 0x80) {
      if (in_escape) {
        out += "\\X0\\";
        in_escape = false;
      }
      out.push_back(static_cast<char>(c));
      continue;
    }
    if (!in_escape) {
      out += "\\X2\\";
      in_escape = true;
    }
    const std::uint32_t value = c;
    for (int shift = 12; shift >= 0; shift -= 4) {
      out.push_back(digits[(value >> shift) & 0xFU]);
    }
  }
  if (in_escape) {
    out += "\\X0\\";
  }
  return out;
}

} // namespace

StepNameRecoding recode_step_names(std::string& text, std::string_view language) {
  StepNameRecoding recoding;
  const std::vector<Literal> literals = text_literals(text);
  // The literals neither ASCII nor UTF-8, by their index.
  std::vector<std::size_t> others;
  for (std::size_t i = 0; i < literals.size(); ++i) {
    const Literal& literal = literals[i];
    const std::string_view bytes(text.data() + literal.begin, literal.end - literal.begin);
    if (bytes.empty()) {
      continue;
    }
    ++recoding.names;
    if (!has_byte_outside_ascii(bytes)) {
      continue;
    }
    ++recoding.not_ascii;
    if (valid_utf8(bytes)) {
      ++recoding.utf8;
    } else {
      others.push_back(i);
    }
  }
  if (others.empty()) {
    return recoding;
  }

  // Every code page's reading.
  std::vector<Reading> readings;
  readings.reserve(code_pages.size());
  for (const CodePage page : code_pages) {
    Reading reading;
    reading.page = page;
    reading.results.reserve(others.size());
    std::vector<char16_t> letters;
    for (const std::size_t index : others) {
      const Literal& literal = literals[index];
      const std::string_view bytes(text.data() + literal.begin, literal.end - literal.begin);
      reading.results.push_back(decode(page, bytes));
      const std::optional<std::u16string>& result = reading.results.back();
      if (!result) {
        continue;
      }
      ++reading.count;
      if (double_byte(page)) {
        continue;
      }
      reading.points += misplaced_characters(*result);
      for (const char16_t c : *result) {
        if (c >= 0x80 && letter(c)) {
          letters.push_back(small_letter(c));
        }
      }
    }
    if (!double_byte(page)) {
      std::sort(letters.begin(), letters.end());
      letters.erase(std::unique(letters.begin(), letters.end()), letters.end());
      reading.points += foreign_letters(letters, page);
    }
    readings.push_back(std::move(reading));
  }

  // One code page for the file (recode_step_names in step_names.hpp).
  const std::optional<CodePage> hint = language_code_page(language);
  const auto all = [&others](const Reading& reading) { return reading.count == others.size(); };
  const Reading* chosen = nullptr;
  for (const Reading& reading : readings) {
    if (hint && reading.page == *hint && all(reading) && reading.points == 0) {
      chosen = &reading;
    }
  }
  for (const Reading& reading : readings) {
    if (!chosen && double_byte(reading.page) && all(reading)) {
      chosen = &reading;
    }
  }
  if (!chosen) {
    for (const Reading& reading : readings) {
      if (double_byte(reading.page) || !all(reading)) {
        continue;
      }
      if (!chosen || reading.points < chosen->points ||
          (reading.points == chosen->points && hint && reading.page == *hint)) {
        chosen = &reading;
      }
    }
  }
  if (!chosen) {
    for (const Reading& reading : readings) {
      if (reading.count > 0 && (!chosen || reading.count > chosen->count)) {
        chosen = &reading;
      }
    }
  }
  if (!chosen) {
    recoding.code_page = "none";
    return recoding;
  }
  recoding.code_page = code_page_name(chosen->page);
  recoding.decoded = chosen->count;
  const std::vector<std::optional<std::u16string>>& best = chosen->results;

  std::string recoded;
  recoded.reserve(text.size() + text.size() / 16);
  std::size_t copied = 0;
  for (std::size_t k = 0; k < others.size(); ++k) {
    if (!best[k]) {
      continue;
    }
    const Literal& literal = literals[others[k]];
    recoded.append(text, copied, literal.begin - copied);
    recoded += escaped(*best[k]);
    copied = literal.end;
  }
  recoded.append(text, copied, std::string::npos);
  text.swap(recoded);
  return recoding;
}

std::string describe(const StepNameRecoding& recoding) {
  std::string line = "STEP names: " + recoding.code_page + " (" + std::to_string(recoding.not_ascii) + " of " +
                     std::to_string(recoding.names) + " names not ASCII";
  const std::size_t left = recoding.not_ascii - recoding.utf8 - recoding.decoded;
  const bool mixed = recoding.code_page != "UTF-8" && recoding.utf8 > 0;
  if (mixed || left > 0) {
    line += ";";
    if (mixed) {
      line += " " + std::to_string(recoding.utf8) + " in UTF-8";
    }
    if (left > 0) {
      line += std::string(mixed ? "," : "") + " " + std::to_string(left) + " not decoded, kept as read";
    }
  }
  line += ")";
  return line;
}

} // namespace mitcad::io::detail

namespace mitcad::io {

namespace {

std::mutex& language_mutex() {
  static std::mutex mutex;
  return mutex;
}

// The language set_step_name_language set, if it was called.
std::optional<std::string>& chosen_language() {
  static std::optional<std::string> language;
  return language;
}

// The environment variable's value, empty when it is not set.
std::string environment_value(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, name) == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// The locale of the environment that names a language: the first of
// LC_ALL, LC_CTYPE and LANG that is set and is not "C" or "POSIX" (with or
// without an encoding, "C.UTF-8").
std::string environment_language() {
  for (const char* name : {"LC_ALL", "LC_CTYPE", "LANG"}) {
    const std::string value = environment_value(name);
    if (value.empty()) {
      continue;
    }
    const std::string_view locale(value);
    const std::string_view language = locale.substr(0, locale.find_first_of(".@"));
    if (language == "C" || language == "POSIX") {
      continue;
    }
    return std::string(locale);
  }
  return {};
}

} // namespace

void set_step_name_language(const std::string& language) {
  const std::lock_guard<std::mutex> lock(language_mutex());
  chosen_language() = language;
}

std::string step_name_language() {
  {
    const std::lock_guard<std::mutex> lock(language_mutex());
    if (chosen_language()) {
      return *chosen_language();
    }
  }
  return environment_language();
}

} // namespace mitcad::io
