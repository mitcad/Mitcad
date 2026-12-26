// SPDX-License-Identifier: MIT
// A bent board's shape on its Browser row: the snapshot's reading of the
// `board_states` query, the badge's words and tooltips, and a BrowserPanel's
// rows in the Docked, the Floating Card and the Floating Rows layout: Bent
// and Flat after the names of the boards the query lists, their words seen
// on their pills, none on another body, a click on one told to the window
// once (also for a double-click) without selecting the row, and a rebuild
// with the other shape shown at once; a narrow Browser with text and
// icons at 200 %, where the badge gives way to the name; and the width where
// it does, the same for both words. That width is looked for on the panel,
// not written here: it follows the font, which differs by platform (Qt's
// offscreen platform on Windows has only the drawings' narrow lettering).
#include "UnitTests.hpp"
#include "browser/BrowserBoard.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Command.hpp"
#include "framework/UiSizes.hpp"

#include <algorithm>
#include <cstdio>
#include <memory>

#include <QApplication>
#include <QColor>
#include <QCoreApplication>
#include <QFont>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_board_badge.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonArray states(const QString& first) {
  return {QJsonObject{{QStringLiteral("body"), QStringLiteral("F1.b0")},
                      {QStringLiteral("shape"), first},
                      {QStringLiteral("last_switch"), QJsonValue::Null}},
          QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                      {QStringLiteral("shape"), QStringLiteral("flat")},
                      {QStringLiteral("last_switch"), QStringLiteral("F9")}}};
}

// A model that answers the `board_states` query alone.
class BoardsModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    return query.value(QStringLiteral("query")).toString() == QStringLiteral("board_states")
               ? QJsonValue(states(QStringLiteral("bent")))
               : QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

void snapshotTests() {
  const DocumentSnapshot snapshot = DocumentSnapshot::read(BoardsModel());
  CHECK(snapshot.boardShape(QStringLiteral("F1.b0")) == QStringLiteral("bent"));
  CHECK(snapshot.boardShape(QStringLiteral("F2.b0")) == QStringLiteral("flat"));
  CHECK(snapshot.boardShape(QStringLiteral("F3.b0")).isEmpty());
  CHECK(featureIcon(QStringLiteral("flatten_board")) == QStringLiteral("flatten_board"));
  CHECK(featureIcon(QStringLiteral("bend_again")) == QStringLiteral("bend_again"));
}

void wordsTests() {
  CHECK(browserBoardText(QStringLiteral("flat")) == QStringLiteral("Flat"));
  CHECK(browserBoardText(QStringLiteral("bent")) == QStringLiteral("Bent"));
  CHECK(browserBoardText(QString()).isEmpty());
  CHECK(browserBoardTip(QStringLiteral("bent")) == QStringLiteral("Bent. Click to flatten the board"));
  CHECK(browserBoardTip(QStringLiteral("flat")) == QStringLiteral("Flat. Click to bend the board again"));
  CHECK(browserBoardTip(QString()).isEmpty());
}

// Three bodies of the root: Shelf (`first`), Side (flat) and Block, which is
// no board.
DocumentSnapshot design(const QString& first) {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  int number = 0;
  for (const QString& name : {QStringLiteral("Shelf"), QStringLiteral("Side"), QStringLiteral("Block")}) {
    DocumentSnapshot::Body body;
    body.uid = QStringLiteral("F%1.b0").arg(++number);
    body.name = name;
    body.component = root.uid;
    root.bodies << body.uid;
    snapshot.bodies.insert(body.uid, body);
  }
  snapshot.components.append(root);
  snapshot.activeComponent = root.uid;
  snapshot.boardStates = states(first);
  return snapshot;
}

void send(QTreeWidget* tree, QEvent::Type type, const QPoint& at) {
  QWidget* viewport = tree->viewport();
  const Qt::MouseButtons held =
      type == QEvent::MouseButtonRelease ? Qt::MouseButtons() : Qt::MouseButtons(Qt::LeftButton);
  QMouseEvent event(type, QPointF(at), QPointF(viewport->mapToGlobal(at)), Qt::LeftButton, held, Qt::NoModifier);
  QCoreApplication::sendEvent(viewport, &event);
  QCoreApplication::processEvents();
}

// The lightest and the darkest pixel in the badge: its word is seen where
// they are well apart.
int spread(QTreeWidget* tree, const QRect& badge) {
  const QImage image = tree->viewport()->grab().toImage();
  const qreal ratio = image.devicePixelRatio();
  const QRect inside = badge.adjusted(3, 2, -3, -2);
  int lightest = 0;
  int darkest = 255;
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      const int lightness = QColor(image.pixel(qRound(x * ratio), qRound(y * ratio))).lightness();
      lightest = std::max(lightest, lightness);
      darkest = std::min(darkest, lightness);
    }
  }
  return lightest - darkest;
}

void panelTests(ChromeStyle style, bool rows) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    const QString shelf = QStringLiteral("Root/Bodies/Shelf");
    const QString side = QStringLiteral("Root/Bodies/Side");
    BrowserPanel panel;
    panel.resize(420, 640);
    panel.setRowsBackground(rows);
    panel.rebuild(design(QStringLiteral("bent")), false);
    panel.show();
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      setChromeStyle(was);
      return;
    }
    tree->expandAll();
    QCoreApplication::processEvents();

    for (const QString& path : {shelf, side}) {
      const BrowserPanel::RowPlaces places = panel.rowPlaces(path);
      CHECK(!places.board.isEmpty());
      CHECK(places.board.left() > places.name.right());
      CHECK(places.policy.isEmpty());
      CHECK(!places.board.isEmpty() && spread(tree, places.board) >= 100);
    }
    CHECK(!panel.rowPlaces(QStringLiteral("Root/Bodies/Block")).name.isEmpty());
    CHECK(panel.rowPlaces(QStringLiteral("Root/Bodies/Block")).board.isEmpty());

    QStringList clicked;
    QObject::connect(&panel, &BrowserPanel::boardShapeClicked, &panel,
                     [&clicked](const BrowserNode& node) { clicked << node.uid + QLatin1Char(' ') + node.boardShape; });
    const QPoint at = panel.rowPlaces(shelf).board.center();
    send(tree, QEvent::MouseButtonPress, at);
    send(tree, QEvent::MouseButtonRelease, at);
    CHECK(clicked == QStringList{QStringLiteral("F1.b0 bent")});
    send(tree, QEvent::MouseButtonDblClick, at);
    send(tree, QEvent::MouseButtonRelease, at);
    CHECK(clicked.size() == 1);
    CHECK(tree->selectedItems().isEmpty());

    // The other shape (a switch, Undo) at the next rebuild.
    const auto described = [tree] {
      const QList<QTreeWidgetItem*> found =
          tree->findItems(QStringLiteral("Shelf"), Qt::MatchExactly | Qt::MatchRecursive);
      return found.isEmpty() ? QString() : found.first()->data(0, Qt::AccessibleDescriptionRole).toString();
    };
    CHECK(described() == QStringLiteral("Bent"));
    panel.rebuild(design(QStringLiteral("flat")), false);
    QCoreApplication::processEvents();
    CHECK(described() == QStringLiteral("Flat"));
    CHECK(!panel.rowPlaces(shelf).board.isEmpty());
  }
  setChromeStyle(was);
}

// A panel's place for the row `path` at a width.
BrowserPanel::RowPlaces placesAt(BrowserPanel& panel, const QString& path, int width) {
  panel.resize(width, 640);
  QCoreApplication::processEvents();
  return panel.rowPlaces(path);
}

// The widest panel, narrower than `wide`, whose row `path` has no board
// badge: one pixel more and it is there. 0 when the badge is not there at
// `wide`, or still there at the panel's least width.
int widestWithoutBadge(BrowserPanel& panel, const QString& path, int wide) {
  int without = panel.minimumWidth();
  int with = wide;
  if (placesAt(panel, path, with).board.isEmpty() || !placesAt(panel, path, without).board.isEmpty()) {
    std::fprintf(stderr, "browser_board_badge.cpp: the badge is not there at %d px or still there at %d px\n", with,
                 without);
    return 0;
  }
  while (with - without > 1) {
    const int middle = (with + without) / 2;
    (placesAt(panel, path, middle).board.isEmpty() ? without : with) = middle;
  }
  return without;
}

// With text and icons at 200 % the badge gives way to the name while the
// Browser is narrow, also on the selected row: no badge and nothing to click
// where it would be; the row still says its shape in its tooltip and to a
// screen reader. It gives way only where its room ends. Wide again, the badge
// is back.
void narrowTests(ChromeStyle style, bool rows) {
  namespace detail = mitcad::ui_sizes_detail;
  const ChromeStyle was = chromeStyle();
  const int text = detail::textPercent;
  const int icon = detail::iconPercent;
  const QFont font = QApplication::font();
  setChromeStyle(style);
  detail::textPercent = 200;
  detail::iconPercent = 200;
  QFont large = font;
  large.setPointSizeF(font.pointSizeF() * 2);
  QApplication::setFont(large);
  {
    const QString shelf = QStringLiteral("Root/Bodies/Shelf");
    BrowserPanel panel;
    panel.resize(700, 640);
    panel.setRowsBackground(rows);
    panel.rebuild(design(QStringLiteral("bent")), false);
    panel.show();
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree != nullptr) {
      tree->expandAll();
      QCoreApplication::processEvents();
      QStringList clicked;
      QObject::connect(&panel, &BrowserPanel::boardShapeClicked, &panel,
                       [&clicked](const BrowserNode& node) { clicked << node.uid; });
      const QTreeWidgetItem* row =
          tree->findItems(QStringLiteral("Shelf"), Qt::MatchExactly | Qt::MatchRecursive).value(0);
      CHECK(row != nullptr);
      // One pixel wider than where it gives way, the badge stands beside the
      // whole name and ends less than its own width before the row's end.
      const int widest = widestWithoutBadge(panel, shelf, 700);
      CHECK(widest > 0);
      const BrowserPanel::RowPlaces fits = placesAt(panel, shelf, widest + 1);
      CHECK(!fits.elided);
      CHECK(!fits.board.isEmpty());
      CHECK(tree->viewport()->width() - fits.board.right() < fits.board.width());
      // Half a badge narrower: the whole name fits, in the selected row's
      // semibold too, and the badge does not.
      const int width = widest - fits.board.width() / 2;
      panel.resize(width, 640);
      QCoreApplication::processEvents();
      for (const bool selected : {false, true}) {
        if (selected) {
          tree->setCurrentItem(const_cast<QTreeWidgetItem*>(row));
          QCoreApplication::processEvents();
        }
        const BrowserPanel::RowPlaces places = panel.rowPlaces(shelf);
        if (places.elided || !places.board.isEmpty()) {
          std::fprintf(stderr, "browser_board_badge.cpp: %d px%s: name %d px wide%s, badge %d px\n", width,
                       selected ? ", selected" : "", places.name.width(), places.elided ? " (cut short)" : "",
                       places.board.isEmpty() ? 0 : places.board.width());
        }
        CHECK(!places.elided);
        CHECK(places.board.isEmpty());
        const QPoint beside(places.name.right() + 16, places.name.center().y());
        send(tree, QEvent::MouseButtonPress, beside);
        send(tree, QEvent::MouseButtonRelease, beside);
        CHECK(clicked.isEmpty());
      }
      CHECK(row != nullptr && row->toolTip(0).contains(QStringLiteral("Bent")));
      CHECK(row != nullptr && row->data(0, Qt::AccessibleDescriptionRole).toString() == QStringLiteral("Bent"));

      // Narrower still, where even the badge's room is not all there, until
      // little of the name is left: it is cut short within the row.
      for (int narrower = width; narrower >= width - fits.name.width(); narrower -= 10) {
        const BrowserPanel::RowPlaces cut = placesAt(panel, shelf, narrower);
        if (cut.name.right() >= tree->viewport()->width()) {
          std::fprintf(stderr, "browser_board_badge.cpp: %d px: the name ends at %d of %d\n", narrower,
                       cut.name.right(), tree->viewport()->width());
        }
        CHECK(cut.name.right() < tree->viewport()->width());
        CHECK(cut.board.isEmpty());
      }

      panel.resize(700, 640);
      QCoreApplication::processEvents();
      CHECK(!panel.rowPlaces(shelf).elided);
      CHECK(!panel.rowPlaces(shelf).board.isEmpty());
    }
  }
  QApplication::setFont(font);
  detail::textPercent = text;
  detail::iconPercent = icon;
  setChromeStyle(was);
}

// The badge has room at the same widths for either word, though Bent is the
// wider one: a click at the narrowest of them, where Flat alone would fit
// for a few pixels more, leaves the badge under the pointer.
void eitherWordTests(ChromeStyle style, bool rows) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    const QString shelf = QStringLiteral("Root/Bodies/Shelf");
    BrowserPanel flat;
    BrowserPanel bent;
    for (BrowserPanel* panel : {&flat, &bent}) {
      panel->resize(420, 640);
      panel->setRowsBackground(rows);
      panel->rebuild(design(panel == &flat ? QStringLiteral("flat") : QStringLiteral("bent")), false);
      panel->show();
      if (auto* tree = panel->findChild<QTreeWidget*>()) {
        tree->expandAll();
      }
    }
    QCoreApplication::processEvents();
    CHECK(flat.rowPlaces(shelf).board.width() < bent.rowPlaces(shelf).board.width());
    // Every width near the one where Bent gives way: farther from it than the
    // two words' widths differ.
    const int differ = bent.rowPlaces(shelf).board.width() - flat.rowPlaces(shelf).board.width();
    const int widest = widestWithoutBadge(bent, shelf, 420);
    CHECK(widest > 0);
    int narrowest = 0;
    int without = 0;
    for (int width = widest + differ + 10; width >= widest - differ - 10; --width) {
      const QRect flatBadge = placesAt(flat, shelf, width).board;
      const QRect bentBadge = placesAt(bent, shelf, width).board;
      if (flatBadge.isEmpty() != bentBadge.isEmpty()) {
        std::fprintf(stderr, "browser_board_badge.cpp: %d px: Flat %s, Bent %s\n", width,
                     flatBadge.isEmpty() ? "gone" : "shown", bentBadge.isEmpty() ? "gone" : "shown");
      }
      CHECK(flatBadge.isEmpty() == bentBadge.isEmpty());
      if (flatBadge.isEmpty()) {
        ++without;
      } else {
        narrowest = width;
        CHECK(bentBadge.contains(flatBadge.center()));
        CHECK(flatBadge.contains(bentBadge.center()));
      }
    }
    CHECK(narrowest == widest + 1);
    CHECK(without > 0);
  }
  setChromeStyle(was);
}

} // namespace

int browserBoardBadgeFailures() {
  failures = 0;
  snapshotTests();
  wordsTests();
  panelTests(ChromeStyle::Docked, false);
  panelTests(ChromeStyle::Floating, false);
  panelTests(ChromeStyle::Floating, true);
  narrowTests(ChromeStyle::Docked, false);
  narrowTests(ChromeStyle::Floating, false);
  narrowTests(ChromeStyle::Floating, true);
  eitherWordTests(ChromeStyle::Docked, false);
  eitherWordTests(ChromeStyle::Floating, false);
  eitherWordTests(ChromeStyle::Floating, true);
  return failures;
}

MITCAD_UNIT_TEST(browserBoardBadgeFailures);
