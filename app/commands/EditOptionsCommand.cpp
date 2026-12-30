// SPDX-License-Identifier: MIT
// Edit Options as a tool card (mitcad#2778): see EditOptionsCommand.hpp.
#include "EditOptionsCommand.hpp"

#include <utility>

#include <QJsonArray>
#include <QObject>
#include <QString>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../browser/DocumentSnapshot.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../library/EditOptionsPanel.hpp"
#include "../library/KeptThreads.hpp"

namespace mitcad {
namespace {

QString nameOf(const EditOptionsCard& card) { return card.target.value(QStringLiteral("name")).toString(); }

QJsonArray commandsOf(const EditOptionsCard& card) {
  return card.panel ? card.panel->commands() : QJsonArray();
}

CommandDef editOptionsCommand(const std::shared_ptr<EditOptionsCard>& card, DocumentHost& host) {
  CommandDef def;
  def.id = QString::fromLatin1(kEditOptionsCommand);
  def.name = QObject::tr("Edit Options");
  def.icon = QStringLiteral("parameters");
  def.tooltip = QObject::tr("Changes an inserted component's options, shown in the view as they are chosen");
  def.keywords = {QStringLiteral("options"), QStringLiteral("configure"), QStringLiteral("configuration"),
                  QStringLiteral("library"), QStringLiteral("component")};
  def.kind = CommandDef::Kind::Feature;
  def.mode = CommandDef::Mode::Model;
  // Opened on a component from the Browser only.
  def.enabled = [card] { return !card->target.isEmpty(); };
  // The options applied for the preview, taken back on a change and by
  // Cancel; OK keeps them as one undo step.
  def.sketchCommand = true;
  def.build = [card](const CommandState&, const CommandContext&) {
    return Built::of(QJsonObject{{QStringLiteral("commands"), commandsOf(*card)}});
  };
  def.sketchPreviewShown = [card](const QJsonObject& answer) {
    card->answer = answer;
    if (card->panel) {
      card->panel->previewed(answer);
    }
  };
  // The threads that stay cosmetic are told at their check box
  // (mitcad#7715).
  def.messageAnswer = withoutKeptThreads;
  // The bodies' volumes as the card opens, before any preview: OK logs
  // what changed, as a model command run by the window does.
  def.init = [card](CommandState&, const CommandContext& context) { card->volumes = bodyVolumes(context); };
  // Named as the model names one change of options.
  def.undoLabel = [card](const CommandState&, const CommandContext&) {
    return QObject::tr("Change Options of %1").arg(nameOf(*card));
  };
  def.confirming = [card](CommandState&, const CommandContext&) {
    if (!card->panel) {
      return false;
    }
    const bool changed = card->panel->takeEdits();
    qInfo().noquote() << QStringLiteral("Edit Options accepted: %1").arg(card->panel->summary());
    return changed;
  };
  def.describe = [card, &host](const CommandState&, const CommandContext& context) {
    if (commandsOf(*card).isEmpty()) {
      return QStringLiteral("Edit Options closed without a change");
    }
    logVolumeChanges(context, card->volumes);
    const QString name = nameOf(*card);
    // The threads that stay cosmetic, also after the card closed
    // (mitcad#7715).
    const QString kept = keptThreadsText(card->answer);
    const NoticeLevel level = kept.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning;
    // This occurrence alone took a component that has these values already
    // (mitcad#2691): said, as nothing new shows in the Browser.
    if (card->answer.value(QStringLiteral("reused")).toBool()) {
      const QString reused = card->answer.value(QStringLiteral("name")).toString();
      qInfo().noquote() << QStringLiteral("Edit Options of %1: reused %2").arg(name, reused);
      host.showStatus(
          withKeptThreads(QObject::tr("The occurrence now uses %1, which has these options already.").arg(reused),
                          kept),
          level);
    } else if (!kept.isEmpty()) {
      host.showStatus(withKeptThreads(QObject::tr("Changed the options of %1.").arg(name), kept), level);
    }
    return QStringLiteral("Edit Options of %1: %2").arg(name, card->panel ? card->panel->summary() : QString());
  };
  def.ended = [card](bool committed) {
    if (!committed) {
      qInfo().noquote() << QStringLiteral("Edit Options closed without a change");
    }
    card->target = QJsonObject();
    card->answer = QJsonObject();
    card->volumes = QJsonObject();
  };
  return def;
}

} // namespace

void registerEditOptionsCommand(CommandRegistry& registry, DocumentHost& host, std::shared_ptr<EditOptionsCard> card) {
  registry.add(editOptionsCommand(card, host));
}

} // namespace mitcad
