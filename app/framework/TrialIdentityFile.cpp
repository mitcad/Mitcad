// SPDX-License-Identifier: MIT
#include "TrialIdentityFile.hpp"

#include <cstdint>
#include <exception>
#include <optional>
#include <string>
#include <vector>

#include <QDir>
#include <QFile>
#include <QFileInfo>

#ifdef _WIN32
#include <windows.h>
#endif

#include "TrialIdentity.hpp"
#include "mitcad_bridge/appinfo.h"

// The CMake options MITCAD_TRIAL_IDENTITY and MITCAD_UPDATE_TEST_HOOKS.
#ifndef MITCAD_TRIAL_IDENTITY
#define MITCAD_TRIAL_IDENTITY 1
#endif
#ifndef MITCAD_UPDATE_TEST_HOOKS
#define MITCAD_UPDATE_TEST_HOOKS 0
#endif

namespace mitcad {
namespace {

// More than any identity file has (core/appinfo refuses it by its size).
constexpr qint64 kMostRead = 64 * 1024;

QString text(const rust::String& value) {
  return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

// The running program's folder, without an application object. "" when the
// system does not say.
QString programFolder() {
#if defined(_WIN32)
  std::vector<wchar_t> path(MAX_PATH);
  for (;;) {
    const DWORD length = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (length == 0) {
      return QString();
    }
    if (length < path.size()) {
      return QFileInfo(QString::fromWCharArray(path.data(), static_cast<qsizetype>(length))).absolutePath();
    }
    if (path.size() > 64 * 1024) {
      return QString();
    }
    path.resize(path.size() * 2);
  }
#elif defined(__linux__)
  const QString program = QFile::symLinkTarget(QStringLiteral("/proc/self/exe"));
  return program.isEmpty() ? QString() : QFileInfo(program).absolutePath();
#else
  return QString();
#endif
}

} // namespace

bool trialIdentityBuiltIn() {
#if MITCAD_TRIAL_IDENTITY && !defined(__APPLE__)
  return true;
#else
  return false;
#endif
}

bool loadTrialIdentityFrom(const QString& folder) {
  if (!trialIdentityBuiltIn() || folder.isEmpty()) {
    return false;
  }
  QFile file(QDir(folder).filePath(text(appinfo::trial_identity_file_name())));
  if (!file.exists()) {
    return false;
  }
  if (!file.open(QIODevice::ReadOnly)) {
    setTrialIdentityProblem(file.errorString());
    return false;
  }
  const QByteArray data = file.read(kMostRead);
  try {
    const appinfo::TrialFields fields = appinfo::trial_identity_set(
        rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t*>(data.constData()),
                                        static_cast<std::size_t>(data.size())),
        MITCAD_UPDATE_TEST_HOOKS != 0);
    TrialIdentity identity;
    identity.channel = text(fields.channel);
    identity.version = text(fields.version);
    identity.kind = text(fields.kind);
    identity.commit = text(fields.commit);
    identity.branch = text(fields.branch);
    identity.service = text(fields.service);
    identity.cloudAddress = text(fields.address);
    identity.storedName = text(fields.stored_name);
    setTrialIdentity(identity);
    setTrialIdentityProblem(QString());
    return true;
  } catch (const std::exception& e) {
    // Never a half trial: an ordinary MitCad, which says why.
    setTrialIdentityProblem(QString::fromUtf8(e.what()));
    return false;
  }
}

void loadTrialIdentity() { loadTrialIdentityFrom(programFolder()); }

QStringList trialVersionLines() {
#ifdef __APPLE__
  return {};
#else
  if (!trialIdentityBuiltIn()) {
    return {QStringLiteral("trial identity: off")};
  }
  if (!trialIdentityProblem().isEmpty()) {
    return {QStringLiteral("trial identity: not valid, ignored (%1)").arg(trialIdentityProblem())};
  }
  const std::optional<TrialIdentity>& trial = trialIdentity();
  if (!trial) {
    return {};
  }
  return {QStringLiteral("trial: channel %1, %2, commit %3, service %4")
              .arg(trial->channel, trial->kind, trial->commit, trial->service),
          QStringLiteral("update test hooks: ignored")};
#endif
}

} // namespace mitcad
