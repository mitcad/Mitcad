// SPDX-License-Identifier: MIT
#include "SimulationPreferences.hpp"

#include <QLatin1String>
#include <QSettings>

namespace mitcad::simulate {

namespace {

const char* const kGpuSetting = "simulate/gpu";

} // namespace

bool gpuAllowed() { return QSettings().value(QLatin1String(kGpuSetting), true).toBool(); }

void setGpuAllowed(bool on) {
  if (on == gpuAllowed()) {
    return;
  }
  QSettings().setValue(QLatin1String(kGpuSetting), on);
}

} // namespace mitcad::simulate
