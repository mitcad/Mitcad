// SPDX-License-Identifier: MIT
// How test_app runs its entry points (mitcad#5182): in parts, each part a
// ctest of its own (app.unit-1 … app.unit-N) so that the runner places them
// side by side, and with each entry point's time.
//
// An entry point's part follows from its name alone (a hash), so a new test
// file moves no other entry point to another part and the parts need no list
// that parallel branches edit.
#pragma once

#include <optional>

#include <QString>
#include <QStringList>

namespace mitcad::tests {

// Part `index` (1-based) of `count`.
struct UnitTestPart {
  int index = 1;
  int count = 1;
};

// The part the arguments ask for: `--part K/N` (1 <= K <= N), the whole run
// (1/1) without the option. Nothing, with the reason in `error`, for a
// malformed or out-of-range option.
std::optional<UnitTestPart> unitTestPartOf(const QStringList& arguments, QString* error);

// The one entry point the arguments name (`--test <entry point>`), or an
// empty string.
QString unitTestOnly(const QStringList& arguments);

// Which part (1-based) of `count` the entry point `name` runs in: the same
// for the same name and count on every platform.
int unitTestPartIndex(const char* name, int count);

// The CPU time the process has used, in milliseconds (all its threads), or
// a negative value when the platform does not say.
double processCpuMilliseconds();

} // namespace mitcad::tests
