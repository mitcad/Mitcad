// SPDX-License-Identifier: MIT
// The CAM and cut-list texts name the stock, the raw block, bar or sheet a
// job is cut from, with the language's word for a workpiece blank or raw
// material, the word of Simulate's Stock Detail menu (mitcad#5198), and not
// with a warehouse, an inventory or a supply (mitcad#5354). The Swedish Git
// text about another history names the repository with one word and keeps
// its whole first sentence.
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"

#include <QString>
#include <QTranslator>

namespace {

mitcad::tests::CatalogueChecks checks("translation_cam_stock_words.cpp");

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

void stockTests(const Language& language) {
  const QString code = QString::fromLatin1(language.code);
  const QTranslator* catalogue = CATALOGUE(code);
  if (catalogue == nullptr) {
    return;
  }
  const QString stock = QString::fromUtf8(language.stock);
  for (const Text& text : kTexts) {
    const QString source = QString::fromUtf8(text.source);
    const QString translation = catalogue->translate(text.context, text.source);
    CHECK(!translation.isEmpty() && translation != source,
          QStringLiteral("%1: \"%2\" is translated").arg(code, source));
    const QString lower = translation.toLower();
    CHECK(lower.contains(stock),
          QStringLiteral("%1: \"%2\" names the stock %3 (\"%4\")").arg(code, source, stock, translation));
    for (const char* const* wrong = language.wrong; *wrong != nullptr; ++wrong) {
      CHECK(!lower.contains(QString::fromUtf8(*wrong)),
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
  const QTranslator* catalogue = CATALOGUE(QStringLiteral("sv"));
  if (catalogue == nullptr) {
    return;
  }
  const char* const source =
      "This repository has another history: Change… only takes a new address of the same repository. Choose an empty "
      "repository with Stop Syncing and Share, or open that project with Open from Git.";
  const QString text = catalogue->translate("ProjectDialogs", source).toLower();
  CHECK(text.count(repository) == 3,
        QStringLiteral("sv: the text names the repository %1 three times (\"%2\")").arg(repository, text));
  CHECK(!text.contains(QStringLiteral("lager")) && !text.contains(QStringLiteral("lagringsplats")),
        QStringLiteral("sv: the text has one word for the repository (\"%1\")").arg(text));
  CHECK(text.contains(QStringLiteral("samma %1.").arg(repository)),
        QStringLiteral("sv: the first sentence ends with the repository (\"%1\")").arg(text));
}

} // namespace

int translationCamStockWordsTests() {
  return checks.run([] {
    for (const Language& language : kLanguages) {
      stockTests(language);
    }
    swedishRepositoryTests();
  });
}

MITCAD_UNIT_TEST(translationCamStockWordsTests);
