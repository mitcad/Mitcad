// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QStringList>

namespace mitcad {

// The User Guide's section of a command (mitcad#4943), for its panel's
// Help button: the heading of the guide that describes the command, by the
// command's id ("solid.router_edge": "Router Edge"); empty when the guide
// has no section of its own for it, and the button opens the guide's start.
// The table is GuideSections.cpp; the ctest repo.guide-sections checks that
// each heading it names is a heading the guide's chapters have once
// (tools/panel-help/check-guide-sections.py).
QString guideSection(const QString& commandId);

// The chapter file of docs/user-guide/ that has the heading `heading`
// (mitcad#5699: the guide is one file per chapter), by its file name
// ("Router Edge": "modify-features.md"); empty for a heading no chapter has.
// From the table the build writes from the chapters
// (guide-chapters.cmake), so a section moved to another chapter needs no
// change here. A heading two chapters have gives the first file's.
QString guideChapter(const QString& heading);

// The headings the commands' sections name, each once, in the table's
// order (for the unit test that every one has its chapter).
QStringList guideSectionHeadings();

} // namespace mitcad
