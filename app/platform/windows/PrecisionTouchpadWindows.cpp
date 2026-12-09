// SPDX-License-Identifier: MIT
// The three-finger scroll on Windows (mitcad#3624, GitHub
// mitcad/Mitcad#1084): a precision touchpad's HID reports through Raw
// Input. A message-only window of its own registers for the touchpad's
// top-level collection (digitizer page 0x0D, usage 0x05) with
// RIDEV_INPUTSINK, as the 3D mouse's Raw Input does
// (SpaceMouseWindows.cpp), and its window procedure reads the reports as
// Qt's event loop dispatches them; input counts only while MitCad is the
// foreground application (RIM_INPUT). Each report is decoded with the HID
// parser (HidP_*): the contact count, and per finger collection (a link
// collection with X and Y) the tip switch, the contact identifier and X
// and Y, scaled to millimeters by the collection's physical extent. The
// frames and the slide are PrecisionTouchpadReports.hpp's, testable without
// a touchpad. Registering changes nothing for the system: the pointer, the
// two-finger scroll and the pinch reach Qt as before, and Windows' own
// gestures stay Windows' (the view takes a slide only while they are set
// to Nothing: OcctViewer, currentThreeFingerScrollOffer).
//
// The debug log: a touchpad's finger collections and scale at its first
// report ("Touchpad: ...").

// windows.h before every other header (OCCT's Standard_Macro.hxx, should one
// come in, defines NOGDI and NOUSER).
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <hidsdi.h>
#include <hidpi.h>

#include "../PrecisionTouchpad.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <map>
#include <utility>
#include <vector>

#include <QDebug>
#include <QElapsedTimer>
#include <QString>

namespace mitcad {
namespace {

constexpr USHORT kDigitizerPage = 0x0D;
constexpr USHORT kTouchPad = 0x05;
constexpr USAGE kTipSwitch = 0x42;
constexpr USAGE kContactIdentifier = 0x51;
constexpr USAGE kContactCount = 0x54;
constexpr USAGE kGenericDesktopPage = 0x01;
constexpr USAGE kUsageX = 0x30;
constexpr USAGE kUsageY = 0x31;
constexpr wchar_t kWindowClass[] = L"MitcadPrecisionTouchpad";
// When the descriptor gives no physical extent: a touchpad about 100 mm wide.
constexpr double kAssumedWidthMillimeters = 100.0;
constexpr qint64 kStateMilliseconds = 2000;

// The default mapping's two-finger pan (mitcad#3794): the frames' finger
// counts and the wheel messages' questions on one steady clock.
TwoFingerScrollWatch& twoFingerWatch() {
  static TwoFingerScrollWatch watch;
  return watch;
}

long long touchpadClock() {
  static QElapsedTimer clock;
  if (!clock.isValid()) {
    clock.start();
  }
  return static_cast<long long>(clock.elapsed());
}

bool isTouchpad(HANDLE device) {
  RID_DEVICE_INFO info{};
  info.cbSize = sizeof(info);
  UINT size = sizeof(info);
  if (GetRawInputDeviceInfoW(device, RIDI_DEVICEINFO, &info, &size) == static_cast<UINT>(-1) ||
      info.dwType != RIM_TYPEHID) {
    return false;
  }
  return info.hid.usUsagePage == kDigitizerPage && info.hid.usUsage == kTouchPad;
}

bool anyTouchpad() {
  UINT count = 0;
  if (GetRawInputDeviceList(nullptr, &count, static_cast<UINT>(sizeof(RAWINPUTDEVICELIST))) != 0 || count == 0) {
    return false;
  }
  std::vector<RAWINPUTDEVICELIST> list(count);
  const UINT listed = GetRawInputDeviceList(list.data(), &count, static_cast<UINT>(sizeof(RAWINPUTDEVICELIST)));
  if (listed == static_cast<UINT>(-1)) {
    return false;
  }
  for (UINT index = 0; index < listed; ++index) {
    if (list[index].dwType == RIM_TYPEHID && isTouchpad(list[index].hDevice)) {
      return true;
    }
  }
  return false;
}

bool swipesOffInRegistry() {
  DWORD value = 0;
  DWORD size = sizeof(value);
  const LSTATUS status =
      RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\PrecisionTouchPad",
                   L"ThreeFingerSlideEnabled", RRF_RT_REG_DWORD, nullptr, &value, &size);
  return status == ERROR_SUCCESS && value == 0;
}

// A value read at most every kStateMilliseconds (Preferences' guide asks
// at every paint).
struct CachedFlag {
  QElapsedTimer age;
  bool value = false;
  template <typename Read>
  bool get(Read read) {
    if (!age.isValid() || age.elapsed() >= kStateMilliseconds) {
      value = read();
      age.start();
    }
    return value;
  }
};

// Where a touchpad's report puts one finger: its link collection and the
// scale of its X and Y.
struct FingerSlot {
  USHORT link = 0;
  long xMin = 0;
  long yMin = 0;
  double xMillimeters = 0.0; // per logical unit
  double yMillimeters = 0.0;
};

// A touchpad's report layout from its report descriptor.
struct TouchpadLayout {
  std::vector<std::uint64_t> preparsed; // HIDP_PREPARSED_DATA, 8-byte aligned
  std::vector<FingerSlot> fingers;
  bool hasCount = false;
  USHORT countLink = 0;
  ULONG usageListLength = 0;
  bool usable = false;

  PHIDP_PREPARSED_DATA data() { return reinterpret_cast<PHIDP_PREPARSED_DATA>(preparsed.data()); }
};

bool covers(const HIDP_VALUE_CAPS& value, USAGE page, USAGE usage) {
  if (value.UsagePage != page) {
    return false;
  }
  const USAGE first = value.IsRange ? value.Range.UsageMin : value.NotRange.Usage;
  const USAGE last = value.IsRange ? value.Range.UsageMax : value.NotRange.Usage;
  return first <= usage && usage <= last;
}

double scaleOf(const HIDP_VALUE_CAPS& value) {
  return touchpadMillimetersPerUnit(value.LogicalMin, value.LogicalMax, value.PhysicalMin, value.PhysicalMax,
                                    value.Units, value.UnitsExp);
}

TouchpadLayout layoutOf(HANDLE device) {
  TouchpadLayout layout;
  UINT size = 0;
  if (GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, nullptr, &size) != 0 || size == 0) {
    return layout;
  }
  layout.preparsed.assign((static_cast<std::size_t>(size) + 7) / 8, 0);
  if (GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, layout.preparsed.data(), &size) == static_cast<UINT>(-1)) {
    return layout;
  }
  HIDP_CAPS caps{};
  if (HidP_GetCaps(layout.data(), &caps) != HIDP_STATUS_SUCCESS || caps.NumberInputValueCaps == 0) {
    return layout;
  }
  USHORT count = caps.NumberInputValueCaps;
  std::vector<HIDP_VALUE_CAPS> values(count);
  if (HidP_GetValueCaps(HidP_Input, values.data(), &count, layout.data()) != HIDP_STATUS_SUCCESS) {
    return layout;
  }
  values.resize(std::min<std::size_t>(count, values.size()));
  // Per link collection: its X, its Y and whether it has a contact id.
  struct Seen {
    const HIDP_VALUE_CAPS* x = nullptr;
    const HIDP_VALUE_CAPS* y = nullptr;
    bool id = false;
  };
  std::map<USHORT, Seen> links;
  for (const HIDP_VALUE_CAPS& value : values) {
    if (covers(value, kGenericDesktopPage, kUsageX)) {
      links[value.LinkCollection].x = &value;
    } else if (covers(value, kGenericDesktopPage, kUsageY)) {
      links[value.LinkCollection].y = &value;
    } else if (covers(value, kDigitizerPage, kContactIdentifier)) {
      links[value.LinkCollection].id = true;
    } else if (covers(value, kDigitizerPage, kContactCount)) {
      layout.hasCount = true;
      layout.countLink = value.LinkCollection;
    }
  }
  for (const auto& [link, seen] : links) {
    if (!seen.x || !seen.y || !seen.id) {
      continue;
    }
    FingerSlot slot;
    slot.link = link;
    slot.xMin = seen.x->LogicalMin;
    slot.yMin = seen.y->LogicalMin;
    slot.xMillimeters = scaleOf(*seen.x);
    slot.yMillimeters = scaleOf(*seen.y);
    if (slot.xMillimeters <= 0.0 && seen.x->LogicalMax > seen.x->LogicalMin) {
      slot.xMillimeters = kAssumedWidthMillimeters / static_cast<double>(seen.x->LogicalMax - seen.x->LogicalMin);
    }
    if (slot.yMillimeters <= 0.0) {
      slot.yMillimeters = slot.xMillimeters; // square units
    }
    layout.fingers.push_back(slot);
  }
  layout.usageListLength = HidP_MaxUsageListLength(HidP_Input, kDigitizerPage, layout.data());
  layout.usable = layout.hasCount && !layout.fingers.empty() && layout.fingers.front().xMillimeters > 0.0;
  return layout;
}

// One input report decoded: its contact count and its finger slots that the
// report carries (a slot of another report id is left out).
TouchpadReport decode(TouchpadLayout& layout, std::uint8_t* data, ULONG length) {
  TouchpadReport report;
  auto* bytes = reinterpret_cast<PCHAR>(data);
  ULONG value = 0;
  if (HidP_GetUsageValue(HidP_Input, kDigitizerPage, layout.countLink, kContactCount, &value, layout.data(), bytes,
                         length) == HIDP_STATUS_SUCCESS) {
    report.contactCount = static_cast<int>(std::min<ULONG>(value, 64));
  }
  std::vector<USAGE> usages(std::max<ULONG>(layout.usageListLength, 1));
  for (const FingerSlot& slot : layout.fingers) {
    ULONG x = 0;
    ULONG y = 0;
    ULONG id = 0;
    if (HidP_GetUsageValue(HidP_Input, kGenericDesktopPage, slot.link, kUsageX, &x, layout.data(), bytes, length) !=
            HIDP_STATUS_SUCCESS ||
        HidP_GetUsageValue(HidP_Input, kGenericDesktopPage, slot.link, kUsageY, &y, layout.data(), bytes, length) !=
            HIDP_STATUS_SUCCESS ||
        HidP_GetUsageValue(HidP_Input, kDigitizerPage, slot.link, kContactIdentifier, &id, layout.data(), bytes,
                           length) != HIDP_STATUS_SUCCESS) {
      continue;
    }
    TouchpadContact contact;
    contact.id = static_cast<int>(id);
    contact.x = (static_cast<double>(x) - static_cast<double>(slot.xMin)) * slot.xMillimeters;
    contact.y = (static_cast<double>(y) - static_cast<double>(slot.yMin)) * slot.yMillimeters;
    ULONG count = static_cast<ULONG>(usages.size());
    if (HidP_GetUsages(HidP_Input, kDigitizerPage, slot.link, usages.data(), &count, layout.data(), bytes, length) ==
        HIDP_STATUS_SUCCESS) {
      contact.tip = std::find(usages.begin(), usages.begin() + static_cast<std::ptrdiff_t>(count), kTipSwitch) !=
                    usages.begin() + static_cast<std::ptrdiff_t>(count);
    }
    report.contacts.push_back(contact);
  }
  return report;
}

class TouchpadInput {
public:
  explicit TouchpadInput(std::function<void(const ThreeFingerStep&)> step) : m_step(std::move(step)) {}

  ~TouchpadInput() {
    if (m_registered) {
      RAWINPUTDEVICE device{kDigitizerPage, kTouchPad, RIDEV_REMOVE, nullptr};
      RegisterRawInputDevices(&device, 1, static_cast<UINT>(sizeof(device)));
    }
    if (m_window != nullptr) {
      SetWindowLongPtrW(m_window, GWLP_USERDATA, 0);
      DestroyWindow(m_window);
    }
  }

  TouchpadInput(const TouchpadInput&) = delete;
  TouchpadInput& operator=(const TouchpadInput&) = delete;

  bool start() {
    const HINSTANCE instance = GetModuleHandleW(nullptr);
    WNDCLASSEXW windowClass{};
    windowClass.cbSize = sizeof(windowClass);
    windowClass.lpfnWndProc = &TouchpadInput::windowProcedure;
    windowClass.hInstance = instance;
    windowClass.lpszClassName = kWindowClass;
    if (RegisterClassExW(&windowClass) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS) {
      qWarning().noquote() << QStringLiteral("Touchpad: Raw Input's window class failed (%1)").arg(GetLastError());
      return false;
    }
    m_window = CreateWindowExW(0, kWindowClass, L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, instance, nullptr);
    if (m_window == nullptr) {
      qWarning().noquote() << QStringLiteral("Touchpad: Raw Input's window failed (%1)").arg(GetLastError());
      return false;
    }
    SetWindowLongPtrW(m_window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(this));
    RAWINPUTDEVICE wanted{kDigitizerPage, kTouchPad, RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, m_window};
    if (!RegisterRawInputDevices(&wanted, 1, static_cast<UINT>(sizeof(wanted)))) {
      qWarning().noquote() << QStringLiteral("Touchpad: Raw Input's registration failed (%1)").arg(GetLastError());
      return false;
    }
    m_registered = true;
    return true;
  }

private:
  struct State {
    TouchpadLayout layout;
    bool described = false;
    TouchpadFrameAssembler frames;
  };

  static LRESULT CALLBACK windowProcedure(HWND window, UINT message, WPARAM wParam, LPARAM lParam) {
    auto* input = reinterpret_cast<TouchpadInput*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (input != nullptr) {
      if (message == WM_INPUT) {
        input->read(wParam, reinterpret_cast<HRAWINPUT>(lParam));
      } else if (message == WM_INPUT_DEVICE_CHANGE && wParam == GIDC_REMOVAL) {
        input->removed(reinterpret_cast<HANDLE>(lParam));
      }
    }
    // WM_INPUT's clean-up is DefWindowProc's.
    return DefWindowProcW(window, message, wParam, lParam);
  }

  void read(WPARAM code, HRAWINPUT handle) {
    UINT size = 0;
    if (GetRawInputData(handle, RID_INPUT, nullptr, &size, static_cast<UINT>(sizeof(RAWINPUTHEADER))) != 0 ||
        size < sizeof(RAWINPUTHEADER)) {
      return;
    }
    // RAWINPUT wants 8-byte alignment on 64-bit Windows.
    m_buffer.assign((static_cast<std::size_t>(size) + 7) / 8, 0);
    if (GetRawInputData(handle, RID_INPUT, m_buffer.data(), &size, static_cast<UINT>(sizeof(RAWINPUTHEADER))) ==
        static_cast<UINT>(-1)) {
      return;
    }
    auto* raw = reinterpret_cast<RAWINPUT*>(m_buffer.data());
    if (raw->header.dwType != RIM_TYPEHID) {
      return;
    }
    auto* base = reinterpret_cast<std::uint8_t*>(m_buffer.data());
    auto* reports = reinterpret_cast<std::uint8_t*>(raw->data.hid.bRawData);
    const std::size_t reportSize = raw->data.hid.dwSizeHid;
    const std::size_t reportCount = raw->data.hid.dwCount;
    if (reportSize == 0 || static_cast<std::size_t>(reports - base) + reportSize * reportCount > size) {
      return;
    }
    const HANDLE source = raw->header.hDevice;
    State& state = m_states[source];
    if (!state.described) {
      state.described = true;
      state.layout = layoutOf(source);
      describe(state.layout);
    }
    if (!state.layout.usable) {
      return;
    }
    // Another application is in front: a slide under way ends, and the
    // reports move nothing.
    if (GET_RAWINPUT_CODE_WPARAM(code) != RIM_INPUT) {
      state.frames.reset();
      feed(source, {});
      return;
    }
    for (std::size_t index = 0; index < reportCount; ++index) {
      const TouchpadReport report =
          decode(state.layout, reports + index * reportSize, static_cast<ULONG>(reportSize));
      std::vector<TouchpadContact> frame;
      if (state.frames.add(report, frame)) {
        feed(source, frame);
      }
    }
  }

  // A frame of one touchpad: the slide follows the touchpad it began on.
  void feed(HANDLE source, const std::vector<TouchpadContact>& frame) {
    // Two fingers down tell the wheel messages of their scroll from a mouse
    // wheel's (mitcad#3794), whichever touchpad they are on.
    twoFingerWatch().frame(touchpadFingersDown(frame), touchpadClock());
    if (m_tracker.sliding() && source != m_slidingOn) {
      return;
    }
    const ThreeFingerStep step = m_tracker.frame(frame);
    if (step.kind == ThreeFingerStep::Kind::Begin) {
      m_slidingOn = source;
    }
    if (step.kind != ThreeFingerStep::Kind::None && m_step) {
      m_step(step);
    }
  }

  void removed(HANDLE device) {
    if (m_tracker.sliding() && device == m_slidingOn) {
      feed(device, {});
    }
    m_states.erase(device);
  }

  static void describe(const TouchpadLayout& layout) {
    if (!layout.usable) {
      qDebug().noquote() << QStringLiteral("Touchpad: a precision touchpad whose reports give no contacts with "
                                           "positions (%1 finger collection(s), contact count %2)")
                                .arg(static_cast<qulonglong>(layout.fingers.size()))
                                .arg(layout.hasCount ? QStringLiteral("present") : QStringLiteral("missing"));
      return;
    }
    qDebug().noquote() << QStringLiteral("Touchpad: a precision touchpad with %1 finger collection(s), %2 mm per "
                                         "unit across and %3 mm down")
                              .arg(static_cast<qulonglong>(layout.fingers.size()))
                              .arg(layout.fingers.front().xMillimeters, 0, 'g', 4)
                              .arg(layout.fingers.front().yMillimeters, 0, 'g', 4);
  }

  std::function<void(const ThreeFingerStep&)> m_step;
  HWND m_window = nullptr;
  bool m_registered = false;
  std::map<HANDLE, State> m_states;
  std::vector<std::uint64_t> m_buffer;
  ThreeFingerTracker m_tracker;
  HANDLE m_slidingOn = nullptr;
};

} // namespace

bool precisionTouchpadPresent() {
  static CachedFlag present;
  return present.get(&anyTouchpad);
}

bool systemThreeFingerSwipesOff() {
  static CachedFlag off;
  return off.get(&swipesOffInRegistry);
}

void startPrecisionTouchpadInput(std::function<void(const ThreeFingerStep&)> step) {
  // The process's one registration for the touchpad's collection (Windows
  // keeps one Raw Input target per collection and process); it lives as
  // long as the process.
  static TouchpadInput* input = nullptr;
  if (input != nullptr) {
    return;
  }
  input = new TouchpadInput(std::move(step));
  if (!input->start()) {
    qDebug().noquote() << QStringLiteral("Touchpad: three-finger scroll not available (Raw Input not started)");
  }
}

bool precisionTouchpadTwoFingerScroll() { return twoFingerWatch().wheel(touchpadClock()); }

} // namespace mitcad
