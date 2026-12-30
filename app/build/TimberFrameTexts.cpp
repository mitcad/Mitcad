// SPDX-License-Identifier: MIT
#include "TimberFrameTexts.hpp"

#include <algorithm>
#include <iterator>

#include <QByteArray>
#include <QCoreApplication>
#include <QJsonValue>
#include <QObject>
#include <QStringList>

namespace mitcad::build {

namespace {

// The roles of one word. The list of the model's messages holds texts of
// two words or more (docs/translations.md "The model's messages"), so
// "king stud" is one of those and these are marked here.
const char* const kOneWordMembers[] = {
    //: A timber frame's member, after its count: an upright of a wall.
    QT_TRANSLATE_NOOP("FrameMember", "stud"),
    //: A timber frame's member, after its count: a floor's beam.
    QT_TRANSLATE_NOOP("FrameMember", "joist"),
    //: A timber frame's member, after its count: a roof's sloping beam.
    QT_TRANSLATE_NOOP("FrameMember", "rafter"),
    //: A timber frame's member, after its count: the beam over an opening, no title.
    QT_TRANSLATE_NOOP("FrameMember", "header"),
    //: A timber frame's member, after its count: the timber under a window's opening.
    QT_TRANSLATE_NOOP("FrameMember", "sill"),
    //: A timber frame's member, after its count: a short piece between two joists.
    QT_TRANSLATE_NOOP("FrameMember", "blocking"),
};

} // namespace

QString frameMemberName(const QString& role) {
  const QByteArray source = role.toUtf8();
  const bool oneWord = std::any_of(std::begin(kOneWordMembers), std::end(kOneWordMembers),
                                   [&source](const char* name) { return source == name; });
  return oneWord ? QCoreApplication::translate("FrameMember", source.constData())
                 : QCoreApplication::translate("ModelMessage", source.constData());
}

FrameText frameMemberCounts(const QJsonObject& roles) {
  QStringList shown;
  QStringList logged;
  for (auto it = roles.begin(); it != roles.end(); ++it) {
    const QString count = QString::number(it.value().toInt());
    //: %1 a count, %2 a timber frame's member in the singular: "5 stud". Where the
    //: name would need another form after a count, "%2: %1".
    shown << QCoreApplication::translate("FrameMember", "%1 %2", "count and member")
                 .arg(count, frameMemberName(it.key()));
    logged << QStringLiteral("%1 %2").arg(count, it.key());
  }
  return {shown.join(QStringLiteral(", ")), logged.join(QStringLiteral(", "))};
}

FrameText frameSplices(const QJsonArray& splices) {
  QStringList shown;
  QStringList logged;
  double longest = 0.0;
  for (const QJsonValue& entry : splices) {
    const QJsonObject splice = entry.toObject();
    QStringList at;
    for (const QJsonValue& joint : splice.value(QStringLiteral("at")).toArray()) {
      at << QString::number(joint.toDouble(), 'f', 0);
    }
    const QString role = splice.value(QStringLiteral("role")).toString();
    shown << QObject::tr("%1 at %2 mm").arg(frameMemberName(role), at.join(QStringLiteral(", ")));
    logged << QStringLiteral("%1 %2").arg(role, at.join(QStringLiteral(" ")));
    longest = std::max(longest, splice.value(QStringLiteral("longest")).toDouble());
  }
  if (shown.isEmpty()) {
    return {};
  }
  return {QObject::tr("Spliced over studs, pieces up to %1 mm: %2")
              .arg(QString::number(longest, 'f', 0), shown.join(QStringLiteral("; "))),
          logged.join(QStringLiteral(", "))};
}

} // namespace mitcad::build
