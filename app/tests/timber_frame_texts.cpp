// SPDX-License-Identifier: MIT
// The timber frame panels' lines of members and of splices (mitcad#7707,
// build/TimberFrameTexts.hpp): with another interface language no member
// has its English name, those of one word ("stud") too, and the log forms
// stay English. The language is the pseudo-language, made of every text
// the catalogues list, translated yet or not.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"
#include "build/TimberFrameTexts.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("timber_frame_texts.cpp");

// Every role the model gives a wall's, a floor's and a roof's members
// (core/model-build/src/frames.rs).
const char* const kRoles[] = {
    "blocking", "bottom plate", "cripple stud", "flat header", "header",        "header joist",
    "joist",    "king stud",    "rafter",       "rim joist",   "sill",          "stud",
    "tail joist", "top plate",  "trimmer joist", "trimmer stud",
};

void frameTexts() {
  QTranslator* pseudo = CATALOGUE(QStringLiteral("xx"));
  if (pseudo == nullptr) {
    return;
  }
  QJsonObject roles;
  QStringList logged;
  for (const char* role : kRoles) {
    roles.insert(QString::fromLatin1(role), 2);
    logged << QStringLiteral("2 %1").arg(QString::fromLatin1(role));
  }
  const auto splice = [](const char* role, const QJsonArray& at) {
    return QJsonObject{{QStringLiteral("role"), QString::fromLatin1(role)},
                       {QStringLiteral("at"), at},
                       {QStringLiteral("longest"), 5400.0}};
  };
  QJsonArray splices;
  splices.append(splice("top plate", QJsonArray{4800.0, 9600.0}));
  splices.append(splice("bottom plate", QJsonArray{5400.0}));

  QCoreApplication::installTranslator(pseudo);
  const mitcad::build::FrameText counts = mitcad::build::frameMemberCounts(roles);
  const mitcad::build::FrameText spliced = mitcad::build::frameSplices(splices);
  QCoreApplication::removeTranslator(pseudo);

  for (const char* role : kRoles) {
    // Its words too: "header" of "flat header".
    for (const QString& word : QString::fromLatin1(role).split(QLatin1Char(' '))) {
      CHECK(!counts.shown.contains(word),
            QStringLiteral("the members' line has the English \"%1\": %2").arg(word, counts.shown));
    }
  }
  CHECK(counts.shown.count(QLatin1Char('2')) == logged.size(),
        QStringLiteral("each member's name has its count: %1").arg(counts.shown));
  CHECK(!spliced.shown.contains(QStringLiteral("plate")),
        QStringLiteral("the splices' line has an English member name: %1").arg(spliced.shown));
  CHECK(spliced.shown.contains(QStringLiteral("4800, 9600")) && spliced.shown.contains(QStringLiteral("5400")),
        QStringLiteral("the splices' line has the joints: %1").arg(spliced.shown));
  CHECK(counts.logged == logged.join(QStringLiteral(", ")),
        QStringLiteral("the log has the members in English: %1").arg(counts.logged));
  CHECK(spliced.logged == QStringLiteral("top plate 4800 9600, bottom plate 5400"),
        QStringLiteral("the log has the splices in English: %1").arg(spliced.logged));
}

} // namespace

int timberFrameTextsTests() {
  return checks.run([] { frameTexts(); });
}
MITCAD_UNIT_TEST(timberFrameTextsTests);
