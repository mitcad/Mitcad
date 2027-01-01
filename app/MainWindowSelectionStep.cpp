// SPDX-License-Identifier: MIT
// Select Parent and Select Child (mitcad#5212; app/COMMANDS.md "Select
// Parent and Select Child", framework/SelectionStep.hpp):
//   - Select Parent (view.select_parent) replaces each selected item with
//     what holds it: a face, edge or vertex its body (in the occurrence it
//     was picked in), a profile, sketch curve or point its sketch, a body
//     or sketch the component occurrence that places it, an occurrence the
//     one it is placed in. An item at the top (in the root, a top-level
//     occurrence) stays; with every item at the top nothing changes and the
//     message band says so.
//   - Select Child (view.select_child) gives back the selection the last
//     Select Parent replaced, step by step; any other change of the
//     selection ends that way back.
//   - Both outside commands and sketches only: by a key of the user's own
//     (Tools › Keyboard Shortcuts, no default), the command search, the
//     selection card's arrows, and Ctrl+Shift+wheel in the 3D view (a
//     notch up Select Parent, down Select Child). The selection filters
//     stay as they are set: the step is an action on what is selected.
//   - Alt and Alt+Shift in the 3D view pick the whole body or its component at
//     once, by the same rule (mitcad#8142, app/command-notes/whole-picks.md).
#include "MainWindow.hpp"

#include <QGridLayout>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include <utility>

#include "OcctViewer.hpp"
#include "flex/FlexEditController.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/CommandSession.hpp"
#include "framework/GlassCard.hpp"
#include "framework/Icons.hpp"
#include "framework/UiSizes.hpp"
#include "render/RenderWorkspace.hpp"

namespace mitcad {
namespace {

// The gesture's keys as the platform names them (Command stands for Ctrl
// on macOS, as in every other gesture).
QString selectionStepKeysText() {
#ifdef Q_OS_MACOS
  return QStringLiteral("⌘ + Shift");
#else
  return QStringLiteral("Ctrl + Shift");
#endif
}

} // namespace

void MainWindow::registerSelectionStepCommands() {
  const auto add = [this](const char* id, const QString& name, const char* icon, const QString& tooltip,
                          const QStringList& keywords, void (MainWindow::*run)()) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.tooltip = tooltip;
    def.kind = CommandDef::Kind::Action;
    // Outside sketches, and not while a command's panel is open: a panel's
    // inputs keep their own picks.
    def.mode = CommandDef::Mode::Model;
    def.keywords = keywords;
    def.enabled = [this] { return m_mode != Mode::PickPlane; };
    def.run = [this, run] { (this->*run)(); };
    m_registry->add(def);
  };
  add("view.select_parent", tr("Select Parent"), "select-parent",
      tr("Replaces the selection with the bodies and components that hold it"),
      {QStringLiteral("select parents"), QStringLiteral("parent"), QStringLiteral("owner"), QStringLiteral("body"),
       QStringLiteral("component"), QStringLiteral("expand selection"), QStringLiteral("grow"), QStringLiteral("up")},
      &MainWindow::selectParent);
  add("view.select_child", tr("Select Child"), "select-child",
      tr("Goes back to the selection the last Select Parent replaced"),
      {QStringLiteral("select children"), QStringLiteral("child"), QStringLiteral("shrink selection"),
       QStringLiteral("back"), QStringLiteral("down")},
      &MainWindow::selectChild);
  // Ctrl+Shift+wheel in the 3D view, outside commands and sketches.
  m_viewer->setSelectionStepWheel([this] { return selectionStepAvailable(); },
                                  [this](int direction) {
                                    if (direction > 0) {
                                      selectParent();
                                    } else {
                                      selectChild();
                                    }
                                  });
  // Alt and Alt+Shift in the 3D view: the whole body or its component
  // (mitcad#8142).
  OcctViewer::WholePickHooks whole;
  whole.offered = [this](WholePick asked) { return wholePickOffered(asked); };
  whole.takes = [this](const SelectionItem& item) { return m_session.isNull() || m_session->activeAccepts(item); };
  whole.lookup = selectionStepLookup();
  m_viewer->setWholePick(std::move(whole));
}

bool MainWindow::selectionStepAvailable() const { return m_mode == Mode::Idle && m_session.isNull(); }

SelectionStepLookup MainWindow::selectionStepLookup() const {
  SelectionStepLookup lookup;
  lookup.component = [this](const QString& occurrence) { return m_snapshot.occurrenceComponent(occurrence); };
  lookup.meshBody = [this](const QString& body) {
    const auto found = m_snapshot.bodies.constFind(body);
    return found != m_snapshot.bodies.cend() && found->isMesh();
  };
  return lookup;
}

std::optional<Selection> MainWindow::selectionParents() const {
  return parentSelection(m_selection, selectionStepLookup());
}

WholePick MainWindow::wholePickOffered(WholePick whole) const {
  if (m_session) {
    return m_session->wholePickOffered(whole);
  }
  const bool ownPicks = m_annotationPick || (m_renderWorkspace != nullptr && m_renderWorkspace->takesPicks()) ||
                        (m_flexEdit != nullptr && m_flexEdit->picking());
  return selectionStepAvailable() && !ownPicks ? whole : WholePick::None;
}

void MainWindow::selectParent() {
  if (!selectionStepAvailable()) {
    qDebug() << "Select Parent: not outside commands and sketches";
    return;
  }
  if (modelBusy()) {
    // The snapshot names the components once the job is done.
    whenIdle(this, [this] { selectParent(); });
    return;
  }
  if (m_selection.isEmpty()) {
    showStatus(tr("Select a face, edge, vertex, body, sketch item or component to select what holds it."),
               NoticeLevel::Information);
    qDebug() << "Select Parent: nothing selected";
    return;
  }
  const std::optional<Selection> parents = selectionParents();
  if (!parents) {
    showStatus(tr("The selection is at the top of the design: nothing above it holds it."), NoticeLevel::Information);
    qDebug().noquote() << QStringLiteral("Select Parent: at the top (%1)").arg(summarize(m_selection));
    return;
  }
  qDebug().noquote() << QStringLiteral("Select Parent: %1 to %2").arg(summarize(m_selection), summarize(*parents));
  m_selectionSteps.steppedUp(m_selection, *parents);
  setSelection(*parents);
}

void MainWindow::selectChild() {
  if (!selectionStepAvailable()) {
    qDebug() << "Select Child: not outside commands and sketches";
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this] { selectChild(); });
    return;
  }
  if (!m_selectionSteps.canStepDown(m_selection)) {
    showStatus(tr("There is no selection to go back to: Select Child goes back through the steps of Select Parent."),
               NoticeLevel::Information);
    qDebug() << "Select Child: nothing to go back to";
    return;
  }
  const Selection before = m_selection;
  const Selection back = m_selectionSteps.stepDown();
  qDebug().noquote() << QStringLiteral("Select Child: %1 to %2").arg(summarize(before), summarize(back));
  setSelection(back);
}

void MainWindow::createSelectionStepButtons(QGridLayout* place) {
  // A column right of the card's text, its arrows on the heading's row
  // (docs/ui-conventions.md, "Cards": the cards' flat 24 px button, a 16 px
  // icon). It keeps no room while hidden, so a card with nothing selected
  // is as before.
  m_selectionStepColumn = new QWidget;
  m_selectionStepColumn->setObjectName(QStringLiteral("selectionStepButtons"));
  auto* column = new QVBoxLayout(m_selectionStepColumn);
  column->setContentsMargins(0, 2, 0, 0);
  column->setSpacing(0);
  // `logged` names the button in the log (English), `name` for a screen
  // reader and the UI tests' button step (the interface language).
  const auto arrow = [this, column](const char* objectName, const char* icon, const char* logged,
                                    const QString& name, const QString& tip, void (MainWindow::*run)()) {
    auto* button = new QToolButton(m_selectionStepColumn);
    button->setObjectName(QString::fromLatin1(objectName));
    setFlatCardButton(button);
    button->setToolButtonStyle(Qt::ToolButtonIconOnly);
    button->setIcon(themeIcon(QString::fromLatin1(icon)));
    button->setIconSize(uiIconSize(16, 16));
    button->setFixedSize(uiRoomSize(24), uiRoomSize(24));
    button->setToolTip(tip);
    button->setAccessibleName(name);
    button->setFocusPolicy(Qt::NoFocus);
    connect(button, &QToolButton::clicked, this, [this, logged, run] {
      qDebug().noquote() << QStringLiteral("Selection card %1").arg(QLatin1String(logged));
      (this->*run)();
    });
    column->addWidget(button);
    return button;
  };
  const QString keys = selectionStepKeysText();
  m_selectParentButton =
      arrow("selectParentButton", "select-parent", "Select Parent", tr("Select Parent"),
            tr("Select Parent: the bodies and components that hold the selection (%1 + wheel up)").arg(keys),
            &MainWindow::selectParent);
  m_selectChildButton =
      arrow("selectChildButton", "select-child", "Select Child", tr("Select Child"),
            tr("Select Child: back to the selection Select Parent replaced (%1 + wheel down)").arg(keys),
            &MainWindow::selectChild);
  column->addStretch(1);
  QSizePolicy policy = m_selectionStepColumn->sizePolicy();
  policy.setRetainSizeWhenHidden(false);
  m_selectionStepColumn->setSizePolicy(policy);
  m_selectionStepColumn->hide();
  place->addWidget(m_selectionStepColumn, 0, 1, Qt::AlignTop | Qt::AlignRight);
  place->setColumnStretch(0, 1);
}

void MainWindow::syncSelectionStepButtons() {
  if (m_selectionStepColumn == nullptr) {
    return;
  }
  const bool shown = !m_selection.isEmpty() && selectionStepAvailable();
  const bool up = shown && selectionParents().has_value();
  const bool down = shown && m_selectionSteps.canStepDown(m_selection);
  m_selectionStepColumn->setVisible(shown);
  m_selectParentButton->setEnabled(up);
  m_selectChildButton->setEnabled(down);
  const QString line = shown ? QStringLiteral("Selection card steps: parent %1, child %2")
                                   .arg(up ? QStringLiteral("on") : QStringLiteral("off"),
                                        down ? QStringLiteral("on") : QStringLiteral("off"))
                             : QStringLiteral("Selection card steps: hidden");
  if (line != m_loggedSelectionStepButtons) {
    m_loggedSelectionStepButtons = line;
    qDebug().noquote() << line;
  }
}

} // namespace mitcad
