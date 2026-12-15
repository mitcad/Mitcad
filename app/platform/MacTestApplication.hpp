// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QtGlobal>
#ifdef Q_OS_MACOS
#include <QStringList>

class QMenuBar;
#endif

namespace mitcad::mac {

// Offscreen Qt component tests are bundled executables too. Prevent their
// process from activating AppKit or presenting a system window before Qt
// starts, and verify that isolation again after startup and at completion.
#ifdef Q_OS_MACOS
bool prepareHeadlessTestApplication(QString& error);
bool headlessTestApplicationIsolated(QString& error);

// Observe the actual, usable AppKit menus of the active document frame.
bool systemMenuBarMatches(QMenuBar& bar, const QStringList& expected, QString& error);
// Whether an item of the AppKit menu bar, at any level, has a title that
// matches the regular expression `title` and the key equivalent
// `keyEquivalent` (none: a key sequence, which Qt shows in the title and
// runs itself, mitcad#2095).
bool systemMenuItemMatches(const QString& title, const QString& keyEquivalent, QString& error);
// The next native save panel (Qt's Cocoa file dialog, an NSSavePanel)
// answered with `path` (mitcad#3940): its folder and name set, then Save as
// its button saves. Armed before the command that shows the panel, it runs
// on a timer of AppKit's modal loop, so Qt's own timers need not run there.
// Logs "Native save panel shown: ...", then "Native save panel answered:
// <path>", or "Native save panel not answered: <why>" after `seconds` (a
// panel shown then is canceled). A panel still open 1 s after its Save has
// its modal session ended with OK ("... its session ended with OK"); a stop
// from a timer waits for an event, so one of no meaning is posted.
void answerSavePanel(const QString& path, int seconds);
#else
inline bool prepareHeadlessTestApplication(QString&) { return true; }
inline bool headlessTestApplicationIsolated(QString&) { return true; }
#endif

} // namespace mitcad::mac
