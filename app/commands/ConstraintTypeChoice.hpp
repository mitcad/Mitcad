// SPDX-License-Identifier: MIT
#pragma once

// The types of the Constraint panels' Type list and its Automatic row
// (commands/JointCommands.cpp), header only so that app.unit reads them
// (tests/constraint_type_label.cpp). The question before a move off
// assembly constraints names a row's type from the same table
// (motion/ConstraintBreakQuestion.cpp, mitcad#6202).

#include <QByteArray>
#include <QCoreApplication>
#include <QObject>
#include <QPair>
#include <QString>
#include <QVector>

namespace mitcad {

namespace cmd {

// The same alias as in CommandSupport.hpp, which needs the geometry.
using Choices = QVector<QPair<QString, QString>>;

// Every type an assembly constraint's row can have, in the list's order:
// the key the model stores and the type's name in English, a fixed choice
// label (translated in the context Choice, framework/Language.hpp).
inline const Choices& constraintTypes() {
  static const Choices types = {{QStringLiteral("align"), QStringLiteral("Align")},
                                {QStringLiteral("angle"), QStringLiteral("Angle")},
                                {QStringLiteral("center"), QStringLiteral("Center")},
                                {QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                {QStringLiteral("insert"), QStringLiteral("Insert")},
                                {QStringLiteral("insert_axis"), QStringLiteral("Insert (Axis)")}};
  return types;
}

} // namespace cmd

// The name in English of the type with the stored key `type`, for
// automaticTypeLabel or choiceText to translate; the key itself when the
// table has none, empty for none.
inline QString constraintTypeLabel(const QString& type) {
  for (const auto& [key, label] : cmd::constraintTypes()) {
    if (key == type) {
      return label;
    }
  }
  return type;
}

// The row's label: "Automatic" while the picks give no type, else
// "Automatic (<type>)" with the inferred type in the interface language.
// `typeLabel` is the type's fixed choice label in English, as the rows
// below it give it; it is translated in the context Choice, where the
// catalogues have it (QT_TRANSLATE_NOOP in framework/CommandPanel.cpp), as
// the panel cannot translate the formatted text (choiceLabel, mitcad#2527).
inline QString automaticTypeLabel(const QString& typeLabel) {
  if (typeLabel.isEmpty()) {
    return QObject::tr("Automatic");
  }
  const QByteArray source = typeLabel.toUtf8();
  return QObject::tr("Automatic (%1)").arg(QCoreApplication::translate("Choice", source.constData()));
}

} // namespace mitcad
