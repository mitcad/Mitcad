// SPDX-License-Identifier: MIT
#pragma once

// The tutorial courses from MitCad Cloud installed on this computer
// (mitcad#2401), apart from any list that shows them: each lesson of each
// course in the tutorial store, read by the core (`tutorial_courses`,
// core/cloud/src/tutorial.rs; no network). The Start page's tutorials
// (Help › Tutorials…, tutorials/TutorialChoice.hpp) list them after the
// sources' tutorials. Installing a course from a link and Update's part
// (`tutorial_course_install`, `tutorial_courses_update`) are the window's,
// cloud/MainWindowCloudTutorials.cpp.
//
// Logged: "Tutorials: MitCad Cloud course <id>: <problem>" (a warning, for
// each problem the core found in an installed course).

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad {

// A lesson of an installed course.
struct CloudLesson {
  // The course: its publication's id, its title, its author ("" unknown)
  // and its service's host (and port) as a person reads it.
  QString course;
  QString courseTitle;
  QString author;
  QString serviceHost;
  // The service's address as the course's record keeps it (the key of the
  // course's trust, mitcad#2679).
  QString service;
  // The lesson's installed folder and its first page.
  QString folder;
  QString page;
  // The lesson's manifest as `tutorial_courses` gives it ("id", "title",
  // "description", "language", "version", "license", "min_mitcad").
  QJsonObject tutorial;
};

// The lessons of the courses installed in the tutorial store `root`, each
// course's in its order.
QVector<CloudLesson> installedCloudLessons(const QString& root);

} // namespace mitcad
