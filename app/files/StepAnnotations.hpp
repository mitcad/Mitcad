// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QJsonObject>
#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// The annotations of STEP AP242 files in the application (mitcad#7236).

// Import or Open of a STEP file that has annotations as data: with them
// (true, the default) or the bodies only (false); nothing when cancelled.
std::optional<bool> askStepAnnotations(QWidget* parent, const QString& file);

// What an import_file reply says of the annotations that came in otherwise
// than the file has them, or not: a line each, for the status and the log.
QStringList annotationRemarks(const QJsonObject& imported);

// The Import Report of a file's annotations: how many came in and as what,
// and a row for each remark. Nothing for a reply without remarks.
void showAnnotationReport(QWidget* parent, const QString& file, const QJsonObject& imported);

} // namespace mitcad
