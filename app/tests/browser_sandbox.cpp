// SPDX-License-Identifier: MIT
// Whether CEF's helpers run sandboxed and which tutorials open (mitcad#2679,
// webbrowser/BrowserSandbox.hpp, webbrowser/TutorialPageRules.hpp): on Linux
// user namespaces first, then the setuid helper where Chromium looks for it
// (root's, setuid, executable by everyone), else none; a tutorial of
// MitCad's public repository always opens, one of another source only
// without WebGL in software in the run and with a module that tells its
// sandbox, and then with the sandbox or, without it, when the user trusts
// its source (or in a test run that allows it); the module's answer read
// back as it was given, anything else unknown.
#include "UnitTests.hpp"
#include "webbrowser/BrowserSandbox.hpp"
#include "webbrowser/TutorialPageRules.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_sandbox.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expression) check((expression), #expression, __LINE__)

namespace sandbox = mitcad::browsersandbox;
namespace rules = mitcad::tutorialrules;
using rules::BrowserSandbox;
using rules::TutorialOpening;
using rules::TutorialTrust;

sandbox::SetuidHelper helper(const QString& path, bool exists, bool root, bool setuid, bool others) {
  sandbox::SetuidHelper result;
  result.path = path;
  result.exists = exists;
  result.rootOwned = root;
  result.setuid = setuid;
  result.othersExecute = others;
  return result;
}

void helperPathTests() {
  const QString folder = QStringLiteral("/opt/mitcad/bin");
  // Beside the executable: that one, whatever the environment says.
  CHECK(sandbox::setuidHelperPath(folder, true, true, QStringLiteral("/elsewhere/chrome-sandbox")) ==
        QStringLiteral("/opt/mitcad/bin/chrome-sandbox"));
  // Elsewhere only for the user's own executable (a build).
  CHECK(sandbox::setuidHelperPath(folder, false, true, QStringLiteral("/usr/local/lib/chrome-sandbox")) ==
        QStringLiteral("/usr/local/lib/chrome-sandbox"));
  CHECK(sandbox::setuidHelperPath(folder, false, false, QStringLiteral("/usr/local/lib/chrome-sandbox")).isEmpty());
  CHECK(sandbox::setuidHelperPath(folder, false, true, QString()).isEmpty());
}

void helperUsableTests() {
  const QString path = QStringLiteral("/usr/local/lib/chrome-sandbox");
  CHECK(sandbox::setuidHelperUsable(helper(path, true, true, true, true)));
  CHECK(!sandbox::setuidHelperUsable(helper(path, false, true, true, true)));
  CHECK(!sandbox::setuidHelperUsable(helper(path, true, false, true, true)));
  CHECK(!sandbox::setuidHelperUsable(helper(path, true, true, false, true)));
  CHECK(!sandbox::setuidHelperUsable(helper(path, true, true, true, false)));
  CHECK(!sandbox::setuidHelperUsable(helper(QString(), true, true, true, true)));
}

void chooseTests() {
  const QString path = QStringLiteral("/usr/local/lib/chrome-sandbox");
  const sandbox::SetuidHelper good = helper(path, true, true, true, true);
  const sandbox::SetuidHelper userOwned = helper(path, true, false, false, true);
  // User namespaces first, even with a helper.
  const sandbox::SandboxChoice namespaces = sandbox::chooseLinuxSandbox(true, good, false);
  CHECK(namespaces.state == BrowserSandbox::On);
  CHECK(sandbox::sandboxWords(namespaces) == QStringLiteral("on (user namespaces)"));
  // The helper where namespaces are refused.
  const sandbox::SandboxChoice setuid = sandbox::chooseLinuxSandbox(false, good, false);
  CHECK(setuid.state == BrowserSandbox::On);
  CHECK(sandbox::sandboxWords(setuid).startsWith(QStringLiteral("on (the setuid helper ")));
  CHECK(sandbox::sandboxWords(setuid).contains(QStringLiteral("CHROME_DEVEL_SANDBOX")));
  CHECK(!sandbox::sandboxWords(sandbox::chooseLinuxSandbox(false, good, true)).contains(QStringLiteral("CHROME_DEVEL")));
  // Neither: off, with why; never asked of CEF (Chromium would end MitCad).
  const sandbox::SandboxChoice none = sandbox::chooseLinuxSandbox(false, helper(QString(), false, false, false, false),
                                                                  false);
  CHECK(none.state == BrowserSandbox::Unavailable);
  CHECK(sandbox::sandboxWords(none).startsWith(QStringLiteral("off (the system allows no user namespaces")));
  const sandbox::SandboxChoice badHelper = sandbox::chooseLinuxSandbox(false, userOwned, true);
  CHECK(badHelper.state == BrowserSandbox::Unavailable);
  CHECK(badHelper.how.contains(QStringLiteral("not root's")));
  CHECK(sandbox::chooseLinuxSandbox(false, helper(path, false, false, false, false), false)
            .how.contains(QStringLiteral("missing")));
  // macOS: on with the sandboxed helper apps (the system always gives it),
  // else not built.
  const sandbox::SandboxChoice mac = sandbox::chooseMacSandbox(true);
  CHECK(mac.state == BrowserSandbox::On);
  CHECK(sandbox::sandboxWords(mac) == QStringLiteral("on (the helper apps sandbox themselves before CEF loads)"));
  const sandbox::SandboxChoice macUnbuilt = sandbox::chooseMacSandbox(false);
  CHECK(macUnbuilt.state == BrowserSandbox::Unsupported);
  CHECK(sandbox::sandboxWords(macUnbuilt).startsWith(QStringLiteral("off (")));
  // This process's own decision: made, and the same each time. test_app is
  // built without the module's MITCAD_BROWSER_SANDBOXED_HELPERS.
  const sandbox::SandboxChoice& own = sandbox::sandboxChoice();
  CHECK(!own.how.isEmpty());
  CHECK(&own == &sandbox::sandboxChoice());
#if !defined(__linux__)
  CHECK(own.state == BrowserSandbox::Unsupported);
#endif
}

void isolationTests() {
  for (const BrowserSandbox state :
       {BrowserSandbox::Unsupported, BrowserSandbox::On, BrowserSandbox::Unavailable}) {
    for (const bool software : {false, true}) {
      rules::BrowserIsolation isolation;
      isolation.sandbox = state;
      isolation.softwareWebgl = software;
      const rules::BrowserIsolation back = rules::isolationFromInt(rules::isolationToInt(isolation));
      CHECK(back.sandbox == state);
      CHECK(back.softwareWebgl == software);
    }
  }
  CHECK(rules::isolationFromInt(-1).sandbox == BrowserSandbox::Unknown);
  CHECK(rules::isolationFromInt(3).sandbox == BrowserSandbox::Unknown);
  CHECK(rules::isolationFromInt(0x200).sandbox == BrowserSandbox::Unknown);
  CHECK(!rules::isolationFromInt(0x200).softwareWebgl);
}

rules::BrowserIsolation isolation(BrowserSandbox state, bool software) {
  rules::BrowserIsolation result;
  result.sandbox = state;
  result.softwareWebgl = software;
  return result;
}

void openingTests() {
  const TutorialTrust publicRepository = TutorialTrust::PublicRepository;
  const TutorialTrust trusted = TutorialTrust::TrustedByUser;
  const TutorialTrust other = TutorialTrust::NotTrusted;
  // MitCad's own tutorials: always, whatever the browser.
  for (const BrowserSandbox state : {BrowserSandbox::Unknown, BrowserSandbox::Unsupported, BrowserSandbox::On,
                                     BrowserSandbox::Unavailable}) {
    CHECK(rules::tutorialOpening(publicRepository, isolation(state, true), false) == TutorialOpening::Allowed);
    CHECK(rules::tutorialOpening(publicRepository, isolation(state, false), false) == TutorialOpening::Allowed);
  }
  // Another source: with the sandbox and no software WebGL, trusted or not.
  for (const TutorialTrust trust : {trusted, other}) {
    CHECK(rules::tutorialOpening(trust, isolation(BrowserSandbox::On, false), false) == TutorialOpening::Allowed);
    CHECK(rules::tutorialOpening(trust, isolation(BrowserSandbox::On, true), false) ==
          TutorialOpening::RefusedSoftwareWebgl);
  }
  // Without the sandbox (mitcad#2679): a source the user trusts opens on
  // every platform; one not trusted is refused.
  for (const BrowserSandbox state : {BrowserSandbox::Unavailable, BrowserSandbox::Unsupported}) {
    CHECK(rules::tutorialOpening(trusted, isolation(state, false), false) == TutorialOpening::AllowedTrusted);
    CHECK(rules::tutorialOpening(other, isolation(state, false), false) == TutorialOpening::RefusedNotTrusted);
  }
  // Trust does not lift the refusals of an old module and of WebGL in
  // software.
  CHECK(rules::tutorialOpening(trusted, isolation(BrowserSandbox::Unknown, false), false) ==
        TutorialOpening::RefusedOldModule);
  CHECK(rules::tutorialOpening(other, isolation(BrowserSandbox::Unknown, false), false) ==
        TutorialOpening::RefusedOldModule);
  CHECK(rules::tutorialOpening(trusted, isolation(BrowserSandbox::Unavailable, true), false) ==
        TutorialOpening::RefusedSoftwareWebgl);
  CHECK(rules::tutorialOpening(trusted, isolation(BrowserSandbox::Unsupported, true), false) ==
        TutorialOpening::RefusedSoftwareWebgl);
  // A test run that allows it: without the sandbox, never with software
  // WebGL or an old module; a trusted source is trusted there too.
  CHECK(rules::tutorialOpening(other, isolation(BrowserSandbox::Unavailable, false), true) ==
        TutorialOpening::AllowedForTest);
  CHECK(rules::tutorialOpening(other, isolation(BrowserSandbox::Unsupported, false), true) ==
        TutorialOpening::AllowedForTest);
  CHECK(rules::tutorialOpening(trusted, isolation(BrowserSandbox::Unsupported, false), true) ==
        TutorialOpening::AllowedTrusted);
  CHECK(rules::tutorialOpening(other, isolation(BrowserSandbox::Unavailable, true), true) ==
        TutorialOpening::RefusedSoftwareWebgl);
  CHECK(rules::tutorialOpening(other, isolation(BrowserSandbox::Unknown, false), true) ==
        TutorialOpening::RefusedOldModule);
  CHECK(rules::tutorialOpeningWords(TutorialOpening::RefusedNotTrusted).startsWith(QStringLiteral("refused: ")));
  CHECK(rules::tutorialOpeningWords(TutorialOpening::AllowedTrusted).startsWith(QStringLiteral("allowed ")));
  CHECK(rules::tutorialOpeningWords(TutorialOpening::Allowed) == QStringLiteral("allowed"));
}

} // namespace

int browserSandboxTests() {
  helperPathTests();
  helperUsableTests();
  chooseTests();
  isolationTests();
  openingTests();
  return failures;
}
MITCAD_UNIT_TEST(browserSandboxTests);
