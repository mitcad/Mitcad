// SPDX-License-Identifier: MIT
// The system's own keyboard layouts typed by the UI tests on Windows
// (mitcad#5001, platform/KeyboardLayoutInput.hpp): the key's place is the
// US English layout's scan code of the letter, the layout's virtual key
// and character there come from the layout itself (MapVirtualKeyEx,
// ToUnicodeEx), and the key is posted as WM_KEYDOWN and WM_KEYUP with that
// layout active for the GUI thread, so that Qt's event loop translates it
// (TranslateMessage's WM_CHAR) and Qt's key mapper makes the event as from
// a person's keyboard.
#include "../KeyboardLayoutInput.hpp"

#include <QChar>
#include <QWindow>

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
  return nullptr;
}

LANGID languageOf(const QString& layout) {
  if (layout == QLatin1String("us")) {
    return 0x0409;
  }
  if (layout == QLatin1String("ru")) {
    return 0x0419;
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

bool layoutKeyAt(const QString& layout, int key, LayoutKey& typed, QString& error) {
  typed = LayoutKey();
  if (!latinKey(key)) {
    error = QStringLiteral("the key is no Latin letter or digit");
    return false;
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
  return true;
}

bool postsNativeKeys() { return true; }

bool postKey(QWindow* window, const QString& layout, int key, LayoutKey& typed, QString& error) {
  if (!layoutKeyAt(layout, key, typed, error)) {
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
}

} // namespace mitcad::layout_input
