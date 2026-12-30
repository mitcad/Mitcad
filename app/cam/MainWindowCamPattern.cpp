// SPDX-License-Identifier: MIT
// Toolpath patterns in the application (PT2; core/model-api/src/reference/manufacturing.md
// "Toolpath patterns", app/COMMANDS.md "Pattern"): the panel that
// puts some of a mill setup's operations (Pattern… on their Browser rows) in
// a new pattern, or edits a pattern (its Browser row's Edit). Placement, as
// in the design's patterns, says where the copies go: Directions, along the
// setup's work X or Y or along an edge, a line, an axis or a flat face's
// normal picked in the view (mitcad#7227), a second direction making a grid;
// or Axis, round one picked in the view, each copy turned with it unless
// Rotate Copies is off. The spacing left empty is the stock's size plus
// 10 mm (shown in the empty field), Order by Operation (each operation
// on every copy before the next) unless Preserve Order (every operation on
// a copy before the next copy) or Order by Tool (as by operation, the
// operations sorted by tool first: PT3).
// New Pattern on the CNC tab's Setup group takes the operations selected in the Browser.
// While the panel is open the view shows the copies and their stock's
// outlines where the model puts them (cam_setup_work). OK runs
// cam_setup_edit with the setup's patterns, one undo step; the model refuses
// in words what cannot be cut.
//
// Messages a person sees say what is wrong in words; the log lines carry
// the names and numbers UI tests read.
#include "../MainWindow.hpp"
#include "../framework/Json.hpp"

#include <array>
#include <cmath>
#include <exception>
#include <optional>
#include <utility>
#include <vector>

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
#include "../framework/Selection.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "CamMessages.hpp"
#include "CamPanelTabs.hpp"
#include "CamPatterns.hpp"
#include "CamStock.hpp"
#include "CamTabPositions.hpp"
#include "CamToolpaths.hpp"
#include "CamUnitTexts.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kMainWindowCamPatternChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Along X"),  QT_TRANSLATE_NOOP("Choice", "Along Y"),
    QT_TRANSLATE_NOOP("Choice", "Along −X"), QT_TRANSLATE_NOOP("Choice", "Along −Y"),
    QT_TRANSLATE_NOOP("Choice", "As Set"),   QT_TRANSLATE_NOOP("Choice", "Order by Operation"),
    QT_TRANSLATE_NOOP("Choice", "Preserve Order"), QT_TRANSLATE_NOOP("Choice", "Order by Tool"),
    QT_TRANSLATE_NOOP("Choice", "Picked Direction"), QT_TRANSLATE_NOOP("Choice", "Directions"),
    QT_TRANSLATE_NOOP("Choice", "Axis"),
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

// What Placement and the direction rows say.
const QString kPlacement = QStringLiteral("placement");
const QString kAroundAxis = QStringLiteral("axis");
const QString kPicked = QStringLiteral("pick");
const QString kRotateCopies = QStringLiteral("rotate_copies");

bool roundAxis(const CommandState& state) { return state.choice(kPlacement) == kAroundAxis; }
bool alongRows(const CommandState& state) { return !roundAxis(state); }
// A work offset moves a program, it does not turn it.
bool turnsCopies(const CommandState& state) { return roundAxis(state) && state.checked(kRotateCopies); }
bool secondRows(const CommandState& state) { return alongRows(state) && state.checked(QStringLiteral("second")); }

// One of the pattern's two directions: its inputs in the panel, its key in
// the model and its place among the worked-out ones.
struct Along {
  const char* key;     // the choice, and the model's key
  const char* pick;    // the pick in the view
  const char* flip;    // its other way
  const char* spacing; // the copies' spacing along it
  const char* count;
  int place;
};
constexpr Along kFirst{"direction", "direction_pick", "flip", "spacing", "count", 0};
constexpr Along kSecond{"direction2", "direction2_pick", "flip2", "spacing2", "count2", 1};

QString inputId(const char* name) { return QString::fromLatin1(name); }

bool picksAlong(const CommandState& state, const Along& along) {
  return (along.place == 0 ? alongRows(state) : secondRows(state)) && state.choice(inputId(along.key)) == kPicked;
}

// The edited pattern's `kind` as the setup has it.
QJsonObject editedKind(const CommandState& state) {
  return editedOf(state).value(QStringLiteral("kind")).toObject();
}

// The direction choices; "As Set" only for a pattern whose direction is in
// numbers and none of them (set through the model's commands), kept as it
// is. In the interface language: the panel shows this list as it is
// (mitcad#3938).
Choices directionChoices(const CommandState& state, const Along& along) {
  Choices choices{{QStringLiteral("x"), QCoreApplication::translate("Choice", "Along X")},
                  {QStringLiteral("y"), QCoreApplication::translate("Choice", "Along Y")},
                  {QStringLiteral("-x"), QCoreApplication::translate("Choice", "Along −X")},
                  {QStringLiteral("-y"), QCoreApplication::translate("Choice", "Along −Y")},
                  {kPicked, QCoreApplication::translate("Choice", "Picked Direction")}};
  if (cam::patternDirectionChoice(editedKind(state).value(QLatin1String(along.key)), QString()) ==
      QStringLiteral("other")) {
    choices.append({QStringLiteral("other"), QCoreApplication::translate("Choice", "As Set")});
  }
  return choices;
}

// A pick as the model keeps it: its reference, in the occurrence it was
// picked in.
QJsonObject pickFields(const SelectionItem& item) {
  QJsonObject fields{{QStringLiteral("at"), item.reference()}};
  if (!item.occurrence.isEmpty()) {
    fields.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return fields;
}

// A stored pick in its selection row; none for a direction or an axis in
// numbers.
void loadPick(CommandState& state, const QString& input, const QJsonValue& stored, const CommandContext& context) {
  const QJsonObject fields = stored.toObject();
  const QJsonValue at = fields.value(QStringLiteral("at"));
  const QString occurrence = fields.value(QStringLiteral("occurrence")).toString();
  if (fields.isEmpty()) {
    return;
  }
  // A place or an axis of its own (its sketch or construction geometry went
  // into a component above) stays picked, so that OK keeps it.
  SelectionItem item = cam::placeItem(at, occurrence);
  if (!item.isValid()) {
    item = cmd::itemOf(at, context);
    item.occurrence = occurrence;
  }
  if (!item.isValid()) {
    item = fixedDirectionItem(at, occurrence);
  }
  if (item.isValid()) {
    state.setItems(input, Selection{item});
  }
}

// The direction as the model keeps it: numbers for the work axes, a pick's
// reference; null for a pick not made.
QJsonValue directionFields(const CommandState& state, const Along& along) {
  const QString choice = state.choice(inputId(along.key));
  if (choice == QStringLiteral("other")) {
    return editedKind(state).value(QLatin1String(along.key));
  }
  if (choice != kPicked) {
    return cam::patternDirection(choice);
  }
  const Selection& picks = state.items(inputId(along.pick));
  if (picks.isEmpty()) {
    return QJsonValue(QJsonValue::Null);
  }
  QJsonObject fields = pickFields(picks.first());
  if (state.checked(inputId(along.flip))) {
    fields.insert(QStringLiteral("flip"), true);
  }
  return fields;
}

// The direction in the work X and Y (of unit length): a picked one's as the
// panel's preview has it (`row`); none while it is not known.
std::optional<std::array<double, 2>> unitAlong(const CommandState& state, const QJsonObject& row, const Along& along) {
  const QJsonArray direction =
      state.choice(inputId(along.key)) == kPicked
          ? row.value(QStringLiteral("directions")).toArray().at(along.place).toArray()
          : directionFields(state, along).toArray();
  const double x = direction.at(0).toDouble();
  const double y = direction.at(1).toDouble();
  const double length = std::hypot(x, y);
  if (direction.size() < 2 || !(length > 1e-12)) {
    return std::nullopt;
  }
  return std::array<double, 2>{x / length, y / length};
}

// The stock's size along the work X and Y (mm), none when not known.
std::optional<std::array<double, 2>> stockSize(const CommandState& state) {
  const QJsonObject work = setupOf(state).value(QStringLiteral("work")).toObject();
  const QJsonArray min = work.value(QStringLiteral("stock_min")).toArray();
  const QJsonArray max = work.value(QStringLiteral("stock_max")).toArray();
  if (min.size() < 2 || max.size() < 2) {
    return std::nullopt;
  }
  return std::array<double, 2>{max.at(0).toDouble() - min.at(0).toDouble(),
                               max.at(1).toDouble() - min.at(1).toDouble()};
}

// The stock's size along the direction plus 10 mm: the spacing the model
// takes when the field is empty (core/model/src/cam/pattern.rs's
// auto_spacing).
QString autoSpacing(const CommandState& state, const QJsonObject& row, const CommandContext& context,
                    const Along& along) {
  const auto size = stockSize(state);
  const auto unit = unitAlong(state, row, along);
  if (!size || !unit) {
    return {};
  }
  return cmd::lengthText(std::abs((*unit)[0]) * (*size)[0] + std::abs((*unit)[1]) * (*size)[1] + 10.0, context);
}

// The spacings typed so close that a copy's stock overlaps the next one's,
// each with its fix (idea A1): the field cleared, so it takes the automatic
// spacing, the stock's size plus 10 mm.
QStringList overlappingSpacings(const CommandState& state, const QJsonObject& row) {
  QStringList ids;
  const auto size = stockSize(state);
  if (!size || roundAxis(state)) {
    return ids;
  }
  const auto check = [&](const Along& along) {
    const QString spacing = inputId(along.spacing);
    const double value = state.value(spacing);
    const auto unit = unitAlong(state, row, along);
    // Both ways across: a slanted row is clear as soon as one of them is.
    if (!state.text(spacing).trimmed().isEmpty() && std::isfinite(value) && unit &&
        value * std::abs((*unit)[0]) < (*size)[0] - 1e-6 && value * std::abs((*unit)[1]) < (*size)[1] - 1e-6 &&
        state.value(inputId(along.count)) > 1.5) {
      ids << spacing;
    }
  };
  check(kFirst);
  if (secondRows(state)) {
    check(kSecond);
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
  const auto refuse = [&](const QString& words, const QString& about) {
    if (why->isEmpty()) {
      *why = words;
      *input = about;
    }
  };
  // A whole number, or an expression kept so that it follows its parameters.
  const auto count = [&](const QString& id, const QString& label) -> QJsonValue {
    const double value = state.value(id);
    if (!std::isfinite(value) || value < 1.0 || std::abs(value - std::round(value)) > 1e-9) {
      refuse(MainWindow::tr("%1: give a whole number of copies, 1 or more.").arg(label), id);
      return QJsonValue(QJsonValue::Null);
    }
    return cam::patternQuantity(state.expression(id));
  };
  const auto spacing = [&](const QString& id, const QString& label) -> QJsonValue {
    if (state.text(id).trimmed().isEmpty()) {
      return QJsonValue(QJsonValue::Null);
    }
    const double value = state.value(id);
    if (!std::isfinite(value) || value <= 0.0) {
      refuse(cam::spacingProblem(label, unit), id);
      return QJsonValue(QJsonValue::Null);
    }
    return state.expression(id);
  };
  QJsonObject kind;
  if (roundAxis(state)) {
    kind.insert(QStringLiteral("type"), QStringLiteral("circular"));
    const Selection& axis = state.items(QStringLiteral("axis"));
    const QJsonValue asSet = editedKind(state).value(QStringLiteral("axis"));
    if (!axis.isEmpty()) {
      kind.insert(QStringLiteral("axis"), pickFields(axis.first()));
    } else if (asSet.isArray()) {
      kind.insert(QStringLiteral("axis"), asSet);
    } else {
      refuse(MainWindow::tr("Axis: pick a round edge, a cylinder's face, an axis or a point."),
             QStringLiteral("axis"));
    }
    kind.insert(QStringLiteral("count"), count(QStringLiteral("count"), MainWindow::tr("Quantity")));
    const QString angle = QStringLiteral("angle");
    if (!std::isfinite(state.value(angle))) {
      refuse(MainWindow::tr("Total Angle: give an angle, 360° for a full circle."), angle);
    } else if (!cam::isFullCircle(state.text(angle))) {
      kind.insert(angle, state.expression(angle));
    }
    if (!state.checked(kRotateCopies)) {
      kind.insert(kRotateCopies, false);
    }
  } else {
    const auto direction = [&](const Along& along, const QString& refusal) {
      const QJsonValue fields = directionFields(state, along);
      if (fields.isNull()) {
        refuse(refusal, inputId(along.pick));
      }
      kind.insert(inputId(along.key), fields);
    };
    const bool grid = secondRows(state);
    kind.insert(QStringLiteral("type"), grid ? QStringLiteral("grid") : QStringLiteral("linear"));
    direction(kFirst, MainWindow::tr("Direction 1: pick a straight edge, a sketch line, an axis or a flat face."));
    kind.insert(QStringLiteral("count"), count(QStringLiteral("count"), MainWindow::tr("Quantity")));
    const QJsonValue first = spacing(QStringLiteral("spacing"), MainWindow::tr("Spacing"));
    if (!first.isNull()) {
      kind.insert(QStringLiteral("spacing"), first);
    }
    if (grid) {
      direction(kSecond, MainWindow::tr("Direction 2: pick a straight edge, a sketch line, an axis or a flat face."));
      kind.insert(QStringLiteral("count2"), count(QStringLiteral("count2"), MainWindow::tr("Quantity 2")));
      const QJsonValue second = spacing(QStringLiteral("spacing2"), MainWindow::tr("Spacing 2"));
      if (!second.isNull()) {
        kind.insert(QStringLiteral("spacing2"), second);
      }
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
  if (!skippedWhy.isEmpty()) {
    refuse(skippedWhy, QStringLiteral("skipped"));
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
  if (state.checked(QStringLiteral("work_offsets")) && !turnsCopies(state)) {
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
  // The pattern as the preview worked it out: a picked direction's numbers.
  const auto previewed = [this] { return m_camPatternPreview ? m_camPatternPreview->row : QJsonObject(); };
  const auto pickInput = [](const Along& along, const QString& label) {
    return selectionInput(inputId(along.pick), label,
                          SelectKind::Axis | SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Face |
                              SelectKind::Plane,
                          0, 1)
        .withAccepts([](const SelectionItem& item) { return cmd::isStraightLine(item) || cmd::isPlanar(item); })
        .withActiveWhenShown()
        .withPicksWhileEmpty()
        .withTooltip(tr("A straight edge, a sketch line, an axis or a flat face's normal, across the work Z"))
        .withVisible([along](const CommandState& state) { return picksAlong(state, along); });
  };
  const auto pickFlip = [](const Along& along, const QString& label) {
    return flipInput(inputId(along.flip), label)
        .withTooltip(tr("Copies against the direction"))
        .withVisible([along](const CommandState& state) { return picksAlong(state, along); });
  };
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
      choiceInput(kPlacement, tr("Placement"),
                  {{QStringLiteral("directions"), QStringLiteral("Directions")}, {kAroundAxis, QStringLiteral("Axis")}},
                  QStringLiteral("directions"))
          .withTooltip(tr("Directions: a row or a grid of copies; Axis: copies round an axis")),
      choiceInput(QStringLiteral("direction"), tr("Direction 1"), {}, QStringLiteral("x"))
          .withChoices([](const CommandState& state) { return directionChoices(state, kFirst); })
          .withTooltip(tr("Along the setup's work X or Y, or a direction you pick"))
          .withVisible(alongRows),
      pickInput(kFirst, tr("Reference")),
      pickFlip(kFirst, tr("Flip")),
      selectionInput(QStringLiteral("axis"), tr("Axis"), cmd::kAxisKinds | cmd::kPointKinds, 0, 1)
          .withAccepts([](const SelectionItem& item) { return cmd::isAxial(item) || cmd::isPointLike(item); })
          .withActiveWhenShown()
          .withPicksWhileEmpty()
          .withTooltip(tr("A round edge, a cylinder's face or an axis along the work Z, or a point it goes through"))
          .withVisible(roundAxis),
      valueInput(QStringLiteral("count"), tr("Quantity"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(1)
          .withTooltip(tr("How many copies along it, the operations where they are counted as the first"))
          .withTooltipFor([](const CommandState& state) {
            return roundAxis(state)
                       ? MainWindow::tr("How many about the axis, the operations where they are counted as the first")
                       : MainWindow::tr("How many copies along it, the operations where they are counted as the first");
          }),
      valueInput(QStringLiteral("angle"), tr("Total Angle"), ValueKind::Angle, QStringLiteral("360 deg"))
          .withTooltip(tr("The angle the copies spread over; a full turn spaces them evenly; below 0: clockwise"))
          .withVisible(roundAxis),
      checkInput(kRotateCopies, tr("Rotate Copies"), true)
          .withTooltip(tr("Each copy turned about the axis; off: only moved, as parts all clamped the same way"))
          .withVisible(roundAxis),
      valueInput(QStringLiteral("spacing"), tr("Spacing"), ValueKind::Length, QString())
          .withAuto([previewed](const CommandState& state, const CommandContext& context) {
            return autoSpacing(state, previewed(), context, kFirst);
          })
          .withTooltip(cam::copySpacingTooltip(QStringLiteral("mm")))
          .withTooltipFor([this](const CommandState&) { return cam::copySpacingTooltip(lengthUnit()); })
          .withVisible(alongRows),
      checkInput(QStringLiteral("second"), tr("Second Direction"))
          .withTooltip(tr("Copies along a second direction too: a grid of parts"))
          .withVisible(alongRows),
      choiceInput(QStringLiteral("direction2"), tr("Direction 2"), {}, QStringLiteral("y"))
          .withChoices([](const CommandState& state) { return directionChoices(state, kSecond); })
          .withTooltip(tr("The second direction: along the setup's work X or Y, or one you pick"))
          .withVisible(secondRows),
      pickInput(kSecond, tr("Reference 2")),
      pickFlip(kSecond, tr("Flip 2")),
      valueInput(QStringLiteral("count2"), tr("Quantity 2"), ValueKind::Unitless, QStringLiteral("2"))
          .withStepMinimum(1)
          .withTooltip(tr("How many rows along the second direction, the first row counted"))
          .withVisible(secondRows),
      valueInput(QStringLiteral("spacing2"), tr("Spacing 2"), ValueKind::Length, QString())
          .withAuto([previewed](const CommandState& state, const CommandContext& context) {
            return autoSpacing(state, previewed(), context, kSecond);
          })
          .withTooltip(cam::rowSpacingTooltip(QStringLiteral("mm")))
          .withTooltipFor([this](const CommandState&) { return cam::rowSpacingTooltip(lengthUnit()); })
          .withVisible(secondRows),
      noteInput(
          QStringLiteral("spacing_fix"),
          [previewed](const CommandState& state) {
            InputNote note;
            const QStringList ids = overlappingSpacings(state, previewed());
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
          .withNoteEdit([previewed](int action, CommandState& state, const CommandContext&) {
            const QStringList ids = overlappingSpacings(state, previewed());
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
          .withTooltip(tr("Copies not cut, by number, like 3, 5: numbered along Direction 1, row by row along "
                          "Direction 2"))
          .withTooltipFor([](const CommandState& state) {
            return roundAxis(state)
                       ? MainWindow::tr("Copies not cut, by number, like 3, 5: numbered round the axis the way the "
                                        "angle goes")
                       : MainWindow::tr("Copies not cut, by number, like 3, 5: numbered along Direction 1, row by row "
                                        "along Direction 2");
          }),
      checkInput(QStringLiteral("work_offsets"), tr("Work Offset per Copy"))
          .withTooltip(tr("Each copy in its own work offset, G55, G56 and so on, with the first copy's coordinates"))
          .withTooltipFor([](const CommandState& state) {
            return turnsCopies(state)
                       ? MainWindow::tr("Not with Rotate Copies: a work offset moves a copy but does not turn it")
                       : MainWindow::tr("Each copy in its own work offset, G55, G56 and so on, with the first copy's "
                                        "coordinates");
          })
          .withEnabled([](const CommandState& state) { return !turnsCopies(state); }),
  };
  // An axis in numbers (set through the model's commands) is kept while
  // none is picked.
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("axis")) {
      input.emptyShows = [](const CommandState& state) {
        const bool asSet = editedKind(state).value(QStringLiteral("axis")).isArray();
        return std::make_pair(asSet ? QCoreApplication::translate("Choice", "As Set") : QString(), QColor());
      };
    }
  }
  // The empty spacings' values and the overlap note follow the preview.
  def.autoTextsFollowInputs = true;
  const auto fill = [](CommandState& state, const CommandContext& context) {
    const QJsonObject pattern = editedOf(state);
    state.setText(QStringLiteral("name"), pattern.value(QStringLiteral("name")).toString());
    const QJsonObject kind = pattern.value(QStringLiteral("kind")).toObject();
    if (kind.isEmpty()) {
      return;
    }
    const QString type = kind.value(QStringLiteral("type")).toString();
    const auto loadDirection = [&](const Along& along, const QString& none) {
      const QJsonValue stored = kind.value(QLatin1String(along.key));
      state.setChoice(inputId(along.key), cam::patternDirectionChoice(stored, none));
      state.setChecked(inputId(along.flip), stored.toObject().value(QStringLiteral("flip")).toBool());
      loadPick(state, inputId(along.pick), stored, context);
    };
    loadDirection(kFirst, QStringLiteral("x"));
    if (type == QStringLiteral("circular")) {
      state.setChoice(kPlacement, kAroundAxis);
      loadPick(state, QStringLiteral("axis"), kind.value(QStringLiteral("axis")), context);
      const QJsonValue angle = kind.value(QStringLiteral("angle"));
      state.setText(QStringLiteral("angle"),
                    angle.isString()
                        ? angle.toString()
                        : QString::number(angle.toDouble(360.0), 'g', 12) + QStringLiteral(" deg"));
      state.setChecked(kRotateCopies, kind.value(kRotateCopies).toBool(true));
    }
    state.setText(QStringLiteral("count"), cam::patternQuantityText(kind.value(QStringLiteral("count"))));
    loadSpacing(state, QStringLiteral("spacing"), kind.value(QStringLiteral("spacing")), context);
    const bool grid = type == QStringLiteral("grid");
    state.setChecked(QStringLiteral("second"), grid);
    if (grid) {
      loadDirection(kSecond, QStringLiteral("y"));
      state.setText(QStringLiteral("count2"), cam::patternQuantityText(kind.value(QStringLiteral("count2"))));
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
  // A new pattern: the setup and the operations patternCamOperations left
  // (Add to New Pattern on Browser rows) or, from the toolbar or the search,
  // those selected in the Browser, which startFeatureCommand read before the
  // selection went (mitcad#7227); none: the panel says how.
  def.init = [this](CommandState& state, const CommandContext&) {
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
  def.build = [previewed](const CommandState& state, const CommandContext& context) -> Built {
    QString why;
    QString input;
    const QJsonObject fields = patternFields(state, context.lengthUnit(), &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    // What the preview asks the model about.
    return Built::of({{QStringLiteral("setup"), setupOf(state).value(QStringLiteral("id"))},
                      {QStringLiteral("index"), placeOf(state)},
                      {QStringLiteral("pattern"), fields},
                      {QStringLiteral("overlap_said"), !overlappingSpacings(state, previewed()).isEmpty()}});
  };
  def.acceptPreview = [this](const QJsonObject& asked) { return previewCamPattern(asked); };
  // Copies whose stock overlaps, where the spacings' own note does not say
  // it: round an axis, or across a grid's slanted rows.
  def.acceptWarning = [this] {
    return !m_camPatternPreview || m_camPatternPreview->overlapSaid
               ? QString()
               : cam::camMessage(userText(str(m_camPatternPreview->row, "warning")), lengthUnit());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) { return acceptCamPattern(state); };
  def.ended = [this](bool) { drawCamScene(); };
  cam::tabPatternPanel(def);
  return def;
}

QString MainWindow::previewCamPattern(const QJsonObject& asked) {
  if (asked.isEmpty() && !m_camPatternPreview) {
    return {};
  }
  m_camPatternPreview.reset();
  QString refused;
  if (!asked.isEmpty()) {
    CamPatternPreview preview;
    preview.setup = asked.value(QStringLiteral("setup")).toInt();
    preview.index = asked.value(QStringLiteral("index")).toInt(-1);
    preview.overlapSaid = asked.value(QStringLiteral("overlap_said")).toBool();
    const QJsonArray patterns = cam::patternsWith(m_snapshot.camSetup(preview.setup), preview.index,
                                                  asked.value(QStringLiteral("pattern")).toObject());
    try {
      const QJsonObject answer = query({{QStringLiteral("query"), QStringLiteral("cam_setup_work")},
                                        {QStringLiteral("setup"), preview.setup},
                                        {QStringLiteral("changes"),
                                         QJsonObject{{QStringLiteral("patterns"), patterns}}}})
                                     .toObject();
      const QJsonObject work = answer.value(QStringLiteral("work")).toObject();
      const QJsonArray rows = answer.value(QStringLiteral("patterns")).toArray();
      preview.row = rows.at(preview.index < 0 ? rows.size() - 1 : preview.index).toObject();
      // (A setup in error has no places to show; its row says why.)
      refused = work.value(QStringLiteral("refused")).toBool() ? str(work, "error") : str(preview.row, "error");
    } catch (const std::exception& e) {
      refused = QString::fromUtf8(e.what());
    }
    if (refused.isEmpty() && !preview.row.isEmpty()) {
      QStringList places;
      for (const cam::CopyPlace& place : cam::copyPlaces(preview.row)) {
        QString words = QStringLiteral("(%1, %2)").arg(cam::shortNumber(place.x), cam::shortNumber(place.y));
        if (place.turn != 0.0) {
          words += QStringLiteral(" turned %1").arg(cam::shortNumber(place.turn));
        }
        places << words;
      }
      qInfo().noquote() << QStringLiteral("CAM pattern preview: %1; copies at %2")
                               .arg(cam::patternWords(preview.row),
                                    places.isEmpty() ? QStringLiteral("none") : places.join(QStringLiteral(", ")));
      m_camPatternPreview = preview;
    } else if (!refused.isEmpty()) {
      qInfo().noquote() << QStringLiteral("CAM pattern preview refused: %1").arg(logname::text(refused));
    }
  }
  placeCamCopies();
  drawCamScene();
  return refused.isEmpty() ? QString() : cam::camMessage(userText(refused), lengthUnit());
}

int MainWindow::placeCamCopies() {
  m_camCopyLines.clear();
  int drawn = 0;
  for (const QJsonValue& entry : m_snapshot.camSetups) {
    const QJsonObject setup = entry.toObject();
    const int setupId = setup.value(QStringLiteral("id")).toInt();
    const QJsonObject work = setup.value(QStringLiteral("work")).toObject();
    const cam::WorkFrame frame = cam::WorkFrame::of(work);
    if (!frame.valid) {
      continue;
    }
    const bool previewed = m_camPatternPreview && m_camPatternPreview->setup == setupId;
    QJsonArray patterns = setup.value(QStringLiteral("patterns")).toArray();
    if (previewed) {
      const int index = m_camPatternPreview->index;
      if (index >= 0 && index < patterns.size()) {
        patterns.replace(index, m_camPatternPreview->row);
      } else {
        patterns.append(m_camPatternPreview->row);
      }
      // The stock at each copy, the pattern being placed.
      const cam::UncutStock stock = cam::uncutStock(work);
      for (const cam::CopyPlace& place : cam::copyPlaces(m_camPatternPreview->row)) {
        cam::appendCopy(stock.edges, frame, place, m_camCopyLines);
      }
    }
    for (const QJsonValue& value : patterns) {
      const QJsonObject pattern = value.toObject();
      if (pattern.value(QStringLiteral("suppressed")).toBool()) {
        continue;
      }
      const std::vector<cam::CopyPlace> places = cam::copyPlaces(pattern);
      const QJsonArray members = pattern.value(QStringLiteral("operations")).toArray();
      for (const CamLines& lines : m_camLines) {
        if (lines.setup != setupId || !members.contains(QJsonValue(lines.operation))) {
          continue;
        }
        for (const cam::CopyPlace& place : places) {
          for (const std::vector<float>* part : {&lines.lines.feeds, &lines.lines.entries, &lines.lines.ramps}) {
            cam::appendCopy(*part, frame, place, m_camCopyLines);
          }
          ++drawn;
        }
      }
    }
  }
  return drawn;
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
  // The design draws the copies from here on, not the preview.
  const std::optional<CamPatternPreview> preview = std::exchange(m_camPatternPreview, std::nullopt);
  if (!runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_setup_edit")},
                        {QStringLiteral("setup"), setupId},
                        {QStringLiteral("changes"),
                         QJsonObject{{QStringLiteral("patterns"), cam::patternsWith(setup, place, pattern)}}}})) {
    m_camPatternPreview = preview;
    qInfo().noquote() << QStringLiteral("CAM pattern refused: %1").arg(logname::text(m_lastError));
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
