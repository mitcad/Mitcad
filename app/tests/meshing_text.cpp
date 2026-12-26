// SPDX-License-Identifier: MIT
// How far a study's meshing is, in the status line's words (mitcad#6747,
// simulate/MeshingText.hpp), of the model's progress: every line one whole
// sentence of the catalogues, a large mesh's count in Qt's plural forms
// (mitcad#6941).
#include "UnitTests.hpp"
#include "simulate/MeshingText.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QLocale>
#include <QSet>
#include <QStringList>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "meshing_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject meshing(int bodies, int done, const QString& body, const QString& step, int round) {
  return {{QStringLiteral("bodies"), bodies},
          {QStringLiteral("done"), done},
          {QStringLiteral("body"), body.isEmpty() ? QJsonValue() : QJsonValue(body)},
          {QStringLiteral("step"), step.isEmpty() ? QJsonValue() : QJsonValue(step)},
          {QStringLiteral("round"), round}};
}

// The mesher's steps by the model's names, with their words in the lines.
struct Step {
  QString name;
  QString words;
  bool rounds;
};

QList<Step> allSteps() {
  return {{QStringLiteral("surface"), QStringLiteral("reading the surface"), false},
          {QStringLiteral("surface_sizing"), QStringLiteral("dividing the surface"), false},
          {QStringLiteral("fill"), QStringLiteral("filling the volume"), false},
          {QStringLiteral("sizing"), QStringLiteral("sizing the elements"), false},
          {QStringLiteral("refine"), QStringLiteral("refining the elements"), true},
          {QStringLiteral("improve"), QStringLiteral("improving the elements"), true},
          {QStringLiteral("fit"), QStringLiteral("fitting the elements to the surface"), false},
          {QStringLiteral("smooth"), QStringLiteral("smoothing the elements"), true}};
}

// Notes what is looked up, and translates two sentences as a language does
// that orders them its own way and has its own forms of a count.
class Language : public QTranslator {
public:
  struct Asked {
    QString source;
    int count;
  };
  mutable QList<Asked> asked;

  bool isEmpty() const override { return false; }
  QString translate(const char* context, const char* source, const char* /*disambiguation*/, int n) const override {
    if (QLatin1String(context) != QLatin1String("SimulationMesh")) {
      return QString();
    }
    const QString text = QString::fromUtf8(source);
    asked.append({text, n});
    if (text == QStringLiteral("Meshing %1, about %Ln element(s): %2, refining the elements, round %3…")) {
      return n == 1 ? QStringLiteral("one (%Ln): %3. %2 (%1)") : QStringLiteral("many (%Ln): %3. %2 (%1)");
    }
    if (text == QStringLiteral("Solving %1: meshing %2%, %3, filling the volume…")) {
      return QStringLiteral("%3 fills: %2 % (%1)");
    }
    return QString();
  }
};

// Every line of every step, for Generate Mesh with and without a count and
// for Solve, begins as `lead` says; each is one lookup of one sentence.
void stepLineTests() {
  using mitcad::simulate::MeshSize;
  using mitcad::simulate::meshingText;
  using mitcad::simulate::solveMeshingText;
  const QString study = QStringLiteral("Bracket");
  const QString body = QStringLiteral("Lid");
  const QString count = QLocale().toString(1200000);
  struct Kind {
    QString lead;
    MeshSize size;
    bool solve;
    int count; // the number its plural form is asked with
  };
  const QList<Kind> kinds{
      {QStringLiteral("Meshing Bracket: "), {12000.0, false}, false, -1},
      {QStringLiteral("Meshing Bracket, more than %1 element(s): ").arg(count), {1234567.0, true}, false, 1200000},
      {QStringLiteral("Meshing Bracket, about %1 element(s): ").arg(count), {1234567.0, false}, false, 1200000},
      {QStringLiteral("Solving Bracket: meshing "), {}, true, -1}};
  Language language;
  CHECK(QCoreApplication::installTranslator(&language));
  QSet<QString> sources;
  int lines = 0;
  // The sentence of the last line is `source` with these values, and no
  // other text was looked up for it.
  const auto once = [&](const Kind& kind, const QStringList& values) {
    CHECK(language.asked.size() == 1);
    if (language.asked.size() == 1) {
      const Language::Asked& asked = language.asked.first();
      CHECK(asked.count == kind.count);
      CHECK(asked.source.contains(QStringLiteral("%Ln")) == (kind.count >= 0));
      for (const QString& value : values) {
        CHECK(!asked.source.contains(value));
      }
      sources.insert(asked.source);
    }
    language.asked.clear();
    ++lines;
  };
  for (const Kind& kind : kinds) {
    const auto line = [&](int bodies, int done, const QString& step, int round) {
      const QJsonObject progress = meshing(bodies, done, body, step, round);
      return kind.solve ? solveMeshingText(study, progress) : meshingText(study, kind.size, progress);
    };
    const QStringList values{study, body, QStringLiteral("40")};
    for (const Step& step : allSteps()) {
      const QString words = QStringLiteral("Lid, ") + step.words;
      language.asked.clear();
      const QString plain = line(1, 0, step.name, 0);
      once(kind, values);
      CHECK(plain == kind.lead + words + QStringLiteral("…"));
      const QString percent = line(5, 2, step.name, 0);
      once(kind, values);
      // The two sentences this language has are held below.
      if (!percent.contains(QStringLiteral("fills"))) {
        CHECK(percent == kind.lead + QStringLiteral("40%, ") + words + QStringLiteral("…"));
      }
      if (step.rounds) {
        const QString round = line(1, 0, step.name, 3);
        once(kind, values);
        if (!round.startsWith(QStringLiteral("many"))) {
          CHECK(round == kind.lead + words + QStringLiteral(", round 3…"));
        }
        const QString both = line(5, 2, step.name, 3);
        once(kind, values);
        CHECK(both == kind.lead + QStringLiteral("40%, ") + words + QStringLiteral(", round 3…"));
      }
    }
    // A step the words do not know: the body alone.
    const QString other = line(1, 0, QStringLiteral("other"), 3);
    once(kind, values);
    CHECK(other == kind.lead + QStringLiteral("Lid…"));
    const QString otherPercent = line(5, 2, QString(), 0);
    once(kind, values);
    CHECK(otherPercent == kind.lead + QStringLiteral("40%, Lid…"));
  }
  CHECK(sources.size() == lines);

  // A language's own order of the values and its own form of the count.
  CHECK(meshingText(study, {1234567.0, false}, meshing(1, 0, body, QStringLiteral("refine"), 3)) ==
        QStringLiteral("many (%1): 3. Lid (Bracket)").arg(count));
  CHECK(solveMeshingText(study, meshing(5, 2, body, QStringLiteral("fill"), 0)) ==
        QStringLiteral("Lid fills: 40 % (Bracket)"));
  QCoreApplication::removeTranslator(&language);
}

} // namespace

int meshingTextTests() {
  failures = 0;
  using mitcad::simulate::aboutCount;
  using mitcad::simulate::MeshSize;
  using mitcad::simulate::meshingText;
  using mitcad::simulate::solveMeshingText;
  const QString study = QStringLiteral("Nonlinear1");
  const QString body = QStringLiteral("Body1");
  const QString fill = QStringLiteral("fill");
  const MeshSize usual{12000.0, false};

  // One body: what is done to it, never a percent that stays at 0.
  CHECK(meshingText(study, usual, QJsonObject()) == QStringLiteral("Meshing Nonlinear1…"));
  CHECK(meshingText(study, usual, meshing(1, 0, QString(), QString(), 0)) == QStringLiteral("Meshing Nonlinear1…"));
  CHECK(meshingText(study, usual, meshing(1, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1: Body1, filling the volume…"));
  CHECK(meshingText(study, usual, meshing(1, 0, body, QStringLiteral("refine"), 3)) ==
        QStringLiteral("Meshing Nonlinear1: Body1, refining the elements, round 3…"));
  CHECK(meshingText(study, usual, meshing(1, 0, body, QString(), 0)) == QStringLiteral("Meshing Nonlinear1: Body1…"));

  // Every step of the model has words of its own: the line changes with it,
  // and shows no percent.
  QSet<QString> lines{meshingText(study, usual, meshing(1, 0, body, QString(), 0))};
  for (const Step& step : allSteps()) {
    const QString line = meshingText(study, usual, meshing(1, 0, body, step.name, 0));
    CHECK(!line.contains(QLatin1Char('%')));
    lines.insert(line);
  }
  CHECK(lines.size() == allSteps().size() + 1);
  stepLineTests();

  // Several bodies: the percent of those done, once one is.
  CHECK(meshingText(study, usual, meshing(5, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1: Body1, filling the volume…"));
  CHECK(meshingText(study, usual, meshing(5, 2, QStringLiteral("Lid"), fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1: 40%, Lid, filling the volume…"));

  // A large mesh says so from its first line on, its count rounded to two
  // digits and grouped. No catalogue is installed here: the counts show the
  // source's words.
  const QString about = aboutCount(1234567.0);
  const QString least = aboutCount(971400.0);
  const MeshSize atLeast{971400.0, true};
  const MeshSize estimated{1234567.0, false};
  CHECK(meshingText(study, atLeast, meshing(0, 0, QString(), QString(), 0)) ==
        QStringLiteral("Meshing Nonlinear1, more than %1 element(s)…").arg(least));
  CHECK(meshingText(study, estimated, QJsonObject()) ==
        QStringLiteral("Meshing Nonlinear1, about %1 element(s)…").arg(about));
  CHECK(meshingText(study, atLeast, meshing(1, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1, more than %1 element(s): Body1, filling the volume…").arg(least));
  CHECK(meshingText(study, estimated, meshing(1, 0, body, fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1, about %1 element(s): Body1, filling the volume…").arg(about));
  CHECK(about == QLocale().toString(1200000) && least == QLocale().toString(970000));
  // More than Qt's plural forms can count: still true.
  CHECK(meshingText(study, {7.0e9, false}, QJsonObject()) ==
        QStringLiteral("Meshing Nonlinear1, more than %1 element(s)…").arg(QLocale().toString(2000000000)));
  // A name with a placeholder's look stays as it is.
  CHECK(meshingText(study, estimated, meshing(1, 0, QStringLiteral("%n %1"), fill, 0)) ==
        QStringLiteral("Meshing Nonlinear1, about ") + about + QStringLiteral(" element(s): %n %1, filling the volume…"));
  // Not one at the limit.
  CHECK(meshingText(study, {500000.0, false}, QJsonObject()) == QStringLiteral("Meshing Nonlinear1…"));

  // A solve's own meshing.
  CHECK(solveMeshingText(study, QJsonObject()) == QStringLiteral("Solving Nonlinear1: meshing…"));
  CHECK(solveMeshingText(study, meshing(1, 0, body, QStringLiteral("smooth"), 2)) ==
        QStringLiteral("Solving Nonlinear1: meshing Body1, smoothing the elements, round 2…"));
  CHECK(solveMeshingText(study, meshing(4, 1, body, fill, 0)) ==
        QStringLiteral("Solving Nonlinear1: meshing 25%, Body1, filling the volume…"));
  return failures;
}

MITCAD_UNIT_TEST(meshingTextTests);
