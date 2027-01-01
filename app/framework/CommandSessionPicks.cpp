// SPDX-License-Identifier: MIT
// CommandSession: parameter names picked from the view into a value field,
// a value field's full tooltip (mitcad#250), the picks a failed
// preview's error names that are gone from the model (mitcad#1780), and a
// click the active input passes to another one (mitcad#8068). The rest of
// the session is in CommandSession.cpp.
#include <algorithm>
#include <exception>
#include "ModelMessages.hpp"
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <QApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "../view/ViewToolTip.hpp"
#include "CommandSession.hpp"
#include "InputPicks.hpp"
#include "ManipulatorOverlay.hpp"
#include "NoticePlaces.hpp"
#include "ParameterPicker.hpp"
#include "UserText.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad {
namespace {

// How long the labels stay after their field lost the keyboard: a click in
// the view takes it before the view sees the click.
constexpr int kPickGraceMs = 400;

// Whether the keyboard is in another control than the view: no click on a
// label took it from the field. Not when nothing has it (another window is
// being activated: the view's, where the panel has one of its own) nor when a
// popup has it, which gives it back to the field.
bool keyboardInOtherControl(const QWidget& view) {
  const QWidget* now = QApplication::focusWidget();
  return now != nullptr && now != &view && !view.isAncestorOf(now) && now->window()->windowType() != Qt::Popup;
}

// A number with or without its unit ("20", "-4 mm", "30 deg").
bool plainNumber(const QString& text) {
  static const QRegularExpression number(
      QStringLiteral(R"(^\s*[-+]?(\d+[.,]?\d*|[.,]\d+)([eE][-+]?\d+)?\s*(mm|cm|m|um|in|ft|deg|rad|°)?\s*$)"));
  return number.match(text).hasMatch();
}

} // namespace

const InputDef* CommandSession::routedTo(const SelectionItem& item) const {
  const InputDef* input = m_done ? nullptr : activeInput();
  if (input == nullptr || !input->routed || !activeKinds(input).testFlag(item.kind) || acceptsNow(input, item)) {
    return nullptr;
  }
  const auto target = slotOf(input->routed->input);
  return target && target->def->accepts(item) && input->routed->takes(item, m_state) ? target->def : nullptr;
}

bool CommandSession::takeRouted(const SelectionItem& item, quint64 click) {
  const InputDef* input = activeInput();
  const InputDef* target = routedTo(item);
  const std::optional<SelectionItem> named = target != nullptr ? referable(item) : std::nullopt;
  if (!named) {
    return false; // refused as any other pick, with why (picked)
  }
  m_host.pickComing(m_def, *target, *named);
  if (m_done || activeInput() != input) {
    return true;
  }
  if (click != 0) {
    m_clickTaken = click;
  }
  m_lastClickItem = SelectionItem();
  const QString key = target->id;
  const SelectionItem entry = target->takenIn(*named, m_state, m_host);
  std::function<bool(CommandState&)> back = input->routed->take(entry, m_state);
  if (!back) {
    qDebug().noquote() << QStringLiteral("%1 %2: %3 is the %4 already")
                              .arg(m_def.name, input->label, entry.logDescription(), target->label);
    return true;
  }
  qDebug().noquote() << QStringLiteral("%1 %2: %3 goes to %4")
                            .arg(m_def.name, input->label, entry.logDescription(), target->label);
  // A second click before the first one's preview: a failure goes back to
  // before both, the last state known to be good.
  if (!m_routedBack) {
    m_routedBack = std::move(back);
  }
  m_routedKey = key;
  m_routedItem = entry;
  selectionChanged(key);
  moveKeyboardToValues();
  return true;
}

bool CommandSession::takeBackRouted(const QJsonObject& report) {
  if (!m_routedBack) {
    return false;
  }
  const std::function<bool(CommandState&)> back = std::exchange(m_routedBack, nullptr);
  if (report.value(QStringLiteral("status")).toString() == QStringLiteral("ok") || !back(m_state)) {
    return false;
  }
  // In the words the panel would have said it in (acceptFeaturePreview).
  const QStringList notices = noticeMessages(report, QStringLiteral("error"));
  const QString why = notices.isEmpty() ? userText(report.value(QStringLiteral("error")).toString())
                                        : notices.join(QLatin1Char(' ')); // one status line
  const InputDef* input = activeInput();
  qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: %4")
                            .arg(m_def.name, input != nullptr ? input->label : QString(),
                                 m_routedItem.logDescription(), logname::text(why));
  // An OK pressed meanwhile was for the extrusion that cannot be made.
  m_commitRequested = false;
  ++m_generation;
  logSelection(m_routedKey);
  listItems();
  updateHighlights();
  inputsChanged();
  m_routedRefusal = why;
  m_host.showHint(why);
  return true;
}

void CommandSession::showPreviewHint(const QString& hint) {
  m_host.showHint(m_routedRefusal.isEmpty() ? hint : m_routedRefusal);
}

bool CommandSession::showRoutedTip(const QPoint& at, const QPoint& global) {
  // A handle under the pointer takes the press and has its own tooltip.
  if (!m_hovered.isValid() || routedTo(m_hovered) == nullptr || (m_manipulators && m_manipulators->takesPress(at))) {
    return false;
  }
  const InputDef::RoutedPick& routed = *activeInput()->routed;
  const QString tip = routed.tip ? routed.tip(m_hovered, m_state) : QString();
  if (tip.isEmpty()) {
    return false;
  }
  // For UI tests: what the hover says.
  qDebug().noquote() << QStringLiteral("%1 hover: %2").arg(m_def.name, tip);
  showViewToolTip(global, tip, &m_host.viewer(), QRect()); // never in the way of a click (mitcad#4105)
  return true;
}

void CommandSession::valueFocused(const QString& key, bool focused) {
  if (m_done) {
    return;
  }
  const auto slot = slotOf(key);
  if (!slot || slot->def->type != InputDef::Type::Value) {
    return;
  }
  m_valueTyped = false; // nothing typed in the field with the keyboard now (mitcad#1421)
  // The keyboard went there by itself: the session is giving it now, or the
  // field has it only since the panel gave it. A panel that is a window of
  // its own gets it a moment after moveKeyboardToValues, when the platform
  // activates that window, and it comes back so from a drop-down's list or
  // another window (mitcad#6689). Not the user's choice of the field.
  const bool given = m_autoFocusing || (focused && m_presenter != nullptr && m_presenter->keyboardGiven(key));
  // The preview of the field with the keyboard (CommandDef::previewFocused,
  // mitcad#5096): it shows the field's value while the field has it, and
  // what the panel has once it lost it (another field, a click elsewhere).
  // Not a field the keyboard went to by itself (as the panel opened, after
  // a pick) until it is typed into (setPresenter's textEdited).
  if (focused) {
    setFocusedValue(!given && !m_openFocusPending ? key : QString());
  } else if (key == m_focusedValue) {
    setFocusedValue(QString());
  }
  if (focused && !slot->list.isEmpty()) {
    // Its row is the one being edited (mitcad#4639): the handles of the
    // row's inputs shown there only go there.
    setEditedRow(slot->list, slot->row);
  }
  // The field in use, for what the command draws (CAM height planes).
  if (focused) {
    m_state.setFocusedValue(key);
  } else if (m_state.focusedValue() == key) {
    m_state.setFocusedValue(QString());
  }
  updateViewZones();
  if (focused) {
    m_valueKeyboard = true;
    const bool onOpen = std::exchange(m_openFocusPending, false);
    if (!given && !onOpen) {
      m_valueTouched = true;
      // The user's click (or Tab) into the field: the names are wanted,
      // also while a selection still takes the picks (mitcad#4699).
      m_labelsHeld = false;
    }
    const bool same = key == m_pickTarget && !m_picker.isNull();
    m_pickTarget = key;
    m_pickFocused = true;
    // The labels shown for this field stay as they are (it takes the
    // keyboard back after a name went in, or is clicked again). None while
    // the keyboard went here by itself as the panel opened (mitcad#587), nor
    // after a pick when the selection takes more items: the next click in
    // the view is its next pick, not a label's name (mitcad#467), nor while
    // a selection made active takes the picks (mitcad#4699), nor after any
    // pick of a sketch command (mitcad#6689): a pick in the edited sketch
    // leaves the dimensions drawn as they are. A click in the field
    // (CommandPanel) or typing in it shows them.
    const bool waits = given && (activeTakesMore() || m_def.mode == CommandDef::Mode::Sketch);
    if (!same && !onOpen && !waits && !labelsHeld()) {
      showParameterLabels();
    } else if (!same && !onOpen && waits) {
      // For UI tests: the keyboard has arrived, and no labels with it.
      qDebug().noquote()
          << QStringLiteral("Parameter labels for %1 wait for a click or typing in %2").arg(m_def.name, key);
    }
    return;
  }
  m_valueKeyboard = false;
  if (key != m_pickTarget) {
    return;
  }
  m_pickFocused = false;
  // Without the wait still after this event, not in it: when another value
  // field gets the keyboard, the labels stay for that one.
  const int grace = keyboardInOtherControl(m_host.viewer()) ? 0 : kPickGraceMs;
  QTimer::singleShot(grace, this, [this] {
    if (!m_pickFocused) {
      hideParameterLabels();
    }
  });
}

void CommandSession::setFocusedValue(const QString& key) {
  if (key == m_focusedValue) {
    return;
  }
  m_focusedValue = key;
  if (m_def.previewFocused) {
    schedulePreview(0);
  }
}

QJsonObject CommandSession::focusedPreview(const QJsonObject& def) const {
  if (m_focusedValue.isEmpty() || !m_def.previewFocused || def.isEmpty()) {
    return def;
  }
  const auto slot = slotOf(m_focusedValue);
  if (!slot || slot->def->type != InputDef::Type::Value || !isShown(*slot)) {
    return def;
  }
  try {
    return m_def.previewFocused(def, slot->def->id, scopeOf(*slot));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Preview %1: the focused field's preview failed: %2")
                                .arg(m_def.name, logname::text(QString::fromUtf8(e.what())));
    return def;
  }
}

QString CommandSession::previewFocus() const {
  if (m_done || m_focusedValue.isEmpty() || !m_def.previewFocused || !m_def.build) {
    return QString();
  }
  Built built;
  try {
    built = m_def.build(m_state, m_host);
  } catch (const std::exception&) {
    return QString();
  }
  if (!built.error.isEmpty()) {
    return QString();
  }
  return focusedPreview(built.def) != built.def ? m_focusedValue : QString();
}

int CommandSession::editedRow(const QString& list) const {
  const int rows = m_state.rows(list);
  const int row = m_editedRows.value(list, -1);
  return row >= 0 && row < rows ? row : rows - 1;
}

void CommandSession::setEditedRow(const QString& list, int row) {
  if (m_editedRows.value(list, -1) == row) {
    return;
  }
  m_editedRows.insert(list, row);
  const int index = m_def.inputIndex(list);
  if (index < 0) {
    return;
  }
  const std::vector<InputDef>& children = m_def.inputs.at(index).children;
  if (std::none_of(children.begin(), children.end(),
                   [](const InputDef& child) { return child.handlesInEditedRow; })) {
    return;
  }
  // Which row's handles are shown, for UI tests (mitcad#4639).
  qDebug().noquote() << QStringLiteral("Panel %1: handles in %2 row %3").arg(m_def.name, list).arg(editedRow(list) + 1);
  updateManipulators();
}

bool CommandSession::activeTakesMore() const {
  const InputDef* input = activeInput();
  if (input == nullptr || input->type != InputDef::Type::Selection) {
    return false;
  }
  const int max = input->maxWhen(isEditing()); // one in an edit (mitcad#2670)
  if (max == 1) {
    return false;
  }
  return max == 0 || m_state.items(m_active).size() < max;
}

void CommandSession::holdParameterLabels() {
  m_labelsHeld = activeTakesMore();
  if (m_labelsHeld) {
    // Gone at once; the field keeps the keyboard and stays the target, so
    // a click into it or typing there shows them again.
    dropParameterPicker();
  }
}

void CommandSession::showParameterLabels() {
  // (Also none when a wait for the model ends while a selection takes the
  // picks, mitcad#4699.)
  if (m_done || m_pickTarget.isEmpty() || labelsHeld()) {
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this] {
      if (!m_done && m_pickFocused) {
        showParameterLabels();
      }
    });
    return;
  }
  std::vector<ParameterPicker::Sketch> sketches;
  QHash<QString, QString> texts;
  // With the linked parameters driven dimensions of linked projections
  // measure, shown after their values (mitcad#5898).
  QHash<QString, QString> sources;
  gatherParameterLabels(m_host, sketches, texts, &sources);
  if (!m_picker) {
    auto* picker = new ParameterPicker(m_host.viewer(), m_def.name);
    m_picker = picker;
    picker->setYieldsTo([handles = m_manipulators](const QPointF& at) { return handles && handles->takesPress(at); });
    connect(picker, &ParameterPicker::picked, this, [this](const QString& name) { insertParameter(name); });
    // Gone with the command, also when it ends while the field has the
    // keyboard.
    connect(this, &CommandSession::finished, picker, &QObject::deleteLater);
    connect(this, &QObject::destroyed, picker, &QObject::deleteLater);
  }
  m_picker->setContent(std::move(sketches), std::move(texts), std::move(sources));
}

void CommandSession::hideParameterLabels() {
  m_pickTarget.clear();
  m_pickFocused = false;
  dropParameterPicker();
}

void CommandSession::dropParameterPicker() {
  if (m_picker) {
    m_picker->hide();
    m_picker->deleteLater();
    m_picker = nullptr;
    qDebug().noquote() << QStringLiteral("Parameter labels for %1 hidden").arg(m_def.name);
  }
}

bool CommandSession::insertParameter(const QString& name) {
  if (m_done || m_pickTarget.isEmpty() || m_presenter == nullptr) {
    return false;
  }
  m_inserting = true;
  const bool inserted = m_presenter->insertIntoValue(m_pickTarget, name);
  m_inserting = false;
  if (!inserted) {
    qDebug().noquote() << QStringLiteral("%1: %2 not inserted, %3 is not shown").arg(m_def.name, name, m_pickTarget);
  }
  return inserted;
}

QString CommandSession::parameterPickField() const {
  // The labels are shown for the field (or would be, over no other
  // sketch): the same rule as theirs (mitcad#587, mitcad#467, mitcad#4699).
  if (m_done || m_pickTarget.isEmpty() || m_picker.isNull() || labelsHeld()) {
    return QString();
  }
  return m_pickTarget;
}

bool CommandSession::insertPickedParameter(const QString& name) {
  if (parameterPickField().isEmpty()) {
    return false;
  }
  return insertParameter(name);
}

void CommandSession::describeParameter(const QString& key, const QString& rename, const QString& text,
                                       const QString& shown) {
  const QString own = m_state.parameterName(key);
  if (own.isEmpty()) {
    return;
  }
  if (shown.isEmpty()) {
    m_state.setParameterTooltip(key, QString());
    return;
  }
  if (!m_parameterComments.contains(own)) {
    try {
      m_parametersWithLimits.clear();
      for (const QJsonValue& entry : m_host.queryArray(QStringLiteral("parameters"))) {
        const QJsonObject p = entry.toObject();
        m_parameterComments.insert(p.value(QStringLiteral("name")).toString(),
                                   p.value(QStringLiteral("comment")).toString());
        if (p.contains(QStringLiteral("limits"))) {
          m_parametersWithLimits.insert(p.value(QStringLiteral("name")).toString());
        }
      }
    } catch (const std::exception&) {
      // Without its comment then.
    }
    if (!m_parameterComments.contains(own)) {
      m_parameterComments.insert(own, QString());
    }
  }
  // Under the name it is given ("depth = 12" renames it on OK).
  const QString name = rename.isEmpty() ? own : rename;
  QString about = plainNumber(text) ? QStringLiteral("%1 = %2").arg(name, shown)
                                    : QStringLiteral("%1 = %2 → %3").arg(name, text, shown);
  if (const QString comment = m_parameterComments.value(own); !comment.isEmpty()) {
    about += QStringLiteral(" (%1)").arg(comment);
  }
  m_state.setParameterTooltip(key, about);
}

QString CommandSession::limitHint(const QString& key, const QString& text) {
  const QString own = m_state.parameterName(key);
  if (own.isEmpty() || text.isEmpty() || !m_parametersWithLimits.contains(own)) {
    return {};
  }
  QString hint;
  QString about;
  try {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("evaluate")},
                      {QStringLiteral("expression"), text},
                      {QStringLiteral("parameter"), own}};
    if (const auto slot = slotOf(key); slot && slot->def->valueKind == ValueKind::Ratio) {
      query.insert(QStringLiteral("kind"), QStringLiteral("ratio")); // "12 %" (mitcad#6184)
    }
    const QJsonObject answer = m_host.queryObject(query);
    const QString limited = answer.value(QStringLiteral("limited")).toString();
    if (!limited.isEmpty()) {
      const QString mark = limited == QStringLiteral("max")   ? QStringLiteral("▲max")
                           : limited == QStringLiteral("min") ? QStringLiteral("▼min")
                                                              : QStringLiteral("◆step");
      const QString to = answer.value(QStringLiteral("limited_text")).toString();
      hint = QStringLiteral("→ %1 %2").arg(to, mark);
      about = tr("%1 will be limited to %2 (%3)").arg(answer.value(QStringLiteral("text")).toString(), to, mark);
    }
  } catch (const std::exception& e) {
    // A strict parameter refuses it: said where the value is, as other
    // problems are told when the panel's OK is pressed.
    about = tr("Refused by the limits of %1: %2").arg(own, mitcad::modelMessage(userText(QString::fromUtf8(e.what()))));
    hint = tr("refused by its limits");
  }
  if (!about.isEmpty()) {
    const QString tooltip = m_state.parameterTooltip(key);
    m_state.setParameterTooltip(key, tooltip.isEmpty() ? about : QString(tooltip + QLatin1Char('\n') + about));
    qDebug().noquote() << QStringLiteral("%1 %2: %3 %4").arg(m_def.name, own, text, logname::text(about));
  }
  return hint;
}

// ---------------------------------------------------------------------------
// Picks that are gone (mitcad#1780)

namespace {

// What the message says of an input's picks of one kind that are gone, the
// input by its label: "A face of Faces is gone: pick it again".
QString goneText(SelectKind kind, int count, const QString& input) {
  const bool one = count == 1;
  switch (kind) {
  case SelectKind::Face:
    return one ? QObject::tr("A face of %1 is gone: pick it again").arg(input)
               : QObject::tr("Some faces of %1 are gone: pick them again").arg(input);
  case SelectKind::Edge:
    return one ? QObject::tr("An edge of %1 is gone: pick it again").arg(input)
               : QObject::tr("Some edges of %1 are gone: pick them again").arg(input);
  case SelectKind::Vertex:
    return one ? QObject::tr("A vertex of %1 is gone: pick it again").arg(input)
               : QObject::tr("Some vertices of %1 are gone: pick them again").arg(input);
  case SelectKind::Profile:
    return one ? QObject::tr("A profile of %1 is gone: pick it again").arg(input)
               : QObject::tr("Some profiles of %1 are gone: pick them again").arg(input);
  default:
    return one ? QObject::tr("A pick of %1 is gone: pick it again").arg(input)
               : QObject::tr("Some picks of %1 are gone: pick them again").arg(input);
  }
}

// The same of picks whose body is not in the model: not said to be gone, as
// a linked design read again may have the same geometry on another body
// (mitcad#7366).
QString bodyGoneText(int count, const QString& input) {
  return count == 1 ? QObject::tr("The body picked for %1 is not here now: pick it again").arg(input)
                    : QObject::tr("Bodies picked for %1 are not here now: pick them again").arg(input);
}

bool isOnBody(const SelectionItem& item) {
  return item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
}

} // namespace

bool CommandSession::pickIsGone(const Slot& slot) const {
  if (!slot.def->repicksWhenGone || !isEditing() || m_host.modelBusy()) {
    return false;
  }
  const Selection& items = m_state.items(slot.key);
  return std::any_of(items.cbegin(), items.cend(), [this](const SelectionItem& item) {
    if (!isOnBody(item)) {
      return false;
    }
    const std::shared_ptr<geometry::Shape> shape = m_host.bodyShape(item.owner);
    if (!shape) {
      return true;
    }
    const std::string name = item.name.toStdString();
    return !(item.kind == SelectKind::Face   ? !shape->matching_faces(name).empty()
             : item.kind == SelectKind::Edge ? shape->resolves_edge(name)
                                             : shape->resolves_vertex(name));
  });
}

QString CommandSession::markMissingPicks(const QJsonObject& report) {
  // The places the error notices name: the references the model did not
  // find (a gone face is painted nowhere, but its place is still named).
  std::vector<QJsonObject> places;
  for (const QJsonValue& value : report.value(QStringLiteral("notices")).toArray()) {
    const QJsonObject notice = value.toObject();
    if (notice.value(QStringLiteral("level")).toString() == QStringLiteral("error")) {
      for (const QJsonValue& place : notice.value(QStringLiteral("places")).toArray()) {
        places.push_back(place.toObject());
      }
    }
  }
  QStringList lines;
  bool changed = false;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    const Selection& items = std::as_const(m_state).items(slot.key);
    QList<int> missing;
    for (int i = 0; i < items.size(); ++i) {
      const SelectionItem& item = items[i];
      const bool named = std::any_of(places.cbegin(), places.cend(), [&item](const QJsonObject& place) {
        return placeNamesPick(place, item);
      });
      // Named, and not in the model as the feature finds it (a face the
      // error is about but which is there, too small or not round, is no
      // missing pick).
      if (named && m_host.itemShape(item).IsNull()) {
        missing << i;
      }
    }
    if (missing != m_state.missingItems(slot.key)) {
      m_state.setMissingItems(slot.key, missing);
      changed = true;
    }
    if (missing.isEmpty()) {
      continue;
    }
    // By kind, in the order of the picks.
    QList<SelectKind> kinds;
    QHash<unsigned, int> counts;
    QStringList logged;
    int bodies = 0; // the picks whose body is not here (mitcad#7366)
    for (const int index : std::as_const(missing)) {
      const SelectKind kind = items[index].kind;
      if (isOnBody(items[index]) && !m_host.bodyShape(items[index].owner)) {
        ++bodies;
        logged << items[index].logDescription();
        continue;
      }
      if (!kinds.contains(kind)) {
        kinds << kind;
      }
      ++counts[static_cast<unsigned>(kind)];
      logged << items[index].logDescription();
    }
    const QString label = slot.def->labelIn(scopeOf(slot));
    for (const SelectKind kind : std::as_const(kinds)) {
      lines << goneText(kind, counts.value(static_cast<unsigned>(kind)), label);
    }
    if (bodies > 0) {
      lines << bodyGoneText(bodies, label);
    }
    // The panel's list names each pick in words (mitcad#1741), the missing
    // ones marked: from the picks as they are now, never by their count
    // alone (mitcad#1844: a pick removed and another added left the words
    // of the earlier picks).
    const QStringList words = wordsOfPicks(*slot.def, items);
    if (words != std::as_const(m_state).itemWords(slot.key)) {
      m_state.setItemWords(slot.key, words);
      changed = true;
    }
    qDebug().noquote() << QStringLiteral("%1 %2: %3 of %4 pick(s) gone: %5")
                              .arg(m_def.name, slot.def->label)
                              .arg(missing.size())
                              .arg(items.size())
                              .arg(logged.join(QStringLiteral("; ")));
  }
  if (changed && m_presenter) {
    m_presenter->refresh(m_state);
  }
  return lines.join(QLatin1Char('\n'));
}

bool CommandSession::clearMissingPicks(const QString& key) {
  bool cleared = false;
  for (const Slot& slot : slotsOf(false)) {
    if ((key.isEmpty() || slot.key == key) && !m_state.missingItems(slot.key).isEmpty()) {
      m_state.setMissingItems(slot.key, {});
      cleared = true;
    }
  }
  return cleared;
}

// ---------------------------------------------------------------------------
// Picks a notice is about (mitcad#5895)

void CommandSession::markNoticedPicks(const QJsonObject& report) {
  const QJsonArray notices = report.value(QStringLiteral("notices")).toArray();
  bool changed = false;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    const Selection& items = std::as_const(m_state).items(slot.key);
    const QList<PickNotice> noticed = noticedPicks(notices, items);
    if (noticed == m_state.pickNotices(slot.key)) {
      continue;
    }
    m_state.setPickNotices(slot.key, noticed);
    changed = true;
    if (noticed.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 %2: no pick with a warning or an error").arg(m_def.name, slot.def->label);
      continue;
    }
    // Their words in the list, as gone picks have them (mitcad#1741); they
    // read the model, so not while a job computes it (the kinds' words
    // until then).
    if (!m_host.modelBusy()) {
      const QStringList words = wordsOfPicks(*slot.def, items);
      if (words != std::as_const(m_state).itemWords(slot.key)) {
        m_state.setItemWords(slot.key, words);
      }
    }
    QStringList logged;
    for (const PickNotice& pick : noticed) {
      logged << QStringLiteral("%1 %2 (%3)")
                    .arg(pick.index + 1)
                    .arg(items[pick.index].logDescription(),
                         pick.error ? QStringLiteral("error") : QStringLiteral("warning"));
    }
    // For the UI tests: which picks are marked.
    qDebug().noquote() << QStringLiteral("%1 %2: %3 of %4 pick(s) noticed: %5")
                              .arg(m_def.name, slot.def->label)
                              .arg(noticed.size())
                              .arg(items.size())
                              .arg(logged.join(QStringLiteral("; ")));
  }
  if (changed && m_presenter) {
    m_presenter->refresh(m_state);
  }
}

bool CommandSession::clearNoticedPicks(const QString& key) {
  bool cleared = false;
  for (const Slot& slot : slotsOf(false)) {
    if ((key.isEmpty() || slot.key == key) && !m_state.pickNotices(slot.key).isEmpty()) {
      m_state.setPickNotices(slot.key, {});
      cleared = true;
    }
  }
  return cleared;
}

} // namespace mitcad
