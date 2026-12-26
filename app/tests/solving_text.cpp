// SPDX-License-Identifier: MIT
// The status line of a running solve after its meshing (mitcad#6951): the
// stages, a topology study's and an infill's iterations, the load steps, the
// contacts', the bolts' and the radiation's iterations, the time reached and
// an airflow's progress. Each line is one whole sentence of the catalogues:
// no translated text is put into another.
#include "UnitTests.hpp"
#include "simulate/AirflowResults.hpp"
#include "simulate/FlowStudy.hpp"
#include "simulate/InfillResults.hpp"
#include "simulate/NonlinearSteps.hpp"
#include "simulate/SimulationUnits.hpp"
#include "simulate/SolvingText.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QString>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "solving_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Notes what is looked up, and has one sentence in an order of its own.
class Language : public QTranslator {
public:
  struct Asked {
    QString source;
    int count;
  };
  mutable QList<Asked> asked;

  bool isEmpty() const override { return false; }
  QString translate(const char* /*context*/, const char* source, const char* /*disambiguation*/,
                    int n) const override {
    const QString text = QString::fromUtf8(source);
    asked.append({text, n});
    if (text == QStringLiteral("Solving %1: factorizing %2%")) {
      return QStringLiteral("%2 % factorized (%1)");
    }
    return QString();
  }
};

// The expected text with its no-break spaces written as underscores.
QString kept(const char* text) { return QString::fromUtf8(text).replace(QLatin1Char('_'), QChar(0x00A0)); }

} // namespace

int solvingTextTests() {
  failures = 0;
  using mitcad::simulate::airflowSolvingText;
  using mitcad::simulate::infillSolvingText;
  using mitcad::simulate::loopSolvingText;
  using mitcad::simulate::stageSolvingText;
  using mitcad::simulate::timeSolvingText;
  using mitcad::simulate::topologySolvingText;
  const QString bar = QStringLiteral("Bar");
  const mitcad::simulate::Units metric = mitcad::simulate::unitsFor(QStringLiteral("mm"));

  Language language;
  CHECK(QCoreApplication::installTranslator(&language));
  // `text` is the expected line, made by one lookup of one sentence that
  // begins with the study, its plural form asked with `count` (-1 for none).
  // Beside it only a time's value with its unit may be looked up.
  const auto line = [&language](const QString& text, const QString& expected, int count = -1) {
    CHECK(text == expected);
    if (text != expected) {
      std::fprintf(stderr, "  got \"%s\", expected \"%s\"\n", qPrintable(text), qPrintable(expected));
    }
    int sentences = 0;
    for (const Language::Asked& asked : language.asked) {
      if (asked.source.startsWith(QStringLiteral("Solving %1: "))) {
        ++sentences;
        CHECK(asked.count == count);
      } else {
        CHECK(asked.source == QStringLiteral("%1 min") || asked.source == QStringLiteral("%1 s"));
      }
    }
    CHECK(sentences == 1);
    language.asked.clear();
  };
  language.asked.clear();

  // The stages, by the model's names.
  line(stageSolvingText(bar, QStringLiteral("check"), 100), QStringLiteral("Solving Bar: checking 100%"));
  line(stageSolvingText(bar, QStringLiteral("assembly"), 40), QStringLiteral("Solving Bar: assembling 40%"));
  line(stageSolvingText(bar, QStringLiteral("solve"), 40), QStringLiteral("Solving Bar: solving 40%"));
  line(stageSolvingText(bar, QStringLiteral("optimise"), 40), QStringLiteral("Solving Bar: optimizing 40%"));
  line(stageSolvingText(bar, QStringLiteral("fatigue"), 40), QStringLiteral("Solving Bar: counting the damage 40%"));
  line(stageSolvingText(bar, QStringLiteral("recovery"), 0),
       QStringLiteral("Solving Bar: computing the stresses 0%"));
  // One in a language's own order.
  line(stageSolvingText(bar, QStringLiteral("factorisation"), 40), QStringLiteral("40 % factorized (Bar)"));

  // The time reached, and a topology study's iteration.
  line(timeSolvingText(bar, kept("12.5_min"), kept("30_min")), kept("Solving Bar: 12.5_min of 30_min"));
  line(topologySolvingText(bar, 12, kept("1230_N·mm"), kept("35.2_%")),
       kept("Solving Bar: iteration 12, compliance 1230_N·mm, volume 35.2_%"));

  // An infill's wall loops.
  QJsonObject infill{{QStringLiteral("wall_loops"), 3},
                     {QStringLiteral("done"), 1},
                     {QStringLiteral("counts"), 3},
                     {QStringLiteral("iteration"), 12}};
  line(infillSolvingText(bar, infill), QStringLiteral("Solving Bar: infill with 3 wall loop(s) (2 of 3), iteration 12"),
       3);
  // The last count stays the last one while it ends.
  infill.insert(QStringLiteral("done"), 3);
  line(infillSolvingText(bar, infill), QStringLiteral("Solving Bar: infill with 3 wall loop(s) (3 of 3), iteration 12"),
       3);

  // A load step, halved or not.
  QJsonObject load{{QStringLiteral("step"), 2},      {QStringLiteral("steps"), 100},
                   {QStringLiteral("reached"), 0.015}, {QStringLiteral("iteration"), 7},
                   {QStringLiteral("max_iterations"), 50}, {QStringLiteral("halvings"), 0}};
  line(loopSolvingText(bar, {{QStringLiteral("nonlinear"), load}}),
       QStringLiteral("Solving Bar: step 2 of 100, 1.5% of the load, iteration 7 of 50"));
  load.insert(QStringLiteral("halvings"), 3);
  line(loopSolvingText(bar, {{QStringLiteral("nonlinear"), load}}),
       QStringLiteral("Solving Bar: step 2 of 100, 1.5% of the load, iteration 7 of 50, halved 3 time(s)"), 3);

  // The contacts' iterations in a load case, whose name stays as it is, the
  // bolts' and the radiation's.
  QJsonObject contact{{QStringLiteral("load_case"), QStringLiteral("%1 up")},
                      {QStringLiteral("step"), 2},
                      {QStringLiteral("steps"), 4},
                      {QStringLiteral("iteration"), 7}};
  line(loopSolvingText(bar, {{QStringLiteral("contact"), contact}}),
       QStringLiteral("Solving Bar: %1 up, step 2 of 4, iteration 7"));
  contact.insert(QStringLiteral("load_case"), QJsonValue());
  line(loopSolvingText(bar, {{QStringLiteral("contact"), contact}}),
       QStringLiteral("Solving Bar: Bolt preload, step 2 of 4, iteration 7"));
  const QJsonObject radiation{{QStringLiteral("iteration"), 3}, {QStringLiteral("max_iterations"), 50}};
  line(loopSolvingText(bar, {{QStringLiteral("radiation"), radiation}}),
       QStringLiteral("Solving Bar: iteration 3 of 50"));

  // An airflow, with what is known of it: the drag, the time left.
  QJsonObject airflow{{QStringLiteral("travel"), 12.3}};
  line(airflowSolvingText(bar, airflow, metric),
       QStringLiteral("Solving Bar: the wind has traveled 12 body length(s)"), 12);
  airflow.insert(QStringLiteral("seconds_left"), 180.0);
  line(airflowSolvingText(bar, airflow, metric),
       kept("Solving Bar: the wind has traveled 12 body length(s), at most 3_min left"), 12);
  airflow.insert(QStringLiteral("seconds_left"), 0.4);
  line(airflowSolvingText(bar, airflow, metric),
       QStringLiteral("Solving Bar: the wind has traveled 12 body length(s), less than a second left"), 12);
  airflow.insert(QStringLiteral("drag"), 0.42);
  const QString drag = mitcad::simulate::flowText(QStringLiteral("drag"), 0.42, QStringLiteral("N"), metric);
  language.asked.clear();
  CHECK(drag.endsWith(kept("_N")));
  line(airflowSolvingText(bar, airflow, metric),
       QStringLiteral("Solving Bar: the wind has traveled 12 body length(s), drag ") + drag +
           QStringLiteral(", less than a second left"),
       12);
  airflow.insert(QStringLiteral("seconds_left"), 180.0);
  line(airflowSolvingText(bar, airflow, metric),
       QStringLiteral("Solving Bar: the wind has traveled 12 body length(s), drag ") + drag +
           kept(", at most 3_min left"),
       12);
  airflow.insert(QStringLiteral("seconds_left"), QJsonValue());
  line(airflowSolvingText(bar, airflow, metric),
       QStringLiteral("Solving Bar: the wind has traveled 12 body length(s), drag ") + drag, 12);

  QCoreApplication::removeTranslator(&language);
  return failures;
}

MITCAD_UNIT_TEST(solvingTextTests);
