// SPDX-License-Identifier: MIT
// How many elements a mesh has or will have, in words (mitcad#6951,
// simulate/MeshCountText.hpp): each text one whole sentence of the catalogues
// with its count in Qt's plural forms.
#include "UnitTests.hpp"
#include "simulate/MeshCountText.hpp"
#include "simulate/MeshingText.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QList>
#include <QLocale>
#include <QString>
#include <QTranslator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mesh_count_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// Notes what is looked up, and has two forms of one sentence, as a language
// with its own forms and order.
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
    if (text == QStringLiteral("%1 is meshed: %Ln element(s). Solve uses this mesh.")) {
      return n == 1 ? QStringLiteral("one (%Ln) in %1") : QStringLiteral("many (%Ln) in %1");
    }
    return QString();
  }
};

} // namespace

int meshCountTextTests() {
  failures = 0;
  using mitcad::simulate::aboutCount;
  using mitcad::simulate::meshedText;
  using mitcad::simulate::meshEstimateText;
  const QString bar = QStringLiteral("Bar");

  // No catalogue is installed here: the counts show the source's words. The
  // estimate is rounded to two digits and grouped.
  const QString about = QLocale().toString(1900);
  CHECK(meshEstimateText(1912.0, false, false) == QStringLiteral("About %1 element(s)").arg(about));
  CHECK(meshEstimateText(1912.0, true, false) == QStringLiteral("More than %1 element(s)").arg(about));
  CHECK(meshEstimateText(1912.0, false, true) == QStringLiteral("About %1 element(s) in the first mesh").arg(about));
  CHECK(meshEstimateText(1912.0, true, true) == QStringLiteral("More than %1 element(s) in the first mesh").arg(about));
  // The same rounding as the meshing's status line has.
  for (const double count : {1.0, 7.0, 42.0, 96.0, 104.0, 995.0, 12345.0, 971400.0, 1234567.0}) {
    CHECK(meshEstimateText(count, false, false) == QStringLiteral("About %1 element(s)").arg(aboutCount(count)));
  }
  // More than Qt's plural forms can count: still true.
  CHECK(meshEstimateText(7.0e9, false, false) ==
        QStringLiteral("More than %1 element(s)").arg(QLocale().toString(2000000000)));

  // The mesh made, its count as it is.
  CHECK(meshedText(bar, 1912) ==
        QStringLiteral("Bar is meshed: %1 element(s). Solve uses this mesh.").arg(QLocale().toString(1912)));
  // A name with a placeholder's look stays as it is.
  CHECK(meshedText(QStringLiteral("%n %1"), 12) ==
        QStringLiteral("%n %1") + QStringLiteral(" is meshed: 12 element(s). Solve uses this mesh."));

  // Every text is one lookup of one sentence, with its count for the plural
  // form.
  Language language;
  CHECK(QCoreApplication::installTranslator(&language));
  const auto once = [&language](int count) {
    CHECK(language.asked.size() == 1);
    if (language.asked.size() == 1) {
      CHECK(language.asked.first().count == count);
      CHECK(language.asked.first().source.contains(QStringLiteral("%Ln element(s)")));
    }
    language.asked.clear();
  };
  language.asked.clear();
  for (const bool least : {false, true}) {
    for (const bool first : {false, true}) {
      CHECK(!meshEstimateText(1912.0, least, first).isEmpty());
      once(1900);
    }
  }
  CHECK(meshedText(bar, 1) == QStringLiteral("one (1) in Bar"));
  once(1);
  CHECK(meshedText(bar, 1912) == QStringLiteral("many (%1) in Bar").arg(QLocale().toString(1912)));
  once(1912);
  QCoreApplication::removeTranslator(&language);
  return failures;
}

MITCAD_UNIT_TEST(meshCountTextTests);
