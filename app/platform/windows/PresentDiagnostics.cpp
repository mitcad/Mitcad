// SPDX-License-Identifier: MIT
// Whether the main window's frames reach the screen on Windows (mitcad#2874,
// mitcad#3502, mitcad#3565): see platform/PresentDiagnostics.hpp.
#include "platform/PresentDiagnostics.hpp"

#include "platform/ScreenVerdict.hpp"

#include <QDir>
#include <QElapsedTimer>
#include <QEvent>
#include <QImage>
#include <QObject>
#include <QOpenGLWidget>
#include <QPixmap>
#include <QPointer>
#include <QProcessEnvironment>
#include <QRgb>
#include <QSurface>
#include <QTimer>
#include <QWidget>
#include <QWindow>
#include <QtLogging>

#include <cstdint>
#include <cstdlib>
#include <vector>

#include <windows.h>
#include <dwmapi.h>
#include <tlhelp32.h>

namespace mitcad::present {

namespace {

// The grid both images are reduced to before they are compared: coarse
// enough that the cursor, a caret or a tooltip change few cells.
constexpr int kGridWidth = 64;
constexpr int kGridHeight = 36;
// A cell differs when a channel differs by more than this (of 255).
constexpr int kCellDifference = 48;
// How long after the last request a screen check runs (ms): the frames of
// a resize or a maximize are presented by then.
constexpr int kCheckDelayMs = 1000;
// How long after its native window changed the window's state is logged
// (ms).
constexpr int kStateDelayMs = 300;
// DWMWA_CLOAKED (Windows 8): by number, as in WindowsFrame.cpp.
constexpr DWORD kDwmCloaked = 14;

QString hexText(quintptr value) { return QStringLiteral("0x%1").arg(value, 0, 16); }

QString rectText(const RECT& rect) {
  return QStringLiteral("%1x%2 at %3,%4")
      .arg(rect.right - rect.left)
      .arg(rect.bottom - rect.top)
      .arg(rect.left)
      .arg(rect.top);
}

// "MITCAD_DIAG_NO_VIEW_GL=1, MITCAD_DIAG_SWAP_INTERVAL=0" or "none".
QString switchesText() {
  QStringList set;
  const QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
  const QStringList keys = environment.keys();
  for (const QString& key : keys) {
    if (key.startsWith(QLatin1String("MITCAD_DIAG_"), Qt::CaseInsensitive)) {
      set << QStringLiteral("%1=%2").arg(key, environment.value(key));
    }
  }
  set.sort();
  return set.isEmpty() ? QStringLiteral("none") : set.join(QStringLiteral(", "));
}

// The executable's own export table (mitcad#2743: the graphics drivers read
// NvOptimusEnablement and AmdPowerXpressRequestHighPerformance from it), with
// the values the two hold now.
QString exportsText() {
  const HMODULE self = GetModuleHandleW(nullptr);
  const auto* base = reinterpret_cast<const unsigned char*>(self);
  if (base == nullptr) {
    return QStringLiteral("unknown");
  }
  const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(base);
  if (dos->e_magic != IMAGE_DOS_SIGNATURE) {
    return QStringLiteral("unknown");
  }
  const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS*>(base + dos->e_lfanew);
  if (nt->Signature != IMAGE_NT_SIGNATURE) {
    return QStringLiteral("unknown");
  }
  const IMAGE_DATA_DIRECTORY& directory = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXPORT];
  if (directory.VirtualAddress == 0 || directory.Size == 0) {
    return QStringLiteral("no export table");
  }
  const auto* table = reinterpret_cast<const IMAGE_EXPORT_DIRECTORY*>(base + directory.VirtualAddress);
  const auto* names = reinterpret_cast<const DWORD*>(base + table->AddressOfNames);
  QStringList listed;
  for (DWORD index = 0; index < table->NumberOfNames && index < 8; ++index) {
    listed << QString::fromLatin1(reinterpret_cast<const char*>(base + names[index]));
  }
  QString text = QStringLiteral("%1 name(s): %2").arg(table->NumberOfNames).arg(listed.join(QStringLiteral(", ")));
  QStringList values;
  if (const FARPROC nvidia = GetProcAddress(self, "NvOptimusEnablement")) {
    values << QStringLiteral("NvOptimusEnablement %1").arg(*reinterpret_cast<const unsigned long*>(nvidia));
  }
  if (const FARPROC amd = GetProcAddress(self, "AmdPowerXpressRequestHighPerformance")) {
    values << QStringLiteral("AmdPowerXpressRequestHighPerformance %1").arg(*reinterpret_cast<const int*>(amd));
  }
  if (!values.isEmpty()) {
    text += QStringLiteral(" (%1)").arg(values.join(QStringLiteral(", ")));
  }
  return text;
}

// The file a loaded module was loaded from, or "not loaded".
QString moduleFile(const wchar_t* name) {
  const HMODULE module = GetModuleHandleW(name);
  if (module == nullptr) {
    return QStringLiteral("not loaded");
  }
  wchar_t path[1024] = {};
  const DWORD length = GetModuleFileNameW(module, path, static_cast<DWORD>(sizeof(path) / sizeof(path[0])));
  return QString::fromWCharArray(path, static_cast<qsizetype>(length));
}

QString executablePath() {
  wchar_t path[1024] = {};
  const DWORD length = GetModuleFileNameW(nullptr, path, static_cast<DWORD>(sizeof(path) / sizeof(path[0])));
  return QString::fromWCharArray(path, static_cast<qsizetype>(length));
}

QString registryString(HKEY root, const wchar_t* key, const wchar_t* value) {
  wchar_t buffer[512] = {};
  DWORD size = static_cast<DWORD>(sizeof(buffer));
  if (RegGetValueW(root, key, value, RRF_RT_REG_SZ, nullptr, buffer, &size) != ERROR_SUCCESS) {
    return {};
  }
  return QString::fromWCharArray(buffer);
}

bool registryNumber(HKEY root, const wchar_t* key, const wchar_t* value, DWORD& number) {
  DWORD size = static_cast<DWORD>(sizeof(number));
  return RegGetValueW(root, key, value, RRF_RT_REG_DWORD, nullptr, &number, &size) == ERROR_SUCCESS;
}

// Windows' settings that change how a window's frames are presented.
QString graphicsSettingsText() {
  QStringList parts;
  DWORD scheduling = 0;
  if (registryNumber(HKEY_LOCAL_MACHINE, L"SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers", L"HwSchMode",
                     scheduling)) {
    parts << QStringLiteral("hardware-accelerated GPU scheduling %1")
                 .arg(scheduling == 2 ? QStringLiteral("on") : scheduling == 1 ? QStringLiteral("off")
                                                                                : QString::number(scheduling));
  } else {
    parts << QStringLiteral("hardware-accelerated GPU scheduling not set");
  }
  const wchar_t* preferences = L"Software\\Microsoft\\DirectX\\UserGpuPreferences";
  const QString exe = QDir::toNativeSeparators(executablePath());
  const QString own = registryString(HKEY_CURRENT_USER, preferences, reinterpret_cast<const wchar_t*>(exe.utf16()));
  parts << QStringLiteral("mitcad.exe's graphics preference %1")
               .arg(own.isEmpty() ? QStringLiteral("not set") : QStringLiteral("\"%1\"").arg(own));
  const QString global = registryString(HKEY_CURRENT_USER, preferences, L"DirectXUserGlobalSettings");
  parts << QStringLiteral("DirectX global settings %1")
               .arg(global.isEmpty() ? QStringLiteral("not set") : QStringLiteral("\"%1\"").arg(global));
  return parts.join(QStringLiteral(", "));
}

// The OpenGL drivers loaded into the process (the vendor's installable
// client driver, Mesa's or Qt's software OpenGL), by file name.
QString glDriverModules() {
  const HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
  if (snapshot == INVALID_HANDLE_VALUE) {
    return QStringLiteral("unknown");
  }
  QStringList found;
  MODULEENTRY32W entry{};
  entry.dwSize = static_cast<DWORD>(sizeof(entry));
  for (BOOL more = Module32FirstW(snapshot, &entry); more != FALSE; more = Module32NextW(snapshot, &entry)) {
    const QString name = QString::fromWCharArray(entry.szModule).toLower();
    const bool intel = name.startsWith(QLatin1String("ig")) && name.contains(QLatin1String("icd"));
    if (intel || name.startsWith(QLatin1String("nvoglv")) || name.startsWith(QLatin1String("atio6axx")) ||
        name.startsWith(QLatin1String("atig6pxx")) || name == QLatin1String("libgallium_wgl.dll") ||
        name == QLatin1String("opengl32sw.dll") || name.startsWith(QLatin1String("dxgi")) ||
        name.startsWith(QLatin1String("d3d1"))) {
      found << name;
    }
  }
  CloseHandle(snapshot);
  found.removeDuplicates();
  return found.isEmpty() ? QStringLiteral("none") : found.join(QStringLiteral(", "));
}

// The pixel format of the window's device context, as the driver describes
// it: the one Qt's composition presents with.
QString pixelFormatText(HWND hwnd) {
  const HDC dc = GetDC(hwnd);
  if (dc == nullptr) {
    return QStringLiteral("no device context");
  }
  const int index = GetPixelFormat(dc);
  PIXELFORMATDESCRIPTOR descriptor{};
  const int described =
      index > 0 ? DescribePixelFormat(dc, index, static_cast<UINT>(sizeof(descriptor)), &descriptor) : 0;
  ReleaseDC(hwnd, dc);
  if (index <= 0) {
    return QStringLiteral("none set");
  }
  if (described == 0) {
    return QStringLiteral("%1 (not described)").arg(index);
  }
  QStringList flags;
  const DWORD bits = descriptor.dwFlags;
  flags << ((bits & PFD_DOUBLEBUFFER) != 0 ? QStringLiteral("double buffered") : QStringLiteral("single buffered"));
  if ((bits & PFD_SWAP_EXCHANGE) != 0) {
    flags << QStringLiteral("swap exchange");
  }
  if ((bits & PFD_SWAP_COPY) != 0) {
    flags << QStringLiteral("swap copy");
  }
  if ((bits & PFD_SUPPORT_COMPOSITION) != 0) {
    flags << QStringLiteral("composition");
  }
  const bool generic = (bits & PFD_GENERIC_FORMAT) != 0;
  const bool genericAccelerated = (bits & PFD_GENERIC_ACCELERATED) != 0;
  flags << (generic ? (genericAccelerated ? QStringLiteral("generic accelerated") : QStringLiteral("generic"))
                    : QStringLiteral("the driver's"));
  return QStringLiteral("%1: %2, colour %3, alpha %4, depth %5, stencil %6")
      .arg(index)
      .arg(flags.join(QStringLiteral(", ")))
      .arg(static_cast<int>(descriptor.cColorBits))
      .arg(static_cast<int>(descriptor.cAlphaBits))
      .arg(static_cast<int>(descriptor.cDepthBits))
      .arg(static_cast<int>(descriptor.cStencilBits));
}

QString exStyleText(LONG_PTR exStyle) {
  QStringList flags;
  if ((exStyle & WS_EX_LAYERED) != 0) {
    flags << QStringLiteral("layered");
  }
  if ((exStyle & WS_EX_TRANSPARENT) != 0) {
    flags << QStringLiteral("transparent");
  }
  if ((exStyle & WS_EX_NOREDIRECTIONBITMAP) != 0) {
    flags << QStringLiteral("no redirection bitmap");
  }
  if ((exStyle & WS_EX_COMPOSITED) != 0) {
    flags << QStringLiteral("composited");
  }
  if ((exStyle & WS_EX_TOOLWINDOW) != 0) {
    flags << QStringLiteral("tool window");
  }
  if ((exStyle & WS_EX_TOPMOST) != 0) {
    flags << QStringLiteral("topmost");
  }
  return flags.isEmpty() ? QStringLiteral("plain") : flags.join(QStringLiteral(" "));
}

bool cloaked(HWND hwnd) {
  DWORD value = 0;
  return SUCCEEDED(DwmGetWindowAttribute(hwnd, kDwmCloaked, &value, static_cast<DWORD>(sizeof(value)))) &&
         value != 0;
}

QString className(HWND hwnd) {
  wchar_t name[256] = {};
  const int length = GetClassNameW(hwnd, name, static_cast<int>(sizeof(name) / sizeof(name[0])));
  return QString::fromWCharArray(name, static_cast<qsizetype>(length > 0 ? length : 0));
}

// The process's other visible top-level windows that overlap `hwnd`.
struct OtherWindows {
  HWND own = nullptr;
  RECT area{};
  QStringList found;
};

BOOL CALLBACK collectOtherWindow(HWND hwnd, LPARAM data) {
  auto* other = reinterpret_cast<OtherWindows*>(data);
  DWORD process = 0;
  GetWindowThreadProcessId(hwnd, &process);
  if (hwnd == other->own || process != GetCurrentProcessId() || IsWindowVisible(hwnd) == FALSE) {
    return TRUE;
  }
  RECT rect{};
  RECT common{};
  if (GetWindowRect(hwnd, &rect) == FALSE || IntersectRect(&common, &rect, &other->area) == FALSE) {
    return TRUE;
  }
  if (other->found.size() < 8) {
    other->found << QStringLiteral("%1 %2 (%3%4)")
                        .arg(className(hwnd), rectText(rect), exStyleText(GetWindowLongPtrW(hwnd, GWL_EXSTYLE)),
                             cloaked(hwnd) ? QStringLiteral(", cloaked") : QString());
  }
  return TRUE;
}

QString surfaceTypeText(const QWindow* window) {
  if (window == nullptr) {
    return QStringLiteral("no QWindow");
  }
  switch (window->surfaceType()) {
  case QSurface::RasterSurface:
    return QStringLiteral("raster");
  case QSurface::OpenGLSurface:
    return QStringLiteral("OpenGL");
  case QSurface::Direct3DSurface:
    return QStringLiteral("Direct3D");
  default:
    break;
  }
  return QStringLiteral("other (%1)").arg(static_cast<int>(window->surfaceType()));
}

// The client area of `hwnd` as the screen shows it: what DWM composed,
// other windows over it included. Null when it cannot be read.
QImage screenImage(HWND hwnd, RECT& onScreen) {
  RECT client{};
  if (GetClientRect(hwnd, &client) == FALSE) {
    return {};
  }
  POINT origin{0, 0};
  ClientToScreen(hwnd, &origin);
  const int width = client.right - client.left;
  const int height = client.bottom - client.top;
  onScreen = RECT{origin.x, origin.y, origin.x + width, origin.y + height};
  if (width <= 0 || height <= 0) {
    return {};
  }
  const HDC screen = GetDC(nullptr);
  if (screen == nullptr) {
    return {};
  }
  const HDC memory = CreateCompatibleDC(screen);
  BITMAPINFO info{};
  info.bmiHeader.biSize = static_cast<DWORD>(sizeof(info.bmiHeader));
  info.bmiHeader.biWidth = width;
  info.bmiHeader.biHeight = -height; // top-down
  info.bmiHeader.biPlanes = 1;
  info.bmiHeader.biBitCount = 32;
  info.bmiHeader.biCompression = BI_RGB;
  void* bits = nullptr;
  const HBITMAP bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
  QImage image;
  if (memory != nullptr && bitmap != nullptr && bits != nullptr) {
    const HGDIOBJ old = SelectObject(memory, bitmap);
    if (BitBlt(memory, 0, 0, width, height, screen, origin.x, origin.y, SRCCOPY | CAPTUREBLT) != FALSE) {
      GdiFlush();
      image = QImage(static_cast<const uchar*>(bits), width, height, width * 4, QImage::Format_RGB32).copy();
    }
    SelectObject(memory, old);
  }
  if (bitmap != nullptr) {
    DeleteObject(bitmap);
  }
  if (memory != nullptr) {
    DeleteDC(memory);
  }
  ReleaseDC(nullptr, screen);
  return image;
}

QImage grid(const QImage& image) {
  return image.scaled(kGridWidth, kGridHeight, Qt::IgnoreAspectRatio, Qt::SmoothTransformation)
      .convertToFormat(QImage::Format_RGB32);
}

int channelDifference(QRgb a, QRgb b) {
  const int red = std::abs(qRed(a) - qRed(b));
  const int green = std::abs(qGreen(a) - qGreen(b));
  const int blue = std::abs(qBlue(a) - qBlue(b));
  return red > green ? (red > blue ? red : blue) : (green > blue ? green : blue);
}

// Whether the screen checks run: on by default, not in the UI tests (their
// windows are in no screen a user sees) unless MITCAD_DIAG_SCREEN_CHECK=1
// asks, never with MITCAD_DIAG_SCREEN_CHECK=0.
bool screenChecksOn() {
  const QByteArray value = qgetenv("MITCAD_DIAG_SCREEN_CHECK").trimmed();
  if (value == "0") {
    return false;
  }
  if (diagSwitch("SCREEN_CHECK")) {
    return true;
  }
  return qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") && qEnvironmentVariableIsEmpty("MITCAD_TEST_HEADLESS");
}

// The watch of one top-level window (watchWindow): a child of the window.
class PresentWatch : public QObject {
public:
  explicit PresentWatch(QWidget* top) : QObject(top), m_top(top) {
    setObjectName(QStringLiteral("mitcadPresentWatch"));
    m_stateTimer.setSingleShot(true);
    m_stateTimer.setInterval(kStateDelayMs);
    QObject::connect(&m_stateTimer, &QTimer::timeout, this, [this] { logState(m_stateReason); });
    m_checkTimer.setSingleShot(true);
    m_checkTimer.setInterval(kCheckDelayMs);
    QObject::connect(&m_checkTimer, &QTimer::timeout, this, [this] { runCheck(); });
    top->installEventFilter(this);
  }

  void addView(QOpenGLWidget* view) {
    if (view == nullptr) {
      return;
    }
    for (const QPointer<QOpenGLWidget>& known : m_views) {
      if (known == view) {
        return;
      }
    }
    m_views.emplace_back(view);
    QObject::connect(view, &QOpenGLWidget::frameSwapped, this, [this] {
      ++m_frames;
      m_lastFrame.start();
    });
  }

  void check(const QString& reason) {
    if (!m_checkReasons.contains(reason)) {
      m_checkReasons << reason;
    }
    m_checkTimer.start();
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched != m_top.data()) {
      return false;
    }
    switch (event->type()) {
    case QEvent::WinIdChange:
      noteState(QStringLiteral("after its native window changed"));
      break;
    // The check logs the state too.
    case QEvent::WindowStateChange:
      check(QStringLiteral("after a window state change"));
      break;
    case QEvent::Resize:
      check(QStringLiteral("after a resize"));
      break;
    // Other windows were in front at the last check (mitcad#7299).
    case QEvent::WindowActivate:
      if (m_lookAgain) {
        check(QStringLiteral("after the window came to the front"));
      }
      break;
    default:
      break;
    }
    return false;
  }

private:
  void noteState(const QString& reason) {
    m_stateReason = reason;
    m_stateTimer.start();
  }

  QString framesText() const {
    if (m_frames == 0) {
      return QStringLiteral("no frames swapped");
    }
    return QStringLiteral("frames swapped %1, the last %2 ms ago").arg(m_frames).arg(m_lastFrame.elapsed());
  }

  HWND nativeWindow() const {
    const HWND hwnd = m_top.isNull() ? nullptr : reinterpret_cast<HWND>(m_top->internalWinId());
    return hwnd != nullptr && IsWindow(hwnd) != FALSE ? hwnd : nullptr;
  }

  void logState(const QString& reason) {
    const HWND hwnd = nativeWindow();
    if (hwnd == nullptr) {
      qInfo().noquote() << QStringLiteral("Present state %1: no native window").arg(reason);
      return;
    }
    const auto handle = reinterpret_cast<quintptr>(hwnd);
    QString made = QStringLiteral("the same");
    if (m_hwnd == 0) {
      made = QStringLiteral("the first");
    } else if (m_hwnd != handle) {
      made = QStringLiteral("made again (was %1)").arg(hexText(m_hwnd));
    }
    m_hwnd = handle;
    RECT client{};
    GetClientRect(hwnd, &client);
    RECT frame{};
    GetWindowRect(hwnd, &frame);
    QStringList shown;
    shown << (IsWindowVisible(hwnd) != FALSE ? QStringLiteral("visible") : QStringLiteral("hidden"));
    if (IsZoomed(hwnd) != FALSE) {
      shown << QStringLiteral("maximized");
    }
    if (IsIconic(hwnd) != FALSE) {
      shown << QStringLiteral("minimized");
    }
    if (cloaked(hwnd)) {
      shown << QStringLiteral("cloaked by DWM");
    }
    if (GetForegroundWindow() == hwnd) {
      shown << QStringLiteral("foreground");
    }
    OtherWindows others;
    others.own = hwnd;
    others.area = frame;
    EnumWindows(collectOtherWindow, reinterpret_cast<LPARAM>(&others));
    const QWindow* window = m_top->windowHandle();
    QString line =
        QStringLiteral("Present state %1: native window %2, %3, class %4, %5, client %6x%7, frame %8; styles %9; "
                       "pixel format %10; Qt surface %11, exposed %12; %13; other visible windows of MitCad over "
                       "it: %14")
            .arg(reason, hexText(handle), made, className(hwnd), shown.join(QStringLiteral(" ")))
            .arg(client.right - client.left)
            .arg(client.bottom - client.top)
            .arg(rectText(frame), exStyleText(GetWindowLongPtrW(hwnd, GWL_EXSTYLE)), pixelFormatText(hwnd),
                 surfaceTypeText(window),
                 window != nullptr && window->isExposed() ? QStringLiteral("yes") : QStringLiteral("no"),
                 framesText(),
                 others.found.isEmpty() ? QStringLiteral("none") : others.found.join(QStringLiteral("; ")));
    if (!m_modulesLogged && m_frames > 0) {
      // The OpenGL driver is loaded with the first context.
      m_modulesLogged = true;
      line += QStringLiteral("; opengl32.dll %1, drivers loaded: %2")
                  .arg(QDir::toNativeSeparators(moduleFile(L"opengl32.dll")), glDriverModules());
    }
    qInfo().noquote() << line;
  }

  void runCheck() {
    const QStringList reasons = m_checkReasons;
    m_checkReasons.clear();
    const QString reason = reasons.join(QStringLiteral(", "));
    logState(reason);
    const HWND hwnd = nativeWindow();
    if (hwnd == nullptr || !screenChecksOn()) {
      return;
    }
    if (IsIconic(hwnd) != FALSE || IsWindowVisible(hwnd) == FALSE) {
      qInfo().noquote() << QStringLiteral("Screen check %1: not shown (minimized or hidden)").arg(reason);
      return;
    }
    // The screen first: the window's own image draws the 3D view again.
    RECT onScreen{};
    const QImage screen = screenImage(hwnd, onScreen);
    if (screen.isNull()) {
      qInfo().noquote() << QStringLiteral("Screen check %1: the screen could not be read").arg(reason);
      return;
    }
    // Points of the client area where the window itself is on top, or
    // another window of MitCad.
    ScreenFindings findings;
    const LONG width = onScreen.right - onScreen.left;
    const LONG height = onScreen.bottom - onScreen.top;
    for (LONG row = 1; row <= 3; ++row) {
      for (LONG column = 1; column <= 5; ++column) {
        const POINT at{onScreen.left + width * column / 6, onScreen.top + height * row / 4};
        const HWND found = WindowFromPoint(at);
        ++findings.points;
        if (found == nullptr) {
          continue;
        }
        if (GetAncestor(found, GA_ROOT) == hwnd) {
          ++findings.ours;
          continue;
        }
        DWORD process = 0;
        GetWindowThreadProcessId(found, &process);
        if (process == GetCurrentProcessId()) {
          ++findings.mitcads;
        }
      }
    }
    const QImage own = m_top->grab().toImage();
    const QImage screenGrid = grid(screen);
    const QImage ownGrid = own.isNull() ? QImage() : grid(own);
    int differing = 0;
    int white = 0;
    int black = 0;
    long long total = 0;
    std::uint64_t hash = 1469598103934665603ULL; // FNV-1a
    for (int y = 0; y < kGridHeight; ++y) {
      for (int x = 0; x < kGridWidth; ++x) {
        const QRgb shown = screenGrid.pixel(x, y);
        if (qRed(shown) >= 240 && qGreen(shown) >= 240 && qBlue(shown) >= 240) {
          ++white;
        } else if (qRed(shown) <= 15 && qGreen(shown) <= 15 && qBlue(shown) <= 15) {
          ++black;
        }
        hash = (hash ^ static_cast<std::uint64_t>((shown >> 4) & 0x0f0f0fU)) * 1099511628211ULL;
        if (!ownGrid.isNull()) {
          const int difference = channelDifference(shown, ownGrid.pixel(x, y));
          total += difference;
          if (difference > kCellDifference) {
            ++differing;
          }
        }
      }
    }
    constexpr int cells = kGridWidth * kGridHeight;
    const int differingPercent = differing * 100 / cells;
    findings.ownImage = !ownGrid.isNull();
    findings.differingPercent = differingPercent;
    const ScreenVerdict verdict = screenVerdict(findings);
    m_lookAgain = verdict.lookAgain;
    QString changed = QStringLiteral("first check");
    if (m_hashed) {
      changed = hash != m_lastHash ? QStringLiteral("yes") : QStringLiteral("no");
    }
    m_hashed = true;
    m_lastHash = hash;
    qInfo().noquote()
        << QStringLiteral("Screen check %1: %2; client %3 on the screen, the window's own image %4x%5; %6% of the "
                          "grid differs from it (mean difference %7 of 255); the screen white %8%, black %9%; changed "
                          "since the last check: %10; %11")
               .arg(reason, verdict.text, rectText(onScreen))
               .arg(own.width())
               .arg(own.height())
               .arg(differingPercent)
               .arg(QString::number(static_cast<double>(total) / cells, 'f', 1))
               .arg(white * 100 / cells)
               .arg(black * 100 / cells)
               .arg(changed, framesText());
    saveImages(screen, own);
  }

  // MITCAD_DIAG_SCREEN_IMAGES=<folder>: both images, for a report.
  void saveImages(const QImage& screen, const QImage& own) {
    const QString folder = qEnvironmentVariable("MITCAD_DIAG_SCREEN_IMAGES");
    if (folder.isEmpty() || !QDir(folder).exists()) {
      return;
    }
    ++m_saved;
    const QString stem = QDir(folder).filePath(QStringLiteral("mitcad-present-%1").arg(m_saved));
    const bool saved = screen.save(stem + QStringLiteral("-screen.png")) &&
                       (own.isNull() || own.save(stem + QStringLiteral("-window.png")));
    qInfo().noquote() << QStringLiteral("Screen check images: %1-screen.png and -window.png %2")
                             .arg(QDir::toNativeSeparators(stem),
                                  saved ? QStringLiteral("saved") : QStringLiteral("not saved"));
  }

  QPointer<QWidget> m_top;
  std::vector<QPointer<QOpenGLWidget>> m_views;
  quintptr m_hwnd = 0;
  int m_frames = 0;
  QElapsedTimer m_lastFrame;
  QString m_stateReason;
  QTimer m_stateTimer;
  QStringList m_checkReasons;
  QTimer m_checkTimer;
  // The last check was "unknown" for the windows in front.
  bool m_lookAgain = false;
  bool m_hashed = false;
  std::uint64_t m_lastHash = 0;
  bool m_modulesLogged = false;
  int m_saved = 0;
};

PresentWatch* watchOf(QWidget* topLevel) {
  if (topLevel == nullptr) {
    return nullptr;
  }
  const QObjectList& children = topLevel->children();
  for (QObject* child : children) {
    if (auto* watch = dynamic_cast<PresentWatch*>(child)) {
      return watch;
    }
  }
  return new PresentWatch(topLevel);
}

} // namespace

QStringList startLines() {
  return {QStringLiteral("Present diagnostics: switches %1; executable exports %2")
              .arg(switchesText(), exportsText()),
          QStringLiteral("Present diagnostics: Windows graphics settings: %1").arg(graphicsSettingsText())};
}

void watchWindow(QWidget* topLevel, QOpenGLWidget* view) {
  if (PresentWatch* watch = watchOf(topLevel)) {
    watch->addView(view);
  }
}

void checkScreen(QWidget* topLevel, const QString& reason) {
  if (topLevel == nullptr) {
    return;
  }
  if (PresentWatch* watch = watchOf(topLevel->window())) {
    watch->check(reason);
  }
}

} // namespace mitcad::present
