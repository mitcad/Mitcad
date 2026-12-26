// SPDX-License-Identifier: MIT
// Toolpath patterns in the application (PT2; core/model-api/src/reference/manufacturing.md
// "Toolpath patterns", app/COMMANDS.md "Pattern"): the panel that
// puts some of a mill setup's operations (Pattern… on their Browser rows) in
// a new pattern, or edits a pattern (its Browser row's Edit). The copies go
// along the setup's work X or Y, the spacing left empty the stock's size
// plus 10 mm (shown in the empty field), Order by Operation (each operation
// on every copy before the next) unless Preserve Order (every operation on
// a copy before the next copy) or Order by Tool (as by operation, the
// operations sorted by tool first: PT3); a second direction makes a grid.
// New Pattern on the CNC tab's Setup group takes the operations selected in the Browser.
// It picks nothing in the view. OK runs cam_setup_edit with the setup's
// patterns, one undo step; the model refuses in words what cannot be cut.
//
// Messages a person sees say what is wrong in words; the log lines carry
// the names and numbers UI tests read.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <cmath>
#include <optional>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QStringList>
#include <QtLogging>

#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../browser/BrowserController.hpp"
#include "../browser/BrowserPanel.hpp"
#include "../framework/CommandRegistry.hpp"
#include "CamPatterns.hpp"
#include "CamUnitTexts.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kMainWindowCamPatternChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Along X"),  QT_TRANSLATE_NOOP("Choice", "Along Y"),
    QT_TRANSLATE_NOOP("Choice", "Along −X"), QT_TRANSLATE_NOOP("Choice", "Along −Y"),
    QT_TRANSLATE_NOOP("Choice", "As Set"),   QT_TRANSLATE_NOOP("Choice", "Order by Operation"),
    QT_TRANSLATE_NOOP("Choice", "Preserve Order"), QT_TRANSLATE_NOOP("Choice", "Order by Tool"),
};

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// The setup (cam_setups' setup) and the pattern the panel works on: the
// pattern's place in the setup's `patterns` (-1: a new one) and its
// operations.
const QString kSetup = QStringLiteral("pattern_setup");
const QString kPlace = QStringLiteral("pattern_place");

QJsonObject setupOf(const CommandState& state) { return state.object(kSetup); }

int placeOf(const CommandState& state) {
  return state.object(kPlace).value(QStringLiteral("index")).toInt(-1);
}

QJsonArray operationsOf(const CommandState& state) {
  return state.object(kPlace).value(QStringLiteral("operations")).toArray();
}

// The edited pattern as the setup has it (none for a new one).
QJsonObject editedOf(const CommandState& state) {
  return setupOf(state).value(QStringLiteral("patterns")).toArray().at(placeOf(state)).toObject();
}

QString nameOf(const QJsonObject& setup, int operation) {
  for (const QJsonValue& op : setup.value(QStringLiteral("operations")).toArray()) {
    if (op.toObject().value(QStringLiteral("id")).toInt() == operation) {
      return op.toObject().value(QStringLiteral("name")).toString();
    }
  }
  return QString::number(operation);
}

QStringList operationNames(const CommandState& state) {
  QStringList names;
  for (const QJsonValue& id : operationsOf(state)) {
    names << nameOf(setupOf(state), id.toInt());
  }
  return names;
}

// The direction choices; "As Set" only for a pattern whose direction is
// none of them (set through the model's commands), kept as it is. In the
// interface language: the panel shows this list as it is (mitcad#3938).
Choices directionChoices(const CommandState& state, const char* key) {
  Choices choices{{QStringLiteral("x"), QCoreApplication::translate("Choice", "Along X")},
                  {QStringLiteral("y"), QCoreApplication::translate("Choice", "Along Y")},
                  {QStringLiteral("-x"), QCoreApplication::translate("Choice", "Along −X")},
                  {QStringLiteral("-y"), QCoreApplication::translate("Choice", "Along −Y")}};
  const QJsonObject kind = editedOf(state).value(QStringLiteral("kind")).toObject();
  if (kind.contains(QLatin1String(key)) &&
      cam::patternDirectionChoice(kind.value(QLatin1String(key)).toArray()) == QStringLiteral("other")) {
    choices.append({QStringLiteral("other"), QCoreApplication::translate("Choice", "As Set")});
  }
  return choices;
}

QJsonArray directionOf(const CommandState& state, const QString& input, const char* key) {
  const QString choice = state.choice(input);
  if (choice == QStringLiteral("other")) {
    return editedOf(state).value(QStringLiteral("kind")).toObject().value(QLatin1String(key)).toArray();
  }
  return cam::patternDirection(choice);
}

// The stock's size along a direction plus 10 mm: the spacing the model
// takes when the field is empty (core/model/src/cam/pattern.rs's
// auto_spacing).
// The stock's size along a direction (mm), none when not known.
std::optional<double> stockSizeAlong(const CommandState& state, const QString& input, const char* key) {
  const QJsonObject work = setupOf(state).value(QStringLiteral("work")).toObject();
  const QJsonArray min = work.value(QStringLiteral("stock_min")).toArray();
  const QJsonArray max = work.value(QStringLiteral("stock_max")).toArray();
  if (min.size() < 2 || max.size() < 2) {
    return std::nullopt;
  }
  const QJsonArray direction = directionOf(state, input, key);
  const double x = direction.at(0).toDouble();
  const double y = direction.at(1).toDouble();
  const double length = std::hypot(x, y);
  if (!(length > 1e-12)) {
    return std::nullopt;
  }
  return std::abs(x / length) * (max.at(0).toDouble() - min.at(0).toDouble()) +
         std::abs(y / length) * (max.at(1).toDouble() - min.at(1).toDouble());
}

QString autoSpacing(const CommandState& state, const CommandContext& context, const QString& input, const char* key) {
  const std::optional<double> size = stockSizeAlong(state, input, key);
  return size ? cmd::lengthText(*size + 10.0, context) : QString();
}

// The spacings typed closer than the stock is wide (their copies' stock
// overlaps), each with its fix (idea A1): the field cleared,
// so it takes the automatic spacing, the stock's size plus 10 mm.
QStringList overlappingSpacings(const CommandState& state) {
  QStringList ids;
  const auto check = [&](const char* spacing, const char* direction, const char* count) {
    const QString id = QString::fromLatin1(spacing);
    const double value = state.value(id);
    const std::optional<double> size = stockSizeAlong(state, QString::fromLatin1(direction), direction);
    if (!state.text(id).trimmed().isEmpty() && std::isfinite(value) && size && value < *size - 1e-6 &&
        state.value(QString::fromLatin1(count)) > 1.5) {
      ids << id;
    }
  };
  check("spacing", "direction", "count");
  if (state.checked(QStringLiteral("second"))) {
    check("spacing2", "direction2", "count2");
  }
  return ids;
}

void loadSpacing(CommandState& state, const QString& id, const QJsonValue& value, const CommandContext& context) {
  if (value.isString()) {
    state.setText(id, value.toString());
  } else if (value.isDouble()) {
    state.setText(id, cmd::lengthText(value.toDouble(), context));
  } else {
    state.setText(id, QString());
  }
}

// The pattern as cam_setup_edit's `patterns` takes it; empty with `why`
// (and the input it is about; its lengths in `unit`) when not complete.
QJsonObject patternFields(const CommandState& state, const QString& unit, QString* why, QString* input) {
  if (setupOf(state).isEmpty() || operationsOf(state).isEmpty()) {
    *why = MainWindow::tr("Select operations of a milling setup in the Browser (none in a pattern), then New Pattern.");
    return {};
  }
  QJsonObject pattern = editedOf(state);
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    pattern.insert(QStringLiteral("name"), name);
  } else {
    pattern.remove(QStringLiteral("name"));
  }
  pattern.insert(QStringLiteral("operations"), operationsOf(state));
  const auto count = [&](const QString& id, const QString& label) -> int {
    const double value = state.value(id);
    if (!std::isfinite(value) || value < 1.0 || std::abs(value - std::round(value)) > 1e-9) {
      if (why->isEmpty()) {
        *why = MainWindow::tr("%1: give a whole number of copies, 1 or more.").arg(label);
        *input = id;
      }
      return 1;
    }
    return static_cast<int>(std::lround(value));
  };
  const auto spacing = [&](const QString& id, const QString& label) -> QJsonValue {
    if (state.text(id).trimmed().isEmpty()) {
      return QJsonValue(QJsonValue::Null);
    }
    const double value = state.value(id);
    if (!std::isfinite(value) || value <= 0.0) {
      if (why->isEmpty()) {
        *why = cam::spacingProblem(label, unit);
        *input = id;
      }
      return QJsonValue(QJsonValue::Null);
    }
    return state.expression(id);
  };
  const bool grid = state.checked(QStringLiteral("second"));
  QJsonObject kind{{QStringLiteral("type"), grid ? QStringLiteral("grid") : QStringLiteral("linear")},
                   {QStringLiteral("direction"), directionOf(state, QStringLiteral("direction"), "direction")},
                   {QStringLiteral("count"), count(QStringLiteral("count"), MainWindow::tr("Quantity"))}};
  const QJsonValue first = spacing(QStringLiteral("spacing"), MainWindow::tr("Spacing"));
  if (!first.isNull()) {
    kind.insert(QStringLiteral("spacing"), first);
  }
  if (grid) {
    kind.insert(QStringLiteral("direction2"), directionOf(state, QStringLiteral("direction2"), "direction2"));
    kind.insert(QStringLiteral("count2"), count(QStringLiteral("count2"), MainWindow::tr("Quantity 2")));
    const QJsonValue second = spacing(QStringLiteral("spacing2"), MainWindow::tr("Spacing 2"));
    if (!second.isNull()) {
      kind.insert(QStringLiteral("spacing2"), second);
    }
  }
  pattern.insert(QStringLiteral("kind"), kind);
  const QString order = state.choice(QStringLiteral("order"));
  if (order == QStringLiteral("preserve_order") || order == QStringLiteral("by_tool")) {
    pattern.insert(QStringLiteral("order"), order);
  } else {
    pattern.remove(QStringLiteral("order"));
  }
  QString skippedWhy;
  const QList<int> skipped = cam::skippedCopies(state.text(QStringLiteral("skipped")), &skippedWhy);
  if (!skippedWhy.isEmpty() && why->isEmpty()) {
    *why = skippedWhy;
    *input = QStringLiteral("skipped");
  }
  if (skipped.isEmpty()) {
    pattern.remove(QStringLiteral("skipped"));
  } else {
    QJsonArray numbers;
    for (const int number : skipped) {
      numbers.append(number);
    }
    pattern.insert(QStringLiteral("skipped"), numbers);
  }
  if (state.checked(QStringLiteral("work_offsets"))) {
    pattern.insert(QStringLiteral("work_offsets"), true);
  } else {
    pattern.remove(QStringLiteral("work_offsets"));
  }
  if (!why->isEmpty()) {
    return {};
  }
  return pattern;
}

} // namespace

CommandDef MainWindow::camPatternCommand() {
  CommandDef def;
  def.id = QStringLiteral("make.cam_pattern");
  def.name = tr("New Pattern");
  def.icon = QStringLiteral("rectangular-pattern");
  def.tooltip = tr("Cuts operations again at more places: several parts from one program");
  def.keywords = {QStringLiteral("cam"),     QStringLiteral("cnc"),    QStringLiteral("toolpath"),
                  QStringLiteral("pattern"), QStringLiteral("copies"), QStringLiteral("array"),
                  QStringLiteral("parts"),   QStringLiteral("grid"),   QStringLiteral("operation")};
  def.editedKind = QStringLiteral("CAM pattern");
  def.enabled = [this] { return !m_snapshot.camSetups.isEmpty(); };
  const auto shownWithSecond = [](const CommandState& state) { return state.checked(QStringLiteral("second")); };
  def.inputs = {
      noteInput(
          QStringLiteral("operations"),
          [](const CommandState& state) {
            InputNote note;
            const QStringList names = operationNames(state);
            note.text = names.isEmpty()
                            ? MainWindow::tr("Select operations of a milling setup in the Browser (none in a pattern), "
                                             "then New Pattern.")
                            : names.join(QStringLiteral(", "));
            // What is not in the pattern is cut
            // once; said plainly, not a warning.
            if (!names.isEmpty()) {
              note.notice = MainWindow::tr("Operations outside the pattern cut the first part only.");
            }
            return note;
          },
          {}, tr("Operations")),
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: Pattern")),
      choiceInput(QStringLiteral("direction"), tr("Direction 1"), {}, QStringLiteral("x"))
          .withChoices([](const CommandState& state) { return directionChoices(state, "direction"); })
          .withTooltip(tr("Along the setup's work X or Y")),
      valueInput(QStringLiteral("count"), tr("Quantity"), ValueKind::Unitless, QStringLiteral("2"))
          .withTooltip(tr("How many copies along it, the operations where they are counted as the first")),
      valueInput(QStringLiteral("spacing"), tr("Spacing"), ValueKind::Length, QString())
          .withAuto([](const CommandState& state, const CommandContext& context) {
            return autoSpacing(state, context, QStringLiteral("direction"), "direction");
          })
          .withTooltip(cam::copySpacingTooltip(QStringLiteral("mm")))
          .withTooltipFor([this](const CommandState&) { return cam::copySpacingTooltip(lengthUnit()); }),
      checkInput(QStringLiteral("second"), tr("Second Direction"))
          .withTooltip(tr("Copies along a second direction too: a grid of parts")),
      choiceInput(QStringLiteral("direction2"), tr("Direction 2"), {}, QStringLiteral("y"))
          .withChoices([](const CommandState& state) { return directionChoices(state, "direction2"); })
          .withTooltip(tr("The second direction: along the setup's work X or Y"))
          .withVisible(shownWithSecond),
      valueInput(QStringLiteral("count2"), tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("2"))
          .withTooltip(tr("How many rows along the second direction, the first row counted"))
          .withVisible(shownWithSecond),
      valueInput(QStringLiteral("spacing2"), tr("Spacing 2"), ValueKind::Length, QString())
          .withAuto([](const CommandState& state, const CommandContext& context) {
            return autoSpacing(state, context, QStringLiteral("direction2"), "direction2");
          })
          .withTooltip(cam::rowSpacingTooltip(QStringLiteral("mm")))
          .withTooltipFor([this](const CommandState&) { return cam::rowSpacingTooltip(lengthUnit()); })
          .withVisible(shownWithSecond),
      noteInput(
          QStringLiteral("spacing_fix"),
          [](const CommandState& state) {
            InputNote note;
            const QStringList ids = overlappingSpacings(state);
            if (ids.isEmpty()) {
              return note;
            }
            note.text = MainWindow::tr("The copies are closer than the stock is wide: their stock overlaps.");
            for (const QString& id : ids) {
              note.actions << (id == QStringLiteral("spacing2")
                                   ? MainWindow::tr("Use Automatic Spacing 2")
                                   : MainWindow::tr("Use Automatic Spacing"));
            }
            return note;
          },
          nullptr)
          .withNoteEdit([](int action, CommandState& state, const CommandContext&) {
            const QStringList ids = overlappingSpacings(state);
            if (action < 0 || action >= ids.size()) {
              return;
            }
            state.setText(ids.at(action), QString());
            state.setValue(ids.at(action), std::nan(""));
            qInfo().noquote() << QStringLiteral("CAM pattern fix: %1 automatic").arg(ids.at(action));
          }),
      choiceInput(QStringLiteral("order"), tr("Operation Order"),
                  {{QStringLiteral("by_operation"), QStringLiteral("Order by Operation")},
                   {QStringLiteral("preserve_order"), QStringLiteral("Preserve Order")},
                   {QStringLiteral("by_tool"), QStringLiteral("Order by Tool")}},
                  QStringLiteral("by_operation"))
          .withHeading(tr("More"))
          .withTooltip(tr("By operation: each on all copies, then the next; Preserve: copy by copy; By tool: grouped by tool")),
      textInput(QStringLiteral("skipped"), tr("Skipped Copies"))
          .withTooltip(tr("Copies not cut, by number (like 3, 5): numbered along Direction 1, row by row along "
                          "Direction 2")),
      checkInput(QStringLiteral("work_offsets"), tr("Work Offset per Copy"))
          .withTooltip(tr("Each copy in its own work offset (G55, G56 …) with the first copy's coordinates")),
  };
  const auto fill = [](CommandState& state, const CommandContext& context) {
    const QJsonObject pattern = editedOf(state);
    state.setText(QStringLiteral("name"), pattern.value(QStringLiteral("name")).toString());
    const QJsonObject kind = pattern.value(QStringLiteral("kind")).toObject();
    if (kind.isEmpty()) {
      return;
    }
    state.setChoice(QStringLiteral("direction"),
                    kind.contains(QStringLiteral("direction"))
                        ? cam::patternDirectionChoice(kind.value(QStringLiteral("direction")).toArray())
                        : QStringLiteral("x"));
    state.setText(QStringLiteral("count"), QString::number(kind.value(QStringLiteral("count")).toInt(2)));
    loadSpacing(state, QStringLiteral("spacing"), kind.value(QStringLiteral("spacing")), context);
    const bool grid = kind.value(QStringLiteral("type")).toString() == QStringLiteral("grid");
    state.setChecked(QStringLiteral("second"), grid);
    if (grid) {
      state.setChoice(QStringLiteral("direction2"),
                      kind.contains(QStringLiteral("direction2"))
                          ? cam::patternDirectionChoice(kind.value(QStringLiteral("direction2")).toArray())
                          : QStringLiteral("y"));
      state.setText(QStringLiteral("count2"), QString::number(kind.value(QStringLiteral("count2")).toInt(2)));
      loadSpacing(state, QStringLiteral("spacing2"), kind.value(QStringLiteral("spacing2")), context);
    }
    const QString order = pattern.value(QStringLiteral("order")).toString();
    state.setChoice(QStringLiteral("order"),
                    order == QStringLiteral("preserve_order") || order == QStringLiteral("by_tool")
                        ? order
                        : QStringLiteral("by_operation"));
    state.setText(QStringLiteral("skipped"),
                  cam::skippedCopiesText(pattern.value(QStringLiteral("skipped")).toArray()));
    state.setChecked(QStringLiteral("work_offsets"), pattern.value(QStringLiteral("work_offsets")).toBool());
  };
  // A new pattern (Pattern… on Browser rows): the setup and the
  // operations patternCamOperations left; started any other way, none (the
  // panel says how).
  def.init = [this](CommandState& state, const CommandContext&) {
    // From the toolbar or the search: the CAM operations selected in the
    // Browser (one mill setup's, in its order).
    if (m_camPatternStart.isEmpty()) {
      m_camPatternStart = camPatternSelection();
    }
    const QJsonObject place = m_camPatternStart;
    m_camPatternStart = QJsonObject();
    state.setObject(kSetup, place.value(QStringLiteral("setup")).toObject());
    state.setObject(kPlace, place);
    qInfo().noquote() << QStringLiteral("CAM pattern panel: new in %1 (%2)")
                             .arg(place.isEmpty() ? QStringLiteral("none")
                                                  : setupOf(state).value(QStringLiteral("name")).toString(),
                                  operationNames(state).join(QStringLiteral(", ")));
  };
  def.load = [fill](const QJsonObject& place, CommandState& state, const CommandContext& context) {
    state.setObject(kSetup, place.value(QStringLiteral("setup")).toObject());
    state.setObject(kPlace, place);
    fill(state, context);
    qInfo().noquote() << QStringLiteral("CAM pattern panel: %1 in %2 (%3)")
                             .arg(placeOf(state) < 0 ? QStringLiteral("new")
                                                     : editedOf(state).value(QStringLiteral("name")).toString(),
                                  setupOf(state).value(QStringLiteral("name")).toString(),
                                  operationNames(state).join(QStringLiteral(", ")));
  };
  def.modelChanged = [this](CommandState& state, const CommandContext&) {
    // The setup as it is now (its stock for the empty spacing's value).
    const QJsonObject now = m_snapshot.camSetup(setupOf(state).value(QStringLiteral("id")).toInt());
    if (!now.isEmpty()) {
      state.setObject(kSetup, now);
    }
  };
  def.build = [](const CommandState& state, const CommandContext& context) -> Built {
    QString why;
    QString input;
    const QJsonObject fields = patternFields(state, context.lengthUnit(), &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(fields);
  };
  def.accept = [this](const CommandState& state, const CommandContext&) { return acceptCamPattern(state); };
  def.ended = [this](bool) { drawCamScene(); };
  return def;
}

bool MainWindow::acceptCamPattern(const CommandState& state) {
  QString why;
  QString input;
  const QJsonObject pattern = patternFields(state, lengthUnit(), &why, &input);
  if (!why.isEmpty()) {
    showHint(why);
    return false;
  }
  const int setupId = setupOf(state).value(QStringLiteral("id")).toInt();
  // The setup as it is now: its other patterns as they are.
  const QJsonObject setup = m_snapshot.camSetup(setupId);
  const int place = placeOf(state);
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_setup_edit")},
                        {QStringLiteral("setup"), setupId},
                        {QStringLiteral("changes"),
                         QJsonObject{{QStringLiteral("patterns"), cam::patternsWith(setup, place, pattern)}}}})) {
    qInfo().noquote() << QStringLiteral("CAM pattern refused: %1").arg(m_lastError);
    return false;
  }
  m_camCurrentSetup = setupId;
  const QJsonArray now = m_snapshot.camSetup(setupId).value(QStringLiteral("patterns")).toArray();
  const QJsonObject made = now.at(place < 0 ? now.size() - 1 : place).toObject();
  qInfo().noquote() << QStringLiteral("CAM pattern %1: %2 in %3 (%4): %5")
                           .arg(place < 0 ? QStringLiteral("added") : QStringLiteral("edited"),
                                made.value(QStringLiteral("name")).toString(), str(setup, "name"),
                                operationNames(state).join(QStringLiteral(", ")), cam::patternWords(made));
  return true;
}

QJsonObject MainWindow::camPatternSelection() const {
  if (m_controller == nullptr || m_controller->browser() == nullptr) {
    return {};
  }
  // The operations selected, those of the first one's setup.
  QString setupId;
  QList<int> picked;
  for (const BrowserNode& node : m_controller->browser()->selectedNodes()) {
    if (node.type != BrowserNode::Type::CamOperation) {
      continue;
    }
    if (setupId.isEmpty()) {
      setupId = node.camSetup;
    }
    if (node.camSetup == setupId) {
      picked.append(node.uid.toInt());
    }
  }
  const QJsonObject setup = m_snapshot.camSetup(setupId.toInt());
  if (picked.isEmpty() || setup.isEmpty() || setup.value(QStringLiteral("turning")).toBool()) {
    return {};
  }
  // In the setup's order; one already in a pattern: none (Edit Pattern…
  // is that pattern's).
  QJsonArray ids;
  for (const QJsonValue& op : setup.value(QStringLiteral("operations")).toArray()) {
    const int id = op.toObject().value(QStringLiteral("id")).toInt();
    if (picked.contains(id)) {
      if (cam::patternOfOperation(setup, id) >= 0) {
        return {};
      }
      ids.append(id);
    }
  }
  return {{QStringLiteral("setup"), setup}, {QStringLiteral("index"), -1}, {QStringLiteral("operations"), ids}};
}

void MainWindow::patternCamOperations(int setup, const QList<int>& operations) {
  if (m_mode != Mode::Idle || operations.isEmpty()) {
    return;
  }
  const QJsonObject json = m_snapshot.camSetup(setup);
  const CommandDef* def = m_registry->find(QStringLiteral("make.cam_pattern"));
  if (json.isEmpty() || def == nullptr) {
    return;
  }
  QJsonArray ids;
  for (const int id : operations) {
    ids.append(id);
  }
  m_camCurrentSetup = setup;
  // A new pattern: no place in the setup's patterns yet. Opened as a new
  // command (its init takes these), so OK adds and Make Default applies.
  m_camPatternStart = QJsonObject{{QStringLiteral("setup"), json},
                                  {QStringLiteral("index"), -1},
                                  {QStringLiteral("operations"), ids}};
  startFeatureCommand(*def);
  m_camPatternStart = QJsonObject();
}

void MainWindow::editCamPattern(int setup, int pattern) {
  if (m_mode != Mode::Idle) {
    return;
  }
  const QJsonObject json = m_snapshot.camSetup(setup);
  const CommandDef* def = m_registry->find(QStringLiteral("make.cam_pattern"));
  if (json.isEmpty() || def == nullptr || pattern < 0 ||
      pattern >= json.value(QStringLiteral("patterns")).toArray().size()) {
    return;
  }
  QJsonArray ids;
  for (const int id : cam::patternOperations(json, pattern)) {
    ids.append(id);
  }
  m_camCurrentSetup = setup;
  // Edited as the session edits an item that is not a feature: its name
  // in the log's "Editing CAM pattern Plates with Pattern".
  startFeatureCommand(*def, QString(),
                      QJsonObject{{QStringLiteral("setup"), json},
                                  {QStringLiteral("index"), pattern},
                                  {QStringLiteral("operations"), ids},
                                  {QStringLiteral("name"), str(json.value(QStringLiteral("patterns"))
                                                                   .toArray()
                                                                   .at(pattern)
                                                                   .toObject(),
                                                               "name")}});
}

} // namespace mitcad
