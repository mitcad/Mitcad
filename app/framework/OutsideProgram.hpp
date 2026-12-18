// SPDX-License-Identifier: MIT
// Outside programs started with the user's environment (mitcad#4099,
// GitHub mitcad/Mitcad#1401).
//
// MitCad changes its own environment at start: QT_SCALE_FACTOR for an
// Interface size other than 100 % (framework/InterfaceSize.hpp), Qt's
// platform after a graphics fallback, the crash folder for its workers.
// Its own processes (the workers, a restart, the updater) inherit those on
// purpose. A program of the user's (a slicer, a browser, a desktop tool)
// must not: a Qt slicer started at Interface size 125 % opened 1.25 times
// too large. Every change goes through setOwnVariable or unsetOwnVariable,
// which keep the user's value once, as MITCAD_USER_<name> ("none" when the
// user had none; a restart inherits the first one), and
// userEnvironment() gives the environment with those values back and the
// MITCAD_USER_ records left out.
#pragma once

#include <QByteArray>
#include <QProcessEnvironment>
#include <QString>
#include <QStringList>

class QProcess;

namespace mitcad {

// The name that keeps the user's value of a variable MitCad changed, and
// what it holds when the user had none (an empty variable cannot be kept
// on Windows, where setting one removes it). InterfaceSize.cpp keeps
// QT_SCALE_FACTOR's the same way.
inline constexpr char kUserVariablePrefix[] = "MITCAD_USER_";
inline constexpr char kUserVariableNone[] = "none";

// Keeps the user's value of the variable, unless kept already (by this
// process or the MitCad that started it). Called before MitCad changes it.
void keepUserValue(const char* name);

// Sets or removes a variable of MitCad's own environment, the user's value
// kept first.
void setOwnVariable(const char* name, const QByteArray& value);
void unsetOwnVariable(const char* name);

// The environment for an outside program: `own` with each kept variable
// back at the user's value (removed for "none") and the records left out.
// Everything else, the user's own MITCAD_ variables too, as it is.
QProcessEnvironment userEnvironment(const QProcessEnvironment& own);
// Of this process.
QProcessEnvironment userEnvironment();

// What `given` has other than `own`, for a log line, the MITCAD_USER_
// records not named: "as MitCad's" when nothing, else a comma-separated
// list: "without QT_SCALE_FACTOR=1.25", "without MITCAD_CRASH_DIR" (MitCad's
// own variables without their values), "QT_QPA_PLATFORM=wayland" (the
// user's value, MitCad's none), "QT_QPA_PLATFORM=wayland (MitCad's xcb)".
QString environmentDifferences(const QProcessEnvironment& own, const QProcessEnvironment& given);

// Starts an outside program detached, in `folder` when one is given, with
// userEnvironment(); `differences` gets environmentDifferences for the
// log. As QProcess::startDetached otherwise.
bool startOutsideProgram(const QString& program, const QStringList& arguments, const QString& folder = QString(),
                         qint64* pid = nullptr, QString* differences = nullptr);
// The same for a process set up by the caller (program, arguments, native
// arguments): its environment is replaced.
bool startOutsideProgram(QProcess& process, qint64* pid = nullptr, QString* differences = nullptr);

} // namespace mitcad
