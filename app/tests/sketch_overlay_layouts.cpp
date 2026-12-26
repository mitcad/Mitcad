// SPDX-License-Identifier: MIT
// The dimensions and constraint symbols the sketch overlay keeps laid out
// (mitcad#6625, sketch/OverlayLayouts.hpp), on a stand-in of the overlay: a
// value and three symbols whose places follow the key as the overlay's
// follow the view and the sketch. A second hit test at the same camera and
// sketch, and the paint after it, lay out nothing; one layout follows each
// change of the camera, the size, the sketch, what is shown, the unit, the
// symbol filter, Show points, the selection and a reveal, and the hit is
// then found at the new place.
#include "UnitTests.hpp"
#include "sketch/OverlayLayouts.hpp"

#include <cstdio>
#include <functional>
#include <memory>
#include <vector>

#include <QPointF>
#include <QRectF>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_overlay_layouts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::sketch;

struct Value {
  QString id;
  QRectF rect;
};
struct Symbol {
  QString id;
  QString type;
  QRectF rect;
};
using Layouts = OverlayLayouts<Value, Symbol>;

// The overlay's part: one value and the symbols of a Horizontal, an Equal
// and a Coincident, beside it.
class Overlay {
public:
  OverlayLayoutKey now; // the view and the sketch as they are
  int madeValues = 0;
  int madeSymbols = 0;

  Overlay()
      : m_layouts(Layouts::Makers{[this] { return values(); },
                                  [this](const std::vector<Value>& around) { return symbols(around); },
                                  [this](const std::vector<Symbol>& all) { return shown(all); }}) {
    now.camera = QStringLiteral("0");
    now.size = QSize(800, 600);
    now.sketch = 1;
    now.showings = 1;
  }

  // As SketchOverlay::hitTest: the values, then the symbols drawn.
  QString hitTest(const QPointF& at) {
    const auto laid = m_layouts.at(now);
    if (now.dimensions) {
      for (const Value& v : laid->dimensions()) {
        if (v.rect.contains(at)) {
          return v.id;
        }
      }
    }
    if (now.constraints || !now.revealed.isEmpty() || !now.stepReveal.empty()) {
      for (const Symbol& s : laid->shownSymbols()) {
        if (s.rect.contains(at)) {
          return s.id;
        }
      }
    }
    return QString();
  }
  OverlayLayoutCounts counts() const { return m_layouts.counts(); }
  std::shared_ptr<Layouts::Layout> laidOut() { return m_layouts.at(now); }

private:
  double shift() const { return now.camera.toDouble() + 100.0 * (now.sketch - 1); }
  std::vector<Value> values() {
    ++madeValues;
    return {{QStringLiteral("k1"), QRectF(100.0 + shift(), 100.0, 40.0, 12.0)}};
  }
  std::vector<Symbol> symbols(const std::vector<Value>& around) {
    ++madeSymbols;
    std::vector<Symbol> all;
    double x = around.front().rect.right() + 10.0;
    for (const QString& type : {QStringLiteral("horizontal"), QStringLiteral("equal"), QStringLiteral("coincident")}) {
      if (now.filter.shows(type)) {
        all.push_back({type, type, QRectF(x, 100.0, 12.0, 12.0)});
        x += 15.0;
      }
    }
    return all;
  }
  std::vector<Symbol> shown(const std::vector<Symbol>& all) const {
    std::vector<Symbol> drawn;
    for (const Symbol& s : all) {
      if (now.constraints || now.revealedIds.contains(s.id) || now.stepReveal.shows(s.id)) {
        drawn.push_back(s);
      }
    }
    return drawn;
  }

  Layouts m_layouts;
};

const QPointF kNothing(5.0, 5.0);

SelectionItem constraintItem(const QString& id) {
  SelectionItem item;
  item.kind = SelectKind::SketchConstraint;
  item.owner = QStringLiteral("F1");
  item.name = id;
  return item;
}

// The hit tests and the paint of one pointer move, and those of the next
// moves at the same camera and sketch.
void movesTest() {
  Overlay overlay;
  CHECK(overlay.counts().dimensions == 0 && overlay.counts().symbols == 0);
  CHECK(overlay.hitTest(kNothing).isEmpty());
  CHECK(overlay.counts().dimensions == 1 && overlay.counts().symbols == 1);
  CHECK(overlay.hitTest(kNothing).isEmpty());
  CHECK(overlay.counts().dimensions == 1 && overlay.counts().symbols == 1);
  for (int move = 0; move < 20; ++move) {
    CHECK(overlay.hitTest(QPointF(105.0 + move, 105.0)) == QStringLiteral("k1"));
    CHECK(overlay.hitTest(QPointF(155.0, 105.0)) == QStringLiteral("horizontal"));
    CHECK(overlay.laidOut()->dimensions().size() == 1); // the paint
    CHECK(overlay.laidOut()->shownSymbols().size() == 3);
  }
  CHECK(overlay.counts().dimensions == 1 && overlay.counts().symbols == 1);
  // The counter counts the work itself.
  CHECK(overlay.madeValues == 1 && overlay.madeSymbols == 1);
}

// One more layout after `change`, for all the hit tests after it.
void changeTest(const char* what, const std::function<void(OverlayLayoutKey&)>& change) {
  Overlay overlay;
  overlay.hitTest(kNothing);
  change(overlay.now);
  overlay.hitTest(kNothing);
  overlay.hitTest(kNothing);
  overlay.laidOut()->shownSymbols();
  const OverlayLayoutCounts counts = overlay.counts();
  if (counts.dimensions != 2 || counts.symbols != 2) {
    std::fprintf(stderr, "after a change of %s: %d layouts of the dimensions, %d of the symbols, 2 of each expected\n",
                 what, counts.dimensions, counts.symbols);
  }
  CHECK(counts.dimensions == 2);
  CHECK(counts.symbols == 2);
  CHECK(overlay.madeValues == 2 && overlay.madeSymbols == 2);
}

void changesTest() {
  using Key = OverlayLayoutKey;
  // The view.
  changeTest("the camera", [](Key& k) { k.camera = QStringLiteral("30"); });
  changeTest("the size", [](Key& k) { k.size = QSize(800, 620); });
  changeTest("the pixel ratio", [](Key& k) { k.pixelRatio = 2.0; });
  // The sketch.
  changeTest("the sketch", [](Key& k) { ++k.sketch; });
  changeTest("the overlay's showings", [](Key& k) { ++k.showings; });
  // What is shown. (Show constraints off is hiddenTest's.)
  changeTest("Show dimensions", [](Key& k) { k.dimensions = false; });
  changeTest("Show points", [](Key& k) { k.points = true; });
  changeTest("the symbol filter", [](Key& k) {
    k.filter.apply({QStringLiteral("equal"), QStringLiteral("horizontal")}, {QStringLiteral("horizontal")}, true);
  });
  changeTest("the filter's projected geometry", [](Key& k) { k.filter.apply({}, {}, false); });
  // The values' texts.
  changeTest("Dimension text", [](Key& k) { k.dimensionText = 1; });
  changeTest("the unit", [](Key& k) { k.lengthScale = 25.4; });
  changeTest("the unit's decimal places", [](Key& k) { k.lengthStyle = NumberStyle(2); });
  changeTest("the angles' decimal places", [](Key& k) { k.angleStyle = NumberStyle(1, true); });
  changeTest("the display of lengths", [](Key& k) { k.lengthDisplay = LengthDisplay::FractionalInches; });
  changeTest("a value dragged", [](Key& k) { k.textOverride = std::make_pair(QStringLiteral("k1"), V2{1.0, 2.0}); });
  // The selection.
  changeTest("the selection", [](Key& k) { k.selection.append(constraintItem(QStringLiteral("k2"))); });
  // A reveal: by the hover, by the step list, by a snap's alignment.
  changeTest("the hover's reveal", [](Key& k) {
    k.revealed = QStringLiteral("c1");
    k.revealedIds = {QStringLiteral("horizontal")};
  });
  changeTest("what the hover reveals", [](Key& k) { k.revealedIds = {QStringLiteral("equal")}; });
  changeTest("the step list's reveal", [](Key& k) { k.stepReveal.hovered = QStringLiteral("horizontal"); });
  changeTest("the step list's selection", [](Key& k) { k.stepReveal.selected << QStringLiteral("horizontal"); });
  changeTest("a snap's alignment", [](Key& k) { k.flashed << QStringLiteral("horizontal"); });
}

// The hit follows what changed, at the first hit test after it.
void placesTest() {
  Overlay overlay;
  CHECK(overlay.hitTest(QPointF(105.0, 105.0)) == QStringLiteral("k1"));
  overlay.now.camera = QStringLiteral("300");
  CHECK(overlay.hitTest(QPointF(105.0, 105.0)).isEmpty());
  CHECK(overlay.hitTest(QPointF(405.0, 105.0)) == QStringLiteral("k1"));
  overlay.now.sketch = 2;
  CHECK(overlay.hitTest(QPointF(505.0, 105.0)) == QStringLiteral("k1"));
  // The filter takes Horizontal out: Equal moves to its place.
  CHECK(overlay.hitTest(QPointF(555.0, 105.0)) == QStringLiteral("horizontal"));
  overlay.now.filter.apply({QStringLiteral("horizontal")}, {}, true);
  CHECK(overlay.hitTest(QPointF(555.0, 105.0)) == QStringLiteral("equal"));
  CHECK(overlay.counts().dimensions == 4);
}

// With Show constraints off no symbol is laid out, until one is revealed.
void hiddenTest() {
  Overlay overlay;
  overlay.now.constraints = false;
  CHECK(overlay.hitTest(QPointF(155.0, 105.0)).isEmpty());
  CHECK(overlay.counts().dimensions == 1 && overlay.counts().symbols == 0);
  overlay.now.revealed = QStringLiteral("c1");
  overlay.now.revealedIds = {QStringLiteral("horizontal")};
  CHECK(overlay.hitTest(QPointF(155.0, 105.0)) == QStringLiteral("horizontal"));
  CHECK(overlay.hitTest(QPointF(170.0, 105.0)).isEmpty()); // Equal stays hidden
  CHECK(overlay.counts().dimensions == 2 && overlay.counts().symbols == 1);
  overlay.now.constraints = true;
  CHECK(overlay.hitTest(QPointF(170.0, 105.0)) == QStringLiteral("equal"));
  CHECK(overlay.counts().dimensions == 3 && overlay.counts().symbols == 2);
}

// A layout held while another one is asked for stays as it was read.
void heldTest() {
  Overlay overlay;
  const auto held = overlay.laidOut();
  const std::vector<Value>& values = held->dimensions();
  overlay.now.camera = QStringLiteral("300");
  CHECK(overlay.laidOut()->dimensions().front().rect.left() == 400.0);
  CHECK(values.front().rect.left() == 100.0);
}

} // namespace

int sketchOverlayLayoutsTests() {
  movesTest();
  changesTest();
  placesTest();
  hiddenTest();
  heldTest();
  return failures;
}

MITCAD_UNIT_TEST(sketchOverlayLayoutsTests);
