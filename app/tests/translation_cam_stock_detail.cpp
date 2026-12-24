// SPDX-License-Identifier: MIT
// The advice that sends the user to Simulate's Stock Detail menu names the
// menu as each catalogue shows it, Display ▸ Stock Detail ▸ Fine in the
// menu's own words, and the stock with the language's word for it: no older
// "Blank Detail" menu, no "blank" page or image, no Fine left in English
// (mitcad#5198, after the Slovak catalogue's mitcad#5187). The menu's Fine is
// a degree of detail, not "good", "end" or "finished". The Turkish Rolled of
// a flange and a hem is a rolled form, not "was turned".
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>

#include <QDir>
#include <QString>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "translation_cam_stock_detail.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

const char* const kAdvice =
    "The tolerance is finer than the stock's detail can show: choose Display ▸ Stock Detail ▸ Fine and Simulate "
    "again.";

// A language and the stem (lower case) of its word for the CAM stock, which
// both the advice and the menu's Stock Detail contain.
struct Language {
  const char* code;
  const char* stock;
};

const Language kLanguages[] = {
    {"fi", "aihio"},
    {"it", "grezzo"},
    {"ja", "ストック"},
    {"zh_CN", "毛坯"},
    {"uk", "заготовк"},
    {"pt_BR", "bruto"},
    {"es", "material en bruto"},
    {"de", "rohteil"},
    {"fr", "brut"},
    {"pl", "półfabrykat"},
    {"hu", "alapanyag"},
    {"cs", "polotovar"},
    {"ko", "소재"},
    {"pt_PT", "bruto"},
    {"bg", "заготовк"},
    {"ro", "semifabricat"},
    {"hr", "pripremk"},
    {"el", "ακατέργαστ"},
    {"nl", "ruw"},
    {"ga", "stoic"},
    {"lv", "sagatav"},
    {"mt", "stokk"},
    {"lt", "ruošin"},
    {"sv", "ämne"},
    {"sk", "polotovar"},
    {"sl", "surov"},
    {"da", "emne"},
    {"et", "toorik"},
    {"tr", "ham parça"},
    {"vi", "phôi"},
};

// The words the menu's Fine had in another sense (lower case): good, end,
// finished.
struct Wrong {
  const char* code;
  const char* word;
};

const Wrong kWrongFine[] = {{"et", "hea"},   {"ga", "críochnaithe"}, {"lt", "gera"},  {"lv", "lab"},
                            {"mt", "tmiem"}, {"nl", "goed"},         {"sl", "konec"}, {"pl", "dobre"}};

// The words of the stock as a warehouse, a supply or an inventory in the
// menu's Stock Detail (lower case).
const Wrong kWrongStock[] = {{"da", "lager"}, {"lt", "sandėl"}, {"lv", "noliktav"}, {"nl", "voorraad"},
                             {"sl", "zalog"}, {"sv", "lager"},  {"tr", "stok"}};

bool load(QTranslator& translator, const QString& code) {
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const bool loaded = translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)));
  check(loaded, QStringLiteral("%1: the catalogue loads").arg(code));
  return loaded;
}

void adviceTests(const Language& language) {
  const QString code = QString::fromLatin1(language.code);
  QTranslator catalogue;
  if (!load(catalogue, code)) {
    return;
  }
  const QString display = catalogue.translate("mitcad::CamPlayerDock", "Display");
  const QString detail = catalogue.translate("mitcad::CamPlayerDock", "Stock Detail");
  const QString fine = catalogue.translate("mitcad::CamPlayerDock", "Fine");
  const QString advice = catalogue.translate("mitcad::MainWindow", kAdvice);
  check(!display.isEmpty() && !detail.isEmpty() && !fine.isEmpty(),
        QStringLiteral("%1: the Stock Detail menu is translated").arg(code));
  check(!advice.isEmpty() && advice != QString::fromUtf8(kAdvice),
        QStringLiteral("%1: the advice is translated").arg(code));
  const QString path = QStringLiteral("%1 ▸ %2 ▸ %3").arg(display, detail, fine);
  check(advice.contains(path),
        QStringLiteral("%1: the advice names the menu as it reads (\"%2\" in \"%3\")").arg(code, path, advice));
  const QString stock = QString::fromUtf8(language.stock);
  check(advice.toLower().contains(stock),
        QStringLiteral("%1: the advice names the stock %2 (\"%3\")").arg(code, stock, advice));
  check(detail.toLower().contains(stock),
        QStringLiteral("%1: the menu's Stock Detail names the stock %2 (\"%3\")").arg(code, stock, detail));
  for (const char* english : {"Blank", "Stock Detail", "Display", "Simulate"}) {
    check(!advice.contains(QString::fromLatin1(english)),
          QStringLiteral("%1: the advice keeps no English \"%2\" (\"%3\")")
              .arg(code, QString::fromLatin1(english), advice));
  }
  check(!fine.endsWith(QLatin1Char('.')),
        QStringLiteral("%1: the menu's Fine is a word, not a sentence (\"%2\")").arg(code, fine));
  for (const Wrong& wrong : kWrongFine) {
    if (code == QLatin1String(wrong.code)) {
      check(!fine.toLower().contains(QString::fromUtf8(wrong.word)),
            QStringLiteral("%1: the menu's Fine is a degree of detail (\"%2\")").arg(code, fine));
    }
  }
  for (const Wrong& wrong : kWrongStock) {
    if (code == QLatin1String(wrong.code)) {
      check(!detail.toLower().contains(QString::fromUtf8(wrong.word)),
            QStringLiteral("%1: the menu's Stock Detail names the stock, not a store (\"%2\")").arg(code, detail));
    }
  }
}

// The Turkish Choice Rolled: a rolled form, a word without a full stop.
void rolledTests() {
  QTranslator catalogue;
  if (!load(catalogue, QStringLiteral("tr"))) {
    return;
  }
  const QString rolled = catalogue.translate("Choice", "Rolled");
  check(!rolled.isEmpty() && rolled != QStringLiteral("Rolled"),
        QStringLiteral("tr: the Choice Rolled is translated (\"%1\")").arg(rolled));
  check(!rolled.endsWith(QLatin1Char('.')) && !rolled.toLower().contains(QStringLiteral("çevir")),
        QStringLiteral("tr: the Choice Rolled is a rolled form, not \"was turned\" (\"%1\")").arg(rolled));
}

#endif

} // namespace

int translationCamStockDetailTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  for (const Language& language : kLanguages) {
    adviceTests(language);
  }
  rolledTests();
  return failures;
#else
  std::fprintf(stderr, "translation_cam_stock_detail.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(translationCamStockDetailTests);
