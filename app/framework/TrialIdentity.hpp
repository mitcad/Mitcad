// SPDX-License-Identifier: MIT
#pragma once

// A trial version (mitcad#5973, docs/updates.md "Trial versions"): an
// ordinary build whose package has an identity file beside the program
// (mitcad-trial.json). It is read once, first thing in main()
// (TrialIdentityFile.hpp); here is what it said, for everything that a
// trial does otherwise than a release: the version shown and reported, the
// stored name, the window's title, the desktop entry, MitCad Cloud's
// address and the updates. Without the file (or with one that is not
// valid) trialIdentity() is empty and MitCad is as it always is.
//
// Header only and plain Qt Core, so that whatever asks needs nothing more.

#include <optional>
#include <utility>

#include <QString>

namespace mitcad {

struct TrialIdentity {
  QString channel; // "simulation"
  QString version; // "0.95.0-simulation.20261221.1"
  QString kind;    // "prerelease" or "untested"
  QString commit;
  QString branch;
  QString service;      // "production", "staging"; "loopback" in a test build
  QString cloudAddress; // the service's, built in
  QString storedName;   // "MitCad Trial simulation"

  bool untested() const { return kind == QLatin1String("untested"); }
  // A test build's stand-in service on this computer.
  bool testService() const { return service == QLatin1String("loopback"); }
};

namespace trial_detail {
inline std::optional<TrialIdentity>& identitySlot() {
  static std::optional<TrialIdentity> identity;
  return identity;
}
inline QString& problemSlot() {
  static QString problem;
  return problem;
}
} // namespace trial_detail

// The trial this process is; empty: an ordinary MitCad.
inline const std::optional<TrialIdentity>& trialIdentity() { return trial_detail::identitySlot(); }
// Set once at the start (and by the unit tests).
inline void setTrialIdentity(std::optional<TrialIdentity> identity) {
  trial_detail::identitySlot() = std::move(identity);
}

// Why the identity file there was refused ("" none): said once the log and
// a window are there.
inline const QString& trialIdentityProblem() { return trial_detail::problemSlot(); }
inline void setTrialIdentityProblem(const QString& problem) { trial_detail::problemSlot() = problem; }

// The version MitCad shows, writes and reports: the trial's, else this
// build's (`built`, MITCAD_VERSION).
inline QString runningVersion(const char* built) {
  return trialIdentity() ? trialIdentity()->version : QString::fromLatin1(built);
}

// What a window's title ends with: "MitCad 0.94.0", or "MitCad Trial —
// simulation".
// `experimental`: started with --experimental (mitcad#7998), which stands
// after it: "MitCad 0.94.0 Experimental".
inline QString windowProgramText(const QString& version, bool experimental = false) {
  const QString program = trialIdentity() ? QStringLiteral("MitCad Trial — %1").arg(trialIdentity()->channel)
                                          : QStringLiteral("MitCad %1").arg(version);
  return experimental ? program + QStringLiteral(" Experimental") : program;
}

// The trial's kind, commit and channel in one line for reports and logs;
// "" for a release.
inline QString trialReportLine() {
  return trialIdentity() ? QStringLiteral("Trial version: channel %1, %2, commit %3, branch %4")
                               .arg(trialIdentity()->channel, trialIdentity()->kind, trialIdentity()->commit,
                                    trialIdentity()->branch)
                         : QString();
}

} // namespace mitcad
