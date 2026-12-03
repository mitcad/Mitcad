// SPDX-License-Identifier: MIT
#pragma once

// The automatic updates' platform names (docs/updates.md): the release
// manifest lists one asset per platform, and a build installs the asset of
// its own operating system and CPU architecture. Plain Qt Core, header only,
// so that the mapping is tested on every machine (app/tests/update_offer.cpp).

#include <QString>
#include <QSysInfo>

namespace mitcad {

// The manifest's platform of an operating system ("windows", "linux",
// "macos") and a CPU architecture in QSysInfo::buildCpuArchitecture()'s
// terms ("x86_64", "arm64"): "windows-x64", "linux-x64", "linux-arm64",
// "macos-arm64" (Apple Silicon) or "macos-x64" (Intel Macs, mitcad#2994);
// empty for a combination no release builds (announce only).
inline QString updatePlatform(const QString& system, const QString& cpu) {
  const bool x64 = cpu == QLatin1String("x86_64");
  const bool arm64 = cpu == QLatin1String("arm64");
  if (system == QLatin1String("windows") && x64) {
    return QStringLiteral("windows-x64");
  }
  if ((system == QLatin1String("linux") || system == QLatin1String("macos")) && (x64 || arm64)) {
    return system + (x64 ? QStringLiteral("-x64") : QStringLiteral("-arm64"));
  }
  return QString();
}

// The operating system this build is for, in updatePlatform()'s terms.
inline QString updateBuildSystem() {
#if defined(_WIN32)
  return QStringLiteral("windows");
#elif defined(__APPLE__)
  return QStringLiteral("macos");
#elif defined(__linux__)
  return QStringLiteral("linux");
#else
  return QString();
#endif
}

// This build's platform: its operating system and the architecture it was
// compiled for (not the machine's: an Intel build under Rosetta stays
// "macos-x64" and updates to the Intel asset).
inline QString updateBuildPlatform() {
  return updatePlatform(updateBuildSystem(), QSysInfo::buildCpuArchitecture());
}

} // namespace mitcad
