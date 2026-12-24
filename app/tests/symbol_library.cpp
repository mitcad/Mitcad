// SPDX-License-Identifier: MIT
// The Symbol Library's lists (mitcad#6225): every name and group of the
// MitCad set is in the list of translated texts and nothing else is; the
// symbols used last are kept, the last first; the list shows the rows it is
// given and draws their pictures a few at a time, each asked for once; a
// picture is painted in its area's middle with the base point's cross.
#include "UnitTests.hpp"
#include "symbols/SymbolList.hpp"
#include "symbols/SymbolPicture.hpp"
#include "symbols/SymbolTexts.hpp"

#include <cstdio>

#include <QColor>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
#include <QSet>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "symbol_library.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::symbols;

// The names and the group levels of the set's files: their lines
// "@ id | Name | Group/Subgroup | words | tag".
QSet<QString> setTexts(int* symbols) {
  QSet<QString> texts;
  for (const char* name : {":/symbol-library/electrical.txt", ":/symbol-library/pneumatic.txt"}) {
    QFile file(QString::fromLatin1(name));
    CHECK(file.open(QIODevice::ReadOnly));
    for (const QString& line : QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'))) {
      if (!line.startsWith(QLatin1Char('@'))) {
        continue;
      }
      const QStringList parts = line.mid(1).split(QLatin1Char('|'));
      CHECK(parts.size() >= 4);
      ++*symbols;
      texts.insert(parts.value(1).trimmed());
      for (const QString& level : parts.value(2).trimmed().split(QLatin1Char('/'))) {
        texts.insert(level);
      }
    }
  }
  return texts;
}

void textTests() {
  int symbols = 0;
  const QSet<QString> set = setTexts(&symbols);
  CHECK(symbols == 64);
  const QStringList listed = symbolTexts();
  const QSet<QString> shown(listed.cbegin(), listed.cend());
  CHECK(shown.size() == listed.size()); // each once
  for (const QString& text : set) {
    if (!shown.contains(text)) {
      std::fprintf(stderr, "not listed for translation: %s\n", qPrintable(text));
    }
  }
  CHECK((set - shown).isEmpty());
  CHECK((shown - set).isEmpty());
  // English: the texts as they are, a user's own too.
  CHECK(shownSymbolText(QStringLiteral("Lamp")) == QStringLiteral("Lamp"));
  CHECK(shownSymbolText(QStringLiteral("My mark")) == QStringLiteral("My mark"));
  CHECK(shownSymbolGroup(QStringLiteral("Electrical/Switching")) == QStringLiteral("Electrical/Switching"));
}

void recentTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("symbol_library"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());

  CHECK(recentSymbols().isEmpty());
  rememberSymbol(QStringLiteral("mitcad:el-lamp"));
  rememberSymbol(QStringLiteral("my:s1"));
  rememberSymbol(QStringLiteral("mitcad:el-lamp"));
  CHECK(recentSymbols() == (QStringList{QStringLiteral("mitcad:el-lamp"), QStringLiteral("my:s1")}));
  for (int i = 0; i < 40; ++i) {
    rememberSymbol(QStringLiteral("my:n%1").arg(i));
  }
  CHECK(recentSymbols().size() == 20);
  CHECK(recentSymbols().constFirst() == QStringLiteral("my:n39"));
  // The search is asked with them, in this order.
  QJsonObject asked;
  const SymbolQuery query = [&asked](const QJsonObject& request) {
    asked = request;
    return QJsonObject();
  };
  findSymbols(query, QStringLiteral("coil"), QStringLiteral("my"), 5);
  CHECK(asked.value(QStringLiteral("query")).toString() == QStringLiteral("symbols"));
  CHECK(asked.value(QStringLiteral("text")).toString() == QStringLiteral("coil"));
  CHECK(asked.value(QStringLiteral("libraries")).toArray() == QJsonArray{QStringLiteral("my")});
  CHECK(asked.value(QStringLiteral("limit")).toInt() == 5);
  CHECK(asked.value(QStringLiteral("used")).toArray().at(0).toString() == QStringLiteral("my:n39"));

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
}

// A picture of one line across, 10 mm, about the base point.
QJsonObject linePicture() {
  QJsonArray lines;
  lines.append(QJsonArray{-5.0, 0.0, 5.0, 0.0});
  QJsonArray rect;
  rect.append(QJsonArray{-5.0, -1.0});
  rect.append(QJsonArray{5.0, 1.0});
  return QJsonObject{{QStringLiteral("rect"), rect},
                     {QStringLiteral("draw"), QJsonObject{{QStringLiteral("lines"), lines}}}};
}

void pictureTests() {
  QImage image(100, 60, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::white);
  QPainter painter(&image);
  paintSymbolPicture(painter, QRectF(0.0, 0.0, 100.0, 60.0), linePicture(), Qt::black, Qt::white);
  painter.end();
  // The line in the middle's row, inside the margin; nothing beside it.
  const auto dark = [&image](int x, int y) {
    return qGray(image.pixel(x, y)) < 160 || qGray(image.pixel(x, y - 1)) < 160;
  };
  CHECK(dark(50, 30) && dark(8, 30) && dark(91, 30));
  CHECK(!dark(50, 20) && !dark(50, 40) && !dark(1, 30));
  // Nothing to paint: nothing painted.
  image.fill(Qt::white);
  QPainter empty(&image);
  paintSymbolPicture(empty, QRectF(0.0, 0.0, 100.0, 60.0), QJsonObject(), Qt::black, Qt::white, true);
  empty.end();
  CHECK(!dark(50, 30));
}

void listTests() {
  int pictures = 0;
  SymbolList list([&pictures](const QJsonObject& request) {
    CHECK(request.value(QStringLiteral("query")).toString() == QStringLiteral("symbol_picture"));
    ++pictures;
    return linePicture();
  });
  QJsonArray symbols;
  for (int i = 0; i < 15; ++i) {
    symbols.append(QJsonObject{{QStringLiteral("library"), QStringLiteral("my")},
                               {QStringLiteral("id"), QStringLiteral("s%1").arg(i)},
                               {QStringLiteral("version"), 1},
                               {QStringLiteral("name"), QStringLiteral("Mark %1").arg(i)},
                               {QStringLiteral("group"), i == 0 ? QString() : QStringLiteral("Marks")},
                               {QStringLiteral("size"), i == 1 ? QStringLiteral("paper") : QStringLiteral("true")}});
  }
  list.showSymbols(symbols);
  CHECK(list.count() == 15);
  CHECK(pictures == 0); // the rows first
  CHECK(symbolKey(list.currentSymbol()) == QStringLiteral("my:s0"));
  CHECK(list.names().constFirst() == QStringLiteral("Mark 0"));
  // Without a group its library; Paper Size marked.
  CHECK(list.item(0)->text().endsWith(symbolLibraryTitle(QStringLiteral("my"))));
  CHECK(list.item(1)->text().contains(QStringLiteral("Paper Size")));
  CHECK(!list.item(2)->text().contains(QStringLiteral("Paper Size")));
  list.step(-1);
  CHECK(list.currentRow() == 0);
  list.step(3);
  CHECK(symbolKey(list.currentSymbol()) == QStringLiteral("my:s3"));
  list.step(100);
  CHECK(list.currentRow() == 14);
  QElapsedTimer clock;
  clock.start();
  while (pictures < 15 && clock.elapsed() < 2000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  CHECK(pictures == 15);
  // Listed again (a filter typed): the pictures are kept.
  list.showSymbols(symbols);
  for (int i = 0; i < 10; ++i) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
  }
  CHECK(pictures == 15);
  list.showSymbols(QJsonArray());
  CHECK(list.currentSymbol().isEmpty());
}

} // namespace

int symbolLibraryTests() {
  failures = 0;
  textTests();
  recentTests();
  pictureTests();
  listTests();
  return failures;
}
MITCAD_UNIT_TEST(symbolLibraryTests);
