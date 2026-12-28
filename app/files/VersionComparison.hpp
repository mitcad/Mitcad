// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad {

// A model message in the interface language: `modelMessage`, or a test's
// own.
using ModelText = std::function<QString(const QString& english)>;

// A version's changes for a person (the version history's `changes`, the
// diff's summary; mitcad#3077) in the interface language: its parts joined
// by ", " ("features added: 1", "d3 20 mm -> 25 mm"), each shown as
// `shownComparisonPart` shows it; a part that is no template's and no
// fixed word stays as it is.
QString shownVersionChanges(const QString& english, const ModelText& model);

// The comparison of two versions for a person (the diff's `plain_text`,
// mitcad#1741) in the interface language, part by part (mitcad#3148):
// "No differences", "Summary: <changes>", the section titles ("Timeline:"),
// and each indented line of a section, "<name>: <parts>" (the name as it
// is), "Total: <parts>" or "warning: <model message>". Its parts are
// joined by "; ", a part's pieces by ", ". The structure and the diff's
// fixed words ("added", "suppressed", "added after %1", "volume %1") are
// the application's own texts (the context VersionComparison); any other
// part goes to `model`. Names, numbers, values and field names stay as
// they are; in English the text comes back unchanged.
QString shownVersionComparison(const QString& english, const ModelText& model);

// One part of a comparison's line or summary: a fixed word or form of the
// diff in the application's words, else `model`'s, else its pieces
// (", ") so, else as it is.
QString shownComparisonPart(const QString& english, const ModelText& model);

// The design's CAM in a comparison (mitcad#7223): the section "CNC:", a
// setup's line with those of what differs in it under it.

// `model` that also shows the fields of a setup, an operation or a tool
// ("Feed 800 mm/min -> 1000 mm/min", "Geometry changed") by the names their
// panels give them in the interface language: `cam` is the comparison's
// `cam`, whose fields say their labels.
ModelText withCamLabels(const QJsonObject& cam, const ModelText& model);

// A line of the section that stands for something the Browser has a row of:
// a setup, an operation or a toolpath pattern that is not deleted.
struct CamComparisonLine {
  int line = 0;       // of the text, the first 0
  QJsonObject target; // {"cam_operation": 5}
  QString name;
};

// Those lines of a comparison's text (`plain_text`, translated or not) by
// its `cam`, in order.
QVector<CamComparisonLine> camComparisonLines(const QString& text, const QJsonObject& cam);

} // namespace mitcad
