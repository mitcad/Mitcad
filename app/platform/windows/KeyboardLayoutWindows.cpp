// SPDX-License-Identifier: MIT
// The system's own keyboard layouts typed by the UI tests on Windows
// (mitcad#5001, platform/KeyboardLayoutInput.hpp): the key's place is the
// US English layout's scan code of the letter, the layout's virtual key
// and character there come from the layout itself (MapVirtualKeyEx,
// ToUnicodeEx), and the key is posted as WM_KEYDOWN and WM_KEYUP with that
// layout active for the GUI thread, so that Qt's event loop translates it
// (TranslateMessage's WM_CHAR) and Qt's key mapper makes the event as from
// a person's keyboard.
//
// A window station without input (the build VM's SSH session, session 0:
// a non-interactive "Service-0x…$" station) has no keyboard layouts:
// GetKeyboardLayoutList gives none and LoadKeyboardLayout gives nothing,
// so no layout can be made the thread's (0.93.0 Windows gate). There the
// same data is read from the layouts' own files (the "Layout File" of
// HKLM\SYSTEM\CurrentControlSet\Control\Keyboard Layouts\<id>, e.g.
// KBDRU.DLL, through its KbdLayerDescriptor tables: scan code to virtual
// key, virtual key to character without modifiers), and the driver sends
// the key with those codes, as on X11 and Wayland (postsNativeKeys false).
#include "../KeyboardLayoutInput.hpp"

#include <QChar>
#include <QWindow>

#include <string>
#include <vector>

#include <windows.h>

namespace mitcad::layout_input {
namespace {

// A layout of the system the step loaded or found, by its XKB name.
struct Loaded {
  QString layout;
  HKL hkl = nullptr;
  // Loaded by the step (not in the system's list before): unloaded again
  // by endKeys.
  bool ours = false;
};

std::vector<Loaded>& loadedLayouts() {
  static std::vector<Loaded> loaded;
  return loaded;
}

// The GUI thread's layout before postKey activated another one.
HKL g_previous = nullptr;
bool g_activated = false;

// AltGr as Windows holds it: Ctrl and the right Alt (mitcad#5457).
constexpr int kAltGrKeys[] = {VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU};
constexpr BYTE kKeyDown = 0x80;

// What a layout types at a place with AltGr held; empty when nothing.
QString altGrCharacter(HKL layout, UINT virtualKey, UINT scan) {
  BYTE state[256] = {};
  for (const int key : kAltGrKeys) {
    state[key] = kKeyDown;
  }
  wchar_t characters[8] = {};
  const int count = ToUnicodeEx(virtualKey, scan, state, characters, 8, 0x4, layout);
  return count > 0 ? QString::fromWCharArray(characters, count) : QString();
}

// The GUI thread's key state before postKey held AltGr in it.
BYTE g_keyState[256] = {};
bool g_altGrHeld = false;

bool holdAltGr() {
  if (g_altGrHeld) {
    return true;
  }
  if (!GetKeyboardState(g_keyState)) {
    return false;
  }
  BYTE state[256] = {};
  for (int key = 0; key < 256; ++key) {
    state[key] = g_keyState[key];
  }
  for (const int key : kAltGrKeys) {
    state[key] = static_cast<BYTE>(state[key] | kKeyDown);
  }
  g_altGrHeld = SetKeyboardState(state) != 0;
  return g_altGrHeld;
}

void letAltGrGo() {
  if (!g_altGrHeld) {
    return;
  }
  g_altGrHeld = false;
  BYTE state[256] = {};
  if (!GetKeyboardState(state)) {
    return;
  }
  for (const int key : kAltGrKeys) {
    state[key] = g_keyState[key];
  }
  SetKeyboardState(state);
}

const wchar_t* layoutId(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return L"00000409";
  }
  if (layout == QLatin1String("ru")) {
    return L"00000419";
  }
  if (layout == QLatin1String("ua")) {
    return L"00000422";
  }
  if (layout == QLatin1String("de")) {
    return L"00000407";
  }
  return nullptr;
}

LANGID languageOf(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return 0x0409;
  }
  if (layout == QLatin1String("ru")) {
    return 0x0419;
  }
  if (layout == QLatin1String("de")) {
    return 0x0407;
  }
  return 0x0422;
}

QString layoutWords(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return QStringLiteral("US English");
  }
  if (layout == QLatin1String("ru")) {
    return QStringLiteral("Russian");
  }
  if (layout == QLatin1String("de")) {
    return QStringLiteral("German");
  }
  return QStringLiteral("Ukrainian");
}

std::vector<HKL> systemLayouts() {
  const int count = GetKeyboardLayoutList(0, nullptr);
  std::vector<HKL> list(count > 0 ? static_cast<size_t>(count) : 0);
  if (count > 0) {
    const int got = GetKeyboardLayoutList(count, list.data());
    list.resize(got > 0 ? static_cast<size_t>(got) : 0);
  }
  return list;
}

LANGID hklLanguage(HKL hkl) { return static_cast<LANGID>(reinterpret_cast<UINT_PTR>(hkl) & 0xFFFF); }

HKL loadLayout(const QString& layout, QString& error) {
  for (const Loaded& loaded : loadedLayouts()) {
    if (loaded.layout == layout) {
      return loaded.hkl;
    }
  }
  const wchar_t* id = layoutId(layout);
  if (id == nullptr) {
    error = QStringLiteral("'%1' is no keyboard layout the test knows").arg(layout);
    return nullptr;
  }
  const std::vector<HKL> before = systemLayouts();
  // Loaded without activating it and without telling the shell (the
  // taskbar's language list).
  HKL hkl = LoadKeyboardLayoutW(id, KLF_NOTELLSHELL);
  // LoadKeyboardLayout gives the default layout when it cannot load the
  // named one.
  if (hkl == nullptr || hklLanguage(hkl) != languageOf(layout)) {
    error = QStringLiteral("the %1 keyboard layout is not on this system").arg(layoutWords(layout));
    return nullptr;
  }
  Loaded loaded;
  loaded.layout = layout;
  loaded.hkl = hkl;
  loaded.ours = true;
  for (HKL known : before) {
    if (known == hkl) {
      loaded.ours = false;
    }
  }
  loadedLayouts().push_back(loaded);
  return hkl;
}

// Whether this window station has keyboard layouts to load and activate
// (none in a window station without input, see the top).
bool layoutsLoadHere() { return GetKeyboardLayoutList(0, nullptr) > 0; }

// A layout file's tables (the KBDTABLES of the Windows Driver Kit's kbd.h,
// the members read here and those before them; native pointers in a
// 64-bit process).
struct FileVkToBit {
  BYTE virtualKey;
  BYTE modifierBits;
};
struct FileModifiers {
  FileVkToBit* vkToBit;
  WORD maxModifierBits;
  BYTE modifierNumber[1];
};
struct FileVkToChars {
  BYTE virtualKey;
  BYTE attributes;
  WCHAR characters[1];
};
struct FileVkToCharTable {
  FileVkToChars* rows;
  BYTE modifications;
  BYTE rowSize;
};
struct FileTables {
  FileModifiers* charModifiers;
  FileVkToCharTable* vkToCharTable;
  void* deadKeys;
  void* keyNames;
  void* keyNamesExtended;
  void* keyNamesDead;
  USHORT* scanToVk;
  BYTE maxScanToVk;
};

// kbd.h's characters that are no character: none, a dead key, a ligature.
constexpr WCHAR kNoCharacter = 0xF000;
constexpr WCHAR kDeadCharacter = 0xF001;
constexpr WCHAR kLigature = 0xF002;

// A layout file the step loaded, by its XKB name.
struct FileLayout {
  QString layout;
  HMODULE module = nullptr;
  const FileTables* tables = nullptr;
};

std::vector<FileLayout>& fileLayouts() {
  static std::vector<FileLayout> loaded;
  return loaded;
}

const FileTables* loadLayoutFile(const QString& layout, QString& error) {
  for (const FileLayout& loaded : fileLayouts()) {
    if (loaded.layout == layout) {
      return loaded.tables;
    }
  }
  const wchar_t* id = layoutId(layout);
  if (id == nullptr) {
    error = QStringLiteral("'%1' is no keyboard layout the test knows").arg(layout);
    return nullptr;
  }
  const std::wstring key = std::wstring(L"SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\") + id;
  wchar_t file[MAX_PATH] = {};
  DWORD size = sizeof(file);
  if (RegGetValueW(HKEY_LOCAL_MACHINE, key.c_str(), L"Layout File", RRF_RT_REG_SZ, nullptr, file, &size) !=
      ERROR_SUCCESS) {
    error = QStringLiteral("the %1 keyboard layout is not on this system").arg(layoutWords(layout));
    return nullptr;
  }
  // A layout file is tables only; from the system folder alone.
  HMODULE module = LoadLibraryExW(file, nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
  if (module == nullptr) {
    error = QStringLiteral("the %1 keyboard layout's file %2 could not be loaded")
                .arg(layoutWords(layout), QString::fromWCharArray(file));
    return nullptr;
  }
  using Descriptor = const FileTables*(WINAPI*)();
  const auto descriptor = reinterpret_cast<Descriptor>(
      reinterpret_cast<void*>(GetProcAddress(module, "KbdLayerDescriptor")));
  const FileTables* tables = descriptor != nullptr ? descriptor() : nullptr;
  if (tables == nullptr || tables->scanToVk == nullptr || tables->vkToCharTable == nullptr ||
      tables->charModifiers == nullptr) {
    FreeLibrary(module);
    error = QStringLiteral("the %1 keyboard layout's file %2 has no layout tables")
                .arg(layoutWords(layout), QString::fromWCharArray(file));
    return nullptr;
  }
  FileLayout loaded;
  loaded.layout = layout;
  loaded.module = module;
  loaded.tables = tables;
  fileLayouts().push_back(loaded);
  return tables;
}

// The virtual key at a scan code in a layout file, 0 when none.
UINT fileVirtualKey(const FileTables* tables, UINT scan) {
  if (scan >= tables->maxScanToVk) {
    return 0;
  }
  const UINT virtualKey = tables->scanToVk[scan] & 0xFFu;
  return virtualKey == 0xFFu ? 0 : virtualKey;
}

// The scan code of a virtual key in a layout file, 0 when none.
UINT fileScanCode(const FileTables* tables, UINT virtualKey) {
  for (UINT scan = 1; scan < tables->maxScanToVk; ++scan) {
    if ((tables->scanToVk[scan] & 0xFFu) == virtualKey) {
      return scan;
    }
  }
  return 0;
}

// kbd.h's modifier bits of AltGr: KBDCTRL | KBDALT.
constexpr WORD kAltGrBits = 2 | 4;

// What a layout file types for a virtual key with the modifier bits held (0:
// none), empty when nothing (as ToUnicodeEx with that key state).
QString fileCharacter(const FileTables* tables, UINT virtualKey, WORD modifierBits = 0) {
  if (modifierBits > tables->charModifiers->maxModifierBits) {
    return QString();
  }
  // SHFT_INVALID (0x0F) is past every table's columns.
  const BYTE* columns = tables->charModifiers->modifierNumber;
  const BYTE column = columns[modifierBits];
  for (const FileVkToCharTable* table = tables->vkToCharTable; table->rows != nullptr; ++table) {
    if (column >= table->modifications) {
      continue;
    }
    const auto* bytes = reinterpret_cast<const BYTE*>(table->rows);
    for (const auto* row = reinterpret_cast<const FileVkToChars*>(bytes); row->virtualKey != 0;
         bytes += table->rowSize, row = reinterpret_cast<const FileVkToChars*>(bytes)) {
      if (row->virtualKey != virtualKey) {
        continue;
      }
      const WCHAR character = row->characters[column];
      if (character == kNoCharacter || character == kDeadCharacter || character == kLigature) {
        return QString();
      }
      return QString(QChar(static_cast<char16_t>(character)));
    }
  }
  return QString();
}

// The key with AltGr held: its character, as Qt reports it (Ctrl and Alt).
bool withAltGr(const QString& text, const QString& layout, LayoutKey& typed, QString& error) {
  if (text.isEmpty()) {
    error = QStringLiteral("the %1 keyboard layout types no character with AltGr at that place")
                .arg(layoutWords(layout));
    return false;
  }
  typed.text = text;
  typed.modifiers = Qt::ControlModifier | Qt::AltModifier;
  return true;
}

// layoutKeyAt from the layouts' files, where no layout can be loaded.
bool fileKeyAt(const QString& layout, int key, LayoutKey& typed, QString& error, bool altGr) {
  const FileTables* us = loadLayoutFile(QStringLiteral("us"), error);
  if (us == nullptr) {
    return false;
  }
  const FileTables* target = loadLayoutFile(layout, error);
  if (target == nullptr) {
    return false;
  }
  const UINT scan = fileScanCode(us, static_cast<UINT>(key));
  if (scan == 0) {
    error = QStringLiteral("the US English keyboard layout has no place for the key");
    return false;
  }
  const UINT virtualKey = fileVirtualKey(target, scan);
  if (virtualKey == 0) {
    error = QStringLiteral("the %1 keyboard layout has no key at that place").arg(layoutWords(layout));
    return false;
  }
  const QString text = fileCharacter(target, virtualKey);
  if (text.isEmpty()) {
    error = QStringLiteral("the %1 keyboard layout types no letter at that place").arg(layoutWords(layout));
    return false;
  }
  typed.text = text;
  typed.key = static_cast<int>(typed.text.at(0).toUpper().unicode());
  typed.nativeScanCode = scan;
  typed.nativeVirtualKey = virtualKey;
  return !altGr || withAltGr(fileCharacter(target, virtualKey, kAltGrBits), layout, typed, error);
}

bool latinKey(int key) { return (key >= Qt::Key_A && key <= Qt::Key_Z) || (key >= Qt::Key_0 && key <= Qt::Key_9); }

LPARAM keyParameter(quint32 value) { return static_cast<LPARAM>(static_cast<qint32>(value)); }

// Qt reads the layout's keys again on WM_INPUTLANGCHANGE
// (QWindowsKeyMapper::changeKeyboard); ActivateKeyboardLayout alone does
// not send it to the window.
void tellWindow(QWindow* window, HKL hkl) {
  if (window == nullptr) {
    return;
  }
  const auto hwnd = reinterpret_cast<HWND>(window->winId());
  if (hwnd != nullptr) {
    SendMessageW(hwnd, WM_INPUTLANGCHANGE, DEFAULT_CHARSET, reinterpret_cast<LPARAM>(hkl));
  }
}

} // namespace

bool knownLayout(const QString& layout) { return layoutId(layout) != nullptr; }

bool layoutKeyAt(const QString& layout, int key, LayoutKey& typed, QString& error, bool altGr) {
  typed = LayoutKey();
  if (!latinKey(key)) {
    error = QStringLiteral("the key is no Latin letter or digit");
    return false;
  }
  if (!layoutsLoadHere()) {
    return fileKeyAt(layout, key, typed, error, altGr);
  }
  HKL us = loadLayout(QStringLiteral("us"), error);
  if (us == nullptr) {
    return false;
  }
  HKL target = loadLayout(layout, error);
  if (target == nullptr) {
    return false;
  }
  // The place: the US layout's scan code of the letter's virtual key (a
  // letter's or digit's virtual key is its character).
  const UINT scan = MapVirtualKeyExW(static_cast<UINT>(key), MAPVK_VK_TO_VSC, us);
  if (scan == 0) {
    error = QStringLiteral("the US English keyboard layout has no place for the key");
    return false;
  }
  const UINT virtualKey = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK, target);
  if (virtualKey == 0) {
    error = QStringLiteral("the %1 keyboard layout has no key at that place").arg(layoutWords(layout));
    return false;
  }
  BYTE state[256] = {};
  wchar_t characters[8] = {};
  // 0x4: the keyboard's dead-key state stays as it is (Windows 10 1607 and
  // later).
  const int count = ToUnicodeEx(virtualKey, scan, state, characters, 8, 0x4, target);
  if (count <= 0) {
    error = QStringLiteral("the %1 keyboard layout types no letter at that place").arg(layoutWords(layout));
    return false;
  }
  typed.text = QString::fromWCharArray(characters, count);
  typed.key = static_cast<int>(typed.text.at(0).toUpper().unicode());
  typed.nativeScanCode = scan;
  typed.nativeVirtualKey = virtualKey;
  return !altGr || withAltGr(altGrCharacter(target, virtualKey, scan), layout, typed, error);
}

// Only where layouts can be made the GUI thread's; otherwise the driver
// sends the keys read from the layouts' files.
bool postsNativeKeys() { return layoutsLoadHere(); }

bool postKey(QWindow* window, const QString& layout, int key, LayoutKey& typed, QString& error, bool altGr) {
  if (!layoutKeyAt(layout, key, typed, error, altGr)) {
    return false;
  }
  if (window == nullptr) {
    error = QStringLiteral("no window takes the keys");
    return false;
  }
  const auto hwnd = reinterpret_cast<HWND>(window->winId());
  if (hwnd == nullptr) {
    error = QStringLiteral("the window that takes the keys has no native window");
    return false;
  }
  HKL target = loadLayout(layout, error);
  if (target == nullptr) {
    return false;
  }
  if (!g_activated) {
    g_previous = GetKeyboardLayout(0);
    g_activated = true;
  }
  if (GetKeyboardLayout(0) != target) {
    // For the GUI thread only (no KLF_SETFORPROCESS): Qt's event loop runs
    // here, and TranslateMessage reads the thread's layout.
    if (ActivateKeyboardLayout(target, 0) == nullptr) {
      error = QStringLiteral("the %1 keyboard layout could not be made the window's layout").arg(layoutWords(layout));
      return false;
    }
    tellWindow(window, target);
  }
  // Posted keys do not change the thread's key state: AltGr is held there
  // while Qt's event loop takes this key. With Ctrl held too the key comes
  // as WM_KEYDOWN, not WM_SYSKEYDOWN, as from a keyboard.
  if (!altGr) {
    letAltGrGo();
  } else if (!holdAltGr()) {
    error = QStringLiteral("AltGr could not be held for the window");
    return false;
  }
  // The key's repeat count 1 and its scan code; the release with its
  // previous state down and its transition up, as a keyboard's.
  const quint32 down = 1u | (typed.nativeScanCode << 16);
  const quint32 up = down | (1u << 30) | (1u << 31);
  if (!PostMessageW(hwnd, WM_KEYDOWN, static_cast<WPARAM>(typed.nativeVirtualKey), keyParameter(down)) ||
      !PostMessageW(hwnd, WM_KEYUP, static_cast<WPARAM>(typed.nativeVirtualKey), keyParameter(up))) {
    error = QStringLiteral("the key could not be posted to the window");
    return false;
  }
  return true;
}

void endKeys(QWindow* window) {
  letAltGrGo();
  if (g_activated) {
    g_activated = false;
    if (g_previous != nullptr && GetKeyboardLayout(0) != g_previous) {
      ActivateKeyboardLayout(g_previous, 0);
      tellWindow(window, g_previous);
    }
  }
  for (const Loaded& loaded : loadedLayouts()) {
    if (loaded.ours && loaded.hkl != GetKeyboardLayout(0)) {
      UnloadKeyboardLayout(loaded.hkl);
    }
  }
  loadedLayouts().clear();
  for (const FileLayout& loaded : fileLayouts()) {
    FreeLibrary(loaded.module);
  }
  fileLayouts().clear();
}

} // namespace mitcad::layout_input
