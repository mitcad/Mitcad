// SPDX-License-Identifier: MIT
// Icons that told different actions apart only by their names (mitcad#3342,
// GitHub mitcad/Mitcad#1123). The sketch's Project, Project Again, Clean Up
// Projections and Clean Up Stale Projections drew the top bar's project
// symbol; each now has its own drawing (sketch/ProjectionIcons.hpp), and
// with the colours muted (the disabled drawing, one colour) their outlines
// stay apart from one another and from the project symbol at the sizes they
// are shown: the rows', menus' and Sketch Palette's 16, the timeline's 24
// and the Floating toolbar's 30 with the thin outline, on both themes. The
// other collisions the review found have drawings of their own as well, and
// so have the ones it noted for a later look (mitcad#3440). The Envelope's
// dashed hull reads as one closed outline at 16 (mitcad#5939).
#include "UnitTests.hpp"
#include "framework/Icons.hpp"
#include "sketch/ProjectionIcons.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <iterator>
#include <vector>

#include <QFile>
#include <QIcon>
#include <QImage>
#include <QPainter>
#include <QPixmap>
#include <QRegularExpression>
#include <QSize>
#include <QString>
#include <QSvgRenderer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "distinct_icons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The projection commands' icons, in the Sketch Palette's and the menus' order.
const char* const kProjectionIcons[] = {projectionicons::kProject, projectionicons::kProjectAgain,
                                        projectionicons::kCleanUpProjections,
                                        projectionicons::kCleanUpStaleProjections};

// The project symbol: the top bar's project indicator for a project on this
// computer, and the project lists of MitCad Cloud's dialogs.
const char* const kProjectSymbol = "project";

// The pairs that shared one icon before the review, each now told apart: the
// icon the command had (another command's) and the one it has.
struct Pair {
  const char* before;
  const char* now;
};
const Pair kCorrected[] = {
    {"project", "open-read-only"},       // Open Read-Only…
    {"macro-record", "macro-stop"},      // Stop Recording
    {"redo", "repeat"},                  // Repeat
    {"open", "run-script"},              // Run Script…
    {"sketch", "sketches-through"},      // Sketches Through Bodies
    {"select", "show-unconstrained"},    // Show Unconstrained
    {"insert-dxf", "insert-points"},     // Insert Points
    {"measure", "attach-diagnostics"},   // Diagnostics…
    {"settings", "print-process"},       // Process Note
    {"settings", "assistant-other"},     // Connect AI Assistant…
    {"assistant-chat", "assistant-other"}, // Connect AI Assistant on the Start page
    // The shared icons the review noted for a later look (mitcad#3440).
    {"measure", "annotations"},            // Annotations… (beside Measure in the Browser's menu)
    {"component", "design-policy"},        // Design Policy…
    {"orientation-cube", "orthographic"},  // Orthographic
    {"perspective", "orthographic"},       // Orthographic beside Perspective in the Camera menu
    {"orientation-cube", "reorient-design"}, // Reorient Design…
    {"parameters", "property-sets"},       // Property Sets…
    {"properties", "design-properties"},   // Design Properties…
    {"insert-dxf", "insert-svg"},          // Insert SVG
    {"import", "insert-svg"},              // Insert SVG in the sketch's step list
    {"insert-points", "insert-svg"},       // Insert SVG beside Insert Points
    {"text", "qr-code"},                   // QR Code and Edit QR Code
    {"remote-open", "open-in-browser"},    // Open in Browser
    {"web", "web-viewer"},                 // Web Viewer…
    {"web", "user-guide"},                 // User Guide
    {"web", "tutorial"},                   // Tutorials…
    {"open-in-browser", "web-viewer"},     // two web pages in the File menu's Project group
    {"web-viewer", "user-guide"},
    // The Insert menu's components shared Insert Component's icon (mitcad#5503).
    {"insert-component", "insert-open-design"},   // From an Open Design…
    {"insert-component", "insert-component-web"}, // Component from Web…
    {"insert-component", "insert-board"},         // Insert Board…
    // Different commands side by side in one menu (mitcad#5573).
    {"perspective", "perspective-orthographic-faces"},  // Perspective with Orthographic Faces (View › Camera)
    {"orthographic", "perspective-orthographic-faces"}, // beside it in the Camera menu
    {"export", "save-component-design"},                // Save Component as Design…
    {"export", "save-single-body"},                     // Save as Single Body…
    {"export", "save-holder"},                          // Save as Holder…
    {"export", "save-fixture"},                         // Save as Fixture…
    {"export", "save-mesh"},                            // Save as Mesh…
    {"component", "new-component"},                     // New Component
    {"component", "move-to-component"},                 // Move to Component…
    {"component", "move-features-to-component"},        // Move Features into a Component
    {"component", "components-from-bodies"},            // Create Components from Bodies
    {"print-3d", "print-bed-face"},                     // Set as Print Bed Face, Clear Print Bed Face
    {"print-3d", "filament-change"},                    // Filament Change Here…
    {"move", "pose-component"},                         // Pose Component…
    {"feedback", "my-reports"},                         // My Reports…
    {"feedback", "feedback-region"},                    // Send Feedback on a Region…
    {"search", "recent-commands"},                      // Recent Commands beside Command Search
    // Zoom to Scale… beside Fit in the View menu (mitcad#5602).
    {"fit", "zoom-to-scale"},
    // Show as Envelope… and Show All as Envelope… beside Show in Full in a
    // linked design's menu (mitcad#5620): the Envelope's light skin.
    {"component", "envelope"},
    // The Start page's Open Project… drew New Project…'s folder with the
    // plus; it draws its command's folder (mitcad#5860).
    {"new-project", "folder"},
    // Choose Linked Parts… beside Show in Full in a linked component's Link
    // submenu, with Replace Component… in the same menu, and a mesh or
    // imported body's Find Repeated Parts drew the component's box
    // (mitcad#5938).
    {"component", "choose-linked-parts"}, // Choose Linked Parts…
    {"component", "find-repeated-parts"}, // Find Repeated Parts
    // Insert Sheet Parts… and its panel drew Insert DXF's icon (mitcad#6109).
    {"insert-dxf", "insert-sheet-parts"},
    {"insert-svg", "insert-sheet-parts"},
    {"insert-points", "insert-sheet-parts"},
    // The Model tab's Sketch Mode (mitcad#6203): Horizontal and Vertical
    // stood side by side with the sketch's one Horizontal/Vertical icon, and
    // Delete Constraints drew Erase's.
    {"horizontal-vertical", "constraint-horizontal"},
    {"horizontal-vertical", "constraint-vertical"},
    {"constraint-horizontal", "constraint-vertical"},
    {"delete", "constraints-delete"},
};

QByteArray iconSource(const QString& name) {
  QFile file(QStringLiteral(":/icons/%1.svg").arg(name));
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// The drawing of a source without its comments.
QString drawingOf(const QString& name) {
  static const QRegularExpression comment(QStringLiteral("<!--[\\s\\S]*?-->"));
  return QString::fromUtf8(iconSource(name)).remove(comment).trimmed();
}

QImage render(const QString& name, IconBackdrop backdrop, int size, double weight) {
  return themeIcon(name, backdrop, weight)
      .pixmap(QSize(size, size), 1.0, QIcon::Disabled)
      .toImage()
      .convertToFormat(QImage::Format_ARGB32);
}

// The drawn pixels of an image: at least half its most opaque pixel's alpha,
// so that a pale fill under the line work does not count.
std::vector<bool> drawn(const QImage& image) {
  int most = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      most = std::max(most, image.pixelColor(x, y).alpha());
    }
  }
  std::vector<bool> mask;
  mask.reserve(static_cast<std::size_t>(image.width() * image.height()));
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      const int alpha = image.pixelColor(x, y).alpha();
      mask.push_back(alpha > 0 && 2 * alpha >= most);
    }
  }
  return mask;
}

// How much two drawings cover the same pixels: the shared drawn pixels over
// the pixels either draws (1: the same outline, 0: nothing in common).
double sameOutline(const std::vector<bool>& a, const std::vector<bool>& b) {
  int both = 0;
  int either = 0;
  for (std::size_t i = 0; i < a.size() && i < b.size(); ++i) {
    both += (a[i] && b[i]) ? 1 : 0;
    either += (a[i] || b[i]) ? 1 : 0;
  }
  return either == 0 ? 1.0 : double(both) / double(either);
}

// Every projection command has a drawing of its own, none of them the
// project symbol's.
void projectionKeyTests() {
  std::vector<const char*> names(std::begin(kProjectionIcons), std::end(kProjectionIcons));
  names.push_back(kProjectSymbol);
  for (std::size_t i = 0; i < names.size(); ++i) {
    const QString own = drawingOf(QString::fromLatin1(names[i]));
    if (own.isEmpty()) {
      std::fprintf(stderr, "%s: no icon\n", names[i]);
      CHECK(false);
      continue;
    }
    for (std::size_t j = i + 1; j < names.size(); ++j) {
      if (own == drawingOf(QString::fromLatin1(names[j]))) {
        std::fprintf(stderr, "%s and %s: the same drawing\n", names[i], names[j]);
        CHECK(false);
      }
    }
  }
}

// The other collisions the review corrected: both icons exist and are drawn
// differently.
void correctedPairTests() {
  for (const Pair& pair : kCorrected) {
    const QString before = drawingOf(QString::fromLatin1(pair.before));
    const QString now = drawingOf(QString::fromLatin1(pair.now));
    CHECK(!before.isEmpty());
    CHECK(!now.isEmpty());
    if (before == now) {
      std::fprintf(stderr, "%s and %s: the same drawing\n", pair.before, pair.now);
      CHECK(false);
    }
  }
}

// With the colours muted, the outlines tell them apart. The projection
// commands share the sketch plane and the projected curve on purpose (one
// family), so less than 0.7 of their outlines are common; the project symbol
// shares hardly anything with them (less than 0.5).
void mutedOutlineTests() {
  struct Size {
    int side;
    double weight;
  };
  for (const Size size : {Size{16, 1.0}, Size{24, kThinOutlineWeight}, Size{30, kThinOutlineWeight}}) {
    for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
      const auto mask = [&](const char* name) {
        return drawn(render(QString::fromLatin1(name), backdrop, size.side, size.weight));
      };
      std::vector<std::vector<bool>> family;
      for (const char* name : kProjectionIcons) {
        family.push_back(mask(name));
        CHECK(std::count(family.back().begin(), family.back().end(), true) > 0);
      }
      const std::vector<bool> project = mask(kProjectSymbol);
      CHECK(std::count(project.begin(), project.end(), true) > 0);
      const char* theme = backdrop == IconBackdrop::Dark ? "dark" : "light";
      for (std::size_t i = 0; i < family.size(); ++i) {
        for (std::size_t j = i + 1; j < family.size(); ++j) {
          const double same = sameOutline(family[i], family[j]);
          if (same >= 0.7) {
            std::fprintf(stderr, "%s and %s at %d (%s): %.2f of their outlines in common\n", kProjectionIcons[i],
                         kProjectionIcons[j], size.side, theme, same);
            CHECK(false);
          }
        }
        const double same = sameOutline(family[i], project);
        if (same >= 0.5) {
          std::fprintf(stderr, "%s and the project symbol at %d (%s): %.2f of their outlines in common\n",
                       kProjectionIcons[i], size.side, theme, same);
          CHECK(false);
        }
      }
    }
  }
}

// The Insert menu's families, which stand side by side in the menu and in
// the Insert group's menu (mitcad#5503, GitHub mitcad/Mitcad#1123): Insert
// DXF, Insert SVG and Insert Points share the plane and the arrow (Insert
// Sheet Parts…, in the Sheet Parts tab, the arrow, mitcad#6109), the
// components Insert Component's arrow, so their muted outlines have less
// than 0.7 in common at 16, 24 and 30 on both themes, as the projection
// commands' (at 16 the file kinds had 0.85 when only their drawings on the
// plane differed, and the four component entries were one icon).
void insertFamilyTests() {
  const std::vector<std::vector<const char*>> families = {
      {"insert-dxf", "insert-svg", "insert-points", "insert-sheet-parts"},
      {"insert-library", "insert-component", "insert-open-design", "insert-component-web", "insert-board"},
  };
  struct Size {
    int side;
    double weight;
  };
  for (const Size size : {Size{16, 1.0}, Size{24, kThinOutlineWeight}, Size{30, kThinOutlineWeight}}) {
    for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
      const char* theme = backdrop == IconBackdrop::Dark ? "dark" : "light";
      for (const std::vector<const char*>& family : families) {
        std::vector<std::vector<bool>> masks;
        for (const char* name : family) {
          masks.push_back(drawn(render(QString::fromLatin1(name), backdrop, size.side, size.weight)));
          CHECK(std::count(masks.back().begin(), masks.back().end(), true) > 0);
        }
        for (std::size_t i = 0; i < masks.size(); ++i) {
          for (std::size_t j = i + 1; j < masks.size(); ++j) {
            const double same = sameOutline(masks[i], masks[j]);
            if (same >= 0.7) {
              std::fprintf(stderr, "%s and %s at %d (%s): %.2f of their outlines in common\n", family[i], family[j],
                           size.side, theme, same);
              CHECK(false);
            }
          }
        }
      }
    }
  }
}

// The menus that offered different commands with one icon side by side
// (mitcad#5573): the View menu's Camera, the Browser's and the view's
// context menus (a component's, a body's, a face's), the Help menu and the
// command search's pair; the View menu's Fit and Zoom to Scale… and the
// File menu's design pages (mitcad#5602). Each group stands in one menu;
// with the colours muted, two of its icons have less than 0.7 of their
// outlines in common at 16, 24 and 30 on both themes, as the Insert
// families'.
void menuFamilyTests() {
  const std::vector<std::vector<const char*>> families = {
      {"perspective", "orthographic", "perspective-orthographic-faces"},
      {"export", "save-component-design", "save-single-body", "save-holder", "save-fixture", "save-mesh"},
      {"component", "new-component", "move-to-component", "move-features-to-component", "design-policy", "move",
       "pose-component", "save-component-design", "save-single-body"},
      {"components-from-bodies", "move-to-component", "move", "save-holder", "save-fixture", "export", "save-mesh"},
      {"print-3d", "print-bed-face", "filament-change"},
      {"feedback", "my-reports", "feedback-region"},
      {"search", "recent-commands"},
      // The View menu's Fit and Zoom to Scale…, the File menu's Design
      // Properties… and Optimize Design… (one family, the design's page)
      // (mitcad#5602; Move/Copy and Pose Component… are in the component's
      // menu's group above).
      {"fit", "zoom-to-scale"},
      {"design-properties", "optimize-design"},
      // A linked design's menu in the Browser: Show as Envelope… and Show
      // All as Envelope… beside Show in Full, then Update Link and Choose
      // Linked Parts… (mitcad#5620).
      {"envelope", "component", "update"},
      // The Start page's quick actions side by side: New Design, Open…,
      // Open Project… and Import… (mitcad#5860, mitcad#5913).
      {"new-design", "open", "folder", "import"},
      // A linked component's Link submenu with Choose Linked Parts… beside
      // Show in Full and the menu's Replace Component… (both the
      // component's box), and a mesh or imported body's menu with Find
      // Repeated Parts beside Create Components from Bodies and Move to
      // Component…, both new icons also against the component's box of Show
      // in Full and Replace Component… (mitcad#5938).
      {"envelope", "component", "update", "choose-linked-parts"},
      {"component", "find-repeated-parts", "components-from-bodies", "move-to-component", "choose-linked-parts"},
      // The Sheet Parts tab's Create group, where Insert Sheet Parts… stands
      // after Convert to Sheet and before Lofted Flange (mitcad#6109).
      {"insert-sheet-parts", "sheet-convert", "sheet-lofted-flange"},
      {"insert-sheet-parts", "sheet-face"},
      {"insert-sheet-parts", "sheet-flange"},
      {"insert-sheet-parts", "sheet-contour-flange"},
      {"insert-sheet-parts", "sheet-hem"},
      {"insert-sheet-parts", "sheet-contour-roll"},
      {"insert-sheet-parts", "sheet-bend"},
      {"insert-sheet-parts", "sheet-fold"},
      {"insert-sheet-parts", "sheet-bump-bend"},
      // The Model tab's Sketch Mode: its Constraints group's buttons and
      // menu, with Erase of the Modify group beside it (mitcad#6203).
      {"coincident", "constraint-horizontal", "constraint-vertical", "tangent", "equal", "parallel", "perpendicular",
       "fix", "concentric", "collinear", "symmetry", "constraints-delete", "delete"},
  };
  struct Size {
    int side;
    double weight;
  };
  for (const Size size : {Size{16, 1.0}, Size{24, kThinOutlineWeight}, Size{30, kThinOutlineWeight}}) {
    for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
      const char* theme = backdrop == IconBackdrop::Dark ? "dark" : "light";
      for (const std::vector<const char*>& family : families) {
        std::vector<std::vector<bool>> masks;
        for (const char* name : family) {
          masks.push_back(drawn(render(QString::fromLatin1(name), backdrop, size.side, size.weight)));
          CHECK(std::count(masks.back().begin(), masks.back().end(), true) > 0);
        }
        for (std::size_t i = 0; i < masks.size(); ++i) {
          for (std::size_t j = i + 1; j < masks.size(); ++j) {
            const double same = sameOutline(masks[i], masks[j]);
            if (same >= 0.7) {
              std::fprintf(stderr, "%s and %s at %d (%s): %.2f of their outlines in common\n", family[i], family[j],
                           size.side, theme, same);
              CHECK(false);
            }
          }
        }
      }
    }
  }
}

// The Envelope's hull at 16 (mitcad#5939): the hexagon envelope.svg draws
// around its two blocks, here closed, without its gaps. The hull's dash
// pattern of 2.2 / 1.6 fell between the pixels at 16, the size of the rows,
// the menus (Show as Envelope…, Show All as Envelope…) and the Browser, and
// the hexagon broke into loose dots; it is now six long dashes, one around
// each corner, with a gap in the middle of every side.
const char* const kEnvelopeHull =
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#000000\" "
    "stroke-width=\"1.5\" stroke-linejoin=\"round\">"
    "<path d=\"M12 3.75 L21.75 7.5 V18 L12 21.75 L2.25 18 V7.5 Z\"/></svg>";

// A drawing rendered as an icon is: antialiased onto a transparent pixmap.
QImage renderDrawing(const QByteArray& svg, int size) {
  QSvgRenderer renderer(svg);
  renderer.setAspectRatioMode(Qt::KeepAspectRatio);
  QPixmap pixmap(size, size);
  pixmap.fill(Qt::transparent);
  {
    QPainter painter(&pixmap);
    painter.setRenderHint(QPainter::Antialiasing);
    renderer.render(&painter);
  }
  return pixmap.toImage().convertToFormat(QImage::Format_ARGB32);
}

// The pieces a mask's drawn pixels make, pixels touching at a side or a
// corner being one piece.
int pieces(const std::vector<bool>& mask, int side) {
  const std::size_t width = static_cast<std::size_t>(side);
  std::vector<bool> seen(mask.size(), false);
  int count = 0;
  for (std::size_t start = 0; start < mask.size(); ++start) {
    if (!mask[start] || seen[start]) {
      continue;
    }
    ++count;
    seen[start] = true;
    std::vector<std::size_t> open{start};
    while (!open.empty()) {
      const std::size_t at = open.back();
      open.pop_back();
      const int x = static_cast<int>(at % width);
      const int y = static_cast<int>(at / width);
      for (int dy = -1; dy <= 1; ++dy) {
        for (int dx = -1; dx <= 1; ++dx) {
          const int nx = x + dx;
          const int ny = y + dy;
          if (nx < 0 || ny < 0 || nx >= side || ny >= side) {
            continue;
          }
          const std::size_t next = static_cast<std::size_t>(ny) * width + static_cast<std::size_t>(nx);
          if (next < mask.size() && mask[next] && !seen[next]) {
            seen[next] = true;
            open.push_back(next);
          }
        }
      }
    }
  }
  return count;
}

// At 16, on both themes, enabled and muted, the Envelope draws more than 0.6
// of the closed hull's pixels, in at most eight pieces (its six dashes, two
// to spare): the hull reads as one closed outline, not as dots.
void envelopeHullTests() {
  constexpr int kSide = 16;
  const std::vector<bool> hull = drawn(renderDrawing(QByteArray(kEnvelopeHull), kSide));
  const auto hullPixels = std::count(hull.begin(), hull.end(), true);
  CHECK(hullPixels > 0);
  if (hullPixels == 0) {
    return;
  }
  for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
    for (const QIcon::Mode mode : {QIcon::Normal, QIcon::Disabled}) {
      const QImage image = themeIcon(QStringLiteral("envelope"), backdrop, 1.0)
                               .pixmap(QSize(kSide, kSide), 1.0, mode)
                               .toImage()
                               .convertToFormat(QImage::Format_ARGB32);
      const std::vector<bool> icon = drawn(image);
      std::vector<bool> shown(hull.size(), false);
      for (std::size_t i = 0; i < hull.size() && i < icon.size(); ++i) {
        shown[i] = hull[i] && icon[i];
      }
      const auto covered = std::count(shown.begin(), shown.end(), true);
      const double share = double(covered) / double(hullPixels);
      const int parts = pieces(shown, kSide);
      const char* theme = backdrop == IconBackdrop::Dark ? "dark" : "light";
      const char* look = mode == QIcon::Disabled ? "muted" : "enabled";
      if (share <= 0.6) {
        std::fprintf(stderr, "envelope at 16 (%s, %s): %.2f of its hull's pixels drawn\n", theme, look, share);
        CHECK(false);
      }
      if (parts > 8) {
        std::fprintf(stderr, "envelope at 16 (%s, %s): its hull in %d pieces\n", theme, look, parts);
        CHECK(false);
      }
    }
  }
}

} // namespace

int distinctIconTests() {
  failures = 0;
  projectionKeyTests();
  correctedPairTests();
  mutedOutlineTests();
  insertFamilyTests();
  menuFamilyTests();
  envelopeHullTests();
  return failures;
}
MITCAD_UNIT_TEST(distinctIconTests);
