// SPDX-License-Identifier: MIT
// Sanity Check's report window (mitcad#8011): the model's sentences in the
// page are shown translated and escaped again; the window's page keeps its
// words and gives its pictures apart; at a narrow width with large text
// nothing is cut off at the side and a picture is no wider than the window;
// nothing the page names is read; Save… saves the page as it was given.
// Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "cam/CamSanityDialog.hpp"

#include <cstdio>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QFont>
#include <QImage>
#include <QPushButton>
#include <QScrollBar>
#include <QString>
#include <QStringList>
#include <QTextBrowser>
#include <QTextDocument>
#include <QUrl>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_sanity_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kPicture = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"720\" height=\"360\" "
                             "viewBox=\"0 0 720 360\"><rect width=\"720\" height=\"360\" fill=\"#eeeeee\"/></svg>";

QString page() {
  return QStringLiteral("<!DOCTYPE html>\n<html><head><title>Part</title>\n<style>\nbody{margin:1.2cm}\n</style></head>"
                        "<body>\n<h1>Part - Sanity Check</h1>\n"
                        "<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\" width=\"100%\">\n"
                        "<tr><th>Result</th><th>Check</th><th>Operation</th><th>Found</th></tr>\n"
                        "<tr><td>! Look at this</td><td>Same coolant</td><td>Contour 1</td><td>The operations have "
                        "different coolants, none of them more often than the others: Off, Flood.</td></tr></table>\n"
                        "<p><span class=\"said\">Tool 1 &lt;A &amp; B&gt; is gone</span>.</p>\n"
                        "<img src=\"data:image/svg+xml;base64,%1\" alt=\"Top\">\n"
                        "<img src=\"file:///etc/hostname\">\n</body></html>\n")
      .arg(QString::fromLatin1(QByteArray(kPicture).toBase64()));
}

void pageTests() {
  QStringList said;
  const QString shown = mitcad::camSanityPage(page(), [&said](const QString& text) {
    said << text;
    return QStringLiteral("Outil 1 <A & B>");
  });
  CHECK(said == QStringList{QStringLiteral("Tool 1 <A & B> is gone")});
  CHECK(shown.contains(QStringLiteral("<p>Outil 1 &lt;A &amp; B&gt;.</p>")));
  CHECK(!shown.contains(QStringLiteral("class=\"said\"")));
  CHECK(shown.contains(QStringLiteral("data:image/svg+xml;base64,")));

  std::vector<QByteArray> pictures;
  const QString window = mitcad::camSanityWindowPage(shown, pictures);
  CHECK(pictures.size() == 1 && pictures[0] == QByteArray(kPicture));
  CHECK(window.contains(QStringLiteral("<img src=\"mitcad-picture:0\" alt=\"Top\">")));
  CHECK(!window.contains(QStringLiteral("<style>")));
}

void windowTests() {
  int saved = 0;
  mitcad::CamSanityDialog dialog(QStringLiteral("Sanity Check: Setup 1"), page(), [&saved](QWidget*) { ++saved; });
  QTextBrowser* text = dialog.browser();
  CHECK(text != nullptr && text->isReadOnly());
  if (text == nullptr) {
    return;
  }
  QFont large = dialog.font();
  large.setPointSizeF(large.pointSizeF() > 0.0 ? large.pointSizeF() * 1.5 : 15.0);
  dialog.setFont(large);
  text->setFont(large);
  dialog.show();
  // An odd and an even width: a table's rounded columns are a pixel too wide
  // at every other one (W-159).
  for (const int width : {900, 520, 521}) {
    dialog.resize(width, 480);
    QCoreApplication::processEvents();
    CHECK(text->horizontalScrollBar()->maximum() == 0);
    const QImage picture =
        text->document()->resource(QTextDocument::ImageResource, QUrl(QStringLiteral("mitcad-picture:0"))).value<QImage>();
    const double drawn = picture.deviceIndependentSize().width();
    CHECK(drawn > 0.5 * text->viewport()->width() && drawn <= text->viewport()->width() && drawn <= 720.5);
  }
  CHECK(text->toPlainText().contains(QStringLiteral("Contour 1")));
  CHECK(!text->loadResource(QTextDocument::ImageResource, QUrl(QStringLiteral("file:///etc/hostname"))).isValid());

  auto* save = dialog.findChild<QPushButton*>(QStringLiteral("camSanitySave"));
  CHECK(save != nullptr);
  if (save != nullptr) {
    save->click();
    CHECK(saved == 1 && dialog.isVisible());
  }
}

} // namespace

int camSanityDialogTests() {
  pageTests();
  windowTests();
  return failures;
}

MITCAD_UNIT_TEST(camSanityDialogTests);
