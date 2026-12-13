// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Sketch › Projected line width (mitcad#4536, GitHub
// mitcad/Mitcad#1491; app/COMMANDS.md "Projected curves' line width"): how
// wide projected sketch curves are drawn, so that one lying on the edge of
// the body it was projected from can be told apart from that edge.
//   - Thin (2 logical pixels, as the other curves; the default), Normal (3),
//     Thick (4): the steps of Constrained line width (mitcad#3201). The view
//     multiplies them by its device pixel ratio.
// Kept in the application's settings ("sketch/projectedLineWidth": "thin",
// "normal" or "thick"); a change goes to every open window at once
// (ProjectedCurveWidthNotifier::changed, OcctViewer::setProjectedLineWidth).

#include <optional>

#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

enum class ProjectedLineWidth { Thin, Normal, Thick };

QString projectedLineWidthId(ProjectedLineWidth width);
std::optional<ProjectedLineWidth> projectedLineWidthFromId(const QString& id);

// The line width in logical pixels: Thin 2, Normal 3, Thick 4.
double projectedCurveWidth(ProjectedLineWidth width);

// The setting above; an unknown or missing value is Thin.
ProjectedLineWidth loadProjectedLineWidth(const QSettings& settings);
void storeProjectedLineWidth(QSettings& settings, ProjectedLineWidth width);

// The application's choice (QSettings of the application), read once and
// kept until saveProjectedLineWidth changes it.
ProjectedLineWidth savedProjectedLineWidth();
// Saves the choice and tells ProjectedCurveWidthNotifier; false when it was
// already so.
bool saveProjectedLineWidth(ProjectedLineWidth width);

// Tells the windows that the choice changed (saveProjectedLineWidth).
class ProjectedCurveWidthNotifier : public QObject {
  Q_OBJECT

public:
  static ProjectedCurveWidthNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
