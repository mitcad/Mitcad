// SPDX-License-Identifier: MIT
#include "LinkedFiles.hpp"

#include <QDir>
#include <QFileInfo>
#include <QRegularExpression>

namespace mitcad {

std::optional<LinkedRefusal> linkedRefusal(const QString& message) {
  // core/model/src/document/components.rs, DocState::editable. The name
  // starts the message or follows a command's own words ("…: ").
  static const QRegularExpression refusal(
      QStringLiteral(R"((?:^|:\s)([^:\n]+?) is linked from (.+?); it changes only with that file(?:\.\s+([^\n]+))?)"));
  const QRegularExpressionMatch match = refusal.match(message);
  if (!match.hasMatch()) {
    return std::nullopt;
  }
  const QString component = match.captured(1).trimmed();
  // A component of a design linked with its components (mitcad#2209): the
  // name read is "<name> is part of <design>, which" (mitcad#3617: the
  // owner whose source commands the notice offers).
  static const QRegularExpression partOf(QStringLiteral(R"(^(.+?) is part of (.+), which$)"));
  const QRegularExpressionMatch part = partOf.match(component);
  const QString owner = part.hasMatch() ? part.captured(2).trimmed() : component;
  // And that component's own name (mitcad#3894).
  const QString inner = part.hasMatch() ? part.captured(1).trimmed() : QString();
  // What the model adds after it (mitcad#4005: Pose Component on a part of
  // a linked design points to Flexible).
  return LinkedRefusal{component, match.captured(2).trimmed(), owner, inner, match.captured(3).trimmed()};
}

QString linkedFilePath(const QString& designFile, const QString& path) {
  if (path.isEmpty()) {
    return QString();
  }
  if (QDir::isAbsolutePath(path)) {
    return QDir::cleanPath(path);
  }
  if (designFile.isEmpty()) {
    return QString();
  }
  const QDir folder = QFileInfo(designFile).absoluteDir();
  return QDir::cleanPath(folder.absoluteFilePath(path));
}

bool sameFile(const QString& a, const QString& b) {
  if (a.isEmpty() || b.isEmpty()) {
    return false;
  }
  const QString canonicalA = QFileInfo(a).canonicalFilePath();
  const QString canonicalB = QFileInfo(b).canonicalFilePath();
  if (!canonicalA.isEmpty() && !canonicalB.isEmpty()) {
    return canonicalA == canonicalB;
  }
  return QDir::cleanPath(QFileInfo(a).absoluteFilePath()) == QDir::cleanPath(QFileInfo(b).absoluteFilePath());
}

} // namespace mitcad
