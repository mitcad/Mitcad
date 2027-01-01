// SPDX-License-Identifier: MIT
#pragma once

// The names of new designs (mitcad#8218, app/command-notes/new-design-names.md):
// Preferences › Files and Saving › Name of a new design, a pattern of text
// and the tokens {YYYY}, {YY}, {MM}, {DD}, {HH}, {mm} and {ss} of the local
// time, for an untitled design, the Projects panel's proposal and the New
// Design dialog. Qt Core only (the unit test new_design_name reads it).

#include <QDateTime>
#include <QSet>
#include <QString>

namespace mitcad {

// Whether a file's name can have this character on every system.
bool fileNameCanHold(QChar character);

// Why no design can be named by `pattern`, in words for the user; empty when
// one can, and for an empty pattern (the names MitCad gives without one).
QString newDesignPatternProblem(const QString& pattern);
// What a character that fileNameCanHold refuses is answered with.
QString fileNameCharactersProblem();

// The name `pattern` gives a design made at `when`, without .mitcad; empty for
// an empty pattern and for one with a problem.
QString newDesignNameFrom(const QString& pattern, const QDateTime& when);

// The local time now; MITCAD_TEST_NEW_DESIGN_TIME (an ISO 8601 date and time)
// in its place for the tests.
QDateTime newDesignTime();

// The names in `folder`, hidden ones too, in lower case.
QSet<QString> namesTakenIn(const QString& folder);
// `base`, or base_2, base_3, … where a name of `taken` (lower case) has it,
// with or without .mitcad.
QString freeDesignName(const QString& base, const QSet<QString>& taken);

// Why new designs cannot be saved in `folder`, in words for the user; empty
// when they can: a file is made there and removed.
QString newDesignFolderProblem(const QString& folder);

} // namespace mitcad
