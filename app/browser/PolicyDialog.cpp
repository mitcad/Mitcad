// SPDX-License-Identifier: MIT
#include "PolicyDialog.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QEvent>
#include <QFrame>
#include <QGridLayout>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QJsonValue>
#include <QLabel>
#include <QMargins>
#include <QMessageBox>
#include <QPushButton>
#include <QRect>
#include <QResizeEvent>
#include <QScopedValueRollback>
#include <QScrollBar>
#include <QShowEvent>
#include <QStringList>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../files/NewDesignPreset.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The dialog's least width.
constexpr int kMinimumWidth = 520;

QString countText(int count) {
  return count == 1 ? QObject::tr("1 violation") : QObject::tr("%1 violations").arg(count);
}

QString presetText(const QString& preset) {
  if (preset == QStringLiteral("assembly")) {
    return QObject::tr("Assembly");
  }
  if (preset == QStringLiteral("part")) {
    return QObject::tr("Component");
  }
  if (preset == QStringLiteral("drawing")) {
    return QObject::tr("Drawing Only");
  }
  // `defaults` is the Hybrid preset's name before mitcad#421.
  if (preset == QStringLiteral("hybrid") || preset == QStringLiteral("defaults")) {
    return QObject::tr("Hybrid");
  }
  return QObject::tr("Custom");
}

} // namespace

QString PolicyDialog::conflictText(const QJsonObject& preset) {
  QStringList reasons;
  for (const QJsonValue& value : preset.value(QStringLiteral("conflicts")).toArray()) {
    const QJsonObject conflict = value.toObject();
    const QString setting = conflict.value(QStringLiteral("setting")).toString();
    const int count = conflict.value(QStringLiteral("count")).toInt();
    QString reason;
    if (setting == QStringLiteral("components")) {
      reason = tr("%n component(s) placed directly in it", nullptr, count);
    } else if (setting == QStringLiteral("sketches")) {
      reason = tr("%n sketch(es) of its own", nullptr, count);
    } else if (setting == QStringLiteral("features")) {
      reason = tr("%n modeling feature(s) of its own", nullptr, count);
    } else if (setting == QStringLiteral("attach_to_others") || setting == QStringLiteral("first_sketch_attaches")) {
      reason = tr("%n sketch(es) attached to other components", nullptr, count);
    } else if (setting == QStringLiteral("attachments_from_others") ||
               setting == QStringLiteral("first_sketch_attachments_from_others")) {
      reason = tr("%n sketch(es) of other components attached to it", nullptr, count);
    } else if (setting == QStringLiteral("reference_others")) {
      reason = tr("%n link(s) to other components' geometry", nullptr, count);
    } else {
      reason = tr("%n link(s) from other components to its geometry", nullptr, count);
    }
    if (!reasons.contains(reason)) {
      reasons << reason;
    }
  }
  if (reasons.isEmpty()) {
    return {};
  }
  return tr("%1 does not fit what it holds now: %2. The design stays as it is; changing to %1 would need moving "
            "or removing those first.")
      .arg(presetText(preset.value(QStringLiteral("preset")).toString()), reasons.join(QStringLiteral(", ")));
}

PolicyDialog::PolicyDialog(Query query, const QString& component, QWidget* parent, bool presetChecks)
    : QDialog(parent), m_query(std::move(query)), m_component(component) {
  QJsonObject report;
  try {
    report = m_query({{QStringLiteral("query"), QStringLiteral("policy")},
                      {QStringLiteral("component"), component}});
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Design Policy: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  m_name = report.value(QStringLiteral("name")).toString(component);
  m_initial = report.value(QStringLiteral("policy")).toObject();
  m_initial.remove(QStringLiteral("preset"));
  m_initial.remove(QStringLiteral("own_preset")); // mitcad#4973
  setWindowTitle(tr("Design Policy of %1").arg(m_name));

  auto* outer = new QVBoxLayout(this);
  // The settings scroll on a screen too low for them; OK and Cancel stay
  // below them, always in sight (GitHub mitcad/Mitcad#2121).
  m_form = new FittingScrollArea(this);
  m_form->setObjectName(QStringLiteral("policySettings"));
  m_form->setWidgetResizable(true);
  m_form->setFrameShape(QFrame::NoFrame);
  m_form->setFocusPolicy(Qt::NoFocus); // no Tab stop of its own
  auto* form = new QWidget;
  auto* layout = new QVBoxLayout(form);
  layout->setContentsMargins(0, 0, 0, 0);
  m_form->setWidget(form);
  // The dialog's own background under the settings (setWidget turns the
  // filling on).
  form->setAutoFillBackground(false);
  m_form->viewport()->setAutoFillBackground(false);
  outer->addWidget(m_form, 1);
  // The control the keyboard comes to is in sight, however it came there: Tab
  // scrolls by itself, a mnemonic (Alt+F) does not. Not a click, which must
  // not move what it presses, nor the window becoming active.
  connect(qApp, &QApplication::focusChanged, m_form, [this](QWidget* from, QWidget* to) {
    if (from != nullptr && to != nullptr && isVisible() && QGuiApplication::mouseButtons() == Qt::NoButton &&
        m_form->widget()->isAncestorOf(to)) {
      m_form->ensureWidgetVisible(to);
    }
  });
  auto* intro = new QLabel(
      tr("What %1 may hold directly, and which links between its geometry and other components' it "
         "allows. Each component and the root has its own settings; they are not inherited.")
          .arg(m_name),
      this);
  intro->setWordWrap(true);
  layout->addWidget(intro);

  auto* presets = new QHBoxLayout;
  presets->addWidget(new QLabel(tr("Preset:"), this));
  m_preset = new QLabel(this);
  presets->addWidget(m_preset);
  presets->addStretch(1);
  const std::pair<QString, QString> presetButtons[] = {
      {QStringLiteral("hybrid"), tr("&Hybrid")},
      {QStringLiteral("part"), tr("Compo&nent")},
      {QStringLiteral("assembly"), tr("&Assembly")},
      // Drawings and purchased items, no model geometry (mitcad#5815).
      {QStringLiteral("drawing"), tr("Drawing On&ly")},
  };
  // The presets the owner's present contents would break (mitcad#3547),
  // only from the Browser Root's preset icon.
  QStringList conflicts;
  QStringList unavailable;
  for (const auto& [preset, text] : presetButtons) {
    auto* button = new QPushButton(text, this);
    button->setAutoDefault(false);
    button->setObjectName(QStringLiteral("policyPreset_%1").arg(preset));
    connect(button, &QPushButton::clicked, this, [this, preset = preset] { applyPreset(preset); });
    presets->addWidget(button);
    // The root's presets an enforced design policy of the project does not
    // allow (mitcad#4973).
    for (const QJsonValue& value : report.value(QStringLiteral("presets")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.value(QStringLiteral("preset")).toString() == preset &&
          entry.value(QStringLiteral("project_allowed")) == QJsonValue(false)) {
        button->setEnabled(false);
        button->setToolTip(tr("Not available: the project's design policy does not allow it"));
        unavailable << preset;
      }
    }
    if (!presetChecks) {
      continue;
    }
    for (const QJsonValue& value : report.value(QStringLiteral("presets")).toArray()) {
      const QJsonObject entry = value.toObject();
      if (entry.value(QStringLiteral("preset")).toString() != preset) {
        continue;
      }
      const QString why = conflictText(entry);
      if (!why.isEmpty()) {
        button->setEnabled(false);
        button->setToolTip(tr("Not available: it does not fit the present contents"));
        conflicts << why;
        unavailable << preset;
      }
    }
  }
  layout->addLayout(presets);
  m_conflicts = new QLabel(conflicts.join(QLatin1Char('\n')), this);
  m_conflicts->setObjectName(QStringLiteral("policyPresetConflicts"));
  m_conflicts->setWordWrap(true);
  setWarningStyleSheet(m_conflicts, QStringLiteral("QLabel { color: %1; }"));
  m_conflicts->setVisible(!conflicts.isEmpty());
  layout->addWidget(m_conflicts);
  if (presetChecks || !unavailable.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Design Policy presets of %1: %2 unavailable")
                              .arg(m_name, unavailable.isEmpty() ? QStringLiteral("none")
                                                                 : unavailable.join(QStringLiteral(", ")));
  }
  auto* presetHelp = new QLabel(tr("Hybrid (the defaults): everything allowed. Component: sketches and features, no "
                                   "components, with outgoing references and first-sketch attachment disabled. "
                                   "Assembly: components, with construction geometry and patterns of components to "
                                   "lay them out; assembly-level modeling available on request. Drawing Only: "
                                   "drawings, 2D drafting and purchased items, no model geometry or components."),
                                this);
  presetHelp->setWordWrap(true);
  layout->addWidget(presetHelp);

  // Own presets (mitcad#4973): applied from the list, saved, renamed and
  // deleted.
  auto* own = new QHBoxLayout;
  m_own = new QComboBox(this);
  m_own->setObjectName(QStringLiteral("policyOwnPreset"));
  m_own->setToolTip(tr("Applies one of your own presets or one the project's design policy stores"));
  auto* ownLabel = new QLabel(tr("O&wn preset:"), this);
  ownLabel->setBuddy(m_own);
  own->addWidget(ownLabel);
  own->addWidget(m_own, 1);
  auto* ownSave = new QPushButton(tr("Sa&ve as Preset…"), this);
  ownSave->setObjectName(QStringLiteral("policyOwnPresetSave"));
  ownSave->setAutoDefault(false);
  ownSave->setToolTip(tr("Keeps these settings under a name of your own, to use in other components and designs"));
  m_ownRename = new QPushButton(tr("Rena&me…"), this);
  m_ownRename->setObjectName(QStringLiteral("policyOwnPresetRename"));
  m_ownRename->setAutoDefault(false);
  m_ownRename->setToolTip(tr("Renames the chosen preset of your own"));
  m_ownDelete = new QPushButton(tr("&Delete"), this);
  m_ownDelete->setObjectName(QStringLiteral("policyOwnPresetDelete"));
  m_ownDelete->setAutoDefault(false);
  m_ownDelete->setToolTip(tr("Deletes the chosen preset of your own; designs keep their settings"));
  own->addWidget(ownSave);
  own->addWidget(m_ownRename);
  own->addWidget(m_ownDelete);
  layout->addLayout(own);
  connect(m_own, &QComboBox::activated, this, [this] { applyOwnPreset(); });
  connect(ownSave, &QPushButton::clicked, this, [this] { saveOwnPreset(); });
  connect(m_ownRename, &QPushButton::clicked, this, [this] { renameOwnPreset(); });
  connect(m_ownDelete, &QPushButton::clicked, this, [this] { deleteOwnPreset(); });

  struct Text {
    const char* key;
    QString heading; // a group starts here
    QString label;
    QString explanation;
  };
  const Text texts[] = {
      {"sketches", tr("Contents"), tr("&Sketches"),
       tr("Sketches can be created in %1 or moved into it.").arg(m_name)},
      {"features", QString(), tr("F&eatures"),
       tr("Modeling features (extrudes, fillets, imported bodies) can be created in %1 or moved into it. "
          "Construction planes, axes and points, patterns of components, joints and other assembly features are "
          "not governed.")
           .arg(m_name)},
      {"components", QString(), tr("&Components"),
       tr("Components can be created, inserted, pasted or moved directly under %1.").arg(m_name)},
      // Drawing Only (mitcad#5815): no model geometry, whatever the three
      // above say.
      {"drawing_only", QString(), tr("Drawin&gs only"),
       tr("%1 holds drawings, 2D drafting and purchased items only: no sketches, features, construction geometry "
          "or components, whatever the settings above say. What it holds already stays and is counted.")
           .arg(m_name)},
      {"attach_to_others", tr("Sketch attachment"), tr("Attach sketches to &other components"),
       tr("Outgoing: sketches of %1 can lie on faces and planes of other components.").arg(m_name)},
      {"attachments_from_others", QString(), tr("Allow sketch a&ttachments from other components"),
       tr("Incoming: sketches of other components can lie on faces and planes of %1. Both sides must allow an "
          "attachment.")
           .arg(m_name)},
      // A component's first sketch, its start in context (mitcad#293).
      {"first_sketch_attaches", QString(), tr("F&irst sketch may attach to other components"),
       tr("Outgoing, first sketch only: the first sketch of %1 (no sketch or modeling feature of it before it) can "
          "lie on faces and planes of other components, also when its sketches do not attach to others.")
           .arg(m_name)},
      {"first_sketch_attachments_from_others", QString(), tr("Allow first s&ketches of other components to attach"),
       tr("Incoming, first sketches only: the first sketch of another component can lie on faces and planes of %1, "
          "also when it allows no other sketch attachments.")
           .arg(m_name)},
      {"reference_others", tr("References"), tr("&Reference other components"),
       tr("Outgoing: sketches and features of %1 can keep links to other components' geometry (linked "
          "projections, tools and objects of other components). Projections without a link are always allowed.")
           .arg(m_name)},
      {"references_from_others", QString(), tr("Allow references &from other components"),
       tr("Incoming: other components can keep links to the geometry of %1. Both sides must allow a reference.")
           .arg(m_name)},
  };
  auto* grid = new QGridLayout;
  int line = 0;
  for (const Text& text : texts) {
    if (!text.heading.isEmpty()) {
      auto* heading = new QLabel(QStringLiteral("<b>%1</b>").arg(text.heading.toHtmlEscaped()), this);
      grid->addWidget(heading, line++, 0, 1, 2);
    }
    Row row;
    row.key = QString::fromLatin1(text.key);
    row.box = new QCheckBox(text.label, this);
    row.box->setChecked(m_initial.value(row.key).toBool());
    row.count = new QPushButton(this);
    row.count->setAutoDefault(false);
    row.count->setFlat(true);
    setWarningStyleSheet(row.count, QStringLiteral("QPushButton { color: %1; }"));
    row.explanation = new QLabel(text.explanation, this);
    row.explanation->setWordWrap(true);
    setRoleStyleSheet(row.explanation, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6415)
    grid->addWidget(row.box, line, 0);
    grid->addWidget(row.count, line++, 1, Qt::AlignRight);
    grid->addWidget(row.explanation, line++, 0, 1, 2);
    const int index = static_cast<int>(m_rows.size());
    connect(row.box, &QCheckBox::toggled, this, [this] {
      if (!m_building) {
        refresh();
      }
    });
    connect(row.count, &QPushButton::clicked, this, [this, index] { showItems(index); });
    m_rows.append(row);
  }
  // How the components placed directly in it move (mitcad#5279): a value
  // of three, what each allows in words below it.
  {
    auto* heading = new QLabel(QStringLiteral("<b>%1</b>").arg(tr("Movement").toHtmlEscaped()), this);
    grid->addWidget(heading, line++, 0, 1, 2);
    auto* choice = new QHBoxLayout;
    auto* label = new QLabel(tr("Com&ponents move:"), this);
    m_movement = new QComboBox(this);
    m_movement->setObjectName(QStringLiteral("policyMovement"));
    m_movement->addItem(tr("Freely"), QStringLiteral("free"));
    m_movement->addItem(tr("Along joints only"), QStringLiteral("joints"));
    m_movement->addItem(tr("Posed only"), QStringLiteral("play"));
    label->setBuddy(m_movement);
    choice->addWidget(label);
    choice->addWidget(m_movement);
    choice->addStretch(1);
    grid->addLayout(choice, line, 0);
    m_movementCount = new QPushButton(this);
    m_movementCount->setAutoDefault(false);
    m_movementCount->setFlat(true);
    setWarningStyleSheet(m_movementCount, QStringLiteral("QPushButton { color: %1; }"));
    m_movementCount->setToolTip(tr("Lists the moves of components this setting would not allow now"));
    grid->addWidget(m_movementCount, line++, 1, Qt::AlignRight);
    m_movementExplanation = new QLabel(this);
    m_movementExplanation->setWordWrap(true);
    setRoleStyleSheet(m_movementExplanation, ColorRole::TextSecondary);
    grid->addWidget(m_movementExplanation, line++, 0, 1, 2);
    m_movement->setCurrentIndex(
        std::max(0, m_movement->findData(m_initial.value(QStringLiteral("movement")).toString(QStringLiteral("free")))));
    connect(m_movement, QOverload<int>::of(&QComboBox::currentIndexChanged), this, [this] {
      if (!m_building) {
        refresh();
      }
    });
    connect(m_movementCount, &QPushButton::clicked, this, [this] { showMovementItems(); });
  }
  layout->addLayout(grid);

  auto* note = new QLabel(tr("A policy governs new work only: changing it removes, moves or detaches nothing. "
                             "Objects that break a blocked setting are counted next to it and stay editable."),
                          this);
  note->setWordWrap(true);
  layout->addWidget(note);
  m_message = new QLabel(this);
  m_message->setObjectName(QStringLiteral("policyMessage"));
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message, QStringLiteral("QLabel { color: %1; }"));
  m_message->hide();
  layout->addWidget(m_message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  m_ok = buttons->button(QDialogButtonBox::Ok);
  connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  outer->addWidget(buttons);
  listOwnPresets();
  refresh();
  // The size before it is shown, where it is centered over the window.
  fitForm(FitMode::Fit);
}

void PolicyDialog::setFormWidth() {
  const QMargins margins = layout()->contentsMargins();
  const int sides = margins.left() + margins.right();
  int width = std::max(kMinimumWidth - sides, m_form->widget()->minimumSizeHint().width());
  // While the settings scroll, the bar gets its width beside them.
  if (m_scrolls) {
    width += m_form->verticalScrollBar()->sizeHint().width();
  }
  // Wider than the screen (large text): sideways too, the window on it.
  const QRect room = screenRoomOf(this);
  if (room.isValid()) {
    width = std::min(width, room.width() - typicalWindowFrame().width() - sides);
  }
  m_form->setMinimumWidth(width);
}

void PolicyDialog::fitForm(FitMode mode) {
  if (m_fitting || testAttribute(Qt::WA_DontShowOnScreen)) {
    return;
  }
  const QScopedValueRollback<bool> fitting(m_fitting, true);
  // Twice at most: once more when the settings start or stop scrolling, for
  // the scroll bar's width.
  for (int pass = 0; pass < 2; ++pass) {
    setFormWidth();
    fitWindowToContents(this, mode);
    const bool scrolls = height() < sizeHint().height();
    if (scrolls == m_scrolls) {
      break;
    }
    m_scrolls = scrolls;
  }
  m_fittedForm = m_form->sizeHint();
}

bool PolicyDialog::event(QEvent* event) {
  const bool handled = QDialog::event(event);
  // A message or an explanation shown or of another length: a window that
  // showed everything grows with it; one that scrolls (a low screen, or made
  // low by the user) keeps its size.
  if (event->type() == QEvent::LayoutRequest && m_form != nullptr && !m_fitting && isVisible()) {
    const QSize wanted = m_form->sizeHint();
    if (wanted != m_fittedForm) {
      const bool showedAll = m_form->height() >= m_fittedForm.height();
      m_fittedForm = wanted;
      if (showedAll) {
        fitForm(FitMode::GrowOnly);
      }
    }
  }
  return handled;
}

void PolicyDialog::resizeEvent(QResizeEvent* event) {
  QDialog::resizeEvent(event);
  // The settings are laid out in the new size already.
  if (m_fitting || !isVisible()) {
    return;
  }
  const bool scrolls = m_form->verticalScrollBar()->maximum() > 0;
  if (scrolls != m_scrolls) {
    m_scrolls = scrolls;
    setFormWidth();
  }
}

void PolicyDialog::showEvent(QShowEvent* event) {
  QDialog::showEvent(event);
  if (testAttribute(Qt::WA_DontShowOnScreen)) {
    return;
  }
  // The window frame is known once shown, on some systems only a moment
  // later: its real size is taken off the screen.
  fitForm(FitMode::Fit);
  keepWindowOnScreen(this);
  TestSync::singleShot(100, this, [this] { capWindowToScreen(this); });
}

void PolicyDialog::showMessage(const QString& text) {
  const bool fresh = m_message->isHidden() || m_message->text() != text;
  m_message->setText(text);
  m_message->show();
  if (!fresh || !isVisible()) {
    return;
  }
  // A new message is brought into sight where the settings scroll, once the
  // click or key that led to it is over.
  TestSync::singleShot(0, this, [this] {
    if (!m_message->isHidden()) {
      QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
      m_form->ensureWidgetVisible(m_message);
    }
  });
}

void PolicyDialog::listOwnPresets(const QString& current) {
  // The own presets the model knows: the project's stored ones and the
  // user's (the `policy` query's `presets` with `own`).
  QJsonObject report;
  try {
    report = m_query({{QStringLiteral("query"), QStringLiteral("policy")}, {QStringLiteral("component"), m_component}});
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Design Policy own presets: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  m_projectPresets = QJsonArray();
  m_own->clear();
  m_own->addItem(tr("Choose a preset"), QString());
  QStringList names;
  for (const QJsonValue& value : report.value(QStringLiteral("presets")).toArray()) {
    const QJsonObject entry = value.toObject();
    if (!entry.value(QStringLiteral("own")).toBool()) {
      continue;
    }
    const QString name = entry.value(QStringLiteral("preset")).toString();
    m_projectPresets.append(entry);
    m_own->addItem(name, name);
    names << name;
    // Not for the root under an enforced policy of the project that does
    // not allow it.
    if (entry.value(QStringLiteral("project_allowed")) == QJsonValue(false)) {
      m_own->setItemData(m_own->count() - 1, tr("Not available: the project's design policy does not allow it"),
                         Qt::ToolTipRole);
    }
  }
  m_own->setCurrentIndex(std::max(0, m_own->findData(current)));
  m_own->setEnabled(!names.isEmpty());
  const QList<OwnDesignPreset> saved = ownDesignPresets();
  const bool mine = !current.isEmpty() && std::any_of(saved.cbegin(), saved.cend(), [&current](const OwnDesignPreset& p) {
                      return p.name == current;
                    });
  m_ownRename->setEnabled(mine);
  m_ownDelete->setEnabled(mine);
  qDebug().noquote() << QStringLiteral("Design Policy own presets: %1")
                            .arg(names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));
}

void PolicyDialog::applyOwnPreset() {
  const QString name = m_own->currentData().toString();
  bool mine = false;
  for (const OwnDesignPreset& own : ownDesignPresets()) {
    mine = mine || own.name == name;
  }
  m_ownRename->setEnabled(mine);
  m_ownDelete->setEnabled(mine);
  for (const QJsonValue& value : std::as_const(m_projectPresets)) {
    const QJsonObject entry = value.toObject();
    if (name.isEmpty() || entry.value(QStringLiteral("preset")).toString() != name) {
      continue;
    }
    const QJsonObject values = entry.value(QStringLiteral("policy")).toObject();
    m_building = true;
    for (Row& row : m_rows) {
      // Drawings only (mitcad#5815) is off unless the preset has it.
      row.box->setChecked(values.value(row.key).toBool(row.key != QLatin1String("drawing_only")));
    }
    // Its movement too (mitcad#5279; free when it has none).
    m_movement->setCurrentIndex(
        std::max(0, m_movement->findData(values.value(QStringLiteral("movement")).toString(QStringLiteral("free")))));
    m_building = false;
    qDebug().noquote() << QStringLiteral("Policy dialog own preset %1").arg(name);
    refresh();
    return;
  }
}

void PolicyDialog::saveOwnPreset() {
  bool accepted = false;
  const QString name =
      dialogText(this, tr("Save as Preset"), tr("The preset's name:"), m_own->currentData().toString(), &accepted)
          .trimmed();
  if (!accepted || name.isEmpty()) {
    return;
  }
  QList<OwnDesignPreset> presets = ownDesignPresets();
  // Free movement is left out (mitcad#5279): such a preset reads in older
  // versions as before.
  QJsonObject settings = policy();
  if (settings.value(QStringLiteral("movement")).toString() == QLatin1String("free")) {
    settings.remove(QStringLiteral("movement"));
  }
  // Drawings only off too (mitcad#5815).
  if (!settings.value(QStringLiteral("drawing_only")).toBool()) {
    settings.remove(QStringLiteral("drawing_only"));
  }
  bool replaced = false;
  for (OwnDesignPreset& own : presets) {
    if (own.name.compare(name, Qt::CaseInsensitive) == 0) {
      if (sheetQuestion(this, tr("Save as Preset"),
                        tr("A preset of your own is named %1. Replace its settings with these?").arg(own.name)) !=
          QMessageBox::Yes) {
        return;
      }
      own.policy = settings;
      replaced = true;
    }
  }
  if (!replaced) {
    presets.append({name, settings});
  }
  QString error;
  if (!storeOwnDesignPresets(presets, &error)) {
    sheetWarning(this, tr("Save as Preset"), tr("The preset was not saved: %1").arg(error));
    return;
  }
  listOwnPresets(name);
  refresh();
}

void PolicyDialog::renameOwnPreset() {
  const QString old = m_own->currentData().toString();
  if (old.isEmpty()) {
    return;
  }
  bool accepted = false;
  const QString name = dialogText(this, tr("Rename Preset"), tr("The preset's new name:"), old, &accepted).trimmed();
  if (!accepted || name.isEmpty() || name == old) {
    return;
  }
  QList<OwnDesignPreset> presets = ownDesignPresets();
  for (OwnDesignPreset& own : presets) {
    if (own.name == old) {
      own.name = name;
    }
  }
  QString error;
  if (!storeOwnDesignPresets(presets, &error)) {
    sheetWarning(this, tr("Rename Preset"), tr("The preset was not renamed: %1").arg(error));
    return;
  }
  // The default for new designs follows the new name.
  GeneralSettings general = GeneralSettings::load();
  if (general.newDesignPreset == old) {
    general.newDesignPreset = name;
    general.save();
  }
  listOwnPresets(name);
  refresh();
}

void PolicyDialog::deleteOwnPreset() {
  const QString name = m_own->currentData().toString();
  if (name.isEmpty()) {
    return;
  }
  if (sheetQuestion(this, tr("Delete Preset"),
                    tr("Delete the preset %1? Components and designs that use its settings keep them.").arg(name)) !=
      QMessageBox::Yes) {
    return;
  }
  QList<OwnDesignPreset> presets = ownDesignPresets();
  presets.erase(std::remove_if(presets.begin(), presets.end(),
                               [&name](const OwnDesignPreset& own) { return own.name == name; }),
                presets.end());
  QString error;
  if (!storeOwnDesignPresets(presets, &error)) {
    sheetWarning(this, tr("Delete Preset"), tr("The preset was not deleted: %1").arg(error));
    return;
  }
  listOwnPresets();
  refresh();
}

QJsonObject PolicyDialog::policy() const {
  QJsonObject settings;
  for (const Row& row : m_rows) {
    settings.insert(row.key, row.box->isChecked());
  }
  // A built-in preset keeps it as chosen (mitcad#5279: the presets ignore
  // it).
  if (m_movement != nullptr) {
    settings.insert(QStringLiteral("movement"), m_movement->currentData().toString());
  }
  return settings;
}

bool PolicyDialog::changed() const { return policy() != m_initial; }

void PolicyDialog::applyPreset(const QString& preset) {
  QJsonObject values;
  try {
    values = m_query({{QStringLiteral("query"), QStringLiteral("policy")},
                      {QStringLiteral("component"), m_component},
                      {QStringLiteral("preset"), preset}})
                 .value(QStringLiteral("policy"))
                 .toObject();
  } catch (const std::exception& e) {
    showMessage(mitcad::modelMessage(e.what()));
    return;
  }
  m_building = true;
  for (Row& row : m_rows) {
    row.box->setChecked(values.value(row.key).toBool());
  }
  m_building = false;
  qDebug().noquote() << QStringLiteral("Policy dialog preset %1").arg(preset);
  refresh();
}

void PolicyDialog::refresh() {
  QJsonObject report;
  try {
    report = m_query({{QStringLiteral("query"), QStringLiteral("policy")},
                      {QStringLiteral("component"), m_component},
                      {QStringLiteral("policy"), policy()}});
  } catch (const std::exception& e) {
    showMessage(mitcad::modelMessage(e.what()));
    return;
  }
  const QString preset = report.value(QStringLiteral("policy")).toObject().value(QStringLiteral("preset")).toString();
  // An own preset by its name (mitcad#4973).
  const QString ownPreset =
      report.value(QStringLiteral("policy")).toObject().value(QStringLiteral("own_preset")).toString();
  m_preset->setText(preset.isEmpty() && !ownPreset.isEmpty() ? ownPreset : presetText(preset));
  // The project's enforced design policy holds the root (mitcad#4973): the
  // settings it would refuse say why, and OK waits.
  const QString refusal =
      report.value(QStringLiteral("project_policy")).toObject().value(QStringLiteral("refusal")).toString();
  if (refusal.isEmpty()) {
    m_message->hide();
  } else {
    showMessage(mitcad::modelMessage(refusal));
  }
  if (m_ok != nullptr) {
    m_ok->setEnabled(refusal.isEmpty());
    m_ok->setToolTip(refusal.isEmpty() ? QString() : tr("The project's design policy does not allow these settings"));
  }
  QStringList states;
  const QJsonArray settings = report.value(QStringLiteral("settings")).toArray();
  for (Row& row : m_rows) {
    // Drawings only (mitcad#5815) is no setting with objects of its own:
    // what it refuses is counted under the three above.
    if (row.key == QLatin1String("drawing_only")) {
      row.count->setVisible(false);
      states << QStringLiteral("drawing_only %1").arg(row.box->isChecked() ? QStringLiteral("on")
                                                                           : QStringLiteral("off"));
      continue;
    }
    QJsonObject setting;
    for (const QJsonValue& value : settings) {
      if (value.toObject().value(QStringLiteral("setting")).toString() == row.key) {
        setting = value.toObject();
      }
    }
    const bool allowed = setting.value(QStringLiteral("allowed")).toBool();
    row.items = setting.value(QStringLiteral("items")).toArray();
    const int count = static_cast<int>(row.items.size());
    row.count->setText(countText(count));
    row.count->setVisible(!allowed && count > 0);
    row.count->setToolTip(tr("Lists the objects that break this setting"));
    states << (allowed ? QStringLiteral("%1 allowed").arg(row.key)
                       : QStringLiteral("%1 blocked (%2)").arg(row.key).arg(count));
  }
  // How its components move (mitcad#5279): what the value allows, and the
  // moves it holds that the value would not allow now.
  if (m_movement != nullptr) {
    const QString value = m_movement->currentData().toString();
    if (value == QLatin1String("play")) {
      m_movementExplanation->setText(
          tr("No move of the components placed directly in %1 is kept: they can only be posed for the session. "
             "Its windows offer only the Mode Play.")
              .arg(m_name));
    } else if (value == QLatin1String("joints")) {
      m_movementExplanation->setText(
          tr("Components placed directly in %1 move only along their joints, assembly constraints and rigid groups: "
             "a drag along joints and Drive Joint are kept; Move/Copy of a component placed before, Capture "
             "Position and a placement set are refused. Its windows offer the Modes Play and Joints.")
              .arg(m_name));
    } else {
      m_movementExplanation->setText(
          tr("Components placed directly in %1 move freely: Move/Copy, Capture Position, drags and poses.")
              .arg(m_name));
    }
    const QJsonObject movement = report.value(QStringLiteral("movement")).toObject();
    m_movementItems = movement.value(QStringLiteral("items")).toArray();
    const int count = static_cast<int>(m_movementItems.size());
    m_movementCount->setText(countText(count));
    m_movementCount->setVisible(count > 0);
    states << QStringLiteral("movement %1 (%2)").arg(value).arg(count);
  }
  const QString line = QStringLiteral("Policy dialog %1: %2; %3%4")
                           .arg(m_name, preset.isEmpty() ? QStringLiteral("custom") : preset,
                                states.join(QStringLiteral(", ")),
                                refusal.isEmpty() ? QString() : QStringLiteral("; refused by the project's design policy"));
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << line;
  }
}

void PolicyDialog::showMovementItems() {
  QStringList lines;
  QStringList names;
  for (const QJsonValue& value : std::as_const(m_movementItems)) {
    const QJsonObject item = value.toObject();
    const QString name = item.value(QStringLiteral("name")).toString();
    names << name;
    lines << tr("%1 (%2 in %3)")
                 .arg(name, item.value(QStringLiteral("type")).toString(),
                      item.value(QStringLiteral("component_name")).toString());
  }
  qDebug().noquote() << QStringLiteral("Policy violations of %1 movement: %2")
                            .arg(m_name, names.join(QStringLiteral(", ")));
  sheetInformation(this, tr("Design Policy of %1").arg(m_name),
                   tr("%1 moves components in a way this Movement would not allow now; it stays as it is:\n\n%2")
                       .arg(lines.size() == 1 ? tr("This feature") : tr("These features"),
                            lines.join(QLatin1Char('\n'))));
}

void PolicyDialog::showItems(int index) {
  if (index < 0 || index >= m_rows.size()) {
    return;
  }
  const Row& row = m_rows[index];
  QStringList lines;
  QStringList names;
  for (const QJsonValue& value : row.items) {
    const QJsonObject item = value.toObject();
    QStringList others;
    for (const QJsonValue& other : item.value(QStringLiteral("others")).toArray()) {
      others << other.toObject().value(QStringLiteral("name")).toString();
    }
    const QString name = item.value(QStringLiteral("name")).toString();
    names << name;
    QString text = tr("%1 (%2 in %3)")
                       .arg(name, item.value(QStringLiteral("type")).toString(),
                            item.value(QStringLiteral("component_name")).toString());
    if (!others.isEmpty()) {
      text += tr(", linked with %1").arg(others.join(QStringLiteral(", ")));
    }
    lines << text;
  }
  qDebug().noquote() << QStringLiteral("Policy violations of %1 %2: %3")
                            .arg(m_name, row.key, names.join(QStringLiteral(", ")));
  sheetInformation(this, tr("Design Policy of %1").arg(m_name),
                   tr("%1 breaks “%2”:\n\n%3")
                       .arg(lines.size() == 1 ? tr("This object") : tr("These objects"),
                            QString(row.box->text()).remove(QLatin1Char('&')), lines.join(QLatin1Char('\n'))));
}

} // namespace mitcad
