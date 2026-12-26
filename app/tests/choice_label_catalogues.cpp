// SPDX-License-Identifier: MIT
// Every text a command panel looks up in the context Choice is translated
// there in every catalogue of app/translations/languages.txt (mitcad#2737),
// without a window: the fixed choices' labels the sources name (the list
// tools/choice-labels/check-choice-labels.py --labels writes at the build,
// the lists of every command and those translated with
// translate("Choice", ...)) and the lists made from model data (the physical
// materials' names, as the 3D print analysis offers them). A label is looked
// up as the panel looks it up (framework/Language, choiceText): in the
// context Choice, with its disambiguation. A translation only in another
// context or in the context-free copy counts as none: the panel then shows
// the English where a language spells a label as the English does
// ("Horizontal" in French), the case that reached a run.
#include "UnitTests.hpp"
#include "framework/Appearances.hpp"
#include "framework/Language.hpp"

#include <cstdio>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

int failures = 0;

#if defined(MITCAD_TEST_TRANSLATIONS_DIR) && defined(MITCAD_TEST_LANGUAGES_LIST)
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "choice_label_catalogues.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A text the panel looks up: its English source, its disambiguation (empty:
// none) and where the test took it from.
struct LookedUp {
  QByteArray source;
  QByteArray comment;
  const char* from;
};

// The lines of a UTF-8 text file, without their ends; empty when it cannot
// be read.
QStringList linesOf(const QString& path) {
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    return {};
  }
  QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'));
  for (QString& line : lines) {
    if (line.endsWith(QLatin1Char('\r'))) {
      line.chop(1);
    }
  }
  return lines;
}

// The languages of languages.txt but English's plural forms (en).
QStringList languageCodes(const QString& list) {
  QStringList codes;
  for (const QString& line : linesOf(list)) {
    const QString entry = line.section(QLatin1Char('#'), 0, 0).trimmed();
    const QString code = entry.section(QRegularExpression(QStringLiteral("\\s+")), 0, 0);
    if (!code.isEmpty() && code != QLatin1String("en")) {
      codes << code;
    }
  }
  return codes;
}
#endif

} // namespace

int choiceLabelCatalogueTests() {
#if defined(MITCAD_TEST_TRANSLATIONS_DIR) && defined(MITCAD_TEST_LANGUAGES_LIST)
  std::vector<LookedUp> texts;
#ifdef MITCAD_TEST_CHOICE_LABELS
  for (const QString& line : linesOf(QStringLiteral(MITCAD_TEST_CHOICE_LABELS))) {
    if (line.isEmpty()) {
      continue;
    }
    texts.push_back(LookedUp{line.section(QLatin1Char('\t'), 0, 0).toUtf8(),
                             line.section(QLatin1Char('\t'), 1).toUtf8(), "the sources"});
  }
  // The commands' lists are hundreds of labels: a short list is a broken
  // scan, not a finished one.
  CHECK(texts.size() > 300);
#else
  std::fprintf(stderr, "choice_label_catalogues: no Python at the build, so no list of the sources' labels: "
                       "the reported labels and the model data's lists alone\n");
#endif
  // The labels of the case reported (mitcad#2737): Equal Spacing's
  // measurements and a material a language spells as the English.
  texts.push_back(LookedUp{QByteArrayLiteral("Horizontal"), QByteArray(), "Equal Spacing"});
  texts.push_back(LookedUp{QByteArrayLiteral("Vertical"), QByteArray(), "Equal Spacing"});
  // The lists made from model data: the physical materials by the names the
  // model stores, as a command offers them (the 3D print analysis' Material).
  for (const auto& material : mitcad::physicalMaterialSources()) {
    texts.push_back(LookedUp{material.second.toUtf8(), QByteArray(), "the physical materials"});
  }
  bool polycarbonate = false;
  for (const LookedUp& text : texts) {
    polycarbonate = polycarbonate || text.source == QByteArrayLiteral("Polycarbonate");
  }
  CHECK(polycarbonate);

  const QStringList codes = languageCodes(QStringLiteral(MITCAD_TEST_LANGUAGES_LIST));
  CHECK(!codes.isEmpty());
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  for (const QString& code : codes) {
    const QString file = folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code));
    QTranslator catalogue;
    const bool loaded = catalogue.load(file);
    CHECK(loaded);
    if (!loaded) {
      std::fprintf(stderr, "choice_label_catalogues: no catalogue %s\n", file.toUtf8().constData());
      continue;
    }
    int missing = 0;
    for (const LookedUp& text : texts) {
      const char* comment = text.comment.isEmpty() ? nullptr : text.comment.constData();
      if (!catalogue.translate(mitcad::kChoiceContext, text.source.constData(), comment).isEmpty()) {
        continue;
      }
      if (++missing <= 25) {
        std::fprintf(stderr, "choice_label_catalogues: %s: \"%s\"%s%s (%s) has no translation in the context Choice\n",
                     code.toUtf8().constData(), text.source.constData(), comment ? " / " : "", comment ? comment : "",
                     text.from);
      }
    }
    if (missing > 0) {
      // An integration line's check (MITCAD_UNTRANSLATED_ALLOWED=1, set by the
      // check for simulation and features) carries untranslated texts until its
      // merge into dev, where they are translated: there they are notes.
      const bool allowed = qEnvironmentVariable("MITCAD_UNTRANSLATED_ALLOWED") == QLatin1String("1");
      std::fprintf(stderr, "choice_label_catalogues: %s: %d of %d texts the panels look up in Choice untranslated%s\n",
                   code.toUtf8().constData(), missing, static_cast<int>(texts.size()),
                   allowed ? " (allowed on an integration line)" : "");
      CHECK(missing == 0 || allowed);
    }
  }

  // The panel's own lookup with a catalogue installed: Finnish spells the
  // reported labels differently, and choiceText finds them in Choice.
  {
    QTranslator finnish;
    if (finnish.load(folder.filePath(QStringLiteral("mitcad_fi.qm"))) &&
        QCoreApplication::installTranslator(&finnish)) {
      CHECK(mitcad::choiceText(QStringLiteral("Horizontal")) != QStringLiteral("Horizontal"));
      CHECK(mitcad::choiceText(QStringLiteral("Polycarbonate")) != QStringLiteral("Polycarbonate"));
      // A run-time label (a design's name) is shown as it is.
      CHECK(mitcad::choiceText(QStringLiteral("No such label 2737")) == QStringLiteral("No such label 2737"));
      QCoreApplication::removeTranslator(&finnish);
    }
  }
#endif
  return failures;
}
MITCAD_UNIT_TEST(choiceLabelCatalogueTests);
