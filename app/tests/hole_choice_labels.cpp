// SPDX-License-Identifier: MIT
// The Hole panel's lists whose options follow other inputs
// (commands/HoleChoices.hpp, mitcad#3938): the panel shows such a list's
// labels as the command gives them, so the command gives its own words in
// the interface language.
// - Placement: By Pick and From Sketch, and a kept placement's name, in
//   English without a translator, translated in the context Choice under
//   one (a marking translator: every Choice text bracketed), their values
//   unchanged (the User Preset row, whose names stay as typed:
//   hole_presets.cpp, mitcad#3934);
// - the ticket's case: in Finnish, from the catalogue the build made,
//   By Pick and From Sketch are not shown in English.
#include "UnitTests.hpp"
#include "commands/HoleChoices.hpp"

#include <cstdio>
#include <cstring>

#include <QCoreApplication>
#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QTranslator>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hole_choice_labels.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using Options = QVector<QPair<QString, QString>>;

// A translator of every text of the context Choice, as «text»; none of
// another context.
class MarkingTranslator : public QTranslator {
public:
  QString translate(const char* context, const char* sourceText, const char* disambiguation = nullptr,
                    int n = -1) const override {
    Q_UNUSED(disambiguation);
    Q_UNUSED(n);
    if (context == nullptr || sourceText == nullptr || std::strcmp(context, "Choice") != 0) {
      return QString();
    }
    return QStringLiteral("«%1»").arg(QString::fromUtf8(sourceText));
  }
  bool isEmpty() const override { return false; }
};

QString marked(const char* text) { return QStringLiteral("«%1»").arg(QString::fromUtf8(text)); }

} // namespace

int holeChoiceLabelTests() {
  failures = 0;
  using mitcad::cmd::holePlacementChoices;

  // English: the labels as written.
  CHECK(holePlacementChoices(false, QString()) ==
        (Options{{QStringLiteral("face"), QStringLiteral("By Pick")},
                 {QStringLiteral("sketch"), QStringLiteral("From Sketch")}}));
  CHECK(holePlacementChoices(true, QStringLiteral("face_offsets")).value(2) ==
        qMakePair(QStringLiteral("positions"), QStringLiteral("From Two Edges")));

  // Under a translator: the command's words in the context Choice, the
  // values unchanged.
  {
    MarkingTranslator marking;
    CHECK(QCoreApplication::installTranslator(&marking));
    CHECK(holePlacementChoices(false, QString()) ==
          (Options{{QStringLiteral("face"), marked("By Pick")}, {QStringLiteral("sketch"), marked("From Sketch")}}));
    const Options kept = holePlacementChoices(true, QStringLiteral("face_offsets"));
    CHECK(kept.size() == 3);
    CHECK(kept.value(2) == qMakePair(QStringLiteral("positions"), marked("From Two Edges")));
    CHECK(holePlacementChoices(true, QStringLiteral("cylinder_offset")).value(2).second == marked("Along a Shaft"));
    CHECK(holePlacementChoices(true, QStringLiteral("plane")).value(2).second == marked("On a Plane"));
    CHECK(holePlacementChoices(true, QStringLiteral("face")).value(2).second == marked("Earlier Positions"));
    // A hole on every point of its placement sketch (mitcad#4777).
    CHECK(holePlacementChoices(true, QStringLiteral("sketch_points")).value(2).second == marked("Placement Sketch"));
    QCoreApplication::removeTranslator(&marking);
  }
  CHECK(holePlacementChoices(false, QString()).value(0).second == QStringLiteral("By Pick"));
  // The sketch Edit Hole Positions opens (mitcad#4777): a hole on sketch
  // points, every point of its placement sketch or listed ones; none for a
  // hole placed by a pick.
  {
    using mitcad::cmd::holePositionsSketch;
    const auto hole = [](const QJsonObject& placement) {
      return QJsonObject{{QStringLiteral("type"), QStringLiteral("hole")}, {QStringLiteral("placement"), placement}};
    };
    CHECK(holePositionsSketch(hole({{QStringLiteral("type"), QStringLiteral("sketch_points")},
                                    {QStringLiteral("sketch"), QStringLiteral("F3")},
                                    {QStringLiteral("all"), true}})) == QStringLiteral("F3"));
    CHECK(holePositionsSketch(hole({{QStringLiteral("type"), QStringLiteral("sketch_points")},
                                    {QStringLiteral("sketch"), QStringLiteral("F4")},
                                    {QStringLiteral("points"), QJsonArray{QStringLiteral("p2")}}})) ==
          QStringLiteral("F4"));
    CHECK(holePositionsSketch(hole({{QStringLiteral("type"), QStringLiteral("at")}})).isEmpty());
  }

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  // The ticket's case, with the catalogue the build made (the public tree
  // carries English only, so the catalogue's own texts are compared): the
  // Placement row in Finnish.
  {
    QTranslator finnish;
    CHECK(finnish.load(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR)).filePath(QStringLiteral("mitcad_fi.qm"))));
    CHECK(QCoreApplication::installTranslator(&finnish));
    const Options shown = holePlacementChoices(false, QString());
    CHECK(shown.size() == 2);
    CHECK(shown.value(0).second == QCoreApplication::translate("Choice", "By Pick"));
    CHECK(shown.value(1).second == QCoreApplication::translate("Choice", "From Sketch"));
    CHECK(shown.value(0).second != QStringLiteral("By Pick"));
    CHECK(shown.value(1).second != QStringLiteral("From Sketch"));
    CHECK(shown.value(0).first == QStringLiteral("face") && shown.value(1).first == QStringLiteral("sketch"));
    QCoreApplication::removeTranslator(&finnish);
  }
#endif
  return failures;
}
MITCAD_UNIT_TEST(holeChoiceLabelTests);
