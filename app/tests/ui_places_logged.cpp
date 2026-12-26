// SPDX-License-Identifier: MIT
// The places the UI tests click by are worked out and logged for them only
// (mitcad#6626): on a drawing sheet with more annotations than a problem
// report takes log lines, one wheel notch logs no place for a user, and the
// report's newest lines still hold the command given before it; with a UI
// test's variable, or MITCAD_LOG_PLACES, the notch logs every annotation's
// place, as before.
#include "UnitTests.hpp"

#include <cstdio>
#include <vector>

#include <QApplication>
#include <QByteArray>
#include <QJsonArray>
#include <QJsonObject>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QWheelEvent>
#include <QtLogging>

#include "drawings/DrawingSheetView.hpp"
#include "framework/Diagnostics.hpp"
#include "mcp/LogRing.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "ui_places_logged.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// More than a problem report's newest lines.
constexpr int kAnnotations = mitcad::mcp::kReportLogLines + 10;

// An environment variable unset for the test and put back after it.
class UnsetVariable {
public:
  explicit UnsetVariable(const char* name)
      : m_name(name), m_had(qEnvironmentVariableIsSet(name)), m_value(qgetenv(name)) {
    qunsetenv(name);
  }
  ~UnsetVariable() {
    if (m_had) {
      qputenv(m_name, m_value);
    } else {
      qunsetenv(m_name);
    }
  }
  UnsetVariable(const UnsetVariable&) = delete;
  UnsetVariable& operator=(const UnsetVariable&) = delete;

private:
  const char* m_name;
  bool m_had;
  QByteArray m_value;
};

// The handler before the ring: the test's own lines stay off stderr.
void swallow(QtMsgType /*type*/, const QMessageLogContext& /*context*/, const QString& /*message*/) {}

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// An A3 sheet with one view and kAnnotations notes beside it.
QJsonObject annotatedSheet() {
  QJsonArray annotations;
  for (int i = 0; i < kAnnotations; ++i) {
    const double x = 10.0 + 25.0 * (i % 16);
    const double y = 10.0 + 20.0 * (i / 16);
    QJsonArray box;
    box.append(xy(x, y));
    box.append(xy(x + 15.0, y + 5.0));
    annotations.append(QJsonObject{{QStringLiteral("id"), i + 1},
                                   {QStringLiteral("type"), QStringLiteral("note")},
                                   {QStringLiteral("label"), QStringLiteral("Note")},
                                   {QStringLiteral("box"), box}});
  }
  QJsonArray viewBox;
  viewBox.append(xy(50.0, 220.0));
  viewBox.append(xy(150.0, 280.0));
  QJsonArray views;
  views.append(QJsonObject{{QStringLiteral("id"), 1},
                           {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("box"), viewBox}});
  return {{QStringLiteral("width"), 420.0},
          {QStringLiteral("height"), 297.0},
          {QStringLiteral("views"), views},
          {QStringLiteral("annotations"), annotations},
          {QStringLiteral("groups"), QJsonArray()}};
}

// What a run of the scenario left in the log.
struct Logged {
  int annotationPlaces = 0; // "Drawing annotation 7 at x,y"
  int viewPlaces = 0;       // "Drawing view 1 at x,y"
  int sheetPlaces = 0;      // "Drawing sheet view …", "Drawing sheet origin …"
  int annotationsDrawn = 0; // "Drawing annotations drawn: …", as the sheet comes
  bool sheetDrawn = false;  // "Drawing sheet drawn: …", which stays for a user
  bool reportHasCommand = false;
};

// A sheet comes, the user gives a command and turns the wheel one notch.
Logged openCommandAndNotch() {
  mitcad::mcp::removeLogRing();
  const QtMessageHandler before = qInstallMessageHandler(swallow);
  mitcad::mcp::installLogRing();
  Logged logged;
  {
    mitcad::drawings::DrawingSheetView sheet;
    sheet.resize(800, 600);
    sheet.show();
    quint64 next = 0;
    mitcad::mcp::logLines(0, 0, &next);
    sheet.setSheet(annotatedSheet());
    for (const mitcad::mcp::LogLine& line : mitcad::mcp::logLines(next - 1, 5000)) {
      logged.annotationsDrawn += line.text.startsWith(QStringLiteral("Drawing annotations drawn: ")) ? 1 : 0;
      logged.sheetDrawn = logged.sheetDrawn || line.text.startsWith(QStringLiteral("Drawing sheet drawn: "));
    }
    // As DrawingWorkspace::run logs what the user did.
    const QString command = QStringLiteral("Drawing command: {\"cmd\":\"add_drawing_annotation\"}");
    qDebug().noquote() << command;
    mitcad::mcp::logLines(0, 0, &next);
    const QPointF at(250.0, 180.0);
    const double zoom = sheet.zoom();
    QWheelEvent notch(at, sheet.mapToGlobal(at), QPoint(), QPoint(0, 120), Qt::NoButton, Qt::NoModifier,
                      Qt::NoScrollPhase, false);
    QApplication::sendEvent(&sheet, &notch);
    CHECK(sheet.zoom() > zoom); // the notch zoomed, with the places or without
    for (const mitcad::mcp::LogLine& line : mitcad::mcp::logLines(next - 1, 5000)) {
      logged.annotationPlaces += line.text.startsWith(QStringLiteral("Drawing annotation ")) ? 1 : 0;
      logged.viewPlaces += line.text.startsWith(QStringLiteral("Drawing view 1 at ")) ? 1 : 0;
      logged.sheetPlaces += line.text.startsWith(QStringLiteral("Drawing sheet view ")) ||
                                    line.text.startsWith(QStringLiteral("Drawing sheet origin "))
                                ? 1
                                : 0;
    }
    for (const mitcad::mcp::LogLine& line : mitcad::mcp::logLines(0, mitcad::mcp::kReportLogLines)) {
      logged.reportHasCommand = logged.reportHasCommand || line.text == command;
    }
  }
  mitcad::mcp::removeLogRing();
  qInstallMessageHandler(before);
  return logged;
}

void checkPlacesLogged(const char* variable) {
  qputenv(variable, "1");
  CHECK(mitcad::uiPlacesLogged());
  const Logged test = openCommandAndNotch();
  qunsetenv(variable);
  CHECK(test.annotationPlaces == kAnnotations);
  CHECK(test.viewPlaces == 1);
  CHECK(test.sheetPlaces == 2);
  CHECK(test.annotationsDrawn == 1);
  CHECK(test.sheetDrawn);
  // The case the gate is for: the notch's places fill the report's lines.
  CHECK(!test.reportHasCommand);
}

} // namespace

int uiPlacesLoggedTests() {
  failures = 0;
  const UnsetVariable sync("MITCAD_TEST_SYNC");
  const UnsetVariable input("MITCAD_TEST_INPUT");
  const UnsetVariable places("MITCAD_LOG_PLACES");

  // A user's run.
  CHECK(!mitcad::uiPlacesLogged());
  const Logged user = openCommandAndNotch();
  CHECK(user.annotationPlaces == 0);
  CHECK(user.viewPlaces == 0);
  CHECK(user.sheetPlaces == 0);
  CHECK(user.annotationsDrawn == 0);
  CHECK(user.sheetDrawn);
  CHECK(user.reportHasCommand);

  // A UI test driven from outside, and a person who debugs.
  checkPlacesLogged("MITCAD_TEST_SYNC");
  checkPlacesLogged("MITCAD_LOG_PLACES");
  // "0" is off, as for the other switches.
  qputenv("MITCAD_TEST_SYNC", "0");
  qputenv("MITCAD_LOG_PLACES", "0");
  CHECK(!mitcad::uiPlacesLogged());
  // A UI test script (the variable names it). The sheet is not opened under
  // it: other parts of the app keep what they first read of this variable
  // for the whole process.
  qputenv("MITCAD_TEST_INPUT", "script.mitcad-ui");
  CHECK(mitcad::uiPlacesLogged());
  return failures;
}
MITCAD_UNIT_TEST(uiPlacesLoggedTests);
