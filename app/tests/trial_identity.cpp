// SPDX-License-Identifier: MIT
// A trial package's identity file (mitcad#5973, TrialIdentityFile.hpp). This
// file is built twice (tests/unit/trial_identity.cmake): with the CMake
// option MITCAD_TRIAL_IDENTITY a missing file changes nothing, a file that is
// not valid (no JSON, a version of another channel, an unknown service, the
// tests' stand-in service in a release build) gives no identity at all and
// says why, and a good one gives the trial's version, names and address;
// without the option even the good one is ignored and --version says so.
// macOS has no such packages yet and reads none.
#include "framework/TrialIdentityFile.hpp"

#include <cstdio>

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QIODevice>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

#include "framework/TrialIdentity.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "trial_identity.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QByteArray kGood = R"({"format": 1, "channel": "simulation", "version": "0.95.0-simulation.20261221.1",
  "kind": "untested", "commit": "0123456789abcdef0123456789abcdef01234567", "branch": "simulation",
  "service": "staging"})";

bool put(const QTemporaryDir& folder, const QByteArray& content) {
  QFile file(QDir(folder.path()).filePath(QStringLiteral("mitcad-trial.json")));
  return file.open(QIODevice::WriteOnly) && file.write(content) == content.size();
}

#if MITCAD_TRIAL_IDENTITY && !defined(__APPLE__)
QByteArray with(const char* from, const char* to) {
  QByteArray changed = kGood;
  changed.replace(from, to);
  return changed;
}
#endif

} // namespace

int main() {
  using namespace mitcad;
  QTemporaryDir folder;
  CHECK(folder.isValid());

  // No file: an ordinary MitCad.
  CHECK(!loadTrialIdentityFrom(folder.path()));
  CHECK(!trialIdentity());
  CHECK(trialIdentityProblem().isEmpty());
  CHECK(runningVersion("0.94.0") == QStringLiteral("0.94.0"));
  CHECK(windowProgramText(QStringLiteral("0.94.0")) == QStringLiteral("MitCad 0.94.0"));
  CHECK(trialReportLine().isEmpty());

#if MITCAD_TRIAL_IDENTITY && !defined(__APPLE__)
  CHECK(trialIdentityBuiltIn());
  CHECK(trialVersionLines().isEmpty());

  // Never a half trial.
  const QByteArray bad[] = {
      QByteArray("{"),
      QByteArray(),
      with("\"channel\": \"simulation\"", "\"channel\": \"drawings\""),
      with("\"untested\"", "\"nightly\""),
      with("\"staging\"", "\"https://example.org\""),
      with("\"staging\"", "\"loopback:8080\""),
      with("\"format\": 1", "\"format\": 2"),
  };
  for (const QByteArray& content : bad) {
    CHECK(put(folder, content));
    CHECK(!loadTrialIdentityFrom(folder.path()));
    CHECK(!trialIdentity());
    CHECK(!trialIdentityProblem().isEmpty());
    CHECK(runningVersion("0.94.0") == QStringLiteral("0.94.0"));
    const QStringList lines = trialVersionLines();
    CHECK(lines.size() == 1);
    CHECK(lines.value(0).startsWith(QStringLiteral("trial identity: not valid, ignored (")));
  }

  CHECK(put(folder, kGood));
  CHECK(loadTrialIdentityFrom(folder.path()));
  CHECK(trialIdentityProblem().isEmpty());
  CHECK(trialIdentity().has_value());
  if (trialIdentity()) {
    CHECK(trialIdentity()->channel == QStringLiteral("simulation"));
    CHECK(trialIdentity()->untested());
    CHECK(!trialIdentity()->testService());
    CHECK(trialIdentity()->cloudAddress == QStringLiteral("https://cloud-staging.mitcad.org"));
    CHECK(trialIdentity()->storedName == QStringLiteral("MitCad Trial simulation"));
  }
  CHECK(runningVersion("0.94.0") == QStringLiteral("0.95.0-simulation.20261221.1"));
  CHECK(windowProgramText(QStringLiteral("0.94.0")) == QStringLiteral("MitCad Trial — simulation"));
  CHECK(windowProgramText(QStringLiteral("0.94.0"), true) == QStringLiteral("MitCad Trial — simulation Experimental"));
  CHECK(trialReportLine() ==
        QStringLiteral("Trial version: channel simulation, untested, commit "
                       "0123456789abcdef0123456789abcdef01234567, branch simulation"));
  CHECK(trialVersionLines() ==
        QStringList({QStringLiteral("trial: channel simulation, untested, commit "
                                    "0123456789abcdef0123456789abcdef01234567, service staging"),
                     QStringLiteral("update test hooks: ignored")}));
#else
  // The option off (or macOS): the good file changes nothing.
  CHECK(!trialIdentityBuiltIn());
  // Started with --experimental, the title says so (mitcad#7998).
  CHECK(windowProgramText(QStringLiteral("0.94.0")) == QStringLiteral("MitCad 0.94.0"));
  CHECK(windowProgramText(QStringLiteral("0.94.0"), true) == QStringLiteral("MitCad 0.94.0 Experimental"));
  CHECK(put(folder, kGood));
  CHECK(!loadTrialIdentityFrom(folder.path()));
  CHECK(!trialIdentity());
  CHECK(trialIdentityProblem().isEmpty());
  CHECK(runningVersion("0.94.0") == QStringLiteral("0.94.0"));
#ifndef __APPLE__
  CHECK(trialVersionLines() == QStringList(QStringLiteral("trial identity: off")));
#endif
#endif

  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("trial identity (option %s): all checks passed\n", trialIdentityBuiltIn() ? "on" : "off");
  return 0;
}
