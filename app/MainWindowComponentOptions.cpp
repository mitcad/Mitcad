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
// - Piping's panel on a placed pipe or fitting (mitcad#7161,
//   commands/BuildPipingCommand.hpp), by a double-click on it and by Edit
//   Piping… in its menus.
// - Place Component's options (commands/MountCommands.hpp): a configurable
//   part's form or choosers (PlacingOptions) under the placing inputs, with
//   the size's designation and articles (mitcad#6923); a change sets the
//   part's row, standard and values, and the preview follows with the pick
//   kept. The size follows the hole clicked until it is set by hand
//   (mitcad#6920).
#include "MainWindow.hpp"

#include <exception>
#include <memory>
#include <utility>

#include <QJsonObject>
#include <QPointer>
#include <QtLogging>

#include "cloud/PipingLibraries.hpp"
#include "commands/BuildPipingCommand.hpp"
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

bool MainWindow::editsPiping(const QString& occurrence) const {
  return !windowReadOnly() && PipingLibraries::instance().shown() && !pipingPartAt(occurrence, *this).isEmpty();
}

void MainWindow::editPiping(const QString& occurrence) {
  if (m_session) {
    showStatus(tr("Piping opens once the open panel is closed."), NoticeLevel::Information);
    return;
  }
  SelectionItem item{SelectKind::Component, m_snapshot.occurrenceComponent(occurrence), QString(), QString()};
  item.occurrence = occurrence;
  startCommand(QString::fromLatin1(kPipingEditCommand), {item}, nullptr);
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
    start.component = part->component;
    start.suppliers = part->suppliers;
    start.supplierFilter = part->supplierFilter;
    start.parameters = part->parameters;
    // The library design's form asked of this design's model, which reads
    // it in the values tried.
    JsonRunner formQuery = [this](const QJsonObject& request) -> QJsonObject {
      try {
        return model().queryObject(request);
      } catch (const std::exception& error) {
        return QJsonObject{{QStringLiteral("error"),
                            QJsonObject{{QStringLiteral("message"), modelMessage(error.what())}}}};
      }
    };
    auto* options = new PlacingOptions(formQuery, libraryCommand, start, &panel);
    // The part as the options have it, from the start on (mitcad#6923: a
    // table's first row, chosen by its filters, is the card's to say). True
    // when the threads it offers changed.
    const auto take = [](MountPart& into, const PlacingOptions& chosen) {
      const auto put = [&into](const QString& key, const QString& value) {
        if (value.isEmpty()) {
          into.library.remove(key);
        } else {
          into.library.insert(key, value);
        }
      };
      put(QStringLiteral("config"), chosen.config());
      put(QStringLiteral("standard"), chosen.standard());
      into.parameters = chosen.parameters();
      into.formConfig = chosen.formConfig();
      into.formValues = chosen.formValues();
      const bool threads = chosen.offersThreads().value_or(into.offersThreads);
      return std::exchange(into.offersThreads, threads) != threads;
    };
    if (take(*part, *options) && session) {
      session->refreshPanel();
    }
    if (!options->hasContent()) {
      delete options;
      part->takeEdits = nullptr;
      part->showSize = nullptr;
      return;
    }
    const QPointer<PlacingOptions> guarded(options);
    part->takeEdits = [guarded] { return guarded && guarded->takeEdits(); };
    // The size a hole chose (mitcad#6920), shown with the preview that has
    // it already: nothing to preview again. True when the panel changed with
    // it (the threads that size offers).
    const std::weak_ptr<MountPart> own(part); // (the part holds this)
    part->showSize = [guarded, own, take](const QJsonObject& size) {
      const std::shared_ptr<MountPart> placed = own.lock();
      if (!guarded || !placed || !guarded->showSize(size)) {
        return false;
      }
      qInfo().noquote() << QStringLiteral("Place Component size follows the hole: %1").arg(guarded->summary());
      return take(*placed, *guarded);
    };
    connect(options, &PlacingOptions::optionSet, this,
            [this, part](const QString& option, bool byHand) { setByHand(*part, *this, option, byHand); });
    connect(options, &PlacingOptions::changed, this, [part, guarded, session, take] {
      if (!guarded) {
        return;
      }
      const bool threadsChanged = take(*part, *guarded);
      qInfo().noquote() << QStringLiteral("Place Component options: %1").arg(guarded->summary());
      // The pick stays; the part shows there with its new options.
      if (session) {
        if (threadsChanged) {
          session->refreshPanel();
        }
        session->previewAgain();
      }
    });
    panel.addSection(options);
    // At the origin the card has no inputs of its own to line up with the
    // form (mitcad#6923).
    if (!part->frames.isEmpty()) {
      alignWithForm(panel, options->form());
    }
  }
}

} // namespace mitcad
