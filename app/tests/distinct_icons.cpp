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
// so have the ones it noted for a later look (mitcad#3440).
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
#include <QPixmap>
#include <QRegularExpression>
#include <QSize>
#include <QString>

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
// DXF, Insert SVG and Insert Points share the plane and the arrow, the
// components Insert Component's arrow, so their muted outlines have less
// than 0.7 in common at 16, 24 and 30 on both themes, as the projection
// commands' (at 16 the file kinds had 0.85 when only their drawings on the
// plane differed, and the four component entries were one icon).
void insertFamilyTests() {
  const std::vector<std::vector<const char*>> families = {
      {"insert-dxf", "insert-svg", "insert-points"},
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

} // namespace

int distinctIconTests() {
  failures = 0;
  projectionKeyTests();
  correctedPairTests();
  mutedOutlineTests();
  insertFamilyTests();
  menuFamilyTests();
  return failures;
}
MITCAD_UNIT_TEST(distinctIconTests);
