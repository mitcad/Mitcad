// SPDX-License-Identifier: MIT
#include "ToleranceStack.hpp"

#include <cmath>
#include <exception>
#include <functional>
#include <initializer_list>
#include <memory>
#include <utility>
#include <vector>

#include <QApplication>
#include <QByteArray>
#include <QClipboard>
#include <QDate>
#include <QDir>
#include <QFileInfo>
#include <QIODevice>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QPrinter>
#include <QRegularExpression>
#include <QSaveFile>
#include <QString>
#include <QStringList>
#include <QWidget>
#include <QtLogging>

#include "../build/ListPages.hpp"
#include "../build/ListTables.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "../printing/PaperPrint.hpp"
#include "CommandSupport.hpp"
#include "MinimumDistance.hpp"
#include "ToleranceStackResult.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kToleranceStackChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Two Picks"),
    QT_TRANSLATE_NOOP("Choice", "Annotation"),
    QT_TRANSLATE_NOOP("Choice", "Dimension"),
    QT_TRANSLATE_NOOP("Choice", "Typed Value"),
    QT_TRANSLATE_NOOP("Choice", "Coating"),
    QT_TRANSLATE_NOOP("Choice", "Opens the Gap"),
    QT_TRANSLATE_NOOP("Choice", "Closes the Gap"),
    QT_TRANSLATE_NOOP("Choice", "On One Side"),
    QT_TRANSLATE_NOOP("Choice", "On Both Sides"),
    QT_TRANSLATE_NOOP("Choice", "General Tolerance"),
    QT_TRANSLATE_NOOP("Choice", "The Annotation's"),
    QT_TRANSLATE_NOOP("Choice", "Plus and Minus"),
    QT_TRANSLATE_NOOP("Choice", "Upper and Lower Deviation"),
    QT_TRANSLATE_NOOP("Choice", "ISO 286 Fit"),
    QT_TRANSLATE_NOOP("Choice", "Normal"),
    QT_TRANSLATE_NOOP("Choice", "Even"),
    QT_TRANSLATE_NOOP("Choice", "None: Each Has Its Own"),
    QT_TRANSLATE_NOOP("Choice", "ISO 2768-1 Fine (f)"),
    QT_TRANSLATE_NOOP("Choice", "ISO 2768-1 Medium (m)"),
    QT_TRANSLATE_NOOP("Choice", "ISO 2768-1 Coarse (c)"),
    QT_TRANSLATE_NOOP("Choice", "ISO 2768-1 Very Coarse (v)"),
};

namespace mitcad {

using namespace cmd;

namespace {

// The panel's inputs.
const QString kGap = QStringLiteral("gap");
const QString kDirection = QStringLiteral("direction");
const QString kRows = QStringLiteral("rows");
const QString kGeneral = QStringLiteral("general");
const QString kGeneralValue = QStringLiteral("general_value");
const QString kLeast = QStringLiteral("least");
const QString kLargest = QStringLiteral("largest");
const QString kCpk = QStringLiteral("cpk");
const QString kTries = QStringLiteral("tries");
const QString kByRow = QStringLiteral("by_row");
const QString kScope = QStringLiteral("scope");
const QString kTable = QStringLiteral("table");

// A row's inputs.
const QString kFrom = QStringLiteral("from");
const QString kName = QStringLiteral("name");
const QString kSign = QStringLiteral("sign");
const QString kPicks = QStringLiteral("picks");
const QString kAnnotation = QStringLiteral("annotation");
const QString kDimension = QStringLiteral("dimension");
const QString kValue = QStringLiteral("value");
const QString kThickness = QStringLiteral("thickness");
const QString kTimes = QStringLiteral("times");
const QString kTolerance = QStringLiteral("tolerance");
const QString kPlusMinus = QStringLiteral("plus_minus");
const QString kUpper = QStringLiteral("upper");
const QString kLower = QStringLiteral("lower");
const QString kFit = QStringLiteral("fit");
const QString kDistribution = QStringLiteral("distribution");

// Where a row is from.
const QString kFromPicks = QStringLiteral("picks");
const QString kFromAnnotation = QStringLiteral("annotation");
const QString kFromDimension = QStringLiteral("dimension");
const QString kFromValue = QStringLiteral("value");
const QString kFromCoating = QStringLiteral("coating");

const QString kOpens = QStringLiteral("opens");
const QString kCloses = QStringLiteral("closes");
const QString kDefault = QStringLiteral("default");
const QString kSymmetric = QStringLiteral("symmetric");
const QString kDeviations = QStringLiteral("deviations");
const QString kNone = QStringLiteral("none");
const QString kNormal = QStringLiteral("normal");
const QString kEven = QStringLiteral("even");

// An annotation option that stands for one deleted since: its name after it.
// A later annotation of the same name is another option.
const QString kGonePrefix = QStringLiteral("__gone/");
// The name of the dimension a row was picked from that is gone (an object
// of the row's state).
const QString kGoneDimension = QStringLiteral("gone_dimension");
// The kept stack's name (an object of the panel's state), for its table.
const QString kStackName = QStringLiteral("stack_name");

constexpr SelectFilter kPickKinds = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Plane |
                                    SelectKind::Axis | SelectKind::Point;

QString nameIn(const QJsonObject& object) { return object.value(QStringLiteral("name")).toString(); }

bool givesDirection(const SelectionItem& item) { return isPlanar(item) || isStraightLine(item); }

// A pick as the model takes it: {"body", "face"} or {"datum"}, with the
// occurrence that places it.
QJsonObject stackPick(const SelectionItem& item) {
  QJsonObject pick =
      item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point
          ? QJsonObject{{QStringLiteral("datum"), item.owner}}
          : item.reference().toObject();
  if (!item.occurrence.isEmpty()) {
    pick.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return pick;
}

SelectionItem stackPickItem(const QJsonObject& pick, const CommandContext& context) {
  const QString datum = pick.value(QStringLiteral("datum")).toString();
  if (datum.isEmpty()) {
    return distancePickItem(pick);
  }
  SelectionItem item = itemOf(datum, context);
  if (item.isValid()) {
    item.occurrence = pick.value(QStringLiteral("occurrence")).toString();
  }
  return item;
}

// The picks of an input that are gone from the model.
QList<int> goneStackPicks(const Selection& items, const CommandContext& context) {
  QList<int> gone;
  for (int i = 0; i < items.size(); ++i) {
    const SelectionItem& item = items.at(i);
    if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge && item.kind != SelectKind::Vertex) {
      continue;
    }
    bool there = false;
    try {
      there = !context.itemShape(item).IsNull();
    } catch (const std::exception&) {
      there = false;
    }
    if (!there) {
      gone << i;
    }
  }
  return gone;
}

// Marks the picks of an input that are gone, until they are picked again.
void markGone(CommandState& state, const QString& key, const CommandContext& context) {
  state.setMissingItems(key, goneStackPicks(state.items(key), context));
}

// The same for the picks of every row (an input's onChange has the panel's
// whole state).
void markGoneRows(CommandState& state, const CommandContext& context) {
  for (int i = 0; i < state.rows(kRows); ++i) {
    markGone(state, CommandState::rowKey(kRows, i, kPicks), context);
  }
}

// What the panel calls a row, from its own state.
QString rowName(const CommandState& row, int index) {
  QString name = row.text(kName);
  if (name.trimmed().isEmpty()) {
    const QString from = row.choice(kFrom);
    if (from == kFromAnnotation) {
      name = row.choice(kAnnotation);
      if (name.startsWith(kGonePrefix)) {
        name = name.mid(kGonePrefix.size());
      }
    } else if (from == kFromDimension) {
      name = row.expression(kDimension);
      if (name.isEmpty()) {
        name = nameIn(row.object(kGoneDimension));
      }
    }
  }
  return stackRowTitle(name, index);
}

// A parameter by its name alone, no expression.
bool isParameterName(const QString& text) {
  static const QRegularExpression name(QStringLiteral("^[\\p{L}_][\\p{L}\\p{N}_]*$"),
                                       QRegularExpression::UseUnicodePropertiesOption);
  return name.match(text).hasMatch();
}

QJsonObject typed(const QString& type) { return {{QStringLiteral("type"), type}}; }

// A row's definition, or what is missing with the row's input it is about.
Built rowDefinition(const CommandState& row, int index) {
  const QString title = rowName(row, index);
  const QString from = row.choice(kFrom);
  QJsonObject source = typed(from);
  if (from == kFromPicks) {
    const Selection& picks = row.items(kPicks);
    if (!row.missingItems(kPicks).isEmpty()) {
      return Built::failure(QObject::tr("%1: what it was picked from is gone. Pick it again.").arg(title), kPicks);
    }
    if (picks.size() != 2) {
      return Built::asking(QObject::tr("%1: select its two ends, faces, edges or axes.").arg(title), kPicks);
    }
    source = typed(QStringLiteral("measured"));
    source.insert(QStringLiteral("a"), stackPick(picks.at(0)));
    source.insert(QStringLiteral("b"), stackPick(picks.at(1)));
  } else if (from == kFromAnnotation) {
    const QString annotation = row.choice(kAnnotation);
    if (annotation.startsWith(kGonePrefix)) {
      return Built::failure(
          QObject::tr("%1: the annotation it was picked from is gone. Choose another.").arg(title), kAnnotation);
    }
    if (annotation.isEmpty()) {
      return Built::asking(QObject::tr("%1: choose its annotation.").arg(title), kAnnotation);
    }
    source.insert(QStringLiteral("annotation"), annotation);
  } else if (from == kFromDimension) {
    const QString parameter = row.expression(kDimension).trimmed();
    if (parameter.isEmpty()) {
      return nameIn(row.object(kGoneDimension)).isEmpty()
                 ? Built::asking(QObject::tr("%1: choose a dimension of a sketch or a value of a feature.").arg(title),
                                 kDimension)
                 : Built::failure(
                       QObject::tr("%1: the dimension it was picked from is gone. Choose another.").arg(title),
                       kDimension);
    }
    if (!isParameterName(parameter)) {
      return Built::failure(
          QObject::tr("%1: Dimension takes the name of one dimension. Choose Typed Value for a number or an "
                      "expression.")
              .arg(title),
          kDimension);
    }
    source.insert(QStringLiteral("parameter"), parameter);
  } else if (from == kFromCoating) {
    source.insert(QStringLiteral("thickness"), row.expression(kThickness));
    if (row.choice(kTimes) == QStringLiteral("2")) {
      source.insert(QStringLiteral("times"), 2);
    }
  } else {
    source = typed(kFromValue);
    source.insert(QStringLiteral("value"), row.expression(kValue));
  }

  QJsonObject def{{QStringLiteral("sign"), row.choice(kSign)}, {QStringLiteral("from"), source}};
  if (const QString name = row.text(kName).trimmed(); !name.isEmpty()) {
    def.insert(QStringLiteral("name"), name);
  }
  const QString kind = row.choice(kTolerance);
  if (kind == kSymmetric) {
    QJsonObject tolerance = typed(kind);
    tolerance.insert(QStringLiteral("value"), row.expression(kPlusMinus));
    def.insert(QStringLiteral("tolerance"), tolerance);
  } else if (kind == kDeviations) {
    QJsonObject tolerance = typed(kind);
    tolerance.insert(QStringLiteral("upper"), row.expression(kUpper));
    tolerance.insert(QStringLiteral("lower"), row.expression(kLower));
    def.insert(QStringLiteral("tolerance"), tolerance);
  } else if (kind == kFit) {
    const QString code = row.text(kFit).trimmed();
    if (code.isEmpty()) {
      return Built::asking(QObject::tr("%1: type its ISO 286 code, such as H7 or g6.").arg(title), kFit);
    }
    QJsonObject tolerance = typed(kind);
    tolerance.insert(QStringLiteral("code"), code);
    def.insert(QStringLiteral("tolerance"), tolerance);
  }
  if (row.choice(kDistribution) == kEven) {
    def.insert(QStringLiteral("distribution"), kEven);
  }
  return Built::of(def);
}

// The design's annotations that are lengths, as the choice lists them; kept
// for the panel, read when it opens and when the model changed.
struct StackAnnotations {
  Choices options;

  void read(const CommandContext& context) {
    options.clear();
    try {
      const LengthFormat format = context.lengthFormat();
      for (const QJsonValue& value : context.queryArray(QStringLiteral("annotations"))) {
        const QJsonObject annotation = value.toObject();
        const QString kind = annotation.value(QStringLiteral("kind")).toString();
        const QString name = nameIn(annotation);
        static const QStringList lengths{QStringLiteral("distance"),      QStringLiteral("offset"),
                                         QStringLiteral("axis_distance"), QStringLiteral("center_distance"),
                                         QStringLiteral("radius"),        QStringLiteral("diameter")};
        if (name.isEmpty() || !lengths.contains(kind)) {
          continue;
        }
        const QJsonValue size = annotation.value(QStringLiteral("value"));
        options.append({name, size.isDouble()
                                  ? QStringLiteral("%1 (%2)").arg(name, lengthInUnit(size.toDouble(), format))
                                  : name});
      }
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Tolerance Stack: annotations not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }

  // With the row's own when it is not in the list (gone, or none yet).
  Choices with(const QString& chosen) const {
    Choices shown;
    shown.append({QString(), options.isEmpty() ? QObject::tr("No annotation in the design")
                                               : QObject::tr("Choose an annotation")});
    if (chosen.startsWith(kGonePrefix)) {
      shown.append({chosen, QObject::tr("%1 (gone)", "an annotation").arg(chosen.mid(kGonePrefix.size()))});
    }
    shown += options;
    return shown;
  }
};

std::function<bool(const CommandState&)> fromIs(const QString& kind) {
  return [kind](const CommandState& row) { return row.choice(kFrom) == kind; };
}

std::function<bool(const CommandState&)> toleranceIs(const QString& kind) {
  return [kind](const CommandState& row) { return row.choice(kTolerance) == kind; };
}

QString cpkText(const CommandState& state) { return state.expression(kCpk); }

// ---------------------------------------------------------------------------
// The table: copied, saved, printed

QJsonObject stackAnswer(const QJsonObject& def, const CommandContext& context) {
  return context.queryObject(
      {{QStringLiteral("query"), QStringLiteral("tolerance_stack")}, {QStringLiteral("def"), def}});
}

void copyTable(const QVector<build::ListTable>& tables) {
  const QString csv = build::csvOf(tables);
  QApplication::clipboard()->setText(csv);
  qInfo().noquote() << QStringLiteral("Tolerance stack copied as CSV: %1 line(s)")
                           .arg(csv.count(QLatin1Char('\n')));
}

void saveTable(const QVector<build::ListTable>& tables, const QString& name) {
  QWidget* parent = QApplication::activeWindow();
  const QString folder = dialogStartFolder(DialogGroup::Export, QDir::homePath());
  QString file = name;
  file.replace(QRegularExpression(QStringLiteral("[\\\\/:*?\"<>|]")), QStringLiteral("_"));
  const QString path = dialogSaveFileName(parent, QObject::tr("Save Tolerance Stack as CSV"),
                                          QDir(folder).filePath(file + QStringLiteral(".csv")),
                                          QObject::tr("CSV files (*.csv)"));
  if (path.isEmpty()) {
    return;
  }
  QSaveFile out(path);
  const QByteArray bytes = build::csvOf(tables).toUtf8();
  if (!out.open(QIODevice::WriteOnly) || out.write(bytes) != bytes.size() || !out.commit()) {
    qWarning().noquote() << QStringLiteral("Tolerance stack not saved: %1").arg(out.errorString());
    sheetCritical(parent, QObject::tr("Save as CSV"), out.errorString());
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  qInfo().noquote() << QStringLiteral("Tolerance stack saved as CSV: %1")
                           .arg(logname::file(QFileInfo(path).fileName()));
}

void printTable(const QVector<build::ListTable>& tables, const QString& name) {
  QWidget* parent = QApplication::activeWindow();
  const std::unique_ptr<QPrinter> printer = printing::newPrinter(parent);
  printer->setDocName(name);
  printer->setCreator(QStringLiteral("MitCad"));
  printer->setPageLayout(build::listPageLayout());
  if (!printing::askPrinter(*printer, parent, 0)) {
    return;
  }
  const QString target = printing::printerTarget(*printer);
  const int pages =
      build::paintListPages(*printer, name, QDate::currentDate().toString(Qt::ISODate), tables);
  if (pages < 0) {
    qWarning().noquote() << QStringLiteral("Tolerance stack not printed");
    sheetWarning(parent, QObject::tr("Print"), QObject::tr("Could not print to %1.").arg(target));
    return;
  }
  qInfo().noquote() << QStringLiteral("Printed tolerance stack: %1 page(s)").arg(pages);
}

InputNote tableNote(const CommandState& state) {
  InputNote note;
  if (toleranceStackDefinition(state).error.isEmpty()) {
    note.actions = {QObject::tr("Copy as CSV"), QObject::tr("Save as CSV…"), QObject::tr("Print…")};
  }
  return note;
}

void tableAction(int action, const CommandState& state, const CommandContext& context) {
  const Built built = toleranceStackDefinition(state);
  if (!built.error.isEmpty()) {
    return;
  }
  QVector<build::ListTable> tables;
  try {
    tables = toleranceStackTables(stackAnswer(built.def, context), context.lengthUnit());
  } catch (const std::exception& e) {
    sheetWarning(QApplication::activeWindow(), QObject::tr("Tolerance Stack"),
                 modelMessage(QString::fromUtf8(e.what())));
    return;
  }
  const QString kept = nameIn(state.whole().object(kStackName));
  const QString name = kept.isEmpty() ? QObject::tr("Tolerance Stack") : kept;
  if (action == 0) {
    copyTable(tables);
  } else if (action == 1) {
    saveTable(tables, name);
  } else {
    printTable(tables, name);
  }
}

// ---------------------------------------------------------------------------
// The inputs

// A value field that may be left empty (InputDef::autoText); what empty
// means is its placeholder's to say.
QString mayBeEmpty(const CommandState&, const CommandContext&) { return QString(); }

std::vector<InputDef> rowInputs(const std::shared_ptr<StackAnnotations>& annotations) {
  return {
      choiceInput(kFrom, QObject::tr("From"),
                  {{kFromPicks, QStringLiteral("Two Picks")},
                   {kFromAnnotation, QStringLiteral("Annotation")},
                   {kFromDimension, QStringLiteral("Dimension")},
                   {kFromValue, QStringLiteral("Typed Value")},
                   {kFromCoating, QStringLiteral("Coating")}},
                  kFromPicks)
          .withTooltip(
              QObject::tr("Where the size is from: picks in the model, a dimension, a typed value or a coating"))
          .withOnChange([annotations](CommandState&, const CommandContext& context) { annotations->read(context); }),
      textInput(kName, QObject::tr("Name"))
          .withTooltip(QObject::tr("What the results call the dimension; empty: what it is picked from")),
      choiceInput(kSign, QObject::tr("Effect"),
                  {{kOpens, QStringLiteral("Opens the Gap")}, {kCloses, QStringLiteral("Closes the Gap")}}, kCloses)
          .withTooltip(QObject::tr("Opens: the gap grows when the dimension is larger. Closes: the gap shrinks.")),
      selectionInput(kPicks, QObject::tr("Picks"), kPickKinds, 2, 2)
          .withTooltip(QObject::tr("Two ends: faces, edges, vertices, planes or axes, measured along the stack"))
          .withOnChange(markGoneRows)
          // Which dimension needs what (or the gap before it), not "Select
          // Picks.".
          .withMissingText(
              [](const CommandState& state, const CommandContext&) { return toleranceStackDefinition(state).error; })
          .withVisible(fromIs(kFromPicks)),
      choiceInput(kAnnotation, QObject::tr("Annotation"), {}, QString())
          .withTooltip(QObject::tr("A length kept in the design; its own tolerance is used unless the row has one"))
          .withChoices([annotations](const CommandState& row) { return annotations->with(row.choice(kAnnotation)); })
          .withVisible(fromIs(kFromAnnotation)),
      valueInput(kDimension, QObject::tr("Dimension"), ValueKind::Length, QString())
          .withTooltip(
              QObject::tr("The name of a sketch's dimension or a feature's value: type it, or choose it with fx"))
          .withAuto(mayBeEmpty)
          .withPlaceholder(QObject::tr("A dimension's name"))
          .withVisible(fromIs(kFromDimension)),
      valueInput(kValue, QObject::tr("Value"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The dimension's size: a number or an expression with the design's parameters"))
          .withVisible(fromIs(kFromValue)),
      valueInput(kThickness, QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("0.02 mm"))
          .withStepMinimum(0.0)
          .withExactDefault()
          .withTooltip(QObject::tr("The coating's thickness on one side"))
          .withVisible(fromIs(kFromCoating)),
      choiceInput(kTimes, QObject::tr("Coated"),
                  {{QStringLiteral("1"), QStringLiteral("On One Side")},
                   {QStringLiteral("2"), QStringLiteral("On Both Sides")}},
                  QStringLiteral("1"))
          .withTooltip(QObject::tr("On both sides the same thickness counts twice, off by the same amount"))
          .withVisible(fromIs(kFromCoating)),
      choiceInput(kTolerance, QObject::tr("Tolerance"), {}, kDefault)
          .withTooltip(QObject::tr("The dimension's own tolerance, or the General Tolerance below"))
          .withChoices([](const CommandState& row) {
            return Choices{{kDefault, row.choice(kFrom) == kFromAnnotation ? QStringLiteral("The Annotation's")
                                                                           : QStringLiteral("General Tolerance")},
                           {kSymmetric, QStringLiteral("Plus and Minus")},
                           {kDeviations, QStringLiteral("Upper and Lower Deviation")},
                           {kFit, QStringLiteral("ISO 286 Fit")}};
          }),
      valueInput(kPlusMinus, QObject::tr("±"), ValueKind::Length, QStringLiteral("0.1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How much larger or smaller the dimension may be"))
          .withVisible(toleranceIs(kSymmetric)),
      valueInput(kUpper, QObject::tr("Upper Deviation"), ValueKind::Length, QStringLiteral("0.1 mm"))
          .withTooltip(QObject::tr("The largest size less the nominal one; negative when the largest is smaller"))
          .withVisible(toleranceIs(kDeviations)),
      valueInput(kLower, QObject::tr("Lower Deviation"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The smallest size less the nominal one, usually negative"))
          .withVisible(toleranceIs(kDeviations)),
      textInput(kFit, QObject::tr("Fit"), QStringLiteral("H7"))
          .withTooltip(QObject::tr("An ISO 286 code at the dimension's size: H7 for a hole, g6 for a shaft"))
          .withVisible(toleranceIs(kFit)),
      choiceInput(kDistribution, QObject::tr("Distribution"),
                  {{kNormal, QStringLiteral("Normal")}, {kEven, QStringLiteral("Even")}}, kNormal)
          .withTooltip(QObject::tr("How the simulation spreads the sizes: most near the middle, or all alike"))
          .withVisible([](const CommandState& row) { return row.whole().checked(kByRow); }),
  };
}

QVector<InputDef> stackInputs(const std::shared_ptr<StackAnnotations>& annotations) {
  return {
      noteInput(
          kScope,
          [](const CommandState&) {
            InputNote note;
            note.text = QObject::tr("One direction only: turning parts and slanted dimensions are not calculated.");
            return note;
          },
          nullptr),
      selectionInput(kGap, QObject::tr("Gap"), kPickKinds, 0, 2)
          .withPicksWhileEmpty()
          .withTooltip(QObject::tr("The two faces of the gap; the dimensions must add up to their distance"))
          .withEmptyText(QObject::tr("Not compared"))
          .withOnChange([](CommandState& state, const CommandContext& context) { markGone(state, kGap, context); }),
      listInput(kRows, QObject::tr("Dimensions"), rowInputs(annotations), QObject::tr("Add Dimension"),
                QObject::tr("Dimension %1"), 1)
          .withOrderedRows()
          .withTooltip(QObject::tr("The chain from one side of the gap round to the other")),
      // After the rows: once Gap has its two picks the next clicks are the
      // first dimension's, not the direction's.
      selectionInput(kDirection, QObject::tr("Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts(givesDirection)
          .withTooltip(
              QObject::tr("An axis, a straight edge or a face's normal; none: the direction between the picks"))
          .withEmptyText(QObject::tr("Between the picks")),
      choiceInput(kGeneral, QObject::tr("General Tolerance"),
                  {{kNone, QStringLiteral("None: Each Has Its Own")},
                   {QStringLiteral("f"), QStringLiteral("ISO 2768-1 Fine (f)")},
                   {QStringLiteral("m"), QStringLiteral("ISO 2768-1 Medium (m)")},
                   {QStringLiteral("c"), QStringLiteral("ISO 2768-1 Coarse (c)")},
                   {QStringLiteral("v"), QStringLiteral("ISO 2768-1 Very Coarse (v)")},
                   {kFromValue, QStringLiteral("Typed Value")}},
                  kNone)
          .withHeading(QObject::tr("Tolerance and target"))
          .withTooltip(QObject::tr("The tolerance of the dimensions without one of their own, by their size or typed")),
      valueInput(kGeneralValue, QObject::tr("General ±"), ValueKind::Length, QStringLiteral("0.1 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How much larger or smaller every dimension without its own tolerance may be"))
          .withVisible([](const CommandState& state) { return state.choice(kGeneral) == kFromValue; }),
      valueInput(kLeast, QObject::tr("Least Gap"), ValueKind::Length, QString())
          .withAuto(mayBeEmpty)
          .withPlaceholder(QObject::tr("No limit"))
          .withTooltip(QObject::tr("The least gap allowed; empty: no limit")),
      valueInput(kLargest, QObject::tr("Largest Gap"), ValueKind::Length, QString())
          .withAuto(mayBeEmpty)
          .withPlaceholder(QObject::tr("No limit"))
          .withTooltip(QObject::tr("The largest gap allowed; empty: no limit")),
      valueInput(kCpk, QObject::tr("Cpk"), ValueKind::Unitless, QStringLiteral("1"))
          .withStepMinimum(0.0, true)
          .withHeading(
              QObject::tr("Statistics"),
              [](const CommandState& state) {
                return cpkText(state) == QStringLiteral("1") && state.expression(kTries) == QStringLiteral("100000") &&
                       !state.checked(kByRow);
              },
              [](const CommandState& state, const CommandContext&) {
                return QObject::tr("Cpk %1, %2 assemblies").arg(cpkText(state), state.expression(kTries));
              })
          .withTooltip(QObject::tr("Process capability: at 1 a tolerance is three standard deviations, at 1.33 four")),
      valueInput(kTries, QObject::tr("Assemblies"), ValueKind::Unitless, QStringLiteral("100000"))
          .withStepMinimum(1000.0)
          .withTooltip(QObject::tr("Random assemblies in the simulation, 1000 to 1000000")),
      checkInput(kByRow, QObject::tr("Distribution by Dimension"), false)
          .withTooltip(QObject::tr("Shows how the simulation spreads each dimension over its tolerance")),
      // A section of its own: without a heading the row is the Statistics
      // section's, which starts folded, and its buttons are out of sight.
      noteInput(kTable, tableNote, tableAction).withHeading(QObject::tr("Table")),
  };
}

} // namespace

Built toleranceStackDefinition(const CommandState& state) {
  QJsonObject def = typed(QStringLiteral("tolerance_stack"));
  const Selection& gap = state.items(kGap);
  if (!state.missingItems(kGap).isEmpty()) {
    return Built::failure(QObject::tr("Gap: what it was picked from is gone. Pick it again."), kGap);
  }
  if (gap.size() == 1) {
    return Built::asking(QObject::tr("Select the other face of the gap."), kGap);
  }
  if (gap.size() == 2) {
    def.insert(QStringLiteral("gap"), QJsonObject{{QStringLiteral("a"), stackPick(gap.at(0))},
                                                  {QStringLiteral("b"), stackPick(gap.at(1))}});
  }
  if (const Selection& direction = state.items(kDirection); !direction.isEmpty()) {
    def.insert(QStringLiteral("direction"), refsOf(direction).first());
    if (!direction.first().occurrence.isEmpty()) {
      def.insert(QStringLiteral("occurrence"), direction.first().occurrence);
    }
  }
  QJsonArray rows;
  for (int i = 0; i < state.rows(kRows); ++i) {
    Built row = rowDefinition(state.row(kRows, i), i);
    if (!row.error.isEmpty()) {
      row.input = CommandState::rowKey(kRows, i, row.input);
      return row;
    }
    rows.append(row.def);
  }
  if (rows.isEmpty()) {
    return Built::asking(QObject::tr("Add the first dimension of the stack."), kRows);
  }
  def.insert(QStringLiteral("rows"), rows);

  const QString general = state.choice(kGeneral);
  if (general == kFromValue) {
    QJsonObject value = typed(kFromValue);
    value.insert(QStringLiteral("value"), state.expression(kGeneralValue));
    def.insert(QStringLiteral("general"), value);
  } else if (general != kNone && !general.isEmpty()) {
    QJsonObject standard = typed(QStringLiteral("iso2768"));
    standard.insert(QStringLiteral("class"), general);
    def.insert(QStringLiteral("general"), standard);
  }
  for (const QString& limit : {kLeast, kLargest}) {
    if (const QString text = state.expression(limit); !text.isEmpty()) {
      def.insert(limit, text);
    }
  }
  const double cpk = state.value(kCpk);
  if (!(cpk > 0.0) || cpk > 10.0) {
    return Built::failure(QObject::tr("Cpk: more than 0, at most 10."), kCpk);
  }
  if (cpk != 1.0) {
    def.insert(QStringLiteral("cpk"), cpk);
  }
  const double tries = state.value(kTries);
  if (!(tries >= 1000.0 && tries <= 1000000.0) || tries != std::floor(tries)) {
    return Built::failure(QObject::tr("Assemblies: a whole number from 1000 to 1000000."), kTries);
  }
  if (tries != 100000.0) {
    def.insert(QStringLiteral("tries"), static_cast<int>(tries));
  }
  return Built::of(def);
}

void loadToleranceStack(const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
  const auto text = [](const QJsonObject& object, const char* key) {
    return object.value(QLatin1String(key)).toString();
  };
  state.setObject(kStackName, {{QStringLiteral("name"), nameIn(analysis)}});
  const auto pair = [&context](const QJsonObject& of) {
    Selection picks;
    for (const char* side : {"a", "b"}) {
      const SelectionItem item = stackPickItem(of.value(QLatin1String(side)).toObject(), context);
      if (item.isValid()) {
        picks.append(item);
      }
    }
    return picks;
  };
  if (const QJsonObject gap = analysis.value(QStringLiteral("gap")).toObject(); !gap.isEmpty()) {
    state.setItems(kGap, pair(gap));
    markGone(state, kGap, context);
  }
  if (const QJsonValue direction = analysis.value(QStringLiteral("direction"));
      !direction.isUndefined() && !direction.isNull()) {
    SelectionItem item = itemOf(direction, context);
    if (item.isValid()) {
      item.occurrence = text(analysis, "occurrence");
      state.setItems(kDirection, {item});
    }
  }

  bool spread = false;
  const QJsonArray rows = analysis.value(QStringLiteral("rows")).toArray();
  state.setRows(kRows, static_cast<int>(rows.size()));
  for (int i = 0; i < rows.size(); ++i) {
    const QJsonObject row = rows.at(i).toObject();
    const auto key = [i](const QString& input) { return CommandState::rowKey(kRows, i, input); };
    state.setText(key(kName), nameIn(row));
    state.setChoice(key(kSign), text(row, "sign"));
    const QJsonObject from = row.value(QStringLiteral("from")).toObject();
    const QString type = text(from, "type");
    const bool gone = from.value(QStringLiteral("gone")).toBool();
    if (type == QStringLiteral("measured")) {
      state.setChoice(key(kFrom), kFromPicks);
      state.setItems(key(kPicks), pair(from));
      markGone(state, key(kPicks), context);
    } else {
      state.setChoice(key(kFrom), type);
    }
    if (type == kFromAnnotation) {
      const QString name = text(from, "annotation");
      state.setChoice(key(kAnnotation), gone ? kGonePrefix + name : name);
    } else if (type == kFromDimension) {
      const QString name = text(from, "parameter");
      state.setText(key(kDimension), gone ? QString() : name);
      if (gone) {
        state.setObject(key(kGoneDimension), {{QStringLiteral("name"), name}});
      }
    } else if (type == kFromValue) {
      state.setText(key(kValue), text(from, "value"));
    } else if (type == kFromCoating) {
      state.setText(key(kThickness), text(from, "thickness"));
      state.setChoice(key(kTimes), QString::number(from.value(QStringLiteral("times")).toInt(1)));
    }
    const QJsonObject tolerance = row.value(QStringLiteral("tolerance")).toObject();
    const QString kind = text(tolerance, "type");
    state.setChoice(key(kTolerance), kind.isEmpty() ? kDefault : kind);
    if (kind == kSymmetric) {
      state.setText(key(kPlusMinus), text(tolerance, "value"));
    } else if (kind == kDeviations) {
      state.setText(key(kUpper), text(tolerance, "upper"));
      state.setText(key(kLower), text(tolerance, "lower"));
    } else if (kind == kFit) {
      state.setText(key(kFit), text(tolerance, "code"));
    }
    const bool even = text(row, "distribution") == kEven;
    state.setChoice(key(kDistribution), even ? kEven : kNormal);
    spread = spread || even;
  }
  state.setChecked(kByRow, spread);

  const QJsonObject general = analysis.value(QStringLiteral("general")).toObject();
  if (text(general, "type") == QStringLiteral("iso2768")) {
    state.setChoice(kGeneral, text(general, "class"));
  } else if (text(general, "type") == kFromValue) {
    state.setChoice(kGeneral, kFromValue);
    state.setText(kGeneralValue, text(general, "value"));
  } else {
    state.setChoice(kGeneral, kNone);
  }
  state.setText(kLeast, text(analysis, "least"));
  state.setText(kLargest, text(analysis, "largest"));
  state.setText(kCpk, QString::number(analysis.value(QStringLiteral("cpk")).toDouble(1.0), 'g', 10));
  state.setText(kTries, QString::number(analysis.value(QStringLiteral("tries")).toInt(100000)));
}

CommandDef toleranceStackCommand(const CommandContext& context) {
  Q_UNUSED(context)
  CommandDef def;
  def.id = QStringLiteral("inspect.tolerance_stack");
  def.name = QObject::tr("Tolerance Stack");
  def.icon = QStringLiteral("tolerance-stack");
  def.tooltip = QObject::tr("Whether parts still go together when every dimension is off within its tolerance");
  def.keywords = {QStringLiteral("tolerance chain"), QStringLiteral("tolerance analysis"), QStringLiteral("worst case"),
                  QStringLiteral("stack up"),        QStringLiteral("rss"),                QStringLiteral("clearance"),
                  QStringLiteral("gap")};
  def.changesNoDesign = true;
  // OK keeps it in the Analysis folder, not drawn, as an interference check;
  // only once it is complete, so that typed rows are not lost.
  def.keepsAnalysis = true;
  def.okNeedsAnswer = true;
  const auto annotations = std::make_shared<StackAnnotations>();
  def.inputs = stackInputs(annotations);
  def.init = [annotations](CommandState&, const CommandContext& model) { annotations->read(model); };
  def.modelChanged = [annotations](CommandState&, const CommandContext& model) { annotations->read(model); };
  def.build = [](const CommandState& state, const CommandContext&) { return toleranceStackDefinition(state); };
  def.load = [annotations](const QJsonObject& analysis, CommandState& state, const CommandContext& model) {
    annotations->read(model);
    loadToleranceStack(analysis, state, model);
  };
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    const Built built = toleranceStackDefinition(state);
    if (!built.error.isEmpty()) {
      Inspection waiting;
      waiting.error = built.error;
      waiting.asks = built.asks;
      return waiting;
    }
    return toleranceStackInspection(stackAnswer(built.def, model), model.lengthFormat());
  };
  // Each arrow's name at its middle, and the gap's size.
  def.previewMarkers = [](const QJsonObject& report) {
    std::vector<PreviewMarker> markers;
    for (const QJsonValue& value : report.value(QStringLiteral("markers")).toArray()) {
      const QJsonObject marker = value.toObject();
      const QJsonArray at = marker.value(QStringLiteral("at")).toArray();
      PreviewMarker shown;
      shown.label = marker.value(QStringLiteral("label")).toString();
      shown.point = gp_Pnt(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble());
      markers.push_back(std::move(shown));
    }
    return markers;
  };
  return def;
}

} // namespace mitcad
