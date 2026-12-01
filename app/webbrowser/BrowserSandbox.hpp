// SPDX-License-Identifier: MIT
#pragma once

// Whether the web browser component's CEF runs its helper processes
// (renderers, GPU, network, utility) in Chromium's sandbox (mitcad#2679,
// docs/development.md "The web browser component", docs/tutorials.md "What a
// page cannot do"). Decided once per process, before CEF starts, the same
// way Chromium decides it, so that CEF is never asked for a sandbox the
// system cannot give (Chromium then ends the whole process: "No usable
// sandbox!"):
//
// - Linux: user namespaces where the system lets an unprivileged process
//   make them (a child process tries it: a new user namespace, its uid and
//   gid maps, then new PID and network namespaces), else the setuid helper
//   chrome-sandbox where Chromium looks for it (beside MitCad's own
//   executable; or CHROME_DEVEL_SANDBOX when MitCad's executable belongs to
//   the user, as a build's does) owned by root with its setuid bit; else
//   no sandbox (Unavailable).
// - macOS: the helper apps put themselves in the sandbox before they load
//   CEF's framework (cef/CefHelper.cpp, CEF's CefScopedSandboxContext); the
//   system always gives it, so it is on wherever the helpers are built with
//   it (MITCAD_BROWSER_SANDBOXED_HELPERS, defined for the module and the
//   helpers by app/webbrowser/CMakeLists.txt), else not built (Unsupported).
// - Windows: not built yet (Unsupported): it needs CEF's bootstrap
//   executable as the browser process.
//
// Plain Qt Core and POSIX, compiled into the module and test_app
// (app/tests/browser_sandbox.cpp).

#include <QString>

#include "TutorialPageRules.hpp"

namespace mitcad::browsersandbox {

// The setuid helper as found where Chromium looks for it.
struct SetuidHelper {
  QString path;        // empty when there is none to look at
  bool exists = false; // a regular file
  bool rootOwned = false;
  bool setuid = false;
  bool othersExecute = false; // executable by every user (Chromium's check)
};

// Where Chromium looks for the setuid helper: chrome-sandbox in the
// executable's folder when it is there; else, when the executable belongs to
// the user running it, the environment's CHROME_DEVEL_SANDBOX; else none.
QString setuidHelperPath(const QString& executableFolder, bool helperBesideExecutable, bool executableOwnedByUser,
                         const QString& develSandbox);
// Whether Chromium takes the helper: root's, with its setuid bit, executable
// by everyone.
bool setuidHelperUsable(const SetuidHelper& helper);

// The decision and its words for the log.
struct SandboxChoice {
  tutorialrules::BrowserSandbox state = tutorialrules::BrowserSandbox::Unsupported;
  // "user namespaces", "the setuid helper <path>", macOS's helper apps, or
  // why there is none.
  QString how;
};
// Linux's decision from what the system allows: user namespaces first (as
// Chromium prefers them), then the setuid helper, else none.
SandboxChoice chooseLinuxSandbox(bool userNamespaces, const SetuidHelper& helper, bool helperBesideExecutable);
// macOS's decision: on when the helper apps are built to put themselves in
// the sandbox (the system always allows it), else not built (Unsupported).
SandboxChoice chooseMacSandbox(bool helpersSandboxed);

// This process's decision, made once (the probe of user namespaces runs a
// child process on Linux); the same answer every time.
const SandboxChoice& sandboxChoice();

// "on (user namespaces)", "off (…)": the log's words of a choice.
QString sandboxWords(const SandboxChoice& choice);

} // namespace mitcad::browsersandbox
