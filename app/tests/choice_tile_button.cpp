// SPDX-License-Identifier: MIT
// The command panel's choice tile (mitcad#3104, GitHub mitcad/Mitcad#1093:
// the Material tool's Default (Steel) and its source line were cut in the
// Floating layout), laid out as CommandPanel lays out the Material row: a
// form that wraps long rows, the label Material, the tile with the fx
// button beside it on its line. At the default Floating panel's width, at a
// narrow one where the row goes under its label, and with a larger text
// size: the swatch a line high, the name and the line under it wrapped
// whole (never cut, no word split), the tile as high as they need, the fx
// beside it inside the panel. BUILD's tiles keep their 40 px picture. On
// Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/ChoiceTileButton.hpp"

#include <QColor>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QFont>
#include <QFontMetrics>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QImage>
#include <QLabel>
#include <QPixmap>
#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QVBoxLayout>
#include <QVector>
#include <QWidget>

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& context) {
  if (!condition) {
    std::fprintf(stderr, "choice_tile_button.cpp:%d: check failed: %s (%s)\n", line, expression,
                 context.toUtf8().constData());
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__, context)

// Lays out what changed: until the sizes in the window have stayed the same
// for two passes of its posted layouts, at most a second.
void settle(const QWidget& window) {
  const auto sizes = [&window] {
    QVector<QSize> now{window.size()};
    for (const QWidget* child : window.findChildren<QWidget*>()) {
      now.append(child->size());
    }
    return now;
  };
  QElapsedTimer clock;
  clock.start();
  QVector<QSize> before = sizes();
  int still = 0;
  while (still < 2 && clock.elapsed() < 1000) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    const QVector<QSize> now = sizes();
    still = now == before ? still + 1 : 0;
    before = now;
  }
}

QImage swatch(int size) {
  QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
  image.fill(QColor(150, 160, 170));
  return image;
}

// The widest word of a text in a label's font.
int widestWord(const QLabel* label) {
  int widest = 0;
  for (const QString& word : label->text().split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
    widest = std::max(widest, label->fontMetrics().horizontalAdvance(word));
  }
  return widest;
}

// The command panel's form (CommandPanel.cpp's PanelFormLayout, mitcad#2956):
// no minimum width of its own in the page's column. A plain form's minimum
// is its rows side by side, wider than a narrow page whose rows go under
// their labels; QBoxLayout then asks the form's height at that minimum
// width and lays the rows out at the real one, which cut them in height
// (this test's narrowest case did so before it used the panel's form).
class PanelForm : public QFormLayout {
public:
  QSize minimumSize() const override { return {0, QFormLayout::minimumSize().height()}; }
};

// A command panel's form with the Material row: its label, then the tile
// and the fx button on one line (InputDef::besidePrevious).
struct Panel {
  QWidget window;
  QFormLayout* form = nullptr;
  mitcad::ChoiceTileButton* tile = nullptr;
  QToolButton* fx = nullptr;

  explicit Panel(int imageSize) {
    auto* page = new QVBoxLayout(&window);
    page->setContentsMargins(8, 8, 8, 8);
    form = new PanelForm;
    form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
    form->setRowWrapPolicy(QFormLayout::WrapLongRows);
    form->setVerticalSpacing(8);
    form->setHorizontalSpacing(10);
    page->addLayout(form);
    page->addStretch(1);
    auto* field = new QWidget;
    auto* column = new QVBoxLayout(field);
    column->setContentsMargins(0, 0, 0, 0);
    auto* line = new QWidget;
    auto* box = new QHBoxLayout(line);
    box->setContentsMargins(0, 0, 0, 0);
    box->setSpacing(4);
    tile = new mitcad::ChoiceTileButton([] {}, imageSize);
    fx = new QToolButton;
    fx->setText(QStringLiteral("fx"));
    fx->setFixedSize(30, 26);
    box->addWidget(tile, 1);
    box->addWidget(fx, 0);
    column->addWidget(line);
    form->addRow(QStringLiteral("Material"), field);
  }

  // The panel at `width`, as high as its rows need there.
  void layOut(int width) {
    window.show();
    for (int pass = 0; pass < 3; ++pass) {
      settle(window);
      const int height = window.layout()->totalHeightForWidth(width);
      window.setFixedSize(width, std::max(height, window.layout()->totalMinimumSize().height()));
    }
    settle(window);
  }
};

QString rectText(const QRect& r) {
  return QStringLiteral("%1,%2 %3x%4").arg(r.x()).arg(r.y()).arg(r.width()).arg(r.height());
}

QString sizeText(const QSize& s) { return QStringLiteral("%1x%2").arg(s.width()).arg(s.height()); }

// What the panel's layouts gave the row and what its widgets ask for, when
// a check of it failed: where the height the tile gets parts from the
// height it needs at its width.
void dump(const Panel& panel, const QString& context) {
  const mitcad::ChoiceTileButton* tile = panel.tile;
  QWidget* line = tile->parentWidget();
  QWidget* field = line != nullptr ? line->parentWidget() : nullptr;
  QWidget* label = field != nullptr ? panel.form->labelForField(field) : nullptr;
  QStringList out;
  out << QStringLiteral("window %1, page hfw %2, page min %3")
             .arg(sizeText(panel.window.size()))
             .arg(panel.window.layout()->totalHeightForWidth(panel.window.width()))
             .arg(sizeText(panel.window.layout()->totalMinimumSize()));
  out << QStringLiteral("form %1, form hfw %2, form min %3")
             .arg(rectText(panel.form->geometry()))
             .arg(panel.form->heightForWidth(panel.form->geometry().width()))
             .arg(sizeText(panel.form->minimumSize()));
  if (label != nullptr) {
    out << QStringLiteral("label %1 hint %2").arg(rectText(label->geometry()), sizeText(label->sizeHint()));
  }
  for (QWidget* widget : {field, line}) {
    if (widget != nullptr) {
      out << QStringLiteral("%1 %2 min %3 hint %4 hfw %5 layout hfw %6")
                 .arg(widget == field ? QStringLiteral("field") : QStringLiteral("line"), rectText(widget->geometry()),
                      sizeText(widget->minimumSizeHint()), sizeText(widget->sizeHint()))
                 .arg(widget->heightForWidth(widget->width()))
                 .arg(widget->layout()->totalHeightForWidth(widget->width()));
    }
  }
  out << QStringLiteral("tile %1 min %2 hint %3 hfw %4 layout hfw %5 layout min %6 minimumSize %7")
             .arg(rectText(tile->geometry()), sizeText(tile->minimumSizeHint()), sizeText(tile->sizeHint()))
             .arg(tile->heightForWidth(tile->width()))
             .arg(tile->layout()->totalHeightForWidth(tile->width()))
             .arg(sizeText(tile->layout()->totalMinimumSize()), sizeText(tile->minimumSize()));
  for (const QLabel* text : {tile->titleLabel(), tile->detailLabel()}) {
    out << QStringLiteral("'%1' %2 hfw %3 min %4 hint %5 minimumSize %6 font %7")
               .arg(text->text(), rectText(text->geometry()))
               .arg(text->heightForWidth(text->width()))
               .arg(sizeText(text->minimumSizeHint()), sizeText(text->sizeHint()), sizeText(text->minimumSize()))
               .arg(text->font().pointSizeF());
  }
  out << QStringLiteral("image %1, fx %2")
             .arg(rectText(tile->imageLabel()->geometry()), rectText(panel.fx->geometry()));
  for (const QString& text : out) {
    std::fprintf(stderr, "choice_tile_button.cpp: %s: %s\n", context.toUtf8().constData(), text.toUtf8().constData());
  }
}

// The tile in the panel shown whole: its texts each as high as they wrap
// to at their width, no word wider than its label, inside the tile; the
// tile as high as it needs; the fx beside it inside the panel.
void checkWholeChecks(const Panel& panel, const QString& context) {
  const mitcad::ChoiceTileButton* tile = panel.tile;
  const QLabel* title = tile->titleLabel();
  const QLabel* detail = tile->detailLabel();
  CHECK(title->isVisible());
  CHECK(title->heightForWidth(title->width()) <= title->height());
  CHECK(widestWord(title) <= title->width());
  CHECK(tile->rect().contains(title->geometry()));
  if (!detail->text().isEmpty()) {
    CHECK(detail->isVisible());
    CHECK(detail->heightForWidth(detail->width()) <= detail->height());
    CHECK(widestWord(detail) <= detail->width());
    CHECK(tile->rect().contains(detail->geometry()));
    CHECK(title->geometry().bottom() < detail->geometry().top());
  }
  CHECK(tile->heightForWidth(tile->width()) <= tile->height());
  CHECK(tile->rect().contains(tile->imageLabel()->geometry()));
  const QRect tileAt(tile->mapTo(&panel.window, QPoint(0, 0)), tile->size());
  const QRect fxAt(panel.fx->mapTo(&panel.window, QPoint(0, 0)), panel.fx->size());
  CHECK(panel.fx->isVisible());
  CHECK(panel.fx->width() == 30);
  CHECK(tileAt.right() < fxAt.left());
  CHECK(fxAt.right() < panel.window.width());
  CHECK(tileAt.left() >= 0);
}

void checkWhole(const Panel& panel, const QString& context) {
  const int before = failures;
  checkWholeChecks(panel, context);
  if (failures != before) {
    dump(panel, context);
  }
}

} // namespace

int choiceTileButtonTests() {
  using namespace mitcad;
  failures = 0;
  QString context = QStringLiteral("sizes");

  // BUILD's tiles: the component's picture as before.
  {
    ChoiceTileButton part([] {});
    CHECK(part.imageSize() == 40);
    CHECK(part.imageLabel()->size() == QSize(40, 40));
    part.setTile(swatch(64), QStringLiteral("M6 hex nut"), QStringLiteral("ISO 4032"));
    CHECK(part.imageLabel()->pixmap().deviceIndependentSize().toSize() == QSize(40, 40));
  }

  // The Material tool: Default (Steel) and its line at the default Floating
  // panel's width (300 px, the card's margins off), then a library's
  // material with a long name at a narrow width and at 175 % text.
  struct Case {
    const char* name;
    QString title;
    QString detail;
    int width;
    double textScale;
  };
  const QVector<Case> cases = {
      {"default floating", QStringLiteral("Default (Steel)"), QStringLiteral("No material of its own"), 284, 1.0},
      {"default docked", QStringLiteral("Default (Steel)"), QStringLiteral("No material of its own"), 300, 1.0},
      {"default narrow", QStringLiteral("Default (Steel)"), QStringLiteral("No material of its own"), 0, 1.0},
      {"default 175%", QStringLiteral("Default (Steel)"), QStringLiteral("No material of its own"), 284, 1.75},
      {"named 175%", QStringLiteral("Polyethylene Terephthalate Glycol-modified"),
       QStringLiteral("This project's library"), 284, 1.75},
      {"named narrow 175%", QStringLiteral("Polyethylene Terephthalate Glycol-modified"),
       QStringLiteral("This project's library"), 0, 1.75},
  };
  for (const Case& c : cases) {
    context = QString::fromLatin1(c.name);
    Panel panel(ChoiceTileButton::kSwatchImageSize);
    QFont font = panel.window.font();
    if (font.pointSizeF() > 0.0) {
      font.setPointSizeF(font.pointSizeF() * c.textScale);
    } else if (font.pixelSize() > 0) {
      font.setPixelSize(static_cast<int>(font.pixelSize() * c.textScale));
    }
    panel.window.setFont(font);
    CHECK(panel.tile->setTile(swatch(24), c.title, c.detail));
    settle(panel.window);
    // Never narrower than the row's least width (the tile's longest word
    // beside its swatch, the fx beside it): a narrow case is that width.
    const int narrowest = 16 + panel.tile->minimumSizeHint().width() + 4 + 30;
    const int width = c.width > 0 ? std::max(c.width, narrowest) : narrowest;
    panel.layOut(width);
    CHECK(panel.window.width() == width);
    CHECK(panel.tile->imageLabel()->size() == QSize(24, 24));
    // The line under the name follows the panel's font: 0.85 of it.
    const QFont small = panel.tile->detailLabel()->font();
    if (font.pointSizeF() > 0.0) {
      CHECK(std::abs(small.pointSizeF() - font.pointSizeF() * 0.85) < 0.01);
    }
    checkWhole(panel, context);
    // Wrapped names make the tile higher, never cut it.
    const int lines = panel.tile->titleLabel()->height() / panel.tile->titleLabel()->fontMetrics().lineSpacing();
    if (lines > 1) {
      CHECK(panel.tile->height() > 24 + 8);
    }
  }

  // The same tile again is no change; another text is.
  {
    context = QStringLiteral("changes");
    ChoiceTileButton tile([] {}, ChoiceTileButton::kSwatchImageSize);
    const QImage image = swatch(24);
    CHECK(tile.setTile(image, QStringLiteral("Steel"), QString()));
    CHECK(!tile.setTile(image, QStringLiteral("Steel"), QString()));
    CHECK(tile.setTile(image, QStringLiteral("Aluminium"), QStringLiteral("Built-in")));
    CHECK(tile.detailLabel()->isVisibleTo(&tile));
    CHECK(tile.setTile(image, QStringLiteral("Aluminium"), QString()));
    CHECK(!tile.detailLabel()->isVisibleTo(&tile));
  }

  // A narrower panel puts the tile under its label rather than squeezing a
  // word of the name: the row's least width holds its longest word.
  {
    context = QStringLiteral("least width");
    ChoiceTileButton tile([] {}, ChoiceTileButton::kSwatchImageSize);
    tile.setTile(swatch(24), QStringLiteral("Polyethylene Terephthalate"), QStringLiteral("Built-in"));
    const int longest = tile.titleLabel()->fontMetrics().horizontalAdvance(QStringLiteral("Terephthalate"));
    CHECK(tile.minimumSizeHint().width() >= longest + 24);
    CHECK(tile.hasHeightForWidth());
    CHECK(tile.heightForWidth(tile.minimumSizeHint().width()) >= tile.heightForWidth(4 * longest));
  }
  return failures;
}
MITCAD_UNIT_TEST(choiceTileButtonTests);
