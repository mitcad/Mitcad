// SPDX-License-Identifier: MIT
// Table Pattern (mitcad#2691, docs/table-patterns.md): a copy of features
// for each row of a design table, at the row's place and with the row's
// parameter values. The table, the place columns and the row values (a
// column → a parameter, one line each) are picked from the design's
// tables and parameters; the rows left out are chosen by the dots at their
// places in the view, as a pattern's copies are. Pattern Type Bodies
// copies bodies as they are, with the Operation New Body or Join
// (mitcad#5483).
#include <cstddef>
#include <memory>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QList>
#include <QStringList>

#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../framework/LengthUnits.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "PatternOptions.hpp"
#include "PatternPlaces.hpp"

namespace mitcad::cmd {
namespace {

const QString kVariables = QStringLiteral("variables");

// Whether the Pattern Type is Bodies (mitcad#5483); Features otherwise.
bool copiesBodies(const CommandState& state) {
  return state.choice(QStringLiteral("object_type")) == QStringLiteral("bodies");
}

using Choices = QVector<QPair<QString, QString>>;

// The design's tables ({name, columns}), read when the command starts.
using TableList = std::shared_ptr<QJsonArray>;

void readTables(const TableList& tables, const CommandContext& context) {
  try {
    *tables = context.queryObject({{QStringLiteral("query"), QStringLiteral("tables")}})
                  .value(QStringLiteral("tables"))
                  .toArray();
  } catch (...) {
    *tables = QJsonArray();
  }
}

QJsonArray columnsOf(const TableList& tables, const QString& table) {
  for (const QJsonValue& value : *tables) {
    const QJsonObject entry = value.toObject();
    if (entry.value(QStringLiteral("name")).toString() == table) {
      return entry.value(QStringLiteral("columns")).toArray();
    }
  }
  return QJsonArray();
}

// The chosen table's columns; with `none`, a None option first.
Choices columnChoices(const TableList& tables, const CommandState& state, bool none) {
  Choices choices;
  if (none) {
    choices.append({QString(), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "None"))});
  }
  for (const QJsonValue& value : columnsOf(tables, state.whole().choice(QStringLiteral("table")))) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    choices.append({name, name});
  }
  return choices;
}

// The design's user parameters.
Choices parameterChoices(const CommandContext& context) {
  Choices choices;
  QJsonArray parameters;
  try {
    parameters = context.queryArray(QStringLiteral("parameters"));
  } catch (...) {
  }
  for (const QJsonValue& value : parameters) {
    const QJsonObject parameter = value.toObject();
    if (parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("user")) {
      const QString name = parameter.value(QStringLiteral("name")).toString();
      choices.append({name, name});
    }
  }
  return choices;
}

// The column named `wanted` when the table has it, else none.
QString columnNamed(const TableList& tables, const QString& table, const QString& wanted) {
  for (const QJsonValue& value : columnsOf(tables, table)) {
    if (value.toObject().value(QStringLiteral("name")).toString() == wanted) {
      return wanted;
    }
  }
  return QString();
}

QString variableKey(int row, const char* id) {
  return CommandState::rowKey(kVariables, row, QString::fromLatin1(id));
}

QJsonObject tableNamed(const TableList& tables, const QString& table) {
  for (const QJsonValue& value : *tables) {
    if (value.toObject().value(QStringLiteral("name")).toString() == table) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

// The rows left out, by number from 1, as typed ("2, 5").
QList<int> suppressedRows(const CommandState& state) {
  QList<int> numbers;
  for (const QString& part : state.text(QStringLiteral("suppressed")).split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    bool ok = false;
    const int number = part.trimmed().toInt(&ok);
    if (ok && number > 0 && !numbers.contains(number)) {
      numbers.append(number);
    }
  }
  return numbers;
}

// The places of the table's rows on the plane, from their X and Y cells
// (a length column in its unit, a plain number in the design's), before
// there is a preview to place them: none for a row whose cells are not
// numbers.
std::vector<std::pair<int, gp_Pnt>> rowPlaces(const TableList& tables, const CommandState& state,
                                              const CommandContext& model) {
  std::vector<std::pair<int, gp_Pnt>> places;
  const QJsonObject table = tableNamed(tables, state.choice(QStringLiteral("table")));
  const QJsonArray columns = table.value(QStringLiteral("columns")).toArray();
  const auto columnOf = [&columns](const QString& name) {
    for (int i = 0; i < columns.size(); ++i) {
      if (!name.isEmpty() && columns[i].toObject().value(QStringLiteral("name")).toString() == name) {
        return i;
      }
    }
    return -1;
  };
  const int x = columnOf(state.choice(QStringLiteral("x")));
  const int y = columnOf(state.choice(QStringLiteral("y")));
  if (x < 0 && y < 0) {
    return places;
  }
  const auto size = [&columns, &model](int column) {
    const QString unit = columns[column].toObject().value(QStringLiteral("unit")).toString().trimmed();
    return unit.isEmpty() ? model.unitMillimetres() : lengthUnitSize(unit);
  };
  PlaneFrame frame;
  if (const Selection& plane = state.items(QStringLiteral("plane")); !plane.isEmpty()) {
    const std::optional<PlaneFrame> picked = frameOf(plane.first(), model);
    if (!picked) {
      return places;
    }
    frame = *picked;
  }
  const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
  for (int r = 0; r < rows.size(); ++r) {
    const QJsonArray cells = rows[r].toArray();
    const auto along = [&cells, &size](int column, double& out) {
      if (column < 0) {
        out = 0.0;
        return true;
      }
      const QJsonValue cell = cells.at(column);
      if (!cell.isDouble()) {
        return false;
      }
      out = cell.toDouble() * size(column);
      return true;
    };
    double u = 0.0;
    double v = 0.0;
    if (along(x, u) && along(y, v)) {
      places.emplace_back(r + 1, frame.origin.Translated(gp_Vec(frame.x) * u + gp_Vec(frame.y) * v));
    }
  }
  return places;
}

// A dot at each row's place that leaves the row out with a click (the
// patterns' Suppressed, docs/ui-conventions.md "Choice dots in the view"):
// at its copy's middle once a preview places the copies, before that at
// the row's place on the plane.
std::vector<Manipulator> rowDots(const TableList& tables, const CommandState& state, const CommandContext& model,
                                 const QJsonObject& preview) {
  std::vector<Manipulator> dots;
  const QList<int> off = suppressedRows(state);
  const auto dot = [&dots, &off](int row, const gp_Pnt& at) {
    Manipulator toggle;
    toggle.kind = Manipulator::Kind::Toggle;
    toggle.origin = at;
    toggle.element = row;
    toggle.on = !off.contains(row);
    dots.push_back(toggle);
  };
  // Where the model says each row's copy is (mitcad#3050): the copy as
  // built with the row's values, the original moved to a left-out row's
  // place.
  const std::vector<std::optional<gp_Pnt>> points = elementPointsOf(preview);
  for (std::size_t i = 1; i < points.size(); ++i) {
    if (points[i]) {
      dot(static_cast<int>(i), *points[i]);
    }
  }
  if (!dots.empty()) {
    return dots;
  }
  for (const auto& [row, at] : rowPlaces(tables, state, model)) {
    dot(row, at);
  }
  return dots;
}

// The Placement section folded while it places the copies as it starts:
// by the columns named X and Y, on the XY plane, from its origin.
bool placementAsStarted(const CommandState& state) {
  return state.choice(QStringLiteral("x")) == QStringLiteral("X") &&
         state.choice(QStringLiteral("y")) == QStringLiteral("Y") && state.choice(QStringLiteral("angle")).isEmpty() &&
         state.items(QStringLiteral("plane")).isEmpty() && state.items(QStringLiteral("anchor")).isEmpty();
}

// The folded Placement's line: the place columns and the plane, "X, Y ·
// XY plane".
QString placementSummary(const CommandState& state, const CommandContext& model) {
  QStringList columns;
  for (const char* id : {"x", "y", "angle"}) {
    const QString column = state.choice(QString::fromLatin1(id));
    if (!column.isEmpty()) {
      columns << column;
    }
  }
  const Selection& plane = state.items(QStringLiteral("plane"));
  const QString on = plane.isEmpty() ? QObject::tr("XY plane") : model.itemText(plane.first());
  return columns.isEmpty() ? QObject::tr("No place columns · %1").arg(on)
                           : QStringLiteral("%1 · %2").arg(columns.join(QStringLiteral(", ")), on);
}

} // namespace

CommandDef tablePatternCommand(const CommandContext& context) {
  const TableList tables = std::make_shared<QJsonArray>();
  CommandDef def;
  def.id = QStringLiteral("solid.table_pattern");
  def.name = QObject::tr("Table Pattern");
  def.icon = QStringLiteral("table-pattern");
  def.tooltip = QObject::tr("Copies features or bodies to each row of a table, features with the row's sizes");
  def.keywords = {QStringLiteral("array"), QStringLiteral("table"), QStringLiteral("rows"),
                  QStringLiteral("variable"), QStringLiteral("driven")};
  def.featureType = QStringLiteral("table_pattern");
  // Features (the default, as before) or bodies (mitcad#5483): bodies are
  // copied as they are, so the row values are for features only.
  const auto ofFeatures = [](const CommandState& state) { return !copiesBodies(state); };
  def.inputs = {
      choiceInput(QStringLiteral("object_type"), QObject::tr("Pattern Type"),
                  {{QStringLiteral("features"), QStringLiteral("Features")},
                   {QStringLiteral("bodies"), QStringLiteral("Bodies")}},
                  QStringLiteral("features"))
          .withTooltip(QObject::tr("Features are built again with each row's values; bodies are copied as "
                                   "they are")),
      selectionInput(QStringLiteral("features"), QObject::tr("Objects"), SelectKind::Feature | SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Features in the timeline, or a face a feature made"))
          .withAccepts([](const SelectionItem& item) { return !item.creatingFeature().isEmpty(); })
          .withConvert([](const SelectionItem& item) {
            return SelectionItem{SelectKind::Feature, item.creatingFeature(), QString(), QString(), item.occurrence};
          })
          .withVisible(ofFeatures),
      selectionInput(QStringLiteral("bodies"), QObject::tr("Objects"), SelectKind::Body, 1, 0)
          .withTooltip(QObject::tr("The bodies to copy to each row's place"))
          .withVisible(copiesBodies),
      choiceInput(QStringLiteral("table"), QObject::tr("Table"), {}, QString())
          .withChoices([tables, &context](const CommandState&) {
            // Each table with its rows' count (mitcad#2691: Pockets (4 rows)),
            // read again: Edit Parameters… may have changed them while the
            // panel is open.
            readTables(tables, context);
            Choices choices;
            for (const QJsonValue& value : *tables) {
              const QJsonObject table = value.toObject();
              const QString name = table.value(QStringLiteral("name")).toString();
              const int rows = static_cast<int>(table.value(QStringLiteral("rows")).toArray().size());
              choices.append({name, QObject::tr("%1 (%n row(s))", nullptr, rows).arg(name)});
            }
            return choices;
          })
          .withTooltip(QObject::tr("One copy for each row of this table"))
          .withOnChange([tables](CommandState& state, const CommandContext&) {
            // Another table: the columns named X and Y, else none.
            const QString table = state.choice(QStringLiteral("table"));
            state.setChoice(QStringLiteral("x"), columnNamed(tables, table, QStringLiteral("X")));
            state.setChoice(QStringLiteral("y"), columnNamed(tables, table, QStringLiteral("Y")));
            state.setChoice(QStringLiteral("angle"), QString());
          }),
      // Join (mitcad#5483): as the other patterns'.
      patternOperationInput(QObject::tr("Join the copies to their original body where they touch")),
      textInput(QStringLiteral("suppressed"), QObject::tr("Suppressed"), QString())
          .withTooltip(QObject::tr("Rows left out, by number, like 2, 5: click the dots in the view"))
          .withPlaceholder(QObject::tr("None (click a dot)"))
          .withToggles([tables](const CommandState& state, const CommandContext& model, const QJsonObject& preview) {
            return rowDots(tables, state, model, preview);
          }),
      choiceInput(QStringLiteral("x"), QObject::tr("X Column"), {}, QString())
          .withChoices([tables](const CommandState& state) { return columnChoices(tables, state, true); })
          .withHeading(QObject::tr("Placement"), placementAsStarted, placementSummary)
          .withTooltip(QObject::tr("Where each copy goes along the plane's x axis")),
      choiceInput(QStringLiteral("y"), QObject::tr("Y Column"), {}, QString())
          .withChoices([tables](const CommandState& state) { return columnChoices(tables, state, true); })
          .withTooltip(QObject::tr("Where each copy goes along the plane's y axis")),
      choiceInput(QStringLiteral("angle"), QObject::tr("Angle Column"), {}, QString())
          .withChoices([tables](const CommandState& state) { return columnChoices(tables, state, true); })
          .withTooltip(QObject::tr("How far each copy turns about the plane's normal")),
      selectionInput(QStringLiteral("plane"), QObject::tr("Plane"), kPlaneKinds, 0, 1)
          .withEmptyText(QObject::tr("XY plane"))
          .withTooltip(QObject::tr("The plane the places are measured on; none: the XY plane")),
      selectionInput(QStringLiteral("anchor"), QObject::tr("Anchor Point"), kPointKinds, 0, 1)
          .withEmptyText(QObject::tr("Plane origin"))
          .withTooltip(QObject::tr("The point put on each row's place; none: the plane's origin")),
      listInput(kVariables, QObject::tr("Row Values"),
                {choiceInput(QStringLiteral("column"), QObject::tr("Column"), {}, QString())
                     .withChoices([tables](const CommandState& state) { return columnChoices(tables, state, false); })
                     .withTooltip(QObject::tr("The column whose cells set the parameter")),
                 choiceInput(QStringLiteral("parameter"), QObject::tr("Parameter"), {}, QString())
                     .withChoices([&context](const CommandState&) { return parameterChoices(context); })
                     .withTooltip(QObject::tr("The parameter each copy is built with"))},
                QObject::tr("Add Parameter"), QObject::tr("Parameter %1"), 0)
          .withHeading(QObject::tr("Row values"))
          .withRowsOnOneLine(QStringLiteral("→"))
          .withTooltip(QObject::tr("Parameters each copy takes from its row"))
          .withVisible(ofFeatures),
  };
  // The dots also before any object is picked (mitcad#2691): the rows'
  // places come from the table.
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("suppressed")) {
      input.togglesUnpreviewed = true;
    }
  }
  // Its tables are edited in Edit Parameters…, a button of the title row.
  def.parametersButton = true;
  def.enabled = [&context] { return hasBodies(context); };
  def.init = [tables](CommandState& state, const CommandContext& model) {
    readTables(tables, model);
    // A body picked before the command: Pattern Type Bodies (mitcad#5483).
    if (state.items(QStringLiteral("features")).isEmpty() && !state.items(QStringLiteral("bodies")).isEmpty()) {
      state.setChoice(QStringLiteral("object_type"), QStringLiteral("bodies"));
    }
    if (state.choice(QStringLiteral("table")).isEmpty() && !tables->isEmpty()) {
      const QString table = tables->first().toObject().value(QStringLiteral("name")).toString();
      state.setChoice(QStringLiteral("table"), table);
      state.setChoice(QStringLiteral("x"), columnNamed(tables, table, QStringLiteral("X")));
      state.setChoice(QStringLiteral("y"), columnNamed(tables, table, QStringLiteral("Y")));
    }
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString table = state.choice(QStringLiteral("table"));
    if (table.isEmpty()) {
      return Built::failure(QObject::tr("The design has no table: add one in Edit Parameters."),
                            QStringLiteral("table"));
    }
    // The objects of the Pattern Type (mitcad#5483): features or bodies by
    // their uids (a picked body's owner, as Pattern at Points takes it).
    const bool bodies = copiesBodies(state);
    const QString objectType = bodies ? QStringLiteral("bodies") : QStringLiteral("features");
    QJsonArray objects;
    for (const SelectionItem& item : state.items(objectType)) {
      if (!objects.contains(item.owner)) {
        objects.append(item.owner);
      }
    }
    QJsonObject placement;
    for (const char* id : {"x", "y", "angle"}) {
      const QString column = state.choice(QString::fromLatin1(id));
      if (!column.isEmpty()) {
        placement.insert(QString::fromLatin1(id), column);
      }
    }
    if (!state.items(QStringLiteral("plane")).isEmpty()) {
      placement.insert(QStringLiteral("plane"), state.items(QStringLiteral("plane")).first().reference());
    }
    if (!state.items(QStringLiteral("anchor")).isEmpty()) {
      placement.insert(QStringLiteral("anchor"), state.items(QStringLiteral("anchor")).first().reference());
    }
    // Row values are for features only: bodies are copied as they are
    // (their rows are hidden then).
    QJsonObject variables;
    for (int i = 0; !bodies && i < state.rows(kVariables); ++i) {
      const CommandState row = state.row(kVariables, i);
      const QString column = row.choice(QStringLiteral("column"));
      const QString parameter = row.choice(QStringLiteral("parameter"));
      if (column.isEmpty() || parameter.isEmpty()) {
        return Built::failure(QObject::tr("Choose the column and the parameter of each row value."),
                              variableKey(i, column.isEmpty() ? "column" : "parameter"));
      }
      if (variables.contains(column)) {
        return Built::failure(QObject::tr("Column %1 sets one parameter only.").arg(column),
                              variableKey(i, "column"));
      }
      variables.insert(column, parameter);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("table_pattern")},
                  {QStringLiteral("objects"),
                   QJsonObject{{QStringLiteral("type"), objectType}, {objectType, objects}}},
                  {QStringLiteral("table"), table}};
    if (!placement.isEmpty()) {
      result.def.insert(QStringLiteral("placement"), placement);
    }
    if (!variables.isEmpty()) {
      result.def.insert(kVariables, variables);
    }
    QJsonArray suppressed;
    for (const int number : suppressedRows(state)) {
      suppressed.append(number);
    }
    if (!suppressed.isEmpty()) {
      result.def.insert(QStringLiteral("suppressed_elements"), suppressed);
    }
    // Join of bodies writes `combine` (mitcad#5483), as the other
    // patterns' Operation does.
    setPatternOperation(result.def, objectType, state.choice(QStringLiteral("operation")));
    return result;
  };
  def.load = [tables](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    readTables(tables, model);
    Selection sources;
    const QJsonObject objects = feature.value(QStringLiteral("objects")).toObject();
    // Features or bodies (mitcad#5483).
    const bool bodies = objects.value(QStringLiteral("type")).toString() == QStringLiteral("bodies");
    const QString objectType = bodies ? QStringLiteral("bodies") : QStringLiteral("features");
    state.setChoice(QStringLiteral("object_type"), objectType);
    for (const QJsonValue& value : objects.value(objectType).toArray()) {
      sources.append(SelectionItem{bodies ? SelectKind::Body : SelectKind::Feature, value.toString(), QString(),
                                   QString(), QString()});
    }
    state.setItems(objectType, sources);
    state.setChoice(QStringLiteral("operation"), patternOperationOf(feature));
    state.setChoice(QStringLiteral("table"), feature.value(QStringLiteral("table")).toString());
    const QJsonObject placement = feature.value(QStringLiteral("placement")).toObject();
    for (const char* id : {"x", "y", "angle"}) {
      state.setChoice(QString::fromLatin1(id), placement.value(QString::fromLatin1(id)).toString());
    }
    const QJsonValue plane = placement.value(QStringLiteral("plane"));
    state.setItems(QStringLiteral("plane"), plane.isUndefined() ? Selection{} : Selection{itemOf(plane, model)});
    const QJsonValue anchor = placement.value(QStringLiteral("anchor"));
    state.setItems(QStringLiteral("anchor"), anchor.isUndefined() ? Selection{} : Selection{itemOf(anchor, model)});
    QStringList suppressed;
    for (const QJsonValue& number : feature.value(QStringLiteral("suppressed_elements")).toArray()) {
      suppressed << QString::number(number.toInt());
    }
    state.setText(QStringLiteral("suppressed"), suppressed.join(QStringLiteral(", ")));
    const QJsonObject variables = feature.value(kVariables).toObject();
    state.setRows(kVariables, static_cast<int>(variables.size()));
    int i = 0;
    for (auto it = variables.begin(); it != variables.end(); ++it, ++i) {
      state.setChoice(variableKey(i, "column"), it.key());
      state.setChoice(variableKey(i, "parameter"), it.value().toString());
    }
  };
  def.canEdit = [&context](const QJsonObject& feature) {
    // A sketch frame is set only through the model's commands; the panel
    // edits planes and anchors it can show.
    const QJsonObject placement = feature.value(QStringLiteral("placement")).toObject();
    if (placement.contains(QStringLiteral("sketch"))) {
      return false;
    }
    // Features or bodies (mitcad#5483).
    const QString objectType =
        feature.value(QStringLiteral("objects")).toObject().value(QStringLiteral("type")).toString();
    if (objectType != QStringLiteral("features") && objectType != QStringLiteral("bodies")) {
      return false;
    }
    for (const char* id : {"plane", "anchor"}) {
      const QJsonValue reference = placement.value(QString::fromLatin1(id));
      if (!reference.isUndefined() && !isShowable(reference, context)) {
        return false;
      }
    }
    return true;
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    // Of bodies (mitcad#5483): their count and the Operation.
    if (copiesBodies(state)) {
      return QStringLiteral("Added table pattern of %1 bodies over table %2, operation %3")
          .arg(state.items(QStringLiteral("bodies")).size())
          .arg(state.choice(QStringLiteral("table")), state.choice(QStringLiteral("operation")));
    }
    return QStringLiteral("Added table pattern of %1 feature(s) over table %2 with %3 variable(s)")
        .arg(state.items(QStringLiteral("features")).size())
        .arg(state.choice(QStringLiteral("table")))
        .arg(state.rows(kVariables));
  };
  return def;
}

} // namespace mitcad::cmd
