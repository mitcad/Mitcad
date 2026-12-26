// SPDX-License-Identifier: MIT
// A drawing view's name where its kind is not told (mitcad#6224), in a
// drawing with Base View 1 whose first model space view has the id 2: its
// problem, warning and out-of-date lines, the error drawn on it and what the
// note dialog says it is on name it Model Space View 1, as its panel does;
// a view of another kind keeps its id as its number. The number itself is
// the model's (model_space_view_name_5591_tests.rs).
#include "UnitTests.hpp"
#include "drawings/ViewName.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(const QString& text, const char* expected, int line) {
  if (text != QString::fromUtf8(expected)) {
    std::fprintf(stderr, "drawing_view_name.cpp:%d: check failed: \"%s\", expected \"%s\"\n", line, qPrintable(text), expected);
    ++failures;
  }
}

#define CHECK_TEXT(text, expected) check((text), (expected), __LINE__)

} // namespace

int drawingViewNameTests() {
  using mitcad::drawings::viewName;
  using mitcad::drawings::viewOutOfDateText;
  using mitcad::drawings::viewProblemText;
  const QJsonArray gone{QStringLiteral("F1.b0")};
  const QJsonObject base{{QStringLiteral("id"), 1}, {QStringLiteral("type"), QStringLiteral("base")},
                         {QStringLiteral("gone"), gone}};
  const QJsonObject first{{QStringLiteral("id"), 2}, {QStringLiteral("type"), QStringLiteral("base")},
                          {QStringLiteral("model_space_number"), 1}, {QStringLiteral("gone"), gone}};
  const QJsonObject second{{QStringLiteral("id"), 3}, {QStringLiteral("type"), QStringLiteral("base")},
                           {QStringLiteral("model_space_number"), 2}};

  // The note dialog's On row and the list of several selected items.
  CHECK_TEXT(viewName(base, 1), "View 1");
  CHECK_TEXT(viewName(first, 2), "Model Space View 1");
  CHECK_TEXT(viewName(second, 3), "Model Space View 2");
  // A view the sheet does not list (gone meanwhile): its id.
  CHECK_TEXT(viewName(QJsonObject(), 4), "View 4");

  // A problem's or a warning's line, and the error drawn on the view; a
  // text with a placeholder of its own stays as it is.
  CHECK_TEXT(viewProblemText(base, 1, QStringLiteral("a body is gone")), "View 1: a body is gone");
  CHECK_TEXT(viewProblemText(first, 2, QStringLiteral("a body is gone")), "Model Space View 1: a body is gone");
  CHECK_TEXT(viewProblemText(second, 3, QStringLiteral("at 50%1")), "Model Space View 2: at 50%1");

  // The out-of-date line, with the marker's own words after the name.
  CHECK_TEXT(viewOutOfDateText(base, 1).section(QStringLiteral(": "), 0, 0), "View 1 out of date");
  CHECK_TEXT(viewOutOfDateText(first, 2).section(QStringLiteral(": "), 0, 0), "Model Space View 1 out of date");
  CHECK_TEXT(viewOutOfDateText(first, 2).section(QStringLiteral(": "), 1),
             qPrintable(mitcad::drawings::staleText(first)));
  return failures;
}

MITCAD_UNIT_TEST(drawingViewNameTests);
