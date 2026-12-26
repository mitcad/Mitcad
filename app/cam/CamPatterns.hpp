// SPDX-License-Identifier: MIT
// A mill setup's toolpath patterns (PT1-PT2, core/model-api/src/reference/manufacturing.md
// "Toolpath patterns"): a run of the setup's operations cut again
// at more places. What the Browser says of a pattern, the setup's patterns
// as cam_setup_edit takes them (a pattern put in, changed, taken out, an
// operation taken out of one) and the Pattern panel's values. Plain Qt Core,
// so that the app's unit tests take it without the window.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>

namespace mitcad::cam {

// A direction of the work XY as the panel's choice: "x", "y", "-x", "-y";
// another direction "other".
QString patternDirectionChoice(const QJsonArray& direction);
// The choice's direction ([1, 0] for "x"; [1, 0] for one it does not know).
QJsonArray patternDirection(const QString& choice);
// The direction in words: "X", "Y", "−X", "−Y", else "[x, y]".
QString patternDirectionWords(const QJsonArray& direction);

// What a pattern (cam_setups' setup's `patterns` row, with its worked-out
// `count`, `spacings`) does in words, for the Browser's tooltip and the
// log: "3 copies, 50 mm apart along X, order by operation", "2 × 3 copies,
// 50 mm along X and 40 mm along Y, preserve order", then ", copy 3 skipped" and ", a work
// offset each" when so. Without its worked-out values (its error), the
// count it asks for. The spacings in `unit`, the design's length unit
// (mitcad#6478); the log's in mm.
QString patternWords(const QJsonObject& pattern, const QString& unit = QStringLiteral("mm"));

// The pattern (its place from 0 in the setup's `patterns`) that holds the
// operation (its id); -1 for none.
int patternOfOperation(const QJsonObject& setup, int operation);
// A pattern's operations (ids) as the setup has them.
QList<int> patternOperations(const QJsonObject& setup, int pattern);

// The setup's patterns as cam_setup_edit's `patterns` takes them (what
// cam_setups adds to each, its copies, count, spacings, error and warning,
// left out): with `pattern` in place of the one at `index`, or added after
// the others when `index` is -1.
QJsonArray patternsWith(const QJsonObject& setup, int index, const QJsonObject& pattern);
// The setup's patterns without the one at `index` (Ungroup: its
// operations stay, cut once).
QJsonArray patternsWithout(const QJsonObject& setup, int index);
// The setup's patterns with `suppressed` of the one at `index` set.
QJsonArray patternsSuppressed(const QJsonObject& setup, int index, bool suppressed);
// The setup's patterns with the operation (its id) out of its pattern; a
// pattern left with none goes.
QJsonArray patternsWithoutOperation(const QJsonObject& setup, int operation);
// Whether the operation can leave its pattern alone: the pattern's first
// or last operation (one in between would split it), and not its only one
// (Ungroup does that).
bool canLeavePattern(const QJsonObject& setup, int operation);

// The copies typed in the panel's Skipped Copies ("3, 5"; empty: none) as
// numbers in order (copy 1 is the operations where they are). A word that
// is not a copy number gives `why`.
QList<int> skippedCopies(const QString& text, QString* why);
// The numbers as the field shows them: "3, 5".
QString skippedCopiesText(const QJsonArray& skipped);

// What Sort by Tool did (PT3), in a sentence for the status line: the
// tool changes now and before from cam_setup_sort_by_tool's `result`, and
// why the first operation `kept` apart from its tool's others stays where
// it is (its name from `setup`, as cam_setups gives it), with how many
// more there are.
QString sortByToolWords(const QJsonObject& result, const QJsonObject& setup);

} // namespace mitcad::cam
