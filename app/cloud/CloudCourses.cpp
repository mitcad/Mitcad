// SPDX-License-Identifier: MIT
// The tutorial courses from MitCad Cloud installed on this computer
// (mitcad#2401): see CloudCourses.hpp.
#include "CloudCourses.hpp"

#include <QJsonArray>
#include <QJsonValue>
#include <QUrl>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "CloudClient.hpp"

namespace mitcad {
namespace {

// A service's address as a person reads it: its host (and port).
QString hostOf(const QString& service) {
  const QUrl url(service);
  if (url.host().isEmpty()) {
    return service;
  }
  return url.port() > 0 ? QStringLiteral("%1:%2").arg(url.host()).arg(url.port()) : url.host();
}

} // namespace

QVector<CloudLesson> installedCloudLessons(const QString& root) {
  const QJsonArray courses = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("tutorial_courses")},
                                              {QStringLiteral("folder"), root}})
                                 .value(QStringLiteral("courses"))
                                 .toArray();
  QVector<CloudLesson> lessons;
  for (const QJsonValue& value : courses) {
    const QJsonObject course = value.toObject();
    const QString publication = course.value(QStringLiteral("publication")).toString();
    for (const QJsonValue& problem : course.value(QStringLiteral("problems")).toArray()) {
      qWarning().noquote() << QStringLiteral("Tutorials: MitCad Cloud course %1: %2")
                                  .arg(publication, logname::text(problem.toString()));
    }
    CloudLesson lesson;
    lesson.course = publication;
    lesson.courseTitle = course.value(QStringLiteral("title")).toString();
    lesson.author = course.value(QStringLiteral("author")).toString();
    lesson.service = course.value(QStringLiteral("service")).toString();
    lesson.serviceHost = hostOf(lesson.service);
    for (const QJsonValue& entry : course.value(QStringLiteral("tutorials")).toArray()) {
      lesson.tutorial = entry.toObject();
      lesson.folder = lesson.tutorial.value(QStringLiteral("folder")).toString();
      lesson.page = lesson.tutorial.value(QStringLiteral("start_path")).toString();
      lessons.append(lesson);
    }
  }
  return lessons;
}

} // namespace mitcad
