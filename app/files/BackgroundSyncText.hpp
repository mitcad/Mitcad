// SPDX-License-Identifier: MIT
#pragma once

// The background sync's words and timing (mitcad#2348, files/
// BackgroundSync.hpp): what an answer of the version history's
// `background_sync` (core/model-api/src/reference/documents.md, "Remote repositories")
// says in the log and in a project's marks, and when a listed project is
// synced again. Plain Qt Core, for app.unit (tests/background_sync.cpp).

#include <QDateTime>
#include <QJsonObject>
#include <QString>

namespace mitcad::background {

// The answer as the log's "Background sync: <name> …" line ends: "took 2
// versions", "sent 1 version", "up to date", "left: local changes: a.txt
// has changes no version holds", "left: sign-in refused: <message>".
QString logged(const QJsonObject& answer);

// What a project's marks say of it in words (their tooltip): why its
// newer versions or its versions to send were left ("Left as it is: local
// changes not recorded"), or "" when nothing was left.
QString words(const QJsonObject& answer);

// The class of the failure that ended it ("auth_failed", "network"; ""
// none), as the marks take a remote's problem.
QString problem(const QJsonObject& answer);

// Whether the answer changed the project's versions (took or sent).
bool changed(const QJsonObject& answer);

// Whether a listed project is synced again at `now`: every `minutes` (the
// project's check interval; 0 never) after `last` (invalid: not yet, due at
// once). `testSeconds` > 0 is the interval instead
// (MITCAD_TEST_BACKGROUND_SYNC_SECONDS).
bool due(const QDateTime& last, int minutes, const QDateTime& now, int testSeconds = 0);

} // namespace mitcad::background
