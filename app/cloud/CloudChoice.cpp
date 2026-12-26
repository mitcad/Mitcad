// SPDX-License-Identifier: MIT
#include "CloudChoice.hpp"

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QLocale>

namespace mitcad {
namespace {

// The dialog's texts, in the context CloudDialogs (lupdate records them).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(CloudDialogs)
};

} // namespace

HeldChoice heldChoice(const QJsonObject& waiting) {
  const QString file = QFileInfo(waiting.value(QStringLiteral("path")).toString()).completeBaseName();
  const QString state = waiting.value(QStringLiteral("state")).toString();
  const bool second = waiting.value(QStringLiteral("can_save_copy")).toBool();
  const HeldChoice::Option saveCopy{QStringLiteral("save_copy"),
                                    Text::tr("Save mine as a new file “%1”").arg(QStringLiteral("%1 (mine)").arg(file))};
  HeldChoice choice;
  if (state == QLatin1String("conflict")) {
    const QJsonObject newer = waiting.value(QStringLiteral("newer")).toObject();
    const QString who = newer.value(QStringLiteral("author_name")).toString();
    const QDateTime when = QDateTime::fromString(newer.value(QStringLiteral("created_at")).toString(), Qt::ISODate);
    const QDateTime first =
        QDateTime::fromSecsSinceEpoch(static_cast<qint64>(waiting.value(QStringLiteral("first_saved")).toDouble()));
    choice.heading = Text::tr("%1 was saved by %2 at %3")
                         .arg(file, who, QLocale().toString(when.toLocalTime().time(), QLocale::ShortFormat));
    choice.words = Text::tr("Your changes since %1 are not in that version.")
                       .arg(QLocale().toString(first.time(), QLocale::ShortFormat));
    choice.options = {
        {QStringLiteral("keep_mine"), Text::tr("Keep mine as the newest version (%1's stays in history)").arg(who)},
        {QStringLiteral("take_theirs"),
         Text::tr("Take %1's version (yours is kept as a copy on this computer)").arg(who)}};
    if (second) {
      choice.options.append(saveCopy);
    }
    return choice;
  }
  if (state == QLatin1String("gone")) {
    choice.heading = Text::tr("%1 is no longer in MitCad Cloud for you").arg(file);
    choice.words = Text::tr("It was deleted, or your access to it was removed. Your copy is not saved there.");
  } else {
    choice.heading = Text::tr("You can read %1 but not change it").arg(file);
    choice.words =
        second ? Text::tr("Your save is kept on this computer. Ask for edit access, or keep your changes as a new file.")
               : Text::tr("Your save is kept on this computer. Ask for edit access to save it in MitCad Cloud.");
  }
  if (second) {
    choice.options.append(saveCopy);
  }
  choice.options.append(
      HeldChoice::Option{QStringLiteral("keep_local"), Text::tr("Keep mine on this computer only")});
  return choice;
}

QString resolvedText(const QJsonObject& resolved, const QString& root) {
  const QString choice = resolved.value(QStringLiteral("choice")).toString();
  const QString copy = resolved.value(QStringLiteral("copy")).toString();
  if (copy.isEmpty()) {
    return {};
  }
  if (choice == QLatin1String("save_copy")) {
    return QCoreApplication::translate("mitcad::CloudController", "Your changes are saved as %1.")
        .arg(QFileInfo(copy).fileName());
  }
  return QCoreApplication::translate("mitcad::CloudController",
                                     "Your version is kept on this computer in the project's folder %1.")
      .arg(QDir::toNativeSeparators(QFileInfo(QDir(root).filePath(copy)).path()));
}

bool fileReplaced(const QJsonObject& resolved) {
  return !resolved.value(QStringLiteral("copy")).toString().isEmpty() &&
         !resolved.value(QStringLiteral("saved_again")).toBool();
}

} // namespace mitcad
