// SPDX-License-Identifier: MIT
// Change Parameters while a sketch or a feature is being created or edited
// (mitcad#564): SKETCH > MODIFY's entry, the SOLID entry and the command
// search while a panel is open, a button in the panel's title row, and the
// parameter table's commands run as the window's mode needs them.
//
// In sketch mode a change is a model command and an undo step as any
// sketch action (Undo in the sketch takes it back; the edit of an existing
// sketch makes it part of its one undo step at Finish Sketch), and the
// sketch is read again, so its dimensions and geometry follow. While a
// panel is open, its session runs it outside the command's undo range
// (CommandSessionParameters.cpp): Cancel keeps it, OK adds or edits the
// feature after it; the names and expressions of an edited feature's own
// parameters stay the panel's.
//
// The Parameters window left open opens again in the next new or opened
// design and after a restart (mitcad#6701).
#include "MainWindow.hpp"

#include <exception>

#include <QAction>
#include <QApplication>
#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QSet>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

#include "WindowManager.hpp"
#include "browser/BrowserController.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/ParametersDialog.hpp"
#include "files/F3dImport.hpp"
#include "framework/Application.hpp"
#include "framework/Command.hpp"
#include "framework/CommandPanel.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/CommandSession.hpp"
#include "framework/IdleCall.hpp"
#include "framework/ParameterEdits.hpp"
#include "framework/SessionEnd.hpp"
#include "framework/UserText.hpp"
#include "platform/NativeDialogs.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeForms.hpp"
#endif
#include "sketch/SketchController.hpp"
#include "sketch/SketchModel.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The dialog's property that says its close is followed (once per dialog).
const char* const kFollowed = "mitcadParameterTableFollowed";

// Whether the Parameters window was open last (mitcad#6701): true once the
// user opens it, false once the user closes it.
const char* const kOpenSetting = "parameters/open";

// Whether a panel has a value field, also in a list's rows: where its
// expressions can use the parameters (the definition's inputs, a list's
// children).
template <typename Inputs>
bool hasValueInput(const Inputs& inputs) {
  for (const InputDef& input : inputs) {
    if (input.type == InputDef::Type::Value ||
        (input.type == InputDef::Type::List && hasValueInput(input.children))) {
      return true;
    }
  }
  return false;
}

} // namespace

void MainWindow::registerParameterEditCommands() {
  CommandDef def;
  def.id = QStringLiteral("sketch.parameters");
  def.name = tr("Edit Parameters…");
  def.icon = QStringLiteral("parameters");
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Sketch;
  def.tooltip = tr("User and model parameters; the sketch stays open and follows them");
  def.keywords = {QStringLiteral("parameters"), QStringLiteral("user parameter"), QStringLiteral("expression"),
                  QStringLiteral("fx")};
  def.enabled = [this] { return !windowReadOnly(); };
  def.run = [this] { openParameterTable(); };
  m_registry->add(def);
}

void MainWindow::openParameterTable(bool activate) {
  m_controller->openParameters(activate);
  ParametersDialog* dialog = m_controller->parametersDialog();
  if (dialog != nullptr && !dialog->property(kFollowed).toBool()) {
    dialog->setProperty(kFollowed, true);
    connect(dialog, &QDialog::finished, this, [this] {
      rememberParameterTableOpen(false);
      parameterTableClosed();
    });
    // No longer kept visible beside another design (mitcad#8100): it goes
    // with its tab at once.
    connect(dialog, &ParametersDialog::keepVisibleChanged, this, [this](bool keep) {
      if (!keep && !m_pageWindowsShown) {
        hidePageWindows();
      }
    });
  }
  rememberParameterTableOpen(true);
}

void MainWindow::rememberParameterTableOpen(bool open) {
  // One presented natively keeps nothing, as its place (mitcad#6043).
  const ParametersDialog* dialog = m_controller->parametersDialog();
  if (dialog == nullptr || dialog->testAttribute(Qt::WA_DontShowOnScreen)) {
    return;
  }
  // Closed with MitCad or with its design's window, not by the user: it was
  // left open.
  if (!open && (Application::quitting() || session_end::ending() ||
                (m_windowManager != nullptr && !m_windowManager->windows().contains(this)))) {
    return;
  }
  QSettings settings;
  if (settings.value(QLatin1String(kOpenSetting), false).toBool() == open) {
    return;
  }
  settings.setValue(QLatin1String(kOpenSetting), open);
  qInfo().noquote() << (open ? QStringLiteral("Parameters window: open at the next design (as left)")
                             : QStringLiteral("Parameters window: closed by the user, not reopened"));
}

void MainWindow::queueParameterTableReopen() {
  if (!m_parameterTableDue || m_parameterTableQueued) {
    return;
  }
  m_parameterTableQueued = true;
  afterEventWhenIdle(*this, this, [this] {
    m_parameterTableQueued = false;
    reopenParameterTable();
  });
}

void MainWindow::reopenParameterTable() {
  if (!m_parameterTableDue) {
    return;
  }
  if (nativeDialogsActive() || !QSettings().value(QLatin1String(kOpenSetting), false).toBool()) {
    m_parameterTableDue = false;
    return;
  }
  // No design on the screen yet: asked again when its window is presented
  // or the Start page is left.
  if (m_controller == nullptr || !isVisible() || m_noDesign || startPageShown()) {
    return;
  }
  // An import still computes the design, or a question waits for its
  // answer: after it, not over it.
  if (m_import || QApplication::activeModalWidget() != nullptr) {
    m_parameterTableQueued = true;
    QTimer::singleShot(250, this, [this] {
      m_parameterTableQueued = false;
      queueParameterTableReopen();
    });
    return;
  }
  m_parameterTableDue = false;
  // Where Edit Parameters is off, and over a drawing the design opened
  // with, nothing opens; one still open from the window's design before
  // shows this design's parameters already.
  const ParametersDialog* dialog = m_controller->parametersDialog();
  if (windowReadOnly() || drawingOpen() || (dialog != nullptr && dialog->isVisible())) {
    return;
  }
  // Where another design's window, still the active one, is now.
  if (auto* active = qobject_cast<ParametersDialog*>(QApplication::activeWindow())) {
    active->keepWindowPlace();
  }
  openParameterTable();
  qInfo().noquote() << QStringLiteral("Parameters window reopened for %1 (it was open)")
                           .arg(logname::design(documentName()));
}

bool MainWindow::settleHeldParameters(bool* applied) {
  ParametersDialog* dialog = m_controller != nullptr ? m_controller->parametersDialog() : nullptr;
  if (dialog == nullptr) {
    return true;
  }
  const ParametersDialog::HeldAnswer answer = dialog->settleHeldEdits();
  if (applied != nullptr) {
    *applied = answer == ParametersDialog::HeldAnswer::Applied;
  }
  if (answer != ParametersDialog::HeldAnswer::Kept) {
    return true;
  }
  // Back to the form that holds them.
  if (!dialog->testAttribute(Qt::WA_DontShowOnScreen)) {
    dialog->raise();
    dialog->activateWindow();
  }
  return false;
}

bool MainWindow::needsHeldParameters(const CommandDef& def) {
  if (def.duringCommands) {
    return false; // the view's
  }
  for (const char* const group : {"view.", "help.", "cloud.", "tools."}) {
    if (def.id.startsWith(QLatin1String(group))) {
      return def.id == QLatin1String("tools.run_script");
    }
  }
  // Those that close or replace this design ask as it goes (maybeSave).
  static const QSet<QString> without{
      QStringLiteral("solid.parameters"),       QStringLiteral("sketch.parameters"),
      QStringLiteral("manage.favorite_parameters"),
      QStringLiteral("edit.repeat"),            QStringLiteral("edit.select_all"),
      QStringLiteral("edit.invert_selection"),
      QStringLiteral("file.new"),               QStringLiteral("file.new_design"),
      QStringLiteral("file.new_with_preset"),   QStringLiteral("file.new_project"),
      QStringLiteral("file.open"),              QStringLiteral("file.open_from_project"),
      QStringLiteral("file.open_project"),      QStringLiteral("file.open_read_only"),
      QStringLiteral("file.open_remote"),       QStringLiteral("file.project_settings"),
      QStringLiteral("file.check_remote"),      QStringLiteral("file.remote_browser"),
      QStringLiteral("file.recover"),           QStringLiteral("file.close"),
      QStringLiteral("file.close_project"),     QStringLiteral("file.exit"),
      QStringLiteral("file.export_drawing_pack"),
  };
  return !without.contains(def.id);
}

void MainWindow::parameterTableClosed() {
  const ParameterEditScope scope = parameterScope();
  if (scope.isEmpty()) {
    return;
  }
  // Back to what stayed open: the panel or the sketch takes the keys again.
  if (!m_nativeUi) {
    window()->raise(); // the document frame's window too (mitcad#1172)
    activateWindow();
  }
  qDebug().noquote() << QStringLiteral("Parameters closed: back to %1")
                            .arg(scope.command.isEmpty() ? scope.sketch : scope.command);
}

void MainWindow::addParametersButton(CommandPanel& panel, const CommandDef& def) {
  if (hasValueInput(def.inputs) || def.parametersButton) {
    panel.addHeaderAction(m_registry->action(QStringLiteral("solid.parameters")));
  }
}

#ifdef MITCAD_MACOS_NATIVE_UI
// The AppKit command form's title row has the same button (mitcad#815).
void MainWindow::addParametersButton(NativeCommandForm& form, const CommandDef& def) {
  if (hasValueInput(def.inputs) || def.parametersButton) {
    form.addHeaderAction(m_registry->action(QStringLiteral("solid.parameters")));
  }
}
#endif

ParameterEditScope MainWindow::parameterScope() const {
  ParameterEditScope scope;
  if (m_sketch->isActive() && (m_mode == Mode::Sketch || (m_mode == Mode::Command && m_commandInSketch))) {
    scope.sketch = m_sketch->model().name;
  }
  if (m_mode == Mode::Command && m_session) {
    scope.command = m_session->def().name;
    if (m_session->isEditing()) {
      scope.editedFeature = m_session->editUid();
      const DocumentSnapshot::Feature* feature = m_snapshot.feature(scope.editedFeature);
      scope.editedName = feature != nullptr ? feature->name : QString();
      scope.editedShownName = feature != nullptr ? feature->shownName() : QString();
    }
  }
  return scope;
}

bool MainWindow::runParameterCommand(const QJsonObject& command) {
  const QString name = command.value(QStringLiteral("name")).toString();
  // A refusal is about the parameter; a success puts right the errors of
  // the parameter commands before it (mitcad#2181).
  m_nextStatusSubject = name.isEmpty() ? QStringLiteral("parameter") : QStringLiteral("parameter/") + name;
  const bool done = runParameterCommandIn(command, name);
  m_nextStatusSubject.clear();
  if (done) {
    resolveMessages(QStringLiteral("parameter"));
  } else if (!lastCancelled()) {
    qDebug().noquote() << QStringLiteral("Parameter command %1 refused: %2")
                              .arg(command.value(QStringLiteral("cmd")).toString(), logname::text(agentText(m_lastModelError)));
  }
  return done;
}

bool MainWindow::runParameterCommandIn(const QJsonObject& command, const QString& name) {
  const ParameterEditScope scope = parameterScope();
  if (!scope.editedFeature.isEmpty() && !name.isEmpty()) {
    // The edited feature's own name and expression are its panel's.
    QString owner;
    try {
      for (const QJsonValue& value : queryArray(QStringLiteral("parameters"))) {
        const QJsonObject parameter = value.toObject();
        if (parameter.value(QStringLiteral("name")).toString() == name) {
          owner = parameter.value(QStringLiteral("owner")).toString();
        }
      }
    } catch (const std::exception&) {
      // Not known: the model answers the command itself.
    }
    QString reason;
    if (scope.refuses(command, owner, &reason)) {
      m_lastError = reason;
      m_lastCancelled = false;
      showError(reason);
      qInfo().noquote() << QStringLiteral("Parameter change refused during %1: %2")
                               .arg(scope.describe(), logname::text(reason));
      return false;
    }
  }
  if (m_mode == Mode::Command && m_session) {
    QString refusal;
    if (m_session->runParameter(command, refusal)) {
      return true;
    }
    if (!refusal.isEmpty()) {
      m_lastError = refusal;
      m_lastCancelled = false;
    }
    return false;
  }
  const bool done = runModelCommand(command);
  if (done && m_mode == Mode::Sketch && m_sketch->isActive() && parameterCommandChangesValues(command)) {
    logSketchDimensions(QStringLiteral("after the parameter change"));
  }
  return done;
}

void MainWindow::logSketchDimensions(const QString& why) {
  QStringList values;
  for (const sketch::DimensionData& dimension : m_sketch->model().dimensions) {
    if (!dimension.parameter.isEmpty()) {
      values << QStringLiteral("%1 %2").arg(dimension.parameter, QString::number(dimension.measured, 'f', 3));
    }
  }
  qDebug().noquote() << QStringLiteral("Sketch %1 dimensions %2: %3")
                            .arg(m_sketch->model().name, why,
                                 values.isEmpty() ? QStringLiteral("none") : values.join(QStringLiteral(", ")));
}

} // namespace mitcad
