// SPDX-License-Identifier: MIT
// The CAM and cut-list texts name the stock, the raw block, bar or sheet a
// job is cut from, with the language's word for a workpiece blank or raw
// material, the word of Simulate's Stock Detail menu (mitcad#5198), and not
// with a warehouse, an inventory or a supply (mitcad#5354). The Swedish Git
// text about another history names the repository with one word and keeps
// its whole first sentence.
#include "UnitTests.hpp"

#include <cstdio>

#include <QDir>
#include <QString>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_cam_stock_words.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// A language, the stem (lower case) of its stock word as the glossary gives
// it, and the words (lower case) of a warehouse, an inventory or a supply,
// or the English word left in.
struct Language {
  const char* code;
  const char* stock;
  const char* wrong[6]; // ends at a nullptr
};

const Language kLanguages[] = {
    {"da", "emne", {"lager", "beholdning", "stock"}},
    {"et", "toorik", {"ladu", "laoseis", "stock"}},
    {"lt", "ruošin", {"sandėl", "atsarg", "stock"}},
    {"lv", "sagatav", {"noliktav", "krājum", "stock"}},
    {"nl", "ruw", {"voorraad", "magazijn", "stock"}},
    {"sl", "surov", {"zalog", "skladišč", "stock"}},
    {"sv", "ämne", {"lager", "f\xc3\xb6rr\xc3\xa5"
                            "d",
                    "bestånd", "aktie", "stock"}},
    {"tr", "ham parça", {"stok", "envanter", "depo"}},
    {"vi", "phôi", {"tồn kho", "hàng tồn", "cổ phiếu", "stock"}},
};

// CAM texts (the setup's stock, the nest's stock sheets, Simulate) and
// cut-list texts (the stock lengths a bar is cut from).
struct Text {
  const char* context;
  const char* source;
};

const Text kTexts[] = {
    {"Choice", "Stock top, front left corner"},
    {"Choice", "Middle of the stock's top"},
    {"NestParts", "Stock sheets of the job's thickness:"},
    {"mitcad::CamSimulateDialog", "Shows the stock as cut so far"},
    {"mitcad::MainWindow", "Pick the body the stock is."},
    {"ModelMessage", "The stock is empty: give it margins or a body."},
    {"ModelMessage", "The part fits on none of the stock, with its grain and the edge clearance."},
    {"QObject", "Stock Length (%1)"},
    {"mitcad::build::BuildListsDialog", "What each saw cut takes from the stock, for the stock pieces needed"},
};

bool load(QTranslator& translator, const QString& code) {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const bool loaded = translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)));
  check(loaded, QStringLiteral("%1: the catalogue loads").arg(code));
  return loaded;
}

void stockTests(const Language& language) {
  const QString code = QString::fromLatin1(language.code);
  QTranslator catalogue;
  if (!load(catalogue, code)) {
    return;
  }
  const QString stock = QString::fromUtf8(language.stock);
  for (const Text& text : kTexts) {
    const QString source = QString::fromUtf8(text.source);
    const QString translation = catalogue.translate(text.context, text.source);
    check(!translation.isEmpty() && translation != source,
          QStringLiteral("%1: \"%2\" is translated").arg(code, source));
    const QString lower = translation.toLower();
    check(lower.contains(stock),
          QStringLiteral("%1: \"%2\" names the stock %3 (\"%4\")").arg(code, source, stock, translation));
    for (const char* const* wrong = language.wrong; *wrong != nullptr; ++wrong) {
      check(!lower.contains(QString::fromUtf8(*wrong)),
            QStringLiteral("%1: \"%2\" names the stock, not a store or supply (\"%3\")").arg(code, source, translation));
    }
  }
}

// The Swedish Git text: the whole sentence, the repository one word, the
// glossary's word for a repository (written in UTF-8 bytes).
QString swedishRepository() {
  return QString::fromUtf8("f\xc3\xb6rr\xc3\xa5"
                           "d");
}

void swedishRepositoryTests() {
  const QString repository = swedishRepository();
  QTranslator catalogue;
  if (!load(catalogue, QStringLiteral("sv"))) {
    return;
  }
  const char* const source =
      "This repository has another history: Change… only takes a new address of the same repository. Choose an empty "
      "repository with Stop Syncing and Share, or open that project with Open from Git.";
  const QString text = catalogue.translate("ProjectDialogs", source).toLower();
  check(text.count(repository) == 3,
        QStringLiteral("sv: the text names the repository %1 three times (\"%2\")").arg(repository, text));
  check(!text.contains(QStringLiteral("lager")) && !text.contains(QStringLiteral("lagringsplats")),
        QStringLiteral("sv: the text has one word for the repository (\"%1\")").arg(text));
  check(text.contains(QStringLiteral("samma %1.").arg(repository)),
        QStringLiteral("sv: the first sentence ends with the repository (\"%1\")").arg(text));
}

#endif

} // namespace

int translationCamStockWordsTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  for (const Language& language : kLanguages) {
    stockTests(language);
  }
  swedishRepositoryTests();
  return failures;
#else
  std::fprintf(stderr, "translation_cam_stock_words.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationCamStockWordsTests);
