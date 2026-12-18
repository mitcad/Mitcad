// SPDX-License-Identifier: MIT
#pragma once

// MitCad Cloud projects in the application (mitcad#1957): the core's
// commands (core/cloud, reference/documents.md "MitCad Cloud") run here or on a
// thread of their own, the service's address, the working copies' folder
// and the failures in words.
//
// The service's address: the command-line option --cloud-service <url>,
// else MITCAD_CLOUD_SERVICE, else the preference cloud/service, else
// https://cloud.mitcad.org (CloudService.hpp, mitcad-cloud#36).
//
// Test hooks (environment):
// MITCAD_TEST_CLOUD_BROWSER is a program run with the sign-in address (or
// the one-time web link) in place of the system's browser (the UI tests:
// curl following the redirect to the loopback answer);
// MITCAD_TEST_KEYCHAIN=off keeps the sign-in and the app's own key for the
// run only, as the chat's keys.

#include <QJsonObject>
#include <QString>

class QObject;

namespace mitcad {

class RemoteTask;

// The address of --cloud-service for this run (main.cpp, before the first
// window).
void setCloudServiceOption(const QString& address);

// The app's release version as About shows it (MITCAD_VERSION, with a test
// build's suffix), which every request to MitCad Cloud names with the
// platform in X-MitCad-App and the User-Agent (mitcad#2354); main.cpp, once,
// before the first request.
void setCloudAppVersion(const QString& version);

// The service's address: --cloud-service, else MITCAD_CLOUD_SERVICE, else
// the preference cloud/service, else https://cloud.mitcad.org; without
// trailing slashes.
QString cloudServiceAddress();

// The folder that holds the working copies (the application's data folder,
// "MitCad Cloud"), and the working copy's folder of a project (or a file
// shared alone) with the id `id` in a space: the one it has already, else
// a new one, names made safe for every file system and numbered when
// taken.
QString cloudWorkingCopiesFolder();
QString cloudWorkingCopyFolder(const QString& space, const QString& project, const QString& id);

// A command that needs no network (status, file, events, session) on this
// thread; its answer.
QJsonObject cloudCommandNow(const QJsonObject& command);

// A command on a thread of its own (named by its "cmd"); not started.
RemoteTask* cloudTask(const QJsonObject& command, QObject* parent);

// The answer's failure in words for people ("" when it has none): by its
// class, the core's own words for the rest.
QString cloudErrorText(const QJsonObject& answer);
QString cloudErrorClass(const QJsonObject& answer);

// A role in words ("Editor", "Reader", ...; "" for none).
QString cloudRoleText(const QString& role);

// Opens the sign-in address (or the one-time web link, mitcad-cloud#36) in
// the browser, or the test's program; never logs the address.
bool openCloudSignInPage(const QString& url);

} // namespace mitcad
