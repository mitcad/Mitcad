// SPDX-License-Identifier: MIT
// windows.h comes before every OCCT header: OCCT's Standard_Macro.hxx
// defines NONLS, which would leave out CP_UTF8 and the code-page conversions.
#if defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif
#include "mitcad/geometry/text.hpp"

#include <algorithm>
#include <cctype>
#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <iterator>
#include <map>
#include <mutex>
#include <stdexcept>
#include <tuple>
#include <utility>

#include <Font_FTFont.hxx>
#include <Font_FontMgr.hxx>
#include <Font_SystemFont.hxx>
#include <NCollection_Buffer.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Sequence.hxx>
#include <TCollection_AsciiString.hxx>
#include <TCollection_HAsciiString.hxx>

#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_OUTLINE_H
#include FT_TRUETYPE_TABLES_H

#if defined(__APPLE__)
#include <cstdlib>
#include <filesystem>
#include <system_error>
#endif

namespace mitcad::geometry {

// The bundled font files (geometry/cmake/embed.cmake).
namespace fonts {
extern const unsigned char droid_sans[];
extern const std::size_t droid_sans_size;
extern const unsigned char droid_sans_bold[];
extern const std::size_t droid_sans_bold_size;
} // namespace fonts

const char* const kBundledFont = "Droid Sans";

namespace {

// Fonts are loaded at 72 points and 4800 dpi: an em is 4800 pixels, and
// FreeType's 26.6 fixed point gives outline coordinates to 1/307200 em.
constexpr unsigned int kPointSize = 72;
constexpr unsigned int kResolution = 4800;
constexpr double kPixelsPerEm = kResolution;
constexpr double kUnitsPerEm = 64.0 * kResolution;

// OCCT's FreeType font with its glyph loading exposed.
class OutlineFont : public Font_FTFont {
public:
  // Readies the font for a character, before its glyph is loaded. OCCT
  // takes a character the font lacks from a fallback face of its script,
  // but its array of those faces has one entry too few
  // (Font_UnicodeSubset_NB equals Font_UnicodeSubset_Arabic): the entry of
  // an Arabic letter lies past it, on the font's own face pointer, which
  // was then used as a font, and the outlines crashed (mitcad#3514). An
  // Arabic letter the font lacks takes the font's own missing glyph.
  void prepare(char32_t c) { SetUseUnicodeSubsetFallback(fallback_ && !IsCharFromArabic(c)); }
  bool load(char32_t c) { return loadGlyph(c); }

private:
  bool fallback_ = ToUseUnicodeSubsetFallback();
};

struct Loaded {
  occ::handle<OutlineFont> font;
  std::string family;
  bool fallback = false;
};

std::string lower(std::string text) {
  std::transform(text.begin(), text.end(), text.begin(),
                 [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
  return text;
}

Font_FTFontParams params(bool italic) {
  Font_FTFontParams p(kPointSize, kResolution);
  p.ToSynthesizeItalic = italic;
  return p;
}

// Fonts installed for the current user only (mitcad#3488). OCCT's font
// manager lists the machine's fonts: on Windows the registry's list of the
// machine (HKEY_LOCAL_MACHINE), not the user's own list (HKEY_CURRENT_USER,
// files in %LOCALAPPDATA%\Microsoft\Windows\Fonts), and on macOS
// /System/Library/Fonts and /Library/Fonts, not ~/Library/Fonts. The font
// chooser lists those fonts (the system's font list has them), so they are
// added to the manager once, before the first lookup. On Linux the manager
// reads fontconfig's folders, the user's own among them.

#if defined(_WIN32)
std::string utf8(const std::wstring& text) {
  if (text.empty()) {
    return std::string();
  }
  const int size = static_cast<int>(text.size());
  const int n = WideCharToMultiByte(CP_UTF8, 0, text.data(), size, nullptr, 0, nullptr, nullptr);
  if (n <= 0) {
    return std::string();
  }
  std::string out(static_cast<std::size_t>(n), '\0');
  WideCharToMultiByte(CP_UTF8, 0, text.data(), size, &out[0], n, nullptr, nullptr);
  return out;
}

std::wstring wide(const std::string& text) {
  if (text.empty()) {
    return std::wstring();
  }
  const int size = static_cast<int>(text.size());
  const int n = MultiByteToWideChar(CP_UTF8, 0, text.data(), size, nullptr, 0);
  if (n <= 0) {
    return std::wstring();
  }
  std::wstring out(static_cast<std::size_t>(n), L'\0');
  MultiByteToWideChar(CP_UTF8, 0, text.data(), size, &out[0], n);
  return out;
}

// A string with its environment variables expanded (REG_EXPAND_SZ).
std::wstring expanded(const std::wstring& text) {
  const DWORD n = ExpandEnvironmentStringsW(text.c_str(), nullptr, 0);
  if (n == 0) {
    return text;
  }
  std::wstring out(n, L'\0');
  const DWORD got = ExpandEnvironmentStringsW(text.c_str(), &out[0], n);
  if (got == 0 || got > n) {
    return text;
  }
  out.resize(got - 1); // without the terminating NUL
  return out;
}

// %LOCALAPPDATA%\Microsoft\Windows\Fonts, where the user's own fonts are.
std::string user_font_folder() {
  const std::wstring local = expanded(L"%LOCALAPPDATA%");
  if (local.empty() || local.front() == L'%') {
    return std::string();
  }
  return utf8(local) + "\\Microsoft\\Windows\\Fonts";
}

// The font files of the current user's list (UTF-8 paths).
std::vector<std::string> user_font_files() {
  std::vector<std::string> files;
  HKEY key = nullptr;
  if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts", 0, KEY_READ,
                    &key) != ERROR_SUCCESS) {
    return files;
  }
  DWORD count = 0;
  DWORD longest_name = 0;
  DWORD longest_data = 0;
  if (RegQueryInfoKeyW(key, nullptr, nullptr, nullptr, nullptr, nullptr, nullptr, &count, &longest_name,
                       &longest_data, nullptr, nullptr) == ERROR_SUCCESS) {
    const std::string folder = user_font_folder();
    std::vector<wchar_t> name(static_cast<std::size_t>(longest_name) + 1);
    std::vector<wchar_t> data(static_cast<std::size_t>(longest_data) / sizeof(wchar_t) + 2);
    for (DWORD i = 0; i < count; ++i) {
      DWORD name_size = static_cast<DWORD>(name.size());
      DWORD data_size = static_cast<DWORD>((data.size() - 1) * sizeof(wchar_t));
      DWORD type = 0;
      if (RegEnumValueW(key, i, name.data(), &name_size, nullptr, &type, reinterpret_cast<LPBYTE>(data.data()),
                        &data_size) != ERROR_SUCCESS ||
          (type != REG_SZ && type != REG_EXPAND_SZ)) {
        continue;
      }
      std::wstring value(data.data(), data_size / sizeof(wchar_t));
      while (!value.empty() && value.back() == L'\0') {
        value.pop_back();
      }
      if (type == REG_EXPAND_SZ) {
        value = expanded(value);
      }
      const std::string path = font_list_entry_path(utf8(value), folder);
      if (!path.empty()) {
        files.push_back(path);
      }
    }
  }
  RegCloseKey(key);
  return files;
}
#elif defined(__APPLE__)
// The font files in ~/Library/Fonts and its subfolders.
std::vector<std::string> user_font_files() {
  std::vector<std::string> files;
  const char* home = std::getenv("HOME");
  if (home == nullptr || *home == '\0') {
    return files;
  }
  std::error_code error;
  const std::filesystem::path folder = std::filesystem::path(home) / "Library" / "Fonts";
  std::filesystem::recursive_directory_iterator it(folder, error);
  for (; !error && it != std::filesystem::recursive_directory_iterator(); it.increment(error)) {
    if (it->is_regular_file(error)) {
      const std::string path = font_list_entry_path(it->path().string(), std::string());
      if (!path.empty()) {
        files.push_back(path);
      }
    }
  }
  std::sort(files.begin(), files.end());
  return files;
}
#else
std::vector<std::string> user_font_files() { return {}; }
#endif

// A form of a UTF-8 path FreeType opens. FreeType reads a file name in
// the system's code page on Windows, so a name with other characters (a
// user folder named in another script) goes as its short form there.
std::string openable_path(const std::string& path) {
#if defined(_WIN32)
  const bool ascii = std::all_of(path.begin(), path.end(), [](unsigned char c) { return c < 0x80; });
  if (ascii) {
    return path;
  }
  const std::wstring name = wide(path);
  std::wstring candidate = name;
  const DWORD n = GetShortPathNameW(name.c_str(), nullptr, 0);
  if (n > 0) {
    std::wstring short_name(n, L'\0');
    const DWORD got = GetShortPathNameW(name.c_str(), &short_name[0], n);
    if (got > 0 && got < n) {
      short_name.resize(got);
      candidate = short_name;
    }
  }
  const int size = static_cast<int>(candidate.size());
  BOOL lossy = FALSE;
  const int m = WideCharToMultiByte(CP_ACP, 0, candidate.data(), size, nullptr, 0, nullptr, &lossy);
  if (m <= 0 || lossy) {
    return path;
  }
  std::string out(static_cast<std::size_t>(m), '\0');
  WideCharToMultiByte(CP_ACP, 0, candidate.data(), size, &out[0], m, nullptr, nullptr);
  return out;
#else
  return path;
#endif
}

// Adds font files to the manager; a family the manager has keeps its
// faces (the machine's font wins over a user's font of the same name and
// style). The faces keep the files' own paths. Returns the families of
// the faces added.
std::vector<std::string> register_files(Font_FontMgr& manager, const std::vector<std::string>& paths) {
  std::vector<std::string> families;
  for (const std::string& path : paths) {
    NCollection_Sequence<occ::handle<Font_SystemFont>> faces;
    if (!manager.CheckFont(faces, TCollection_AsciiString(openable_path(path).c_str()))) {
      continue;
    }
    const TCollection_AsciiString own(path.c_str());
    for (const occ::handle<Font_SystemFont>& face : faces) {
      for (int a = 0; a < Font_FontAspect_NB; ++a) {
        const auto aspect = static_cast<Font_FontAspect>(a);
        if (face->HasFontAspect(aspect)) {
          face->SetFontPath(aspect, own, face->FontFaceId(aspect));
        }
      }
      if (manager.RegisterFont(face, false)) {
        families.emplace_back(face->FontName().ToCString());
      }
    }
  }
  return families;
}

// OCCT's font manager with the current user's fonts added (under
// font_mutex).
Font_FontMgr& font_manager() {
  static const occ::handle<Font_FontMgr> manager = [] {
    occ::handle<Font_FontMgr> m = Font_FontMgr::GetInstance();
    register_files(*m, user_font_files());
    return m;
  }();
  return *manager;
}

Font_FontAspect aspect_of(bool bold, bool italic) {
  return bold ? (italic ? Font_FontAspect_BoldItalic : Font_FontAspect_Bold)
              : (italic ? Font_FontAspect_Italic : Font_FontAspect_Regular);
}

// The family FreeType reads from a face, and its weight class (400 when
// the face has none), or no family for a file that does not open.
struct FaceFamily {
  std::string family;
  int weight = 400;
};

FaceFamily face_family(FT_Library library, const std::string& path, int index) {
  FaceFamily result;
  FT_Face face = nullptr;
  if (FT_New_Face(library, openable_path(path).c_str(), index, &face) != 0) {
    return result;
  }
  if (face->family_name != nullptr) {
    result.family = face->family_name;
  }
  const auto* os2 = static_cast<const TT_OS2*>(FT_Get_Sfnt_Table(face, FT_SFNT_OS2));
  if (os2 != nullptr && os2->version != 0xFFFFu && os2->usWeightClass > 0) {
    result.weight = os2->usWeightClass;
  }
  FT_Done_Face(face);
  return result;
}

// The manager's keys of families asked for by another name, by the
// requested family (lower case) and boldness; "" for none (under
// font_mutex, forgotten when fonts are added).
std::map<std::pair<std::string, bool>, std::string>& family_keys() {
  static std::map<std::pair<std::string, bool>, std::string> keys;
  return keys;
}

// An installed family by the name the system's font list shows, or null
// (under font_mutex; mitcad#3514). OCCT's font manager keys a face by
// FreeType's family with the face's style appended when that style is not
// regular, bold or italic: "Roboto" in "Black" is "Roboto Black", which
// the system lists as a family of its own, as its own name tables say.
// But a family whose faces carry such a style in their only style name
// ("osifont" in "Medium", the lettering font) is listed by the system
// without it. So the exact key first; failing that, the faces keyed
// "<family> <style>" whose FreeType family is the requested one, the one
// of the weight nearest the requested (400, or 700 for bold). A family
// whose own name is longer ("Noto Sans Arabic" for "Noto Sans") is not
// taken.
occ::handle<Font_SystemFont> find_family(const std::string& family, bool bold, bool italic) {
  Font_FontAspect aspect = aspect_of(bold, italic);
  Font_FontMgr& manager = font_manager();
  occ::handle<Font_SystemFont> found =
      manager.FindFont(TCollection_AsciiString(family.c_str()), Font_StrictLevel_Strict, aspect, false);
  if (!found.IsNull() || family.empty()) {
    return found;
  }
  const std::string wanted = lower(family);
  const auto request = std::make_pair(wanted, bold);
  auto known = family_keys().find(request);
  if (known == family_keys().end()) {
    const std::string prefix = wanted + " ";
    NCollection_List<occ::handle<Font_SystemFont>> fonts;
    manager.AvailableFonts(fonts);
    std::string best_key;
    int best_distance = 0;
    FT_Library library = nullptr;
    for (NCollection_List<occ::handle<Font_SystemFont>>::Iterator it(fonts); it.More(); it.Next()) {
      const occ::handle<Font_SystemFont>& font = it.Value();
      const std::string key = font->FontKey().ToCString();
      if (key.size() <= prefix.size() || key.compare(0, prefix.size(), prefix) != 0) {
        continue;
      }
      if (library == nullptr && FT_Init_FreeType(&library) != 0) {
        library = nullptr;
        break;
      }
      bool synthesize = false;
      int index = 0;
      const TCollection_AsciiString& path = font->FontPathAny(aspect, synthesize, index);
      if (path.IsEmpty()) {
        continue;
      }
      const FaceFamily face = face_family(library, path.ToCString(), index);
      if (lower(face.family) != wanted) {
        continue;
      }
      const int distance = std::abs(face.weight - (bold ? 700 : 400));
      if (best_key.empty() || distance < best_distance || (distance == best_distance && key < best_key)) {
        best_key = key;
        best_distance = distance;
      }
    }
    if (library != nullptr) {
      FT_Done_FreeType(library);
    }
    known = family_keys().emplace(request, best_key).first;
  }
  if (!known->second.empty()) {
    found = manager.FindFont(TCollection_AsciiString(known->second.c_str()), Font_StrictLevel_Strict, aspect, false);
  }
  return found;
}

// The bundled font from the library's own copy.
occ::handle<OutlineFont> bundled(bool bold, bool italic) {
  const unsigned char* data = bold ? fonts::droid_sans_bold : fonts::droid_sans;
  const std::size_t size = bold ? fonts::droid_sans_bold_size : fonts::droid_sans_size;
  occ::handle<NCollection_Buffer> buffer =
      new NCollection_Buffer(NCollection_BaseAllocator::CommonBaseAllocator(), size);
  std::memcpy(buffer->ChangeData(), data, size);
  occ::handle<OutlineFont> font = new OutlineFont();
  if (!font->Init(buffer, bold ? "DroidSans-Bold.ttf" : "DroidSans.ttf", params(italic), 0)) {
    throw std::runtime_error("the bundled font could not be loaded");
  }
  return font;
}

// An installed family, or null.
occ::handle<OutlineFont> installed(const std::string& family, bool bold, bool italic, std::string& name) {
  const Font_FontAspect aspect = aspect_of(bold, italic);
  const occ::handle<Font_SystemFont> found = find_family(family, bold, italic);
  if (found.IsNull()) {
    return occ::handle<OutlineFont>();
  }
  Font_FTFontParams p = params(false);
  int face = 0;
  const TCollection_AsciiString& path = found->FontPathAny(aspect, p.ToSynthesizeItalic, face);
  occ::handle<OutlineFont> font = new OutlineFont();
  if (path.IsEmpty() || !font->Init(TCollection_AsciiString(openable_path(path.ToCString()).c_str()), p, face)) {
    return occ::handle<OutlineFont>();
  }
  name = found->FontName().ToCString();
  return font;
}

std::mutex& font_mutex() {
  static std::mutex mutex;
  return mutex;
}

// Loaded fonts by requested family and style (under font_mutex).
std::map<std::tuple<std::string, bool, bool>, Loaded>& font_cache() {
  static std::map<std::tuple<std::string, bool, bool>, Loaded> cache;
  return cache;
}

const Loaded& font_for(const std::string& family, bool bold, bool italic) {
  auto& cache = font_cache();
  const auto key = std::make_tuple(lower(family), bold, italic);
  const auto found = cache.find(key);
  if (found != cache.end()) {
    return found->second;
  }
  Loaded loaded;
  const bool wants_bundled = family.empty() || lower(family) == lower(kBundledFont);
  if (!wants_bundled) {
    loaded.font = installed(family, bold, italic, loaded.family);
  }
  if (loaded.font.IsNull()) {
    loaded.font = bundled(bold, italic);
    loaded.family = kBundledFont;
    loaded.fallback = !wants_bundled;
  }
  return cache.emplace(key, loaded).first->second;
}

// Collects the contours of an outline as Bezier pieces in ems.
struct Contours {
  std::vector<std::vector<std::vector<gp_Pnt2d>>> list;
  gp_Pnt2d pen;

  static gp_Pnt2d point(const FT_Vector* v) {
    return gp_Pnt2d(static_cast<double>(v->x) / kUnitsPerEm, static_cast<double>(v->y) / kUnitsPerEm);
  }

  void add(std::vector<gp_Pnt2d> piece) {
    const bool empty = std::all_of(piece.begin() + 1, piece.end(),
                                   [&piece](const gp_Pnt2d& p) { return p.Distance(piece.front()) <= 1e-12; });
    pen = piece.back();
    if (!empty && !list.empty()) {
      list.back().push_back(std::move(piece));
    }
  }
};

int move_to(const FT_Vector* to, void* user) {
  auto& c = *static_cast<Contours*>(user);
  c.list.emplace_back();
  c.pen = Contours::point(to);
  return 0;
}

int line_to(const FT_Vector* to, void* user) {
  auto& c = *static_cast<Contours*>(user);
  c.add({c.pen, Contours::point(to)});
  return 0;
}

int conic_to(const FT_Vector* control, const FT_Vector* to, void* user) {
  auto& c = *static_cast<Contours*>(user);
  c.add({c.pen, Contours::point(control), Contours::point(to)});
  return 0;
}

int cubic_to(const FT_Vector* control1, const FT_Vector* control2, const FT_Vector* to, void* user) {
  auto& c = *static_cast<Contours*>(user);
  c.add({c.pen, Contours::point(control1), Contours::point(control2), Contours::point(to)});
  return 0;
}

// The closed contours of a glyph; open or degenerate ones are left out.
std::vector<std::vector<std::vector<gp_Pnt2d>>> contours_of(const FT_Outline* outline) {
  Contours c;
  FT_Outline_Funcs funcs{};
  funcs.move_to = move_to;
  funcs.line_to = line_to;
  funcs.conic_to = conic_to;
  funcs.cubic_to = cubic_to;
  if (FT_Outline_Decompose(const_cast<FT_Outline*>(outline), &funcs, &c) != 0) {
    return {};
  }
  std::vector<std::vector<std::vector<gp_Pnt2d>>> closed;
  for (auto& contour : c.list) {
    if (contour.size() >= 2 && contour.back().back().Distance(contour.front().front()) <= 1e-9) {
      contour.back().back() = contour.front().front();
      closed.push_back(std::move(contour));
    }
  }
  return closed;
}

// The code points of UTF-8 text.
std::u32string decode(const std::string& text) {
  const auto fail = [] { return std::invalid_argument("the text is not UTF-8 or has a NUL character"); };
  std::u32string out;
  for (std::size_t i = 0; i < text.size();) {
    const auto lead = static_cast<unsigned char>(text[i]);
    const std::size_t n = lead < 0x80            ? 1
                          : (lead >> 5) == 0x6   ? 2
                          : (lead >> 4) == 0xE   ? 3
                          : (lead >> 3) == 0x1E ? 4
                                                 : 0;
    if (n == 0 || i + n > text.size()) {
      throw fail();
    }
    char32_t c = n == 1 ? lead : static_cast<char32_t>(lead & (0xFFu >> (n + 1)));
    for (std::size_t k = 1; k < n; ++k) {
      const auto next = static_cast<unsigned char>(text[i + k]);
      if ((next & 0xC0) != 0x80) {
        throw fail();
      }
      c = (c << 6) | (next & 0x3Fu);
    }
    if (c == 0) {
      throw fail();
    }
    out.push_back(c);
    i += n;
  }
  return out;
}

} // namespace

TextOutlines text_outlines(const std::string& family, bool bold, bool italic, const std::string& text) {
  const std::u32string chars = decode(text);
  const std::lock_guard<std::mutex> lock(font_mutex());
  const Loaded& loaded = font_for(family, bold, italic);
  OutlineFont& font = *loaded.font;
  TextOutlines result;
  result.family = loaded.family;
  result.fallback = loaded.fallback;
  result.ascender = font.Ascender() / kPixelsPerEm;
  result.descender = font.Descender() / kPixelsPerEm;
  result.line_spacing = font.LineSpacing() / kPixelsPerEm;
  for (std::size_t i = 0; i < chars.size(); ++i) {
    GlyphOutline glyph;
    const char32_t c = chars[i];
    if (c != U'\n' && c != U'\r') {
      const char32_t next = i + 1 < chars.size() && chars[i + 1] != U'\n' ? chars[i + 1] : 0;
      font.prepare(c);
      if (const FT_Outline* outline = font.renderGlyphOutline(c)) {
        glyph.contours = contours_of(outline);
      }
      if (font.load(c)) {
        glyph.advance = font.AdvanceX(c, next) / kPixelsPerEm;
      }
    }
    result.glyphs.push_back(std::move(glyph));
  }
  return result;
}

FontFile font_file(const std::string& family, bool bold, bool italic) {
  FontFile result;
  if (family.empty() || lower(family) == lower(kBundledFont)) {
    return result;
  }
  const std::lock_guard<std::mutex> lock(font_mutex());
  const Font_FontAspect aspect = aspect_of(bold, italic);
  const occ::handle<Font_SystemFont> found = find_family(family, bold, italic);
  if (found.IsNull()) {
    return result;
  }
  bool synthesize = false;
  int face = 0;
  const TCollection_AsciiString& path = found->FontPathAny(aspect, synthesize, face);
  if (path.IsEmpty()) {
    return result;
  }
  result.found = true;
  result.family = found->FontName().ToCString();
  result.path = path.ToCString();
  result.index = face;
  result.synthetic_italic = italic && synthesize;
  return result;
}

std::vector<std::string> font_families() {
  const std::lock_guard<std::mutex> lock(font_mutex());
  NCollection_Sequence<occ::handle<TCollection_HAsciiString>> names;
  font_manager().GetAvailableFontsNames(names);
  std::vector<std::string> families{kBundledFont};
  for (const occ::handle<TCollection_HAsciiString>& name : names) {
    families.emplace_back(name->ToCString());
  }
  std::sort(families.begin(), families.end(),
            [](const std::string& a, const std::string& b) { return lower(a) < lower(b); });
  families.erase(std::unique(families.begin(), families.end(),
                             [](const std::string& a, const std::string& b) { return lower(a) == lower(b); }),
                 families.end());
  return families;
}

std::vector<std::string> add_installed_font_files(const std::vector<std::string>& paths) {
  const std::lock_guard<std::mutex> lock(font_mutex());
  std::vector<std::string> families = register_files(font_manager(), paths);
  if (!families.empty()) {
    family_keys().clear();
    // A family asked for before may be among them now.
    auto& cache = font_cache();
    for (auto it = cache.begin(); it != cache.end();) {
      it = it->second.fallback ? cache.erase(it) : std::next(it);
    }
  }
  return families;
}

std::string font_list_entry_path(const std::string& entry, const std::string& folder) {
  const std::size_t dot = entry.find_last_of('.');
  const std::size_t separator = entry.find_last_of("/\\");
  if (dot == std::string::npos || (separator != std::string::npos && dot < separator)) {
    return std::string();
  }
  const std::string extension = lower(entry.substr(dot + 1));
  if (extension != "ttf" && extension != "otf" && extension != "ttc") {
    return std::string();
  }
  const bool absolute = (!entry.empty() && (entry[0] == '/' || entry[0] == '\\')) ||
                        (entry.size() > 2 && entry[1] == ':' && (entry[2] == '\\' || entry[2] == '/'));
  if (absolute) {
    return entry;
  }
  if (folder.empty()) {
    return std::string();
  }
  const char last = folder.back();
  return last == '\\' || last == '/' ? folder + entry : folder + "\\" + entry;
}

} // namespace mitcad::geometry
