// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>

namespace mitcad {

struct SiAppDeviceEvent {
  enum class Kind { Other, Motion, Rest, Buttons, ButtonDown, ButtonUp, DeviceChange };
  Kind kind = Kind::Other;
  std::array<int, 6> axes{};
  std::uint32_t buttons = 0;
  int button = -1;
};

// The SiApp message begins with a 32-bit type. In the motion payload, the
// four button words precede the six 32-bit axes. Hardware button events
// put the one-based button number at the beginning of their payload.
inline SiAppDeviceEvent parseSiAppDeviceEvent(const std::byte* data, std::size_t length) {
  if (!data || length < 4) {
    return {};
  }
  const auto word = [data](std::size_t offset) {
    std::uint32_t value{};
    std::memcpy(&value, data + offset, sizeof(value));
    return value;
  };
  SiAppDeviceEvent result;
  switch (word(0)) {
  case 1:
    if (length >= 12) {
      result.kind = SiAppDeviceEvent::Kind::Buttons;
      result.buttons = word(8);
    }
    break;
  case 2:
    if (length >= 44) {
      result.kind = SiAppDeviceEvent::Kind::Motion;
      for (std::size_t axis = 0; axis < result.axes.size(); ++axis) {
        std::int32_t value{};
        std::memcpy(&value, data + 20 + axis * sizeof(value), sizeof(value));
        result.axes[axis] = std::clamp(value, std::int32_t{-32768}, std::int32_t{32767});
      }
    }
    break;
  case 4:
    result.kind = SiAppDeviceEvent::Kind::Rest;
    break;
  case 12:
  case 13:
    if (length >= 8) {
      const auto button = word(4);
      if (button >= 1 && button <= 32) {
        result.kind = word(0) == 12 ? SiAppDeviceEvent::Kind::ButtonDown : SiAppDeviceEvent::Kind::ButtonUp;
        result.button = static_cast<int>(button) - 1;
      }
    }
    break;
  case 14:
    result.kind = SiAppDeviceEvent::Kind::DeviceChange;
    break;
  default:
    break;
  }
  return result;
}

// In X11's 16-bit ClientMessage, six signed axes start at word two.
inline std::array<int, 6> magellanMotion(const std::array<std::uint16_t, 10>& words) {
  std::array<int, 6> axes{};
  for (std::size_t axis = 0; axis < axes.size(); ++axis) {
    std::int16_t value{};
    std::memcpy(&value, &words[axis + 2], sizeof(value));
    axes[axis] = value;
  }
  return axes;
}

// The vendor driver's own axis filters (mitcad#5095, GitHub
// mitcad/Mitcad#1689). The driver keeps settings of its own for each
// application, among them Dominant: with it on, the driver sends only the
// axis deflected most, so the view moved along one axis at a time (a tilt
// or a spin or a roll, never a blend) whatever the 3D Mouse tab's
// Dominant axis only and Ignore weaker axes said. MitCad filters the axes
// itself (view/SpaceMouseNavigation.hpp), so its driver clients ask the
// driver for every axis and no dominant one once they are connected.

// SiApp (Windows): SiSyncSetFilter's filters and their values, as the
// driver's SDK numbers them (siSync.h).
enum class SiSyncFilter : int { Translations = 1, Rotations = 2, Dominant = 3 };
enum class SiSyncFilterValue : int { Off = 0, On = 1, InBetween = 2 };

struct SiSyncFilterSetting {
  SiSyncFilter filter = SiSyncFilter::Dominant;
  SiSyncFilterValue value = SiSyncFilterValue::Off;
};

// What the Windows client sets: Dominant off. The driver's Translations
// and Rotations stay as its own keys set them (a key assigned to the
// driver's rotation toggle keeps working).
inline std::array<SiSyncFilterSetting, 1> spaceMouseSiAppFilters() {
  return {{{SiSyncFilter::Dominant, SiSyncFilterValue::Off}}};
}

// The 3DxWare client framework (macOS): ConnexionClientControl's message
// that sets the client's feature switches ('3dss'), and its switches.
constexpr std::uint32_t kConnexionCtlSetSwitches = 0x33647373;
constexpr std::uint32_t kConnexionSwitchDominant = 0x0002;
constexpr std::uint32_t kConnexionSwitchEnableAll = 0x00FC; // the six axes

// What the macOS client sets: the six axes on and Dominant off. The client
// takes the device over, so no driver key toggles the axes meanwhile.
inline std::uint32_t spaceMouseConnexionSwitches() {
  return kConnexionSwitchEnableAll & ~kConnexionSwitchDominant;
}

// Whether a driver client could not turn the driver's Dominant off (an
// older runtime without the call, or the call refused): Preferences' 3D
// Mouse tab then says to turn it off in the driver's settings. Set by the
// 3DxWare backends, cleared by the next one that succeeds.
inline bool& spaceMouseDriverDominantKept() {
  static bool kept = false;
  return kept;
}

} // namespace mitcad
