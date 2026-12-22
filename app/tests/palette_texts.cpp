// SPDX-License-Identifier: MIT
// The Sketch Palette shows the model's solve notices and warnings in the
// interface language (mitcad#5922): a Symmetry that partly repeats the
// other constraints read in English in a Japanese interface. The palette
// compares and logs the English (a warning notice the warnings list has is
// left out by its English text) and shows each message as the catalogue
// translates it; the link's target stays. Through the build's catalogues:
// Finnish, Japanese and the pseudo-language that marks every text.
#include "UnitTests.hpp"
#include "framework/ModelMessages.hpp"
#include "sketch/PaletteTexts.hpp"

#include <cstdio>
#include <vector>

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {
int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "palette_texts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::NoticeLevel;
using mitcad::sketch::PaletteNotice;
using mitcad::sketch::paletteNotices;
using mitcad::sketch::paletteWarningText;
using mitcad::sketch::ShownText;

// The reporter's notice (one degree of freedom) and its plural form.
const char* const kPartly = "the Symmetry partly repeats the others; it still removes one degree of freedom";
const char* const kPartlyTwo = "the Symmetry partly repeats the others; it still removes 2 degrees of freedom";
// A warning of the sketch query's `warnings`, also one of its notices.
const char* const kRedundant = "Redundant: 2 constraints follow from the others";

QJsonObject notice(const char* level, const QString& message, const QString& target = QString()) {
  QJsonObject out{{QStringLiteral("level"), QString::fromLatin1(level)}, {QStringLiteral("message"), message}};
  if (!target.isEmpty()) {
    out.insert(QStringLiteral("target"), target);
  }
  return out;
}

// The sketch query's notices: the partly redundant Symmetry linked to its
// constraint, the plural form without a link, the redundant warning (the
// warnings list has it) and an error (the status says it).
QJsonArray solveNotices() {
  return QJsonArray{notice("info", QString::fromUtf8(kPartly), QStringLiteral("k3")),
                    notice("info", QString::fromUtf8(kPartlyTwo)),
                    notice("warning", QString::fromUtf8(kRedundant)),
                    notice("error", QStringLiteral("the sketch did not solve"))};
}

const QStringList kWarnings{QString::fromUtf8(kRedundant)};

// English: the model's texts shown as they are.
void english() {
  const ShownText same = [](const QString& text) { return text; };
  const std::vector<PaletteNotice> notices = paletteNotices(solveNotices(), kWarnings, same);
  CHECK(notices.size() == 2);
  if (notices.size() != 2) {
    return;
  }
  CHECK(notices[0].level == NoticeLevel::Information);
  CHECK(notices[0].english == QString::fromUtf8(kPartly));
  CHECK(notices[0].shown == QString::fromUtf8(kPartly));
  CHECK(notices[0].target == QStringLiteral("k3"));
  CHECK(notices[1].shown == QString::fromUtf8(kPartlyTwo));
  CHECK(notices[1].target.isEmpty());
  // A warning notice the list does not have stays a notice.
  const std::vector<PaletteNotice> unlisted = paletteNotices(solveNotices(), QStringList(), same);
  CHECK(unlisted.size() == 3 && unlisted[2].level == NoticeLevel::Warning);
  CHECK(paletteWarningText(QString::fromUtf8(kRedundant), false, same) == QString::fromUtf8(kRedundant));
  CHECK(paletteWarningText(QString::fromUtf8(kRedundant), true, same).endsWith(QString::fromUtf8(kRedundant)));
  // Without a translation at all, the English too.
  CHECK(paletteWarningText(QString::fromUtf8(kRedundant), false, ShownText()) == QString::fromUtf8(kRedundant));
}

#ifdef MITCAD_TEST_TRANSLATIONS_DIR
// Through a language's catalogue: each message translated, the English
// kept for the log and the comparison, the target kept.
void language(const mitcad::ModelMessageCatalogue& catalogue, const char* file, const QString& partly,
              bool marked) {
  QTranslator translator;
  const QString path = QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR)).filePath(QString::fromLatin1(file));
  CHECK(QFileInfo::exists(path) && translator.load(path));
  const ShownText shown = [&](const QString& english) {
    return catalogue.translate(english,
                               mitcad::ModelMessageCatalogue::Translate([&translator](const char* source, int count) {
                                 return translator.translate("ModelMessage", source, nullptr, count);
                               }));
  };
  const std::vector<PaletteNotice> notices = paletteNotices(solveNotices(), kWarnings, shown);
  CHECK(notices.size() == 2);
  if (notices.size() != 2) {
    std::fprintf(stderr, "palette_texts.cpp: %s: %d notices\n", file, static_cast<int>(notices.size()));
    return;
  }
  CHECK(notices[0].english == QString::fromUtf8(kPartly));
  CHECK(notices[0].target == QStringLiteral("k3"));
  CHECK(notices[0].shown != notices[0].english);
  CHECK(notices[1].shown != notices[1].english && notices[1].shown.contains(QLatin1Char('2')));
  if (!partly.isEmpty()) {
    CHECK(notices[0].shown == partly);
  }
  if (notices[0].shown == notices[0].english || (!partly.isEmpty() && notices[0].shown != partly)) {
    std::fprintf(stderr, "palette_texts.cpp: %s shows \"%s\"\n", file, notices[0].shown.toUtf8().constData());
  }
  const QString warning = paletteWarningText(QString::fromUtf8(kRedundant), false, shown);
  CHECK(warning != QString::fromUtf8(kRedundant) && warning.contains(QLatin1Char('2')));
  CHECK(paletteWarningText(QString::fromUtf8(kRedundant), true, shown).endsWith(warning));
  if (marked) {
    CHECK(notices[0].shown.trimmed().startsWith(QLatin1Char('[')));
    CHECK(notices[1].shown.trimmed().startsWith(QLatin1Char('[')));
    CHECK(warning.trimmed().startsWith(QLatin1Char('[')));
  }
}
#endif

} // namespace

int paletteTextsTests() {
  english();
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  const std::vector<const char*> templates = mitcad::modelMessageTemplates();
  const mitcad::ModelMessageCatalogue catalogue(templates.data(), static_cast<int>(templates.size()));
  language(catalogue, "mitcad_fi.qm",
           QStringLiteral("Symmetria-rajoite toistaa osittain muita; se poistaa silti yhden vapausasteen"), false);
  // The reporter's language and words.
  language(catalogue, "mitcad_ja.qm", QStringLiteral("対称拘束は他の拘束と一部重複しますが、自由度を1減らします"),
           false);
  // The pseudo-language of a test build marks every text.
  if (QFileInfo::exists(QDir(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR)).filePath(QStringLiteral("mitcad_xx.qm")))) {
    language(catalogue, "mitcad_xx.qm", QString(), true);
  }
#endif
  return failures;
}
MITCAD_UNIT_TEST(paletteTextsTests);
