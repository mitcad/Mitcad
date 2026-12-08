// SPDX-License-Identifier: MIT
// Sketch text finds fonts installed for the current user only on Windows
// (mitcad#3514, follow-up of mitcad#3488). OCCT's font manager reads the
// machine's font list (HKEY_LOCAL_MACHINE); text.cpp adds the current
// user's list (HKEY_CURRENT_USER) before the first lookup. This test
// installs two of the model's test fonts for the current user, then runs
// its checks in a child process, the first lookup of that process:
//
// - Noto Sans Arabic as Windows installs a font for one user: the file in
//   %LOCALAPPDATA%\Microsoft\Windows\Fonts and an absolute path in the
//   user's list (no Windows has it for the machine);
// - Liberation Sans, its family renamed "MitCadTest Sans" in the copy (a
//   machine may have Liberation Sans), in a folder whose name has letters
//   outside the system's code page (A with a diaeresis and two CJK
//   characters), opened through its short form (the short-name route of
//   text.cpp) unless the process's code page is UTF-8.
//
// Each family must come from its own file (the machine's font of a family
// would win over the user's, so the file proves the user's route), with
// its own outlines and no fallback (the "not installed" warning), and be
// in the family list; a family installed nowhere still falls back. The
// child keeps the files open until it ends; the installing process then
// removes the files and the list's values, whatever the child's end (a
// crash is reported with its status, after the child's last step line),
// and first sweeps those a crashed earlier run left. Windows only.
#if defined(_WIN32)
// windows.h before every OCCT header (text.hpp and check.hpp include
// some): OCCT's Standard_Macro.hxx defines NONLS.
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

#include <cstdio>

#include "bundled_test.hpp"

#if defined(_WIN32)
#include <cmath>
#include <cstring>
#include <cwchar>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include "check.hpp"
#include "mitcad/geometry/text.hpp"

namespace {

using namespace mitcad::geometry;

const wchar_t* const kFontsKey = L"Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";
// The values this test writes: "<prefix><process id> <family> (TrueType)".
const std::wstring kValuePrefix = L"MitCad test font 3514 ";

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

std::wstring environment(const wchar_t* name) {
  const DWORD n = GetEnvironmentVariableW(name, nullptr, 0);
  if (n == 0) {
    return std::wstring();
  }
  std::wstring out(n, L'\0');
  const DWORD got = GetEnvironmentVariableW(name, &out[0], n);
  if (got == 0 || got >= n) {
    return std::wstring();
  }
  out.resize(got);
  return out;
}

std::wstring temp_folder() {
  wchar_t buffer[MAX_PATH + 1] = {};
  const DWORD got = GetTempPathW(MAX_PATH + 1, buffer);
  if (got == 0 || got > MAX_PATH) {
    return std::wstring();
  }
  std::wstring folder(buffer, got);
  while (!folder.empty() && (folder.back() == L'\\' || folder.back() == L'/')) {
    folder.pop_back();
  }
  return folder;
}

// Whether a path has a form in the process's code page that keeps every
// letter.
bool fits_code_page(const std::wstring& path) {
  if (GetACP() == CP_UTF8) {
    return true;
  }
  BOOL lossy = FALSE;
  const int n =
      WideCharToMultiByte(CP_ACP, 0, path.data(), static_cast<int>(path.size()), nullptr, 0, nullptr, &lossy);
  return n > 0 && !lossy;
}

std::wstring short_form(const std::wstring& path) {
  const DWORD n = GetShortPathNameW(path.c_str(), nullptr, 0);
  if (n == 0) {
    return path;
  }
  std::wstring out(n, L'\0');
  const DWORD got = GetShortPathNameW(path.c_str(), &out[0], n);
  if (got == 0 || got >= n) {
    return path;
  }
  out.resize(got);
  return out;
}

bool process_alive(DWORD id) {
  HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, id);
  if (process == nullptr) {
    // Access denied: a process of that id runs (another user's).
    return GetLastError() == ERROR_ACCESS_DENIED;
  }
  DWORD code = 0;
  const bool alive = GetExitCodeProcess(process, &code) != 0 && code == STILL_ACTIVE;
  CloseHandle(process);
  return alive;
}

// The current user's font list values, files and folders this test made;
// all removed when it ends, a failed check or an exception included.
class UserFonts {
public:
  UserFonts() {
    DWORD disposition = 0;
    if (RegCreateKeyExW(HKEY_CURRENT_USER, kFontsKey, 0, nullptr, 0, KEY_READ | KEY_SET_VALUE, nullptr, &key_,
                        &disposition) != ERROR_SUCCESS) {
      key_ = nullptr;
      return;
    }
    created_key_ = disposition == REG_CREATED_NEW_KEY;
    sweep();
  }

  UserFonts(const UserFonts&) = delete;
  UserFonts& operator=(const UserFonts&) = delete;

  ~UserFonts() {
    for (const std::wstring& name : values_) {
      RegDeleteValueW(key_, name.c_str());
    }
    for (const std::wstring& file : files_) {
      DeleteFileW(file.c_str());
    }
    for (auto it = folders_.rbegin(); it != folders_.rend(); ++it) {
      RemoveDirectoryW(it->c_str()); // only when empty
    }
    if (key_ != nullptr) {
      DWORD count = 1;
      const bool empty = RegQueryInfoKeyW(key_, nullptr, nullptr, nullptr, nullptr, nullptr, nullptr, &count, nullptr,
                                          nullptr, nullptr, nullptr) == ERROR_SUCCESS &&
                         count == 0;
      RegCloseKey(key_);
      if (created_key_ && empty) {
        RegDeleteKeyW(HKEY_CURRENT_USER, kFontsKey);
      }
    }
  }

  bool ready() const { return key_ != nullptr; }

  // A folder, made if it is not there (and then removed at the end when
  // it is empty).
  bool folder(const std::wstring& path) {
    if (CreateDirectoryW(path.c_str(), nullptr)) {
      folders_.push_back(path);
      return true;
    }
    return GetLastError() == ERROR_ALREADY_EXISTS;
  }

  // Writes a font's bytes to `target` and lists it for the current user as
  // Windows does, an absolute path under "<family> (TrueType)".
  bool install(const std::string& font, const std::wstring& target, const std::wstring& family) {
    HANDLE file = CreateFileW(target.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) {
      const DWORD error = GetLastError();
      std::fprintf(stderr, "could not write %s (error %lu)\n", utf8(target).c_str(), error);
      return false;
    }
    files_.push_back(target);
    DWORD written = 0;
    const bool complete = WriteFile(file, font.data(), static_cast<DWORD>(font.size()), &written, nullptr) != FALSE &&
                          written == font.size();
    CloseHandle(file);
    if (!complete) {
      std::fprintf(stderr, "could not write %s\n", utf8(target).c_str());
      return false;
    }
    const std::wstring name = kValuePrefix + std::to_wstring(GetCurrentProcessId()) + L" " + family + L" (TrueType)";
    const DWORD bytes = static_cast<DWORD>((target.size() + 1) * sizeof(wchar_t));
    if (RegSetValueExW(key_, name.c_str(), 0, REG_SZ, reinterpret_cast<const BYTE*>(target.c_str()), bytes) !=
        ERROR_SUCCESS) {
      std::fprintf(stderr, "could not list %s for the current user\n", utf8(target).c_str());
      return false;
    }
    values_.push_back(name);
    return true;
  }

private:
  // Removes the values (and their files) of earlier runs whose process
  // has ended: a crashed run could not remove them, and its file of the
  // same family would come before this run's.
  void sweep() {
    std::vector<std::pair<std::wstring, std::wstring>> stale;
    for (DWORD i = 0;; ++i) {
      wchar_t name[512];
      wchar_t data[1024];
      DWORD name_size = 512;
      DWORD data_size = static_cast<DWORD>(sizeof(data) - sizeof(wchar_t));
      DWORD type = 0;
      const LONG status =
          RegEnumValueW(key_, i, name, &name_size, nullptr, &type, reinterpret_cast<LPBYTE>(data), &data_size);
      if (status == ERROR_NO_MORE_ITEMS) {
        break;
      }
      if (status != ERROR_SUCCESS || type != REG_SZ) {
        continue;
      }
      const std::wstring value(name, name_size);
      if (value.compare(0, kValuePrefix.size(), kValuePrefix) != 0) {
        continue;
      }
      const DWORD id = static_cast<DWORD>(std::wcstoul(value.c_str() + kValuePrefix.size(), nullptr, 10));
      if (id != 0 && process_alive(id)) {
        continue;
      }
      data[data_size / sizeof(wchar_t)] = L'\0';
      stale.emplace_back(value, std::wstring(data));
    }
    // Only the files and folders this test names "mitcad-test-3514-...".
    const std::wstring own = L"mitcad-test-3514-";
    for (const auto& entry : stale) {
      RegDeleteValueW(key_, entry.first.c_str());
      const std::wstring& file = entry.second;
      const std::size_t separator = file.find_last_of(L"\\/");
      if (separator == std::wstring::npos) {
        continue;
      }
      const std::wstring parent = file.substr(0, separator);
      const std::size_t parent_separator = parent.find_last_of(L"\\/");
      const bool own_folder =
          parent_separator != std::wstring::npos && parent.find(own, parent_separator) != std::wstring::npos;
      if (own_folder || file.find(own, separator) != std::wstring::npos) {
        DeleteFileW(file.c_str());
      }
      if (own_folder) {
        RemoveDirectoryW(parent.c_str()); // when empty
      }
    }
  }

  HKEY key_ = nullptr;
  bool created_key_ = false;
  std::vector<std::wstring> values_;
  std::vector<std::wstring> files_;
  std::vector<std::wstring> folders_;
};

bool listed(const std::string& family) {
  for (const std::string& name : font_families()) {
    if (name == family) {
      return true;
    }
  }
  return false;
}

// Whether two glyphs have the same outline: the same advance and the same
// contours, point for point.
bool same_glyph(const GlyphOutline& a, const GlyphOutline& b) {
  if (std::abs(a.advance - b.advance) > 1e-9 || a.contours.size() != b.contours.size()) {
    return false;
  }
  for (std::size_t c = 0; c < a.contours.size(); ++c) {
    if (a.contours[c].size() != b.contours[c].size()) {
      return false;
    }
    for (std::size_t p = 0; p < a.contours[c].size(); ++p) {
      if (a.contours[c][p].size() != b.contours[c][p].size()) {
        return false;
      }
      for (std::size_t k = 0; k < a.contours[c][p].size(); ++k) {
        if (!a.contours[c][p][k].IsEqual(b.contours[c][p][k], 1e-9)) {
          return false;
        }
      }
    }
  }
  return true;
}


// The bytes of a file, or none.
std::string read_file(const std::wstring& path) {
  std::string bytes;
  HANDLE file =
      CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) {
    return bytes;
  }
  LARGE_INTEGER size{};
  if (GetFileSizeEx(file, &size) != FALSE && size.QuadPart > 0 && size.QuadPart < (1LL << 28)) {
    bytes.resize(static_cast<std::size_t>(size.QuadPart));
    DWORD got = 0;
    if (ReadFile(file, &bytes[0], static_cast<DWORD>(bytes.size()), &got, nullptr) == FALSE || got != bytes.size()) {
      bytes.clear();
    }
  }
  CloseHandle(file);
  return bytes;
}

unsigned big_endian(const std::string& bytes, std::size_t at, std::size_t size) {
  unsigned value = 0;
  for (std::size_t i = 0; i < size; ++i) {
    value = (value << 8) | static_cast<unsigned char>(bytes[at + i]);
  }
  return value;
}

// A font with its family renamed in its name table, `from` and `to` of one
// length (the names in UTF-16BE and the Macintosh platform's 8-bit ones),
// so that no font installed on a machine has the copy's family. FreeType
// does not check the table's checksum. Returns the number of names
// changed.
int rename_family(std::string& font, const std::string& from, const std::string& to) {
  if (font.size() < 12 || from.size() != to.size()) {
    return 0;
  }
  const unsigned tables = big_endian(font, 4, 2);
  for (unsigned i = 0; i < tables; ++i) {
    const std::size_t record = 12 + 16 * static_cast<std::size_t>(i);
    if (record + 16 > font.size()) {
      return 0;
    }
    if (font.compare(record, 4, "name") != 0) {
      continue;
    }
    const std::size_t offset = big_endian(font, record + 8, 4);
    const std::size_t end = offset + big_endian(font, record + 12, 4);
    if (end > font.size()) {
      return 0;
    }
    std::string wide_from;
    std::string wide_to;
    for (std::size_t k = 0; k < from.size(); ++k) {
      wide_from.push_back('\0');
      wide_from.push_back(from[k]);
      wide_to.push_back('\0');
      wide_to.push_back(to[k]);
    }
    int count = 0;
    const std::pair<std::string, std::string> names[] = {{wide_from, wide_to}, {from, to}};
    for (const auto& name : names) {
      for (std::size_t at = font.find(name.first, offset); at != std::string::npos && at + name.first.size() <= end;
           at = font.find(name.first, at + name.first.size())) {
        font.replace(at, name.first.size(), name.second);
        ++count;
      }
    }
    return count;
  }
  return 0;
}

void step(const char* what) { std::printf("step: %s\n", what); }

// A family installed for the current user: its own file, its own outlines
// of `text` (with `compare` not the bundled font's glyph, for a text the
// bundled font has), no fallback, listed.
void check_user_family(const std::string& family, const std::wstring& file, const std::string& text, bool compare) {
  const FontFile found = font_file(family, false, false);
  if (found.found && found.path != utf8(file)) {
    std::fprintf(stderr,
                 "%s comes from %s, not the current user's %s: is it installed for the machine? The current user's "
                 "route is not proven with it.\n",
                 family.c_str(), found.path.c_str(), utf8(file).c_str());
  }
  CHECK(found.found);
  CHECK(found.path == utf8(file));
  CHECK(found.family == family);
  CHECK(found.index == 0);
  step("its outlines");
  const TextOutlines outlines = text_outlines(family, false, false, text);
  CHECK(!outlines.fallback);
  CHECK(outlines.family == family);
  CHECK(outlines.glyphs.size() == 1);
  if (outlines.glyphs.size() == 1) {
    CHECK(!outlines.glyphs[0].contours.empty());
    CHECK(outlines.glyphs[0].advance > 0.1);
    if (compare) {
      const TextOutlines bundled_font = text_outlines("", false, false, text);
      CHECK(bundled_font.glyphs.size() == 1 && !same_glyph(outlines.glyphs[0], bundled_font.glyphs[0]));
    }
  }
  step("its bold and the family list");
  // Bold of a family with only its regular face: the same file.
  const FontFile bold = font_file(family, true, false);
  CHECK(bold.found && bold.path == utf8(file));
  CHECK(listed(family));
}

const wchar_t* const kArabicVariable = L"MITCAD_TEST_3514_ARABIC";
const wchar_t* const kLatinVariable = L"MITCAD_TEST_3514_LATIN";
const char* const kLatinFamily = "MitCadTest Sans"; // Liberation Sans renamed, of the same length

// The checks, in the child process the installing one starts: the files
// stay open in the font manager until this process ends, so they are
// removed after it. Each step is printed before it runs, so a crash names
// its step.
int check_installed() {
  std::setvbuf(stdout, nullptr, _IONBF, 0);
  const std::wstring arabic = environment(kArabicVariable);
  const std::wstring latin = environment(kLatinVariable);
  if (arabic.empty() || latin.empty()) {
    std::fprintf(stderr, "run without --check: the fonts are installed by the test itself\n");
    return 2;
  }
  // The first lookup of the process: the geometry reads the user's list now.
  step("Noto Sans Arabic from the current user's font folder");
  check_user_family("Noto Sans Arabic", arabic, "\xD8\xA8", false); // U+0628 ARABIC LETTER BEH

  // FreeType opens a file name in the process's code page: the folder's
  // short form when the long one has letters outside it. Without short
  // names on the volume (8.3 names turned off) and a code page other than
  // UTF-8 such a file cannot be opened; then the case is left out.
  const bool outside = !fits_code_page(latin);
  const bool openable = !outside || fits_code_page(short_form(latin));
  std::printf("user font path %s the code page (%u)%s\n", outside ? "outside" : "inside", GetACP(),
              outside ? (openable ? ", through its short form" : "") : "");
  if (openable) {
    step("MitCadTest Sans from a folder named outside the code page");
    check_user_family(kLatinFamily, latin, "O", true);
  } else {
    std::printf("skipped: the non-ASCII user font path has no short form here and the code page is not UTF-8\n");
  }

  // A family installed nowhere still falls back to the bundled font, the
  // fallback the "not installed" warning reports.
  step("a family installed nowhere");
  const TextOutlines missing = text_outlines("MitCad No Such Family 3514", false, false, "O");
  CHECK(missing.fallback);
  CHECK(missing.family == kBundledFont);
  CHECK(!font_file("MitCad No Such Family 3514", false, false).found);
  CHECK(!listed("MitCad No Such Family 3514"));
  return test::failures == 0 ? 0 : 1;
}

// Runs this test again with --check in a child process with this one's
// environment and standard handles; returns its exit status.
DWORD run_checks() {
  std::vector<wchar_t> program(32768);
  const DWORD n = GetModuleFileNameW(nullptr, program.data(), static_cast<DWORD>(program.size()));
  if (n == 0 || n >= program.size()) {
    std::fprintf(stderr, "the test's own program was not found\n");
    return 1;
  }
  std::wstring command = L"\"" + std::wstring(program.data(), n) + L"\" user_fonts_windows --check";
  STARTUPINFOW startup{};
  startup.cb = sizeof(startup);
  startup.dwFlags = STARTF_USESTDHANDLES;
  startup.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
  startup.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
  startup.hStdError = GetStdHandle(STD_ERROR_HANDLE);
  PROCESS_INFORMATION process{};
  std::fflush(stdout);
  std::fflush(stderr);
  if (CreateProcessW(nullptr, &command[0], nullptr, nullptr, TRUE, 0, nullptr, nullptr, &startup, &process) ==
      FALSE) {
    std::fprintf(stderr, "the check process could not be started (error %lu)\n", GetLastError());
    return 1;
  }
  WaitForSingleObject(process.hProcess, INFINITE);
  DWORD code = 1;
  if (GetExitCodeProcess(process.hProcess, &code) == FALSE) {
    code = 1;
  }
  CloseHandle(process.hThread);
  CloseHandle(process.hProcess);
  return code;
}

// Installs the fonts for the current user, runs the checks in a child
// process, and removes the fonts after it has ended, however it ended.
int install_and_check() {
  const DWORD id = GetCurrentProcessId();
  const std::wstring source_folder = wide(MITCAD_TEST_FONT_DIR);
  const std::wstring local = environment(L"LOCALAPPDATA");
  const std::wstring temp = temp_folder();
  if (local.empty() || temp.empty()) {
    std::fprintf(stderr, "no %s folder\n", local.empty() ? "LOCALAPPDATA" : "temporary");
    return 1;
  }
  std::string latin_font = read_file(source_folder + L"\\LiberationSans-Regular.ttf");
  const std::string arabic_font = read_file(source_folder + L"\\NotoSansArabic-Regular.ttf");
  if (latin_font.empty() || arabic_font.empty()) {
    std::fprintf(stderr, "the test fonts could not be read from %s\n", MITCAD_TEST_FONT_DIR);
    return 1;
  }
  if (rename_family(latin_font, "Liberation Sans", kLatinFamily) == 0) {
    std::fprintf(stderr, "the family of the Latin test font could not be renamed\n");
    return 1;
  }
  UserFonts fonts;
  if (!fonts.ready()) {
    std::fprintf(stderr, "the current user's font list could not be opened\n");
    return 1;
  }

  // Noto Sans Arabic as Windows installs a font for the current user (no
  // Windows has it for the machine).
  const std::wstring user_folder = local + L"\\Microsoft\\Windows\\Fonts";
  const std::wstring arabic = user_folder + L"\\mitcad-test-3514-" + std::to_wstring(id) + L"-NotoSansArabic.ttf";
  // The renamed Liberation Sans in a folder named with A-umlaut and two
  // CJK characters, outside a Western code page.
  const std::wstring odd_folder = temp + L"\\mitcad-test-3514-" + std::to_wstring(id) + L"-\x00C4\x5B57\x4F53";
  const std::wstring latin = odd_folder + L"\\MitCadTestSans.ttf";
  const bool installed = fonts.folder(local + L"\\Microsoft") && fonts.folder(local + L"\\Microsoft\\Windows") &&
                         fonts.folder(user_folder) && fonts.install(arabic_font, arabic, L"Noto Sans Arabic") &&
                         fonts.folder(odd_folder) && fonts.install(latin_font, latin, L"MitCadTest Sans");
  if (!installed) {
    std::fprintf(stderr, "the test fonts could not be installed for the current user\n");
    return 1;
  }
  SetEnvironmentVariableW(kArabicVariable, arabic.c_str());
  SetEnvironmentVariableW(kLatinVariable, latin.c_str());
  const DWORD status = run_checks();
  if (status != 0) {
    std::fprintf(stderr, "the check process ended with status 0x%08lX%s\n", status,
                 status == 0xC0000005UL ? " (an access violation; its last step line names where)" : "");
  }
  return status == 0 ? 0 : 1;
}

// The bundled font asked for a letter it does not have, an Arabic one, and
// a letter after it. OCCT takes the letter from its Arabic fallback face,
// on Windows Times New Roman's. Before port patch 3561 that face's entry
// lay past the end of OCCT's array of fallback faces, on the font's face
// pointer, and the outlines crashed (mitcad#3514); mitcad#3514's
// workaround gave the letter the bundled font's missing glyph instead
// (mitcad#3561 took it out). Expected: the letter's outlines and advance
// those of the same text in Times New Roman, not the bundled font's
// missing glyph (that of a private-use character no font has), and the
// Latin letter after it the bundled font's own. A ctest of its own
// (--bundled-letter), apart from the current user's fonts.
int bundled_missing_letter() {
  std::setvbuf(stdout, nullptr, _IONBF, 0);
  step("the bundled font with a letter it does not have");
  const TextOutlines text = text_outlines("", false, false, "\xD8\xA8O"); // U+0628 ARABIC LETTER BEH, O
  CHECK(!text.fallback);
  CHECK(text.family == kBundledFont);
  CHECK(text.glyphs.size() == 2);
  if (text.glyphs.size() == 2) {
    CHECK(text.glyphs[1].contours.size() == 2 && text.glyphs[1].advance > 0.1);
    step("the letter's outlines from the Arabic fallback face");
    const GlyphOutline& letter = text.glyphs[0];
    CHECK(!letter.contours.empty());
    CHECK(letter.advance > 0.1);
    const TextOutlines missing = text_outlines("", false, false, "\xEE\x80\x80"); // U+E000, private use
    CHECK(missing.glyphs.size() == 1 && !same_glyph(letter, missing.glyphs[0]));
    const TextOutlines times = text_outlines("Times New Roman", false, false, "\xD8\xA8O");
    if (times.fallback) {
      std::fprintf(stderr, "Times New Roman is not installed: the Arabic fallback face is not proven.\n");
    }
    CHECK(!times.fallback);
    CHECK(times.glyphs.size() == 2 && same_glyph(letter, times.glyphs[0]));
  }
  return test::failures == 0 ? 0 : 1;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(user_fonts_windows) {
  const bool child = argc > 1 && std::strcmp(argv[1], "--check") == 0;
  if (argc > 1 && std::strcmp(argv[1], "--bundled-letter") == 0) {
    const int status = bundled_missing_letter();
    std::printf(status == 0 ? "checks passed\n" : "checks failed\n");
    return status;
  }
  int status = 1;
  try {
    status = child ? check_installed() : install_and_check();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "exception: %s\n", error.what());
    status = 1;
  }
  if (child) {
    std::printf(status == 0 ? "checks passed\n" : "checks failed\n");
  } else {
    std::printf(status == 0 ? "user fonts: all checks passed\n" : "user fonts: failed\n");
  }
  return status;
}

#else

MITCAD_BUNDLED_TEST(user_fonts_windows) {
  std::printf("skipped: the current user's font list is Windows'\n");
  return 0;
}

#endif
