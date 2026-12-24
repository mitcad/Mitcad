// SPDX-License-Identifier: MIT
#pragma once

// A trial version's channel in MitCad Cloud as its updates reach it
// (mitcad#5973): core commands with the account's sign-in, given by the
// windows (cloud/MainWindowTrial.cpp) to the application's UpdateController.

#include <functional>

#include <QJsonObject>

namespace mitcad {

struct TrialCloud {
  // Runs `command` (its service set there) once a kept sign-in has been
  // resumed; `done` gets its answer once, whatever happens to the window.
  std::function<void(const QJsonObject& command, std::function<void(const QJsonObject& answer)> done)> run;
  // Asks to sign in; true when an account is signed in then.
  std::function<bool()> signIn;
};

} // namespace mitcad
