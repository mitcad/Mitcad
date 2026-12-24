// SPDX-License-Identifier: MIT
// The manufacturing services of Send to a manufacturing service
// (mitcad#2043, files/ManufacturingServices.hpp): each entry whole, so that
// a further service is an entry and its place in the default layout and
// nothing else, and the two there are as their quote pages want them.
#include "UnitTests.hpp"
#include "files/ManufacturingServices.hpp"

#include <cstdio>

#include <QFile>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QUrl>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "manufacturing_services.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ManufacturingService;

void everyEntryIsWhole() {
  QFile layout(QStringLiteral(":/layout/default.json"));
  CHECK(layout.open(QIODevice::ReadOnly));
  const QString placed = QString::fromUtf8(layout.readAll());
  const QStringList known{QStringLiteral("step"), QStringLiteral("pdf"), QStringLiteral("dxf")};
  QSet<QString> ids;
  QSet<QString> names;
  for (const ManufacturingService& service : mitcad::manufacturingServices()) {
    const QString id = QString::fromLatin1(service.command);
    CHECK(!ids.contains(id));
    ids.insert(id);
    CHECK(mitcad::manufacturingServiceOf(id) == &service);
    // On a tab of the default layout, not only in the command search.
    CHECK(placed.contains(QLatin1Char('"') + id + QLatin1Char('"')));
    // Two services never read the same in the command search; both ask for
    // a file first, so the names end with an ellipsis.
    const QString name = service.displayName();
    CHECK(name.endsWith(QChar(0x2026)) && !names.contains(name));
    names.insert(name);
    CHECK(!service.displayTooltip().isEmpty());
    CHECK(!QString::fromLatin1(service.company).isEmpty());
    const QUrl page(QString::fromLatin1(service.quoteUrl), QUrl::StrictMode);
    CHECK(page.isValid() && page.scheme() == QStringLiteral("https") && !page.host().isEmpty());
    const QStringList formats = service.formatList();
    CHECK(formats.contains(QStringLiteral("step")));
    for (const QString& format : formats) {
      CHECK(known.contains(format));
    }
    CHECK(service.maxBytes > 0);
  }
  CHECK(mitcad::manufacturingServiceOf(QStringLiteral("make.cam_setup")) == nullptr);
}

void theQuotePages() {
  const ManufacturingService* machining = mitcad::manufacturingServiceOf(QStringLiteral("make.send_to_jlccnc"));
  const ManufacturingService* sheet = mitcad::manufacturingServiceOf(QStringLiteral("sheet.send_to_jlccnc"));
  CHECK(machining != nullptr && sheet != nullptr);
  if (machining == nullptr || sheet == nullptr) {
    return;
  }
  CHECK(machining->processKey() == QStringLiteral("machining"));
  CHECK(QLatin1String(machining->quoteUrl) == QLatin1String("https://jlccnc.com/cnc-machining-quote"));
  CHECK(machining->maxBytes == 100000000);
  CHECK(sheet->processKey() == QStringLiteral("sheet_metal"));
  CHECK(QLatin1String(sheet->quoteUrl) == QLatin1String("https://jlccnc.com/sheet-metal-quote"));
  // The Flat Pattern goes with a sheet.
  CHECK(sheet->formatList().contains(QStringLiteral("dxf")));
}

} // namespace

int manufacturingServicesTests() {
  everyEntryIsWhole();
  theQuotePages();
  return failures;
}
MITCAD_UNIT_TEST(manufacturingServicesTests);
