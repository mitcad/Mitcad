// SPDX-License-Identifier: MIT
#pragma once

// Reading a trial package's identity file (mitcad#5973, TrialIdentity.hpp):
// the application, its import worker and mitcad-cli call
// loadTrialIdentity() before anything else, as the version and the folders
// follow it. The file is checked in core/appinfo, which then gives every
// file and request MitCad writes the trial's version.
//
// The CMake option MITCAD_TRIAL_IDENTITY (on by default) builds this in; a
// build without it ignores the file and --version says so. macOS has no
// trial packages of this kind yet: there the file is never read.

#include <QString>
#include <QStringList>

namespace mitcad {

// Whether this build reads an identity file (the CMake option, and not
// macOS).
bool trialIdentityBuiltIn();

// Reads the identity file in the folder of the running program, once.
void loadTrialIdentity();
// The same of a given folder (the tests). True when this process is a
// trial now; trialIdentityProblem() says why a file there was refused.
bool loadTrialIdentityFrom(const QString& folder);

// What --version prints after its first line: nothing for a release that
// has no identity file; "trial identity: off" for a build that ignores it;
// a trial's channel, kind, commit and service, and "update test hooks:
// ignored"; a refused file's reason.
QStringList trialVersionLines();

} // namespace mitcad
