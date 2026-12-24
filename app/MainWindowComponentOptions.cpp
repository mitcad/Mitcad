// SPDX-License-Identifier: MIT
// Options on tool cards (mitcad#2778; app/COMMANDS.md, "Edit Options" and
// "Component libraries"):
//
// - Edit Options' card (commands/EditOptionsCommand.hpp), opened on a
//   component by the Browser's gear and Edit Options… (editComponentOptions):
//   its content is an EditOptionsPanel in the command's panel. Its model
//   reads take the card's applied preview back first
//   (CommandSession::takeBackPreviewForRead), so that its form compares with
//   the component's values before the card; each change previews again.
// - Place Component's options (commands/MountCommands.hpp): a configurable
//   part's form or choosers (PlacingOptions) under the placing inputs; a
//   change sets the part's row and values, and the preview follows with the
//   pick kept.
#include "MainWindow.hpp"

#include <exception>
#include <memory>

#include <QJsonObject>
#include <QPointer>
#include <QtLogging>

#include "commands/EditOptionsCommand.hpp"
#include "commands/MountCommands.hpp"
#include "files/Libraries.hpp"
#include "forms/ParameterForm.hpp"
#include "framework/CommandPanel.hpp"
#include "framework/CommandSession.hpp"
#include "framework/ModelMessages.hpp"
#include "library/EditOptionsPanel.hpp"
#include "library/PlacingOptions.hpp"

namespace mitcad {
namespace {

// The card's own inputs and its options form in one label column and one
// control column (mitcad#5567; docs/ui-conventions.md, "A parameter
// form"): the form's label column leaves the card's labels their room,
// and the card's fields start and end where the form's controls do, as
// the form's width changes. The card's rows are one more group of the
// form's layout (mitcad#5731): on their lines while a row of the form is
// on its line in that column and the card's fields have their room
// there, else under their labels, ending where the form's controls end.
void alignWithForm(CommandPanel& panel, ParameterForm* form) {
  if (form == nullptr) {
    return;
  }
  form->setOuterRows(panel.inputControlsNeed(), panel.inputFieldsNeed());
  const QPointer<ParameterForm> guarded(form);
  QObject::connect(form, &ParameterForm::columnsChanged, &panel, [&panel, guarded] {
    if (guarded) {
      panel.alignInputs(guarded, guarded->controlsStart(), guarded->controlsEnd(), guarded->outerInLine());
    }
  });
  QObject::connect(&panel, &CommandPanel::inputNeedsChanged, form, [&panel, guarded] {
    if (guarded) {
      guarded->setOuterRows(panel.inputControlsNeed(), panel.inputFieldsNeed());
    }
  });
  panel.alignInputs(form, form->controlsStart(), form->controlsEnd(), form->outerInLine());
}

} // namespace

void MainWindow::editComponentOptions(const QJsonObject& target) {
  if (!m_optionsCard) {
    return;
  }
  // A command's panel is open (this card, or another command's): it keeps
  // what it was opened on.
  if (m_session) {
    qDebug().noquote() << QStringLiteral("Edit Options not opened for %1")
                              .arg(target.value(QStringLiteral("name")).toString());
    showStatus(tr("Edit Options opens once the open panel is closed."), NoticeLevel::Information);
    return;
  }
  m_optionsCard->target = target;
  startCommand(QString::fromLatin1(kEditOptionsCommand), Selection(), nullptr);
  if (!m_session || m_session->def().id != QLatin1String(kEditOptionsCommand)) {
    // Not opened (another command's panel is open): nothing waits for it.
    m_optionsCard->target = QJsonObject();
    qDebug().noquote() << QStringLiteral("Edit Options not opened for %1")
                              .arg(target.value(QStringLiteral("name")).toString());
  }
}

void MainWindow::addComponentOptions(CommandPanel& panel, const CommandDef& def) {
  const QPointer<CommandSession> session = m_session;
  if (def.id == QLatin1String(kEditOptionsCommand)) {
    if (!m_optionsCard || m_optionsCard->target.isEmpty()) {
      return;
    }
    const QJsonObject target = m_optionsCard->target;
    const QString name = target.value(QStringLiteral("name")).toString();
    // The design as it was before the card: its applied preview taken back
    // for the read, applied again once the event loop turns.
    JsonRunner query = [this, session](const QJsonObject& request) -> QJsonObject {
      if (session) {
        session->takeBackPreviewForRead();
      }
      try {
        return model().queryObject(request);
      } catch (const std::exception& error) {
        return QJsonObject{{QStringLiteral("error"),
                            QJsonObject{{QStringLiteral("message"), modelMessage(error.what())}}}};
      }
    };
    auto* options = new EditOptionsPanel(query, target.value(QStringLiteral("component")).toString(), name,
                                         target.value(QStringLiteral("library_table")).toObject(), &panel);
    // A design linked with its components changes its configuration row
    // here (mitcad#2695).
    if (target.value(QStringLiteral("offer_rows")).toBool()) {
      options->offerRows();
    }
    // The occurrence it was opened on and how many the component has
    // (mitcad#2691): the scope, and the options kept per occurrence.
    options->setOccurrence(target.value(QStringLiteral("occurrence")).toString(),
                           target.value(QStringLiteral("occurrences")).toInt(1),
                           target.value(QStringLiteral("shown_name")).toString());
    m_optionsCard->panel = options;
    connect(options, &EditOptionsPanel::changed, this, [session] {
      if (session) {
        session->previewAgain();
      }
    });
    panel.addSection(options);
    alignWithForm(panel, options->form());
    qDebug().noquote() << QStringLiteral("Edit Options opened for %1").arg(name);
    if (session) {
      session->previewAgain();
    }
    return;
  }
  if (def.id == QLatin1String(kMountPartCommand)) {
    if (!m_mountPart || m_mountPart->library.isEmpty()) {
      return;
    }
    const std::shared_ptr<MountPart> part = m_mountPart;
    PlacingOptions::Start start;
    start.library = part->library;
    start.formConfig = part->formConfig;
    start.formValues = part->formValues;
    start.table = part->table;
    start.parameters = part->parameters;
    // The library design's form asked of this design's model, which reads
    // it in the values tried (as Insert from Library asks it).
    JsonRunner formQuery = [this](const QJsonObject& request) -> QJsonObject {
      try {
        return model().queryObject(request);
      } catch (const std::exception& error) {
        return QJsonObject{{QStringLiteral("error"),
                            QJsonObject{{QStringLiteral("message"), modelMessage(error.what())}}}};
      }
    };
    auto* options = new PlacingOptions(formQuery, libraryCommand, start, &panel);
    if (!options->hasOptions()) {
      delete options;
      part->takeEdits = nullptr;
      return;
    }
    const QPointer<PlacingOptions> guarded(options);
    part->takeEdits = [guarded] { return guarded && guarded->takeEdits(); };
    connect(options, &PlacingOptions::changed, this, [part, guarded, session] {
      if (!guarded) {
        return;
      }
      part->parameters = guarded->parameters();
      if (const QString row = guarded->config(); row.isEmpty()) {
        part->library.remove(QStringLiteral("config"));
      } else {
        part->library.insert(QStringLiteral("config"), row);
      }
      qInfo().noquote() << QStringLiteral("Place Component options: %1").arg(guarded->summary());
      // The pick stays; the part shows there with its new options.
      if (session) {
        session->previewAgain();
      }
    });
    panel.addSection(options);
    alignWithForm(panel, options->form());
  }
}

} // namespace mitcad
