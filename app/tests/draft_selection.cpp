// SPDX-License-Identifier: MIT
// 2D drafting selection and grips in the view (mitcad#4739): the
// drafting_select commands a click, Tab and a drag's window or crossing
// make (the keys held, the rule, the paper space's sheet), the
// drafting_selection query and its answer read (the count, the grips, the
// highlight), the grip under the pointer, the highlight and grips painted
// in the colors given, and the Classic drafting selection preference. The
// model's side is tested in core (core/drafting/src/select/tests.rs,
// core/drafting/src/grips/tests.rs, core/drafting/src/command/grip/tests.rs
// and the model tests' drafting_select_4739_tests.rs).
#include "UnitTests.hpp"
#include "drawings/DraftSelection.hpp"

#include <QCoreApplication>
#include <QImage>
#include <QJsonArray>
#include <QPainter>
#include <QSettings>
#include <QTemporaryDir>

#include <cmath>
#include <cstdio>
#include <cstdlib>

namespace {

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// Whether two colors are close (an antialiased edge aside).
bool closeTo(QRgb a, const QColor& b) {
  return std::abs(qRed(a) - b.red()) + std::abs(qGreen(a) - b.green()) + std::abs(qBlue(a) - b.blue()) < 60;
}

} // namespace

int draftSelectionTests() {
  using namespace mitcad::drawings;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_selection: %s\n", message);
      ++failures;
    }
  };

  // A drag's direction: a window from left to right, a crossing from right
  // to left, whatever its height.
  check(draftWindowKind(QPointF(0, 0), QPointF(10, 10)) == QLatin1String("window"), "left to right is a window");
  check(draftWindowKind(QPointF(0, 10), QPointF(10, 0)) == QLatin1String("window"), "down and right is a window");
  check(draftWindowKind(QPointF(10, 0), QPointF(0, 10)) == QLatin1String("crossing"),
        "right to left is a crossing");

  // A click in the model space by MitCad's rule, no keys: no sheet, no
  // cycle, no keys written.
  const DraftSelectSpace model{QStringLiteral("D1"), std::nullopt};
  const QJsonObject click =
      draftSelectClickCommand(model, QPointF(5, 6), 0.5, 0, QString(), Qt::NoModifier, false);
  check(click.value(QStringLiteral("cmd")).toString() == QLatin1String("drafting_select"), "a click's command");
  check(click.value(QStringLiteral("how")).toString() == QLatin1String("click"), "a click's how");
  check(click.value(QStringLiteral("drawing")).toString() == QLatin1String("D1"), "a click's drawing");
  check(!click.contains(QStringLiteral("sheet")), "the model space has no sheet");
  check(click.value(QStringLiteral("at")).toArray() == xy(5, 6), "a click's point");
  check(click.value(QStringLiteral("tolerance")).toDouble() == 0.5, "a click's tolerance");
  check(!click.contains(QStringLiteral("cycle")) && !click.contains(QStringLiteral("replacing")),
        "a first click cycles nothing");
  check(!click.contains(QStringLiteral("ctrl")) && !click.contains(QStringLiteral("shift")), "no keys held");
  check(click.value(QStringLiteral("rule")).toString() == QLatin1String("mitcad"), "MitCad's rule");

  // Tab after it on a sheet's paper space, Ctrl and Shift held, the
  // classic rule.
  const DraftSelectSpace paper{QStringLiteral("D1"), 2};
  const QJsonObject tab = draftSelectClickCommand(paper, QPointF(5, 6), 0.5, 1, QStringLiteral("2A"),
                                                  Qt::ControlModifier | Qt::ShiftModifier, true);
  check(tab.value(QStringLiteral("sheet")).toInt(-1) == 2, "a paper space's sheet");
  check(tab.value(QStringLiteral("cycle")).toInt() == 1, "Tab's cycle");
  check(tab.value(QStringLiteral("replacing")).toString() == QLatin1String("2A"), "Tab replaces the last pick");
  check(tab.value(QStringLiteral("ctrl")).toBool() && tab.value(QStringLiteral("shift")).toBool(), "the keys held");
  check(tab.value(QStringLiteral("rule")).toString() == QLatin1String("classic"), "the classic rule");

  // A drag's window and crossing.
  const QJsonObject window = draftSelectWindowCommand(model, QPointF(0, 0), QPointF(20, 10), Qt::NoModifier, false);
  check(window.value(QStringLiteral("how")).toString() == QLatin1String("window"), "a drag's how");
  check(window.value(QStringLiteral("corners")).toArray() == QJsonArray({xy(0, 0), xy(20, 10)}),
        "a drag's corners as pressed and let go");
  check(window.value(QStringLiteral("kind")).toString() == QLatin1String("window"), "a drag to the right");
  const QJsonObject crossing =
      draftSelectWindowCommand(model, QPointF(20, 10), QPointF(0, 0), Qt::ShiftModifier, true);
  check(crossing.value(QStringLiteral("kind")).toString() == QLatin1String("crossing"), "a drag to the left");
  check(crossing.value(QStringLiteral("shift")).toBool(), "Shift on a crossing");

  // The query: the window as two corners, with its pixel; none without.
  const QJsonObject query = draftSelectionQuery(model, QRectF(QPointF(-10, -5), QPointF(30, 25)), 0.1);
  check(query.value(QStringLiteral("query")).toString() == QLatin1String("drafting_selection"), "the query");
  check(query.value(QStringLiteral("window")).toArray() == QJsonArray({xy(-10, -5), xy(30, 25)}),
        "the query's window");
  check(query.value(QStringLiteral("pixel")).toDouble() == 0.1, "the query's pixel");
  const QJsonObject bare = draftSelectionQuery(paper, QRectF(), 0.1);
  check(!bare.contains(QStringLiteral("window")) && !bare.contains(QStringLiteral("pixel")),
        "no window, no highlight asked");
  check(bare.value(QStringLiteral("sheet")).toInt(-1) == 2, "the query's sheet");

  // The answer read.
  QJsonArray lines;
  lines.append(QJsonArray{1, 5, 9, 5});
  const QJsonObject answer{
      {QStringLiteral("count"), 2},
      {QStringLiteral("handles"), QJsonArray{QStringLiteral("2A"), QStringLiteral("2B")}},
      {QStringLiteral("previous"), 1},
      {QStringLiteral("selecting"), false},
      {QStringLiteral("grips"),
       QJsonArray{QJsonObject{{QStringLiteral("handle"), QStringLiteral("2A")},
                              {QStringLiteral("at"), xy(5, 5)},
                              {QStringLiteral("kind"), QStringLiteral("end")}},
                  QJsonObject{{QStringLiteral("handle"), QStringLiteral("2A")},
                              {QStringLiteral("at"), xy(1, 5)},
                              {QStringLiteral("kind"), QStringLiteral("end")}},
                  QJsonObject{{QStringLiteral("handle"), QStringLiteral("2B")},
                              {QStringLiteral("at"), xy(5, 8)},
                              {QStringLiteral("kind"), QStringLiteral("center")}}}},
      {QStringLiteral("highlight"), QJsonObject{{QStringLiteral("lines"), lines}}},
      {QStringLiteral("drawn"), 2},
      {QStringLiteral("more"), false},
  };
  const DraftSelectionState state = DraftSelectionState::fromAnswer(answer);
  check(state.count == 2 && state.handles.size() == 2 && state.handles.at(1) == QLatin1String("2B"),
        "the selection read");
  check(state.previous == 1 && !state.selecting, "previous and selecting read");
  check(state.grips.size() == 3 && state.grips.at(2).kind == QLatin1String("center") &&
            state.grips.at(2).at == QPointF(5, 8),
        "the grips read");
  check(state.highlight.pens.size() == 1 && state.highlight.pens.at(0).lineCount == 1, "the highlight read");
  check(state.drawn == 2 && !state.more, "drawn and more read");
  check(DraftSelectionState::fromAnswer(QJsonObject()).count == 0, "a refused query: nothing selected");

  // The grip under the pointer: the nearest within reach, as a square.
  check(draftGripNear(state.grips, QPointF(5.2, 5.3), 0.5) == 0, "the grip within reach");
  check(draftGripNear(state.grips, QPointF(5.0, 6.6), 0.5) == std::nullopt, "no grip out of reach");
  check(draftGripNear(state.grips, QPointF(5.0, 7.0), 2.0) == 2, "the nearest of two within reach");
  check(draftGripNear(state.grips, QPointF(5.4, 5.4), 0.45) == 0, "a square's corner is within reach");

  // Painted: 10 pixels a unit, y up. The highlight's line along y 5, each
  // grip a square, the hot one in the hover color.
  const QColor select(Qt::blue);
  const QColor hover(Qt::red);
  const auto toWidget = [](const QPointF& p) { return QPointF(p.x() * 10.0, 100.0 - p.y() * 10.0); };
  QImage image(100, 100, QImage::Format_ARGB32);
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    paintDraftSelection(painter, state, toWidget, select, hover, 1);
  }
  check(closeTo(image.pixel(30, 49), select), "the highlight's line in the selection's color");
  check(closeTo(image.pixel(30, 30), QColor(Qt::white)), "nothing off the highlight");
  check(closeTo(image.pixel(50, 50), select), "a grip in the selection's color");
  check(closeTo(image.pixel(50, 20), select), "the other entity's grip");
  check(closeTo(image.pixel(10, 50), hover), "the hot grip in the hover color");
  check(closeTo(image.pixel(50, 56), QColor(Qt::white)), "a grip is a small square");
  // A dynamic block reference's grips (mitcad#5230): their shape and
  // direction read, a triangle drawn pointing down within the square, an
  // arrow pair along its direction.
  const QJsonObject dynamicAnswer{
      {QStringLiteral("count"), 1},
      {QStringLiteral("handles"), QJsonArray{QStringLiteral("28")}},
      {QStringLiteral("grips"),
       QJsonArray{QJsonObject{{QStringLiteral("handle"), QStringLiteral("28")},
                              {QStringLiteral("at"), xy(5, 5)},
                              {QStringLiteral("kind"), QStringLiteral("dynamic")},
                              {QStringLiteral("shape"), QStringLiteral("triangle")}},
                  QJsonObject{{QStringLiteral("handle"), QStringLiteral("28")},
                              {QStringLiteral("at"), xy(5, 2)},
                              {QStringLiteral("kind"), QStringLiteral("dynamic")},
                              {QStringLiteral("shape"), QStringLiteral("arrow_pair")},
                              {QStringLiteral("direction"), xy(1, 0)}}}},
  };
  const DraftSelectionState dynamicState = DraftSelectionState::fromAnswer(dynamicAnswer);
  check(dynamicState.grips.size() == 2 && dynamicState.grips.at(0).shape == QLatin1String("triangle") &&
            dynamicState.grips.at(0).direction == QPointF() &&
            dynamicState.grips.at(1).direction == QPointF(1, 0),
        "a dynamic grip's shape and direction read");
  QImage shapes(100, 100, QImage::Format_ARGB32);
  shapes.fill(Qt::white);
  {
    QPainter painter(&shapes);
    paintDraftSelection(painter, dynamicState, toWidget, select, hover, std::nullopt);
  }
  check(closeTo(shapes.pixel(50, 48), select), "a triangle's wide side up");
  check(closeTo(shapes.pixel(53, 53), QColor(Qt::white)), "a triangle leaves the square's lower corners");
  check(closeTo(shapes.pixel(51, 80), select) && closeTo(shapes.pixel(48, 80), select),
        "an arrow pair on both sides of its point");
  check(closeTo(shapes.pixel(50, 80), QColor(Qt::white)), "an arrow pair's arrows apart at its point");
  check(closeTo(shapes.pixel(53, 77), QColor(Qt::white)), "an arrow narrows to its tip");
  QImage empty(20, 20, QImage::Format_ARGB32);
  empty.fill(Qt::white);
  {
    QPainter painter(&empty);
    paintDraftSelection(painter, DraftSelectionState(), toWidget, select, hover, std::nullopt);
  }
  check(closeTo(empty.pixel(10, 10), QColor(Qt::white)), "nothing selected, nothing painted");

  // The preference: off by default, saved, a save of the same value
  // changes nothing. In settings of the test's own, put back afterwards:
  // with no organization named, as the unit runner may have it, QSettings
  // reads and writes nothing.
  check(draftSelectionRuleId(true) == QLatin1String("classic") &&
            draftSelectionRuleId(false) == QLatin1String("mitcad"),
        "the rules' ids");
  QTemporaryDir directory;
  check(directory.isValid(), "a folder for the settings");
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadDraftSelectionTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadDraftSelectionTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  check(!classicDraftSelection(), "off by default");
  check(saveClassicDraftSelection(true), "a changed preference is saved");
  check(classicDraftSelection(), "the preference read back");
  check(!saveClassicDraftSelection(true), "the same value again changes nothing");
  check(saveClassicDraftSelection(false) && !classicDraftSelection(), "turned off again");
  {
    QSettings settings;
    settings.clear();
    settings.sync();
  }
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}

MITCAD_UNIT_TEST(draftSelectionTests);
