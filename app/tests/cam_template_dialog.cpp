// SPDX-License-Identifier: MIT
// Insert Template…'s notes on a machine's tool in the place of a template's
// (cam/CamTemplateDialog.hpp, mitcad#6644): how its diameter, flutes and
// stick-out differ, in the design's length unit, as both tools' words are
// (mitcad#6648), in a row as high as the note (mitcad#6655) and a column of a
// readable width beside long tool names (mitcad#6657), and why an
// operation's Hole Selection cannot be used (mitcad#6650), all of it readable
// in a narrow dialog (mitcad#6652); the model's answers are the test's own.
#include "UnitTests.hpp"
#include "cam/CamTemplateDialog.hpp"

#include <cstdio>

#include <QAbstractItemView>
#include <QComboBox>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTableWidget>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_template_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The two tools as the model writes them (core/model/src/cam/templates.rs),
// the machine's in a holder.
const char* const kTemplates = "T1 Ø6.35 flat end mill, 2 flutes, 25.4 mm flutes, 50.8 mm out";
const char* const kHere = "T1 Ø12.7 flat end mill, 4 flutes, 12.7 mm flutes, 38.1 mm out, ER20";
// The same as the dialog shows them in a millimetre design: a length and its
// unit joined with a nonbreaking space (mitcad#6662). The log has the model's.
const char* const kTemplatesShown = "T1 Ø6.35 flat end mill, 2 flutes, 25.4\u00a0mm flutes, 50.8\u00a0mm out";
const char* const kHereShown = "T1 Ø12.7 flat end mill, 4 flutes, 12.7\u00a0mm flutes, 38.1\u00a0mm out, ER20";

// A Hole Selection's refusal about a place, as the model writes it
// (core/model/src/document/cam/holes.rs): the person's words, then the line
// with the place and the agents' detail.
QString refusal(const QString& depth) {
  return QStringLiteral(
             "Hole Selection found a hole %1 deep: the drilling's Bottom goes deeper. Tick Only Same Hole Depth, or "
             "set the Bottom.")
      .arg(depth);
}

QString refusalDetail() {
  return QStringLiteral(
      "Hole Selection found a hole 6.35 mm deep at X45 Y30: the drilling's Bottom goes deeper. Tick Only Same Hole "
      "Depth, or set the Bottom.");
}

QString placedRefusal() {
  const QString message = refusal(QStringLiteral("6.35 mm"));
  return message + QStringLiteral("\n[placed: {\"message\":\"") + message + QStringLiteral("\",\"detail\":\"") +
         refusalDetail() + QStringLiteral("\",\"places\":[{\"kind\":\"point\",\"at\":[45.0,30.0,10.0]}]}]");
}

QStringList& logged() {
  static QStringList lines;
  return lines;
}

void keepLog(QtMsgType, const QMessageLogContext&, const QString& message) { logged() << message; }

// One template with one tool the machine has not got: its T1 is wider, with
// shorter flutes, and sticks out less. Its drilling's Hole Selection is
// refused.
QJsonObject answer(const QJsonObject& asked) {
  if (asked.value(QStringLiteral("query")).toString() == QLatin1String("cam_templates")) {
    const QJsonObject listed{{QStringLiteral("id"), QStringLiteral("m-1")},
                             {QStringLiteral("name"), QStringLiteral("Slots")},
                             {QStringLiteral("kind"), QStringLiteral("operations")}};
    QJsonArray templates;
    templates.append(listed);
    return QJsonObject{{QStringLiteral("templates"), templates}};
  }
  QJsonArray warnings;
  warnings.append(QStringLiteral("Its diameter is 12.7 mm where the template's is 6.35 mm: the toolpath changes."));
  warnings.append(QStringLiteral(
      "Its flutes are 12.7 mm long where the template's are 25.4 mm: a cut as deep may rub the shank."));
  warnings.append(QStringLiteral(
      "It sticks out 38.1 mm where the template's tool sticks out 50.8 mm: the holder comes closer to the part."));
  QJsonArray closest;
  closest.append(QJsonObject{{QStringLiteral("number"), 1},
                             {QStringLiteral("words"), QString::fromUtf8(kHere)},
                             {QStringLiteral("warnings"), warnings}});
  QJsonArray tools;
  tools.append(QJsonObject{{QStringLiteral("tool"), 1},
                           {QStringLiteral("words"), QString::fromUtf8(kTemplates)},
                           {QStringLiteral("make_number"), 2},
                           {QStringLiteral("closest"), closest}});
  QJsonArray operations;
  operations.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("Drilling 1")},
                                {QStringLiteral("kind"), QStringLiteral("drill")},
                                {QStringLiteral("tool"), 1},
                                {QStringLiteral("picks"), QStringLiteral("holes")},
                                {QStringLiteral("holes_error"), placedRefusal()}});
  return QJsonObject{{QStringLiteral("tools"), tools}, {QStringLiteral("operations"), operations}};
}

// The template's tool, the machine's T1 as the choice offers it and as the
// log has it, and the note beside it, in a design of `unit`.
struct ToolRow {
  QString templates;
  QString here;
  QString logged;
  QString note;
};

ToolRow toolRow(const QString& unit) {
  mitcad::CamTemplateDialog::Host host;
  host.query = answer;
  host.command = [](const QJsonObject&) { return true; };
  host.lengthUnit = unit;
  mitcad::CamTemplateDialog dialog(host, 1);
  auto* choice = dialog.findChild<QComboBox*>(QStringLiteral("camTemplateToolChoice0"));
  const auto* tools = dialog.findChild<QTableWidget*>(QStringLiteral("camTemplateTools"));
  CHECK(choice != nullptr && tools != nullptr);
  if (choice == nullptr || tools == nullptr) {
    return ToolRow();
  }
  choice->setCurrentIndex(choice->findData(1));
  const QTableWidgetItem* templates = tools->item(0, 0);
  const QTableWidgetItem* note = tools->item(0, 2);
  CHECK(templates != nullptr && note != nullptr);
  if (templates == nullptr || note == nullptr) {
    return ToolRow();
  }
  return ToolRow{templates->text(), choice->currentText(), choice->currentData(Qt::UserRole + 1).toString(),
                 note->text()};
}

// The Geometry cell of the refused drilling in a design of `unit`; the
// dialog's log lines are in logged().
QString geometryCell(const QString& unit) {
  mitcad::CamTemplateDialog::Host host;
  host.query = answer;
  host.command = [](const QJsonObject&) { return true; };
  host.lengthUnit = unit;
  logged().clear();
  const QtMessageHandler previous = qInstallMessageHandler(keepLog);
  const mitcad::CamTemplateDialog dialog(host, 1);
  qInstallMessageHandler(previous);
  const auto* operations = dialog.findChild<QTableWidget*>(QStringLiteral("camTemplateOperations"));
  CHECK(operations != nullptr && operations->rowCount() == 1);
  const QTableWidgetItem* cell = operations == nullptr ? nullptr : operations->item(0, 2);
  CHECK(cell != nullptr);
  return cell == nullptr ? QString() : cell->text();
}

// Why the Hole Selection cannot be used (mitcad#6650): the person's words
// without the place's line and its coordinates, the depth in the design's
// unit; the log has the agents' text, in mm with X and Y, in both.
void refusedHoleSelection() {
  const QString line = QStringLiteral("CAM Insert Template plan: Slots; tools: T1 make T2; operations: Drilling 1 "
                                      "(holes: %1)")
                           .arg(refusalDetail());
  const QString inches = geometryCell(QStringLiteral("in"));
  CHECK(logged().contains(line));
  const QString millimetres = geometryCell(QStringLiteral("mm"));
  CHECK(logged().contains(line));
  CHECK(inches == refusal(QStringLiteral("0.25\u00a0in")));
  CHECK(millimetres == refusal(QStringLiteral("6.35\u00a0mm")));
  for (const QString& shown : {inches, millimetres}) {
    CHECK(!shown.contains(QStringLiteral("[placed:")));
    CHECK(!shown.contains(QStringLiteral("X45")) && !shown.contains(QStringLiteral("45.0")));
  }
}

// Runs the events until `condition` holds, at most five seconds.
template <typename Condition>
bool comesTrue(const Condition& condition) {
  QElapsedTimer clock;
  clock.start();
  while (!condition() && clock.elapsed() < 5000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  return condition();
}

// The whole refusal can be read (mitcad#6652): its row is as high as the
// wrapped sentence and follows the dialog's width, and each Geometry cell
// has its text as the tooltip. Beside it an operation with a short text.
void refusalReadableWhenNarrow() {
  mitcad::CamTemplateDialog::Host host;
  host.query = [](const QJsonObject& asked) {
    QJsonObject out = answer(asked);
    if (out.contains(QStringLiteral("operations"))) {
      QJsonArray operations = out.value(QStringLiteral("operations")).toArray();
      operations.append(QJsonObject{{QStringLiteral("name"), QStringLiteral("Facing 1")},
                                    {QStringLiteral("kind"), QStringLiteral("facing")},
                                    {QStringLiteral("tool"), 1},
                                    {QStringLiteral("picks"), QStringLiteral("stock")}});
      out.insert(QStringLiteral("operations"), operations);
    }
    return out;
  };
  host.command = [](const QJsonObject&) { return true; };
  host.lengthUnit = QStringLiteral("mm");
  mitcad::CamTemplateDialog dialog(host, 1);
  const auto* operations = dialog.findChild<QTableWidget*>(QStringLiteral("camTemplateOperations"));
  CHECK(operations != nullptr && operations->rowCount() == 2);
  if (operations == nullptr || operations->rowCount() != 2) {
    return;
  }
  const QTableWidgetItem* refused = operations->item(0, 2);
  const QTableWidgetItem* brief = operations->item(1, 2);
  CHECK(refused != nullptr && brief != nullptr);
  if (refused == nullptr || brief == nullptr) {
    return;
  }
  CHECK(refused->text() == refusal(QStringLiteral("6.35\u00a0mm")));
  CHECK(refused->toolTip() == refused->text());
  CHECK(!brief->text().isEmpty() && brief->toolTip() == brief->text());

  // Wide enough for the sentence on one line, narrow, and wide again.
  const auto oneLine = [operations] { return operations->rowHeight(0) == operations->rowHeight(1); };
  const QAbstractItemView* view = operations; // its sizeHintForRow is public, the table's is not
  const auto wrapped = [operations, view] {
    return operations->rowHeight(0) > operations->rowHeight(1) && operations->rowHeight(0) >= view->sizeHintForRow(0);
  };
  dialog.resize(2400, 600);
  dialog.show();
  CHECK(comesTrue(oneLine));
  const int wideColumn = operations->columnWidth(2);
  dialog.resize(500, 600);
  CHECK(comesTrue([&] { return operations->columnWidth(2) < wideColumn && wrapped(); }));
  dialog.resize(2400, 600);
  CHECK(comesTrue(oneLine));
}

// A machine's tool with a long note (mitcad#6655): its row is as high as the
// wrapped note when the dialog opens, narrower and wide again.
void noteRowFollowsWidth() {
  mitcad::CamTemplateDialog::Host host;
  host.query = answer;
  host.command = [](const QJsonObject&) { return true; };
  host.lengthUnit = QStringLiteral("mm");
  mitcad::CamTemplateDialog dialog(host, 1);
  auto* choice = dialog.findChild<QComboBox*>(QStringLiteral("camTemplateToolChoice0"));
  const auto* tools = dialog.findChild<QTableWidget*>(QStringLiteral("camTemplateTools"));
  CHECK(choice != nullptr && tools != nullptr && tools->rowCount() == 1);
  if (choice == nullptr || tools == nullptr || tools->rowCount() != 1) {
    return;
  }
  choice->setCurrentIndex(choice->findData(1)); // the machine's T1, with three warnings

  const QAbstractItemView* view = tools; // its sizeHintForRow is public, the table's is not
  // The hidden header's own hint is the least height a fitted row gets.
  const auto fitted = [tools, view] {
    return tools->rowHeight(0) == qMax(view->sizeHintForRow(0), tools->verticalHeader()->sectionSizeHint(0));
  };
  // The Notes column fills what the other two leave of the table.
  const auto laidOut = [tools] {
    return tools->columnWidth(0) + tools->columnWidth(1) + tools->columnWidth(2) == tools->viewport()->width();
  };
  dialog.resize(2400, 600);
  dialog.show();
  CHECK(comesTrue([&] { return laidOut() && fitted(); }));
  const int wideColumn = tools->columnWidth(2);
  const int wideRow = tools->rowHeight(0);
  // Narrower by most of the Notes column, whatever the font's width; the
  // tools' columns give it a part of theirs then (mitcad#6657).
  dialog.resize(2400 - wideColumn * 3 / 4, 600);
  CHECK(comesTrue([&] { return tools->columnWidth(2) < wideColumn * 3 / 4 && laidOut() && fitted(); }));
  const int narrowRow = tools->rowHeight(0);
  CHECK(narrowRow > wideRow);
  dialog.resize(2400, 600);
  CHECK(comesTrue([&] { return tools->columnWidth(2) > wideColumn * 3 / 4 && laidOut() && fitted(); }));
  CHECK(tools->rowHeight(0) < narrowRow);
}

// Two long tool names in a dialog of its first size (mitcad#6657): the Notes
// keep a readable width, and what does not fit its column can be read in full:
// the template's tool wrapped and as the tooltip, the choice as its tooltip.
void notesReadableBesideLongNames() {
  mitcad::CamTemplateDialog::Host host;
  host.query = [](const QJsonObject& asked) {
    QJsonObject out = answer(asked);
    if (out.contains(QStringLiteral("tools"))) {
      QJsonArray two = out.value(QStringLiteral("tools")).toArray();
      QJsonObject second = two.at(0).toObject();
      second.insert(QStringLiteral("tool"), 2);
      second.insert(QStringLiteral("words"),
                    QString::fromUtf8("T2 Ø9.525 bull nose end mill, 3 flutes, 28.575 mm flutes, 53.975 mm out"));
      second.insert(QStringLiteral("make_number"), 3);
      two.append(second);
      out.insert(QStringLiteral("tools"), two);
    }
    return out;
  };
  host.command = [](const QJsonObject&) { return true; };
  host.lengthUnit = QStringLiteral("mm");
  mitcad::CamTemplateDialog dialog(host, 1);
  auto* tools = dialog.findChild<QTableWidget*>(QStringLiteral("camTemplateTools"));
  CHECK(tools != nullptr && tools->rowCount() == 2);
  if (tools == nullptr || tools->rowCount() != 2) {
    return;
  }
  const QAbstractItemView* view = tools; // its size hints are public, the table's are not
  const auto laidOut = [tools] {
    return tools->columnWidth(0) + tools->columnWidth(1) + tools->columnWidth(2) == tools->viewport()->width();
  };
  // As high as the row's highest cell at its column's width: the wrapped texts.
  const auto wholeRows = [tools, view] {
    return tools->rowHeight(0) >= view->sizeHintForRow(0) && tools->rowHeight(1) >= view->sizeHintForRow(1);
  };
  for (int row = 0; row < 2; ++row) {
    auto* choice = dialog.findChild<QComboBox*>(QStringLiteral("camTemplateToolChoice%1").arg(row));
    CHECK(choice != nullptr);
    if (choice == nullptr) {
      return;
    }
    CHECK(choice->toolTip() == choice->currentText());
    choice->setCurrentIndex(choice->findData(1)); // the machine's T1, with three warnings
    CHECK(choice->currentText() == QStringLiteral("Use ") + QString::fromUtf8(kHereShown));
    CHECK(choice->toolTip() == choice->currentText());
    CHECK(choice->currentData(Qt::ToolTipRole).toString() == choice->currentText());
    const QTableWidgetItem* templates = tools->item(row, 0);
    CHECK(templates != nullptr && !templates->text().isEmpty() && templates->toolTip() == templates->text());
  }

  dialog.show();
  CHECK(comesTrue([&] { return laidOut() && wholeRows() && tools->columnWidth(2) * 3 >= tools->width(); }));

  // In a wide dialog both tools have their whole text on one line.
  const auto* choice = dialog.findChild<QComboBox*>(QStringLiteral("camTemplateToolChoice0"));
  dialog.resize(2400, 600);
  CHECK(comesTrue([&] {
    return laidOut() && tools->columnWidth(0) >= view->sizeHintForColumn(0) &&
           tools->columnWidth(1) >= choice->sizeHint().width();
  }));

  // A column dragged keeps its width when the dialog's changes.
  const int dragged = tools->columnWidth(0) + 40;
  tools->setColumnWidth(0, dragged);
  dialog.resize(940, 600);
  CHECK(comesTrue([&] { return tools->width() < 940 && wholeRows(); }));
  CHECK(tools->columnWidth(0) == dragged);
}

} // namespace

int camTemplateDialogTests() {
  failures = 0;
  refusedHoleSelection();
  refusalReadableWhenNarrow();
  noteRowFollowsWidth();
  notesReadableBesideLongNames();
  const ToolRow inches = toolRow(QStringLiteral("in"));
  const ToolRow millimetres = toolRow(QStringLiteral("mm"));
  CHECK(inches.templates == QString::fromUtf8("T1 Ø0.25 flat end mill, 2 flutes, 1\u00a0in flutes, 2\u00a0in out"));
  CHECK(inches.here ==
        QString::fromUtf8("Use T1 Ø0.5 flat end mill, 4 flutes, 0.5\u00a0in flutes, 1.5\u00a0in out, ER20"));
  CHECK(millimetres.templates == QString::fromUtf8(kTemplatesShown));
  CHECK(millimetres.here == QStringLiteral("Use ") + QString::fromUtf8(kHereShown));
  // The log has the choice in mm in both, as the model writes it.
  const QString inLog = QStringLiteral("Use ") + QString::fromUtf8(kHere);
  CHECK(inches.logged == inLog && millimetres.logged == inLog);
  CHECK(inches.note ==
        QStringLiteral("Its diameter is 0.5\u00a0in where the template's is 0.25\u00a0in: the toolpath changes. "
                       "Its flutes are 0.5\u00a0in long where the template's are 1\u00a0in: a cut as deep may rub "
                       "the shank. It sticks out 1.5\u00a0in where the template's tool sticks out 2\u00a0in: the "
                       "holder comes closer to the part."));
  CHECK(millimetres.note ==
        QStringLiteral("Its diameter is 12.7\u00a0mm where the template's is 6.35\u00a0mm: the toolpath changes. "
                       "Its flutes are 12.7\u00a0mm long where the template's are 25.4\u00a0mm: a cut as deep may rub "
                       "the shank. It sticks out 38.1\u00a0mm where the template's tool sticks out 50.8\u00a0mm: the "
                       "holder comes closer to the part."));
  return failures;
}
MITCAD_UNIT_TEST(camTemplateDialogTests);
