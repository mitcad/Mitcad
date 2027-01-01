// SPDX-License-Identifier: MIT
// Test steps for the 3D view's picture: images, pixels and their colours, line widths,
// smooth or stepped shading, the background and the viewport's framebuffer.
// Split from TestDriver.cpp (mitcad#2173), so that a UI test depends on the
// step areas it uses; the steps are described in TestDriver.hpp.
#include "TestDriver.hpp"
#include "TestDriverSupport.hpp"
#include "Diagnostics.hpp"
#include "LinePixels.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <limits>
#include <memory>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_TShape.hxx>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAction>
#include <QAbstractScrollArea>
#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDir>
#include <QDockWidget>
#include <QEnterEvent>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QHash>
#include <QHeaderView>
#include <QIcon>
#include <QImage>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QOpenGLWidget>
#include <QPainter>
#include <QPixmap>
#include <QPointF>
#include <QPolygonF>
#include <QPointingDevice>
#include <QRect>
#include <QRectF>
#include <QRegion>
#include <QRegularExpression>
#include <QScreen>
#include <QScrollArea>
#include <QSettings>
#include <QShortcut>
#include <QStyleHints>
#include <QThread>
#include <QTimer>
#include <QToolBar>
#include <QToolButton>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QTextDocument>
#include <QWheelEvent>
#include <QWidget>
#include <QWindow>
#include <QtGlobal>
#include <QtLogging>

#include "../platform/MacChrome.hpp"
#include "../platform/MacTestApplication.hpp"
#include "../platform/NativeTestInput.hpp"
#include "../OcctViewer.hpp"
#include "../DocumentFrame.hpp"
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"
#include "../update/UpdateController.hpp"
#include "../view/SpaceMouseController.hpp"
#include "../view/ViewController.hpp"
#include "../view/ViewEdges.hpp"
#include "../sketch/SketchController.hpp"
#include "../sketch/SketchOverlay.hpp"
#include "../sketch/SketchTool.hpp"
#include "../browser/TimelineWidget.hpp"
#include "GlassCard.hpp"
#include "Ribbon.hpp"
#include "TestSync.hpp"
#include "HangWatchdog.hpp"
#include "SessionLog.hpp"
#include "Dialogs.hpp"
#include "DisplayMeshes.hpp"
#include "Icons.hpp"
#include "ComputeProgress.hpp"
#include "Theme.hpp"
#include "TreeItemDelegate.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad/io/mesh.hpp"

namespace mitcad {

using namespace testdriver;

namespace {

// The width in pixels of the line drawn through a pixel of a frame
// (view-line-width, mitcad#2063). The line's colour is the pixel near it
// most unlike the frame `reach` pixels away; each pixel across the line
// counts by how far its colour lies from the background on its side
// towards the line's (the multisampling's fringe counts in part). Across
// a line in four directions (the axes and the diagonals), the narrowest
// count is its width, at most 8 % too wide for a line between them.
double lineWidthAt(const QImage& frame, QPoint at, int reach, QPoint& centre, QColor& colour) {
  const auto rgb = [&frame](QPoint p) {
    const QPoint inside(std::clamp(p.x(), 0, frame.width() - 1), std::clamp(p.y(), 0, frame.height() - 1));
    const QColor c = frame.pixelColor(inside);
    return std::array<double, 3>{c.redF(), c.greenF(), c.blueF()};
  };
  const std::array<QPoint, 4> directions = {QPoint(1, 0), QPoint(0, 1), QPoint(1, 1), QPoint(1, -1)};
  std::array<double, 3> farAway = {0.0, 0.0, 0.0};
  for (const QPoint& direction : directions) {
    for (const int side : {-1, 1}) {
      const std::array<double, 3> c = rgb(at + direction * (side * reach));
      for (int i = 0; i < 3; ++i) {
        farAway[i] += c[i] / 8.0;
      }
    }
  }
  const auto distance = [](const std::array<double, 3>& a, const std::array<double, 3>& b) {
    return std::abs(a[0] - b[0]) + std::abs(a[1] - b[1]) + std::abs(a[2] - b[2]);
  };
  centre = at;
  double unlike = -1.0;
  for (int dy = -2; dy <= 2; ++dy) {
    for (int dx = -2; dx <= 2; ++dx) {
      const double d = distance(rgb(at + QPoint(dx, dy)), farAway);
      if (d > unlike) {
        unlike = d;
        centre = at + QPoint(dx, dy);
      }
    }
  }
  const std::array<double, 3> line = rgb(centre);
  colour = frame.pixelColor(centre);
  double width = std::numeric_limits<double>::max();
  for (const QPoint& direction : directions) {
    double count = 1.0;
    bool along = false;
    for (const int side : {-1, 1}) {
      const std::array<double, 3> background = rgb(centre + direction * (side * reach));
      double span = 0.0;
      for (int i = 0; i < 3; ++i) {
        span += (line[i] - background[i]) * (line[i] - background[i]);
      }
      if (span < 1e-4) {
        // The line's own colour that far away: this direction runs along
        // the line, not across it (a line of shallow slope crossed
        // horizontally), and says nothing of its width.
        along = true;
        break;
      }
      for (int step = 1; step < reach; ++step) {
        const std::array<double, 3> c = rgb(centre + direction * (side * step));
        double toward = 0.0;
        for (int i = 0; i < 3; ++i) {
          toward += (c[i] - background[i]) * (line[i] - background[i]);
        }
        const double cover = std::clamp(toward / span, 0.0, 1.0);
        if (cover < 0.05) {
          break;
        }
        count += cover;
      }
    }
    if (along) {
      continue;
    }
    const double length = (direction.x() != 0 && direction.y() != 0) ? std::sqrt(2.0) : 1.0;
    width = std::min(width, count * length);
  }
  return width == std::numeric_limits<double>::max() ? 0.0 : width;
}

const TestDriver::StepSpec kStepSpecs[] = {
    {"capture-view-image", 1, 1, TestDriver::kIdle},
    // expect-view-image <image> same|changed [<pixels>]: at most that many
    // pixels clearly different (same, 10 unless given), or at least that
    // many (changed, 50 unless given; mitcad#5171).
    {"expect-view-image", 2, 3, TestDriver::kIdle},
    // expect-view-image-now: the same while the app computes, for a picture
    // that has to stay until a held job is let go (mitcad#8169).
    {"expect-view-image-now", 2, 3, TestDriver::kPlain},
    {"capture-view-target", 1, 1, TestDriver::kIdle},
    {"capture-view-pixel", 2, 2, TestDriver::kIdle},
    {"expect-view-pixel", 3, 3, TestDriver::kIdle},
    // The framebuffer's colour where a model point is (mitcad#2069).
    {"capture-view-point-pixel", 2, 2, TestDriver::kIdle},
    {"expect-view-point-pixel", 2, 6, TestDriver::kIdle},
    // A line's width in the view's own frame (mitcad#2063).
    {"view-line-width", 3, 4, TestDriver::kIdle},
    // A see-through preview without a pattern of its triangles (mitcad#1575).
    {"expect-view-smooth", 1, 1, TestDriver::kIdle},
    {"expect-view-stepped", 1, 1, TestDriver::kIdle},
    {"expect-viewport", 0, 0, TestDriver::kIdle},
    // The 3D view's background, top and bottom: `dark` or `light` (Follow
    // System's two gradients) or two colours (mitcad#2145).
    {"expect-view-background", 1, 2, TestDriver::kIdle},
    // What a see-through object does to what is behind it, a line's
    // contrast on the background, two colours alike (the uncut stock,
    // mitcad#2569).
    {"capture-view-point-tint", 3, 3, TestDriver::kIdle},
    {"capture-view-edge-contrast", 3, -1, TestDriver::kIdle},
    {"expect-colors-near", 3, 3, TestDriver::kPlain},
    // A line drawn solid all along a segment between two model points
    // (mitcad#3035).
    {"expect-view-line-solid", 4, 4, TestDriver::kIdle},
    // A thin line's own colour between two model points, over the face at a
    // third (mitcad#6972).
    {"expect-view-line-color", 5, 5, TestDriver::kIdle},
    // Point clouds' sizes in the framebuffer (mitcad#3761): the size handed
    // to the renderer, a point's footprint and two frames' difference.
    {"view-point-size", 1, 1, TestDriver::kIdle},
    {"view-point-footprint", 2, 3, TestDriver::kIdle},
    {"view-image-difference", 1, 1, TestDriver::kIdle},
    // The mean luminance of a part of the view's frame, captured or
    // compared with a captured one (Anaglyph 3D's brightness, mitcad#5172).
    {"capture-view-luminance", 2, 2, TestDriver::kIdle},
    {"expect-view-luminance", 3, 3, TestDriver::kIdle},
    // The pixels just beside a line on one side, in the line's colour
    // (mitcad#5450: an edge lying on another body's face).
    {"expect-view-line-beside", 5, 5, TestDriver::kIdle},
    // Publish to Library's preview saved as a PNG (mitcad#5612).
    {"save-library-preview", 1, 1, TestDriver::kIdle},
    // The view's picture for elsewhere, as an assistant or a thumbnail gets
    // it (OcctViewer::grabPicture, mitcad#7962), saved as a PNG.
    {"save-view-picture", 1, 1, TestDriver::kIdle},
    // A selected face without new steps inside it against a picture of
    // the view without the selection (mitcad#5809).
    {"expect-view-face-unstepped", 4, 4, TestDriver::kIdle},
    // No pixel of a colour inside a polygon of model points on the screen
    // (mitcad#5779: a region's outline along a curve of another colour).
    {"expect-view-color-absent", 4, -1, TestDriver::kIdle},
    // Every pixel inside a polygon of model points on the screen near a
    // colour, or none bluer than its red by more than a limit (mitcad#7104:
    // what shows in thin specks through a plate).
    {"expect-view-area", 5, -1, TestDriver::kIdle},
    // At least ten such pixels there (mitcad#6991: a selected vertex's ball).
    {"expect-view-color-present", 4, -1, TestDriver::kIdle},
    // Every body's object in the look the body asks for (mitcad#6848).
    {"expect-drawn-looks", 1, 2, TestDriver::kIdle},
    // That comparison and the view's own tried on objects given another
    // colour (mitcad#6848).
    {"stain-drawn-looks", 2, 2, TestDriver::kIdle},
    {"expect-drawn-looks-differ", 2, 2, TestDriver::kIdle},
    // The axes' letters at the orientation cube, drawn (mitcad#7300).
    {"expect-axis-letters", 1, 3, TestDriver::kIdle},
};

// A colour written #rrggbb, or a view colour role's name: its colour on a
// light background, or on a dark one with ":dark" after it
// (expect-view-line-solid, mitcad#3035). Invalid when it is neither.
QColor namedViewColor(const QString& text) {
  const bool dark = text.endsWith(QLatin1String(":dark"));
  const QString role = dark ? text.chopped(5) : text;
  for (const ColorRole candidate : allColorRoles()) {
    if (colorRoleName(candidate) == role) {
      return viewColor(candidate, dark);
    }
  }
  return dark ? QColor() : QColor(text);
}

// A colour in linear light, where the view's samples are averaged.
std::array<double, 3> linearColor(const QColor& color) {
  const auto channel = [](int value) {
    const double c = static_cast<double>(value) / 255.0;
    return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4);
  };
  return {channel(color.red()), channel(color.green()), channel(color.blue())};
}

// A pixel read as `line` covering a share of it over `under`
// (expect-view-line-color, mitcad#6972): the share, 0 to 1, that comes
// nearest the pixel, and how far the pixel is from it, squared.
struct LineCover {
  double share = 0.0;
  double off = 0.0;
};
LineCover lineCover(const QColor& pixel, const QColor& under, const QColor& line) {
  const std::array<double, 3> p = linearColor(pixel);
  const std::array<double, 3> u = linearColor(under);
  const std::array<double, 3> l = linearColor(line);
  double along = 0.0;
  double whole = 0.0;
  for (std::size_t i = 0; i < p.size(); ++i) {
    along += (p[i] - u[i]) * (l[i] - u[i]);
    whole += (l[i] - u[i]) * (l[i] - u[i]);
  }
  LineCover cover;
  cover.share = whole > 0.0 ? std::clamp(along / whole, 0.0, 1.0) : 0.0;
  for (std::size_t i = 0; i < p.size(); ++i) {
    const double rest = p[i] - (u[i] + (l[i] - u[i]) * cover.share);
    cover.off += rest * rest;
  }
  return cover;
}

// A model point written x,y,z (mm).
bool modelPoint(const QString& text, gp_Pnt& point) {
  const QStringList coordinates = text.split(QLatin1Char(','));
  if (coordinates.size() != 3) {
    return false;
  }
  double xyz[3] = {0.0, 0.0, 0.0};
  for (int i = 0; i < 3; ++i) {
    if (!toNumber(coordinates.at(i).trimmed(), xyz[i])) {
      return false;
    }
  }
  point.SetCoord(xyz[0], xyz[1], xyz[2]);
  return true;
}

// A colour's brightness, 0 to 255.
double brightnessOf(const QColor& color) {
  return 0.299 * color.red() + 0.587 * color.green() + 0.114 * color.blue();
}

// A rectangle written x0,y0,x1,y1 in fractions of a frame, from its top
// left (capture-view-luminance, mitcad#5172). False when the text is not
// four numbers from 0 to 1 with x0 < x1 and y0 < y1.
bool fractionRect(const QString& text, QRectF& rect) {
  const QStringList parts = text.split(QLatin1Char(','));
  if (parts.size() != 4) {
    return false;
  }
  std::array<double, 4> v{};
  for (std::size_t i = 0; i < v.size(); ++i) {
    if (!toNumber(parts.at(static_cast<int>(i)).trimmed(), v[i]) || v[i] < 0.0 || v[i] > 1.0) {
      return false;
    }
  }
  if (!(v[0] < v[2]) || !(v[1] < v[3])) {
    return false;
  }
  rect = QRectF(QPointF(v[0], v[1]), QPointF(v[2], v[3]));
  return true;
}

// The mean relative luminance (0 to 1, in linear light: the sRGB pixels
// decoded, Rec. 709's weights) of a frame's pixels inside a rectangle in
// fractions of the frame (capture-view-luminance, mitcad#5172); -1 when
// the rectangle holds no pixel of the frame.
double meanLuminance(const QImage& frame, const QRectF& area, int& pixels) {
  std::array<double, 256> linear{};
  for (std::size_t i = 0; i < linear.size(); ++i) {
    const double c = static_cast<double>(i) / 255.0;
    linear[i] = c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4);
  }
  const int x0 = std::clamp(static_cast<int>(std::floor(area.left() * frame.width())), 0, frame.width());
  const int x1 = std::clamp(static_cast<int>(std::ceil(area.right() * frame.width())), 0, frame.width());
  const int y0 = std::clamp(static_cast<int>(std::floor(area.top() * frame.height())), 0, frame.height());
  const int y1 = std::clamp(static_cast<int>(std::ceil(area.bottom() * frame.height())), 0, frame.height());
  pixels = 0;
  double sum = 0.0;
  for (int y = y0; y < y1; ++y) {
    for (int x = x0; x < x1; ++x) {
      const QRgb p = frame.pixel(x, y);
      sum += 0.2126 * linear[static_cast<std::size_t>(qRed(p))] +
             0.7152 * linear[static_cast<std::size_t>(qGreen(p))] +
             0.0722 * linear[static_cast<std::size_t>(qBlue(p))];
      ++pixels;
    }
  }
  return pixels > 0 ? sum / pixels : -1.0;
}

// The pictures of a failed expect-view-face-unstepped (mitcad#6037), at
// `prefix` (MITCAD_TEST_FAILURE_PICTURE.fail-<line>): the view's frame as
// checked (<prefix>.view.png, at its own size, with the square outlined in
// one pixel of magenta round it), and the square enlarged eight times
// (<prefix>.square.png): left the picture without the selection, in the
// middle the frame, right its pixels as counted (`counts`: stepped red,
// left out near a step of the picture gray, flat black). Their places are
// logged; a picture that cannot be written is logged as such. All in device
// pixels: the frame's own device pixel ratio is dropped from the copies, or
// the painter would place the square and the middle panel in logical pixels.
void saveFaceSquarePictures(const QString& prefix, const QImage& frame, const QImage& bare, const QImage& counts,
                            const QRect& area) {
  const auto devicePixels = [](QImage image) {
    image.setDevicePixelRatio(1.0);
    return image;
  };
  QImage view = devicePixels(frame.copy());
  {
    QPainter painter(&view);
    painter.setPen(QColor(Qt::magenta));
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(area.adjusted(-1, -1, 0, 0));
  }
  constexpr int kZoom = 8;
  constexpr int kGap = 4;
  const QSize big = area.size() * kZoom;
  QImage square(3 * big.width() + 2 * kGap, big.height(), QImage::Format_RGB32);
  square.fill(Qt::white);
  {
    QPainter painter(&square);
    painter.drawImage(0, 0,
                      devicePixels(bare.copy(area)).scaled(big, Qt::IgnoreAspectRatio, Qt::FastTransformation));
    painter.drawImage(big.width() + kGap, 0,
                      devicePixels(frame.copy(area)).scaled(big, Qt::IgnoreAspectRatio, Qt::FastTransformation));
    painter.drawImage(2 * (big.width() + kGap), 0,
                      devicePixels(counts).scaled(big, Qt::IgnoreAspectRatio, Qt::FastTransformation));
  }
  const std::array<std::pair<QString, const QImage*>, 2> pictures{
      {{QStringLiteral("%1.view.png").arg(prefix), &view}, {QStringLiteral("%1.square.png").arg(prefix), &square}}};
  for (const auto& [path, image] : pictures) {
    if (image->save(path)) {
      qCritical().noquote() << QStringLiteral("TestDriver: the view face's pictures at the failure (%1 x %2): %3")
                                   .arg(image->width())
                                   .arg(image->height())
                                   .arg(path);
    } else {
      qCritical().noquote() << QStringLiteral("TestDriver: the view face's picture could not be written: %1")
                                   .arg(path);
    }
  }
}

// The pictures of a failed expect-view-image (W-224), at `prefix`
// (MITCAD_TEST_FAILURE_PICTURE.fail-<line>), each at the frame's own size:
// the picture it is compared with (<prefix>.expected.png), the view's frame
// as compared (<prefix>.view.png), and the frame in pale gray with the
// clearly different pixels red (<prefix>.changed.png; `changed` has them
// white on black). Their places are logged; one that cannot be written is
// logged as such.
void saveImagePictures(const QString& prefix, const QImage& expected, const QImage& frame, const QImage& changed) {
  QImage marked(frame.size(), QImage::Format_RGB32);
  for (int y = 0; y < frame.height(); ++y) {
    for (int x = 0; x < frame.width(); ++x) {
      const int pale = 160 + qGray(frame.pixel(x, y)) * 95 / 255;
      marked.setPixel(x, y, changed.pixelIndex(x, y) != 0 ? QColor(Qt::red).rgb() : qRgb(pale, pale, pale));
    }
  }
  const std::array<std::pair<QString, const QImage*>, 3> pictures{
      {{QStringLiteral("%1.expected.png").arg(prefix), &expected},
       {QStringLiteral("%1.view.png").arg(prefix), &frame},
       {QStringLiteral("%1.changed.png").arg(prefix), &marked}}};
  for (const auto& [path, image] : pictures) {
    if (image->save(path)) {
      qCritical().noquote() << QStringLiteral("TestDriver: the view image's pictures at the failure (%1 x %2): %3")
                                   .arg(image->width())
                                   .arg(image->height())
                                   .arg(path);
    } else {
      qCritical().noquote() << QStringLiteral("TestDriver: the view image's picture could not be written: %1")
                                   .arg(path);
    }
  }
}

} // namespace

const TestDriver::StepArea TestDriver::kViewPixelSteps{
    kStepSpecs, std::size(kStepSpecs), &TestDriver::runViewPixelStep};

void TestDriver::runViewPixelStep(const QString& name, const QStringList& a, int line) {
  // A regular expression argument.
  const auto regex = [&](const QString& pattern, QRegularExpression& re) {
    re = QRegularExpression(pattern);
    if (!re.isValid()) {
      fail(line, QStringLiteral("bad regular expression '%1': %2").arg(pattern, re.errorString()));
      return false;
    }
    return true;
  };
  if (name == QLatin1String("capture-view-image") || name == QLatin1String("expect-view-image") ||
      name == QLatin1String("expect-view-image-now")) {
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("OCCT viewport missing")); return; }
    // Screenshot assertions compare a settled camera, not an intermediate
    // Fit All or animated view frame that may finish while the tooltip opens.
    view->settleCamera();
    if (name == QLatin1String("capture-view-image")) {
      QDir().mkpath(QFileInfo(a.at(0)).absolutePath());
      if (!view->grabInFull().save(a.at(0))) fail(line, QStringLiteral("cannot save viewport image"));
      return;
    }
    const QImage original(a.at(0));
    const bool changed = a.at(1) == QStringLiteral("changed");
    // The pixel count a third argument gives (mitcad#5171), else 10 for
    // same and 50 for changed.
    int limit = changed ? 50 : 10;
    bool limitRead = true;
    if (a.size() > 2) limit = a.at(2).toInt(&limitRead);
    if (original.isNull() || (!changed && a.at(1) != QStringLiteral("same")) || !limitRead || limit < 0) {
      fail(line, QStringLiteral("expect-view-image requires an image, same|changed and an optional pixel count")); return;
    }
    whenReady([this, view, original, changed, limit] {
      const QImage current = view->grabInFull();
      if (original.size() != current.size()) {
        m_waitDetail = QStringLiteral("viewport size changed");
        m_failurePictures = nullptr; // not those of an earlier look
        return false;
      }
      int pixels = 0;
      // Where the clearly different pixels lie (mitcad#5171): the box
      // around them, for a failure's line.
      QRect where;
      // And each of them, for a failure's pictures (W-224).
      QImage marks(current.size(), QImage::Format_Mono);
      marks.fill(0);
      for (int y = 0; y < current.height(); ++y) for (int x = 0; x < current.width(); ++x) {
        const QColor a = original.pixelColor(x, y), b = current.pixelColor(x, y);
        if (std::abs(a.red() - b.red()) + std::abs(a.green() - b.green()) + std::abs(a.blue() - b.blue()) > 30) {
          ++pixels;
          where |= QRect(x, y, 1, 1);
          marks.setPixel(x, y, 1);
        }
      }
      m_failurePictures = [original, current, marks](const QString& prefix) {
        saveImagePictures(prefix, original, current, marks);
      };
      m_waitDetail = QStringLiteral("viewport changed pixels: %1").arg(pixels);
      if (pixels > 0) {
        m_waitDetail += QStringLiteral(" (within %1,%2 to %3,%4 of the %5x%6 frame; limit %7)")
                            .arg(where.left()).arg(where.top()).arg(where.right()).arg(where.bottom())
                            .arg(current.width()).arg(current.height()).arg(limit);
      }
      return changed ? pixels >= limit : pixels <= limit;
    }, 6, QStringLiteral("hidden feature framebuffer indication"),
    [this] { qDebug().noquote() << QStringLiteral("TestDriver: view image %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-viewport")) {
    whenReady([this] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (!view || !view->isValid() || view->glVersion().isEmpty()) return false;
      const QImage image = view->grabInFull();
      const qreal scale = view->devicePixelRatioF();
      const bool retina = qEnvironmentVariableIntValue("MITCAD_UI_REQUIRE_RETINA") != 0;
      m_waitDetail = QStringLiteral("viewport logical %1x%2, framebuffer %3x%4, scale %5")
          .arg(view->width()).arg(view->height()).arg(image.width()).arg(image.height()).arg(scale);
      if (image.isNull() || image.width() < 300 || image.height() < 200 ||
          std::abs(image.width() - view->width() * scale) > 1 ||
          std::abs(image.height() - view->height() * scale) > 1 || (retina && scale < 1.9)) return false;
      const QScreen* screen = view->screen();
      qDebug().noquote() << QStringLiteral("TestDriver: %1; screen %2x%3 points, refresh %4 Hz; OpenGL %5")
          .arg(m_waitDetail).arg(screen ? screen->geometry().width() : 0)
          .arg(screen ? screen->geometry().height() : 0).arg(screen ? screen->refreshRate() : 0)
          .arg(view->glVersion());
      return true;
    }, 10, QStringLiteral("the viewport framebuffer does not match its actual backing scale"));
  } else if (name == QLatin1String("capture-view-target")) {
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view || !view->isValid()) { fail(line, QStringLiteral("capture-view-target requires an initialized viewport")); return; }
    // The view at rest, as capture-view-orientation has it: a glide still on
    // its way ends where it was going first (mitcad#7005).
    view->settleCamera();
    const gp_Pnt target = view->camera().target;
    m_vars[a.at(0)] = QStringLiteral("%1,%2,%3").arg(target.X(), 0, 'g', 17)
        .arg(target.Y(), 0, 'g', 17).arg(target.Z(), 0, 'g', 17);
  } else if (name == QLatin1String("capture-view-pixel") || name == QLatin1String("expect-view-pixel")) {
    // The view's own frame (without the widgets over it, such as the
    // annotations' overlay) at a logged pick place (mitcad#1166): its
    // colour into a variable, or compared with one.
    const bool capture = name == QLatin1String("capture-view-pixel");
    QRegularExpression re;
    if (!regex(capture ? a.at(1) : a.at(0), re)) {
      return;
    }
    QColor wanted;
    int tolerance = 0;
    if (!capture) {
      wanted = QColor(a.at(1));
      bool number = false;
      tolerance = a.at(2).toInt(&number);
      if (!wanted.isValid() || !number || tolerance < 0) {
        fail(line, QStringLiteral("expect-view-pixel <regex> <#rrggbb> <tolerance>"));
        return;
      }
    }
    const QString variable = capture ? a.at(0) : QString();
    const auto seen = std::make_shared<QColor>();
    whenReady(
        [this, re, seen, capture, wanted, tolerance] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          // The newest pick places only, as click-pick reads them.
          static const QRegularExpression places(QStringLiteral("^Pick places:"));
          QPoint at;
          if (!loggedPoint(re, std::max(findLastLine(places, 0), 0), at)) {
            m_waitDetail = QStringLiteral("no place logged");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const QPoint pixel = (QPointF(view->mapFrom(topWindow(), at)) * view->devicePixelRatioF()).toPoint();
          if (frame.isNull() || !frame.rect().contains(pixel)) {
            m_waitDetail = QStringLiteral("%1,%2 is outside the view's frame").arg(pixel.x()).arg(pixel.y());
            return false;
          }
          *seen = frame.pixelColor(pixel);
          m_waitDetail = QStringLiteral("%1 at %2,%3").arg(seen->name()).arg(pixel.x()).arg(pixel.y());
          if (capture) {
            return true;
          }
          const int off = std::abs(seen->red() - wanted.red()) + std::abs(seen->green() - wanted.green()) +
                          std::abs(seen->blue() - wanted.blue());
          m_waitDetail += QStringLiteral(", wanted %1, off by %2").arg(wanted.name()).arg(off);
          return off <= tolerance;
        },
        6,
        capture ? QStringLiteral("no view pixel at the place of '%1'").arg(a.at(1))
                : QStringLiteral("the view's pixel at the place of '%1' is not %2").arg(a.at(0), a.at(1)),
        [this, variable, seen, capture] {
          if (capture) {
            m_vars.insert(variable, seen->name());
          }
          qDebug().noquote() << QStringLiteral("TestDriver: view pixel %1").arg(m_waitDetail);
        });
  } else if (name == QLatin1String("view-line-width")) {
    // The width of the line the view draws at a logged pick place or at a
    // sketch point, in the view's own frame (without the widgets over it):
    // at least <least> logical pixels (less half a pixel), and wider than
    // ${narrower} when given (mitcad#2063: lines 1 pixel wide whatever
    // their width in a core profile).
    double least = 0.0;
    if (!toNumber(a.at(1), least) || least <= 0.0) {
      fail(line, QStringLiteral("view-line-width <var> <least px> <place regex>|sketch:<x>,<y> [<narrower var>]"));
      return;
    }
    const QString place = a.at(2);
    QRegularExpression re;
    double sketchX = 0.0;
    double sketchY = 0.0;
    const bool inSketch = place.startsWith(QLatin1String("sketch:"));
    if (inSketch) {
      const QStringList xy = place.mid(7).split(QLatin1Char(','));
      if (xy.size() != 2 || !toNumber(xy.at(0), sketchX) || !toNumber(xy.at(1), sketchY)) {
        fail(line, QStringLiteral("'%1' is not sketch:<x>,<y>").arg(place));
        return;
      }
    } else if (!regex(QStringLiteral("^Pick (?:.*)(?:%1)").arg(place), re)) {
      // Matched against "Pick <kind> <owner>/<name>", the view's own pick
      // points as click-pick-offset finds them (no "Pick places" logged).
      return;
    }
    double narrower = 0.0;
    if (a.size() > 3) {
      if (!m_vars.contains(a.at(3)) || !toNumber(m_vars.value(a.at(3)), narrower)) {
        fail(line, QStringLiteral("no line width in ${%1}").arg(a.at(3)));
        return;
      }
    }
    const QString variable = a.at(0);
    const auto width = std::make_shared<double>(0.0);
    whenReady(
        [this, re, inSketch, sketchX, sketchY, least, narrower, width] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          QPoint at; // in the view
          bool found = false;
          if (inSketch) {
            found = sketchPoint(sketchX, sketchY, at);
            at = view->mapFrom(topWindow(), at);
          } else {
            for (const auto& [item, point] : view->pickPoints(SelectKind::Face | SelectKind::Edge | SelectKind::Vertex)) {
              const QString description = QStringLiteral("Pick %1 %2/%3")
                                              .arg(SelectionItem::kindName(item.kind), item.owner, item.name);
              if (re.match(description).hasMatch()) {
                at = point;
                found = true;
              }
            }
          }
          if (!found) {
            m_waitDetail = inSketch ? QStringLiteral("no sketch view logged") : QStringLiteral("no pick point");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          const QPoint pixel = (QPointF(at) * ratio).toPoint();
          if (frame.isNull() || !frame.rect().contains(pixel)) {
            m_waitDetail = QStringLiteral("%1,%2 is outside the view's frame").arg(pixel.x()).arg(pixel.y());
            return false;
          }
          // Wider than the widest highlight (6 logical pixels) and its fringe.
          const int reach = static_cast<int>(std::ceil(10.0 * ratio));
          QPoint centre;
          QColor colour;
          *width = lineWidthAt(frame, pixel, reach, centre, colour);
          m_waitDetail = QStringLiteral("%1 px at %2,%3 in %4, ratio %5")
                             .arg(*width, 0, 'f', 1)
                             .arg(centre.x())
                             .arg(centre.y())
                             .arg(colour.name())
                             .arg(ratio);
          const double wanted = least * ratio - 0.5;
          if (narrower > 0.0) {
            m_waitDetail += QStringLiteral(", wider than %1 px").arg(narrower, 0, 'f', 1);
          }
          m_waitDetail += QStringLiteral(", at least %1 px wanted").arg(wanted, 0, 'f', 1);
          return *width >= wanted && (narrower <= 0.0 || *width > narrower + 0.5);
        },
        6, QStringLiteral("the view's line at '%1' is too narrow").arg(place),
        [this, variable, width] {
          m_vars.insert(variable, QString::number(*width, 'f', 2));
          qDebug().noquote() << QStringLiteral("TestDriver: view line width %1").arg(m_waitDetail);
        });
  } else if (name == QLatin1String("capture-view-point-pixel") ||
             name == QLatin1String("expect-view-point-pixel")) {
    // The view's own frame where a model point is on the screen
    // (mitcad#2069): its colour into a variable, or a test of its look:
    // blue-over-red (its blue channel above its red), or nearer <a> <b>
    // (nearer colour a than colour b, each #rrggbb or a view colour role's
    // name on a light background, e.g. PreviewRemove, or with ":dark" on a
    // dark one, e.g. Interference:dark, mitcad#5423), or share <base>
    // <toward> <least> <most> (mitcad#5486: how far the pixel lies from
    // colour base toward colour toward, 0 at base and 1 at toward, along
    // the line between them, within least and most: a see-through colour
    // over base blends that far).
    const bool capture = name == QLatin1String("capture-view-point-pixel");
    const QStringList coordinates = a.at(capture ? 1 : 0).split(QLatin1Char(','));
    double xyz[3] = {0.0, 0.0, 0.0};
    bool parsed = coordinates.size() == 3;
    for (int i = 0; parsed && i < 3; ++i) {
      parsed = toNumber(coordinates.at(i).trimmed(), xyz[i]);
    }
    const auto colorOf = [](const QString& text) {
      const QString darkSuffix = QStringLiteral(":dark");
      const bool dark = text.endsWith(darkSuffix);
      const QString roleName = dark ? text.chopped(darkSuffix.size()) : text;
      for (const ColorRole role : allColorRoles()) {
        if (colorRoleName(role) == roleName) {
          return viewColor(role, dark);
        }
      }
      return QColor(text);
    };
    const QString rule = capture ? QString() : a.at(1);
    QColor nearColor;
    QColor farColor;
    if (!capture && rule == QLatin1String("nearer") && a.size() == 4) {
      nearColor = colorOf(a.at(2));
      farColor = colorOf(a.at(3));
    }
    // share: nearColor is the base, farColor the colour it goes toward.
    double least = 0.0;
    double most = 0.0;
    bool shareParsed = false;
    if (!capture && rule == QLatin1String("share") && a.size() == 6) {
      nearColor = colorOf(a.at(2));
      farColor = colorOf(a.at(3));
      shareParsed = nearColor.isValid() && farColor.isValid() && nearColor != farColor &&
                    toNumber(a.at(4), least) && toNumber(a.at(5), most) && least <= most;
    }
    if (!parsed || (!capture && !(rule == QLatin1String("blue-over-red") && a.size() == 2) &&
                    !(rule == QLatin1String("nearer") && a.size() == 4 && nearColor.isValid() &&
                      farColor.isValid()) &&
                    !(rule == QLatin1String("share") && shareParsed))) {
      fail(line, capture ? QStringLiteral("capture-view-point-pixel <var> <x,y,z>")
                         : QStringLiteral("expect-view-point-pixel <x,y,z> blue-over-red | nearer <color> <color> | "
                                          "share <base color> <toward color> <least> <most>"));
      return;
    }
    const gp_Pnt point(xyz[0], xyz[1], xyz[2]);
    const QString variable = capture ? a.at(0) : QString();
    const auto seen = std::make_shared<QColor>();
    whenReady(
        [this, point, seen, capture, rule, nearColor, farColor, least, most] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const QPoint pixel = (QPointF(view->toWidget(point)) * view->devicePixelRatioF()).toPoint();
          if (frame.isNull() || !frame.rect().contains(pixel)) {
            m_waitDetail = QStringLiteral("%1,%2 is outside the view's frame").arg(pixel.x()).arg(pixel.y());
            return false;
          }
          *seen = frame.pixelColor(pixel);
          m_waitDetail = QStringLiteral("%1 at %2,%3").arg(seen->name()).arg(pixel.x()).arg(pixel.y());
          if (capture) {
            return true;
          }
          if (rule == QLatin1String("blue-over-red")) {
            m_waitDetail += QStringLiteral(", blue %1 over red %2").arg(seen->blue()).arg(seen->red());
            return seen->blue() > seen->red();
          }
          if (rule == QLatin1String("share")) {
            // The pixel projected on the line from the base to the colour
            // it goes toward, by channels.
            const double dr = farColor.red() - nearColor.red();
            const double dg = farColor.green() - nearColor.green();
            const double db = farColor.blue() - nearColor.blue();
            const double along = (seen->red() - nearColor.red()) * dr + (seen->green() - nearColor.green()) * dg +
                                 (seen->blue() - nearColor.blue()) * db;
            const double share = along / (dr * dr + dg * dg + db * db);
            m_waitDetail += QStringLiteral(", %1 of the way from %2 to %3")
                                .arg(share, 0, 'f', 2)
                                .arg(nearColor.name(), farColor.name());
            return share >= least && share <= most;
          }
          const auto off = [&seen](const QColor& to) {
            return std::abs(seen->red() - to.red()) + std::abs(seen->green() - to.green()) +
                   std::abs(seen->blue() - to.blue());
          };
          m_waitDetail += QStringLiteral(", off %1 from %2 and %3 from %4")
                              .arg(off(nearColor))
                              .arg(nearColor.name())
                              .arg(off(farColor))
                              .arg(farColor.name());
          return off(nearColor) < off(farColor);
        },
        6,
        capture ? QStringLiteral("no view pixel at %1").arg(a.at(1))
                : QStringLiteral("the view's pixel at %1 is not %2").arg(a.at(0), a.mid(1).join(QLatin1Char(' '))),
        [this, variable, seen, capture] {
          if (capture) {
            m_vars.insert(variable, seen->name());
          }
          qDebug().noquote() << QStringLiteral("TestDriver: view point pixel %1").arg(m_waitDetail);
        });
  } else if (name == QLatin1String("expect-view-smooth") || name == QLatin1String("expect-view-stepped")) {
    // expect-view-smooth <most %> | expect-view-stepped <least %>: a
    // command's see-through preview drawn without (with) a pattern of its
    // mesh's triangles (mitcad#1575, GitHub #219). In the view's own frame,
    // the middle of the preview's box on the screen (a square of 0.4 times
    // its smaller side, inside a sphere's outline from any side): the share
    // of pixels where the brightness steps, its second difference across or
    // down over kStep levels, among those where the frame without the
    // previews is flat. Shading varies smoothly, with no such steps; the
    // edges of triangles blended over a flat background have them. What
    // lies behind the preview (a picked plane's axis lines and outline, the
    // grid) steps in both frames: a pixel within kNear pixels of a step of
    // the frame without the previews is not counted, whatever direction
    // that line runs in.
    const bool smooth = name == QLatin1String("expect-view-smooth");
    double limit = 0.0;
    if (!toNumber(a.at(0), limit) || limit < 0.0) {
      fail(line, smooth ? QStringLiteral("expect-view-smooth <most stepped pixels, %>")
                        : QStringLiteral("expect-view-stepped <least stepped pixels, %>"));
      return;
    }
    whenReady(
        [this, limit, smooth] {
          constexpr double kStep = 4.0;
          constexpr double kBehindStep = 2.0;
          constexpr int kNear = 2;
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QRectF box = view->previewScreenBox();
          if (box.isEmpty()) {
            m_waitDetail = QStringLiteral("no preview shown");
            return false;
          }
          const QImage behind = view->grabWithoutPreviews().convertToFormat(QImage::Format_RGB32);
          const QImage frame = view->grabInFull().convertToFormat(QImage::Format_RGB32);
          const qreal scale = view->devicePixelRatioF();
          const double half = 0.2 * std::min(box.width(), box.height()) * scale;
          const QPointF middle = box.center() * scale;
          const QRect area = QRectF(middle.x() - half, middle.y() - half, 2.0 * half, 2.0 * half)
                                 .toAlignedRect()
                                 .intersected(frame.rect().adjusted(kNear + 1, kNear + 1, -kNear - 1, -kNear - 1));
          if (frame.isNull() || behind.size() != frame.size() || area.width() < 40 || area.height() < 40) {
            m_waitDetail = QStringLiteral("the preview's middle is %1 x %2 pixels in the frame")
                               .arg(area.width())
                               .arg(area.height());
            return false;
          }
          const auto brightness = [](const QImage& image, int x, int y) {
            const QRgb c = image.pixel(x, y);
            return 0.299 * qRed(c) + 0.587 * qGreen(c) + 0.114 * qBlue(c);
          };
          const auto step = [&brightness](const QImage& image, int x, int y) {
            const double here = brightness(image, x, y);
            const double across = std::abs(brightness(image, x - 1, y) - 2.0 * here + brightness(image, x + 1, y));
            const double down = std::abs(brightness(image, x, y - 1) - 2.0 * here + brightness(image, x, y + 1));
            return std::max(across, down);
          };
          // The steps of what lies behind, kNear pixels wide on each side.
          const int width = area.width() + 2 * kNear;
          const int height = area.height() + 2 * kNear;
          std::vector<char> busy(static_cast<std::size_t>(width) * static_cast<std::size_t>(height), 0);
          for (int y = 0; y < height; ++y) {
            for (int x = 0; x < width; ++x) {
              if (step(behind, area.left() - kNear + x, area.top() - kNear + y) <= kBehindStep) {
                continue;
              }
              for (int dy = -kNear; dy <= kNear; ++dy) {
                for (int dx = -kNear; dx <= kNear; ++dx) {
                  const int nx = x + dx;
                  const int ny = y + dy;
                  if (nx >= 0 && ny >= 0 && nx < width && ny < height) {
                    busy[static_cast<std::size_t>(ny) * static_cast<std::size_t>(width) + static_cast<std::size_t>(nx)] = 1;
                  }
                }
              }
            }
          }
          long long stepped = 0;
          long long counted = 0;
          double sum = 0.0;
          for (int y = area.top(); y <= area.bottom(); ++y) {
            for (int x = area.left(); x <= area.right(); ++x) {
              const std::size_t at = static_cast<std::size_t>(y - area.top() + kNear) * static_cast<std::size_t>(width) +
                                     static_cast<std::size_t>(x - area.left() + kNear);
              if (busy[at] != 0) {
                continue;
              }
              stepped += step(frame, x, y) > kStep ? 1 : 0;
              ++counted;
              sum += brightness(frame, x, y);
            }
          }
          const long long all = static_cast<long long>(area.width()) * area.height();
          if (counted * 5 < all) {
            m_waitDetail = QStringLiteral("only %1 of %2 pixels have a flat background").arg(counted).arg(all);
            return false;
          }
          const double share = 100.0 * static_cast<double>(stepped) / static_cast<double>(counted);
          m_waitDetail = QStringLiteral("%1 % of %2 pixels stepped (%3 %4 %), brightness %5, "
                                        "%6 x %7 pixels at %8,%9")
                             .arg(share, 0, 'f', 3)
                             .arg(counted)
                             .arg(smooth ? QStringLiteral("most") : QStringLiteral("least"))
                             .arg(limit)
                             .arg(sum / static_cast<double>(counted), 0, 'f', 1)
                             .arg(area.width())
                             .arg(area.height())
                             .arg(area.left())
                             .arg(area.top());
          return smooth ? share <= limit : share >= limit;
        },
        6,
        smooth ? QStringLiteral("the see-through preview's brightness steps (a pattern of triangles)")
               : QStringLiteral("the see-through preview's brightness does not step (no pattern of triangles)"),
        [this, smooth] {
          qDebug().noquote() << QStringLiteral("TestDriver: view %1: %2")
                                    .arg(smooth ? QStringLiteral("smooth") : QStringLiteral("stepped"), m_waitDetail);
        });
  } else if (name == QLatin1String("expect-view-background")) {
    // The view's background as drawn now (mitcad#2145): `dark` and `light`
    // are Follow System's gradients (ViewSettings::automaticColors), else
    // two colours, top and bottom. Waits for a theme change still on its
    // way.
    QString top = a.at(0);
    QString bottom = a.size() > 1 ? a.at(1) : QString();
    if (a.size() == 1 && (top == QLatin1String("dark") || top == QLatin1String("light"))) {
      QColor upper;
      QColor lower;
      ViewSettings::automaticColors(top == QLatin1String("dark"), upper, lower);
      top = upper.name();
      bottom = lower.name();
    }
    if (!QColor::isValidColorName(top) || !QColor::isValidColorName(bottom)) {
      fail(line, QStringLiteral("expect-view-background dark|light|<top> <bottom>, not '%1'")
                     .arg(a.join(QLatin1Char(' '))));
      return;
    }
    const QString wanted = QStringLiteral("%1 %2").arg(QColor(top).name(), QColor(bottom).name());
    whenReady([this, wanted] {
      auto* view = qobject_cast<OcctViewer*>(viewer());
      if (view == nullptr) {
        m_waitDetail = QStringLiteral("no 3D view");
        return false;
      }
      QColor shownTop;
      QColor shownBottom;
      view->backgroundColors(shownTop, shownBottom);
      const QString shown = QStringLiteral("%1 %2").arg(shownTop.name(), shownBottom.name());
      m_waitDetail = QStringLiteral("the view's background is %1, the theme %2")
                         .arg(shown, isDarkTheme() ? QStringLiteral("dark") : QStringLiteral("light"));
      if (shown != wanted) {
        return false;
      }
      qDebug().noquote() << QStringLiteral("TestDriver: view Background %1").arg(shown);
      return true;
    }, 6, QStringLiteral("the view's background is not %1").arg(wanted));
  } else if (name == QLatin1String("capture-view-point-tint")) {
    // capture-view-point-tint <var> <x,y,z> <x,y,z> (mitcad#2569): how much
    // what the view draws at the first model point differs in brightness
    // (0 to 255) from what it draws at the second, beside it on the
    // screen: a see-through object over the background (the uncut
    // stock), 0 where nothing is drawn over it.
    gp_Pnt at;
    gp_Pnt beside;
    if (!modelPoint(a.at(1), at) || !modelPoint(a.at(2), beside)) {
      fail(line, QStringLiteral("capture-view-point-tint <var> <x,y,z> <beside x,y,z>"));
      return;
    }
    const QString variable = a.at(0);
    const auto tint = std::make_shared<double>(0.0);
    whenReady(
        [this, at, beside, tint] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          const QPoint here = (view->toWidgetF(at) * ratio).toPoint();
          const QPoint there = (view->toWidgetF(beside) * ratio).toPoint();
          if (frame.isNull() || !frame.rect().contains(here) || !frame.rect().contains(there)) {
            m_waitDetail = QStringLiteral("%1,%2 or %3,%4 is outside the view's frame")
                               .arg(here.x())
                               .arg(here.y())
                               .arg(there.x())
                               .arg(there.y());
            return false;
          }
          const QColor drawn = frame.pixelColor(here);
          const QColor behind = frame.pixelColor(there);
          *tint = std::abs(brightnessOf(drawn) - brightnessOf(behind));
          m_waitDetail = QStringLiteral("%1: %2 at %3,%4 beside %5 at %6,%7")
                             .arg(*tint, 0, 'f', 1)
                             .arg(drawn.name())
                             .arg(here.x())
                             .arg(here.y())
                             .arg(behind.name())
                             .arg(there.x())
                             .arg(there.y());
          return true;
        },
        6, QStringLiteral("no view pixels at %1 and %2").arg(a.at(1), a.at(2)),
        [this, variable, tint] {
          m_vars.insert(variable, QString::number(*tint, 'f', 1));
          qDebug().noquote() << QStringLiteral("TestDriver: view point tint %1 %2").arg(variable, m_waitDetail);
        });
  } else if (name == QLatin1String("capture-view-edge-contrast")) {
    // capture-view-edge-contrast <var> <beside x,y,z> <x,y,z>...
    // (mitcad#2569): the contrast ratio (WCAG) of a line the view draws
    // through the model points with the background at the first point,
    // beside it on the screen. At each point the pixel within two logical
    // pixels of it that is most unlike the background is the line's; the
    // highest ratio among the points is taken, since a thin line covers a
    // pixel wholly only where it runs through its middle (multisampling).
    gp_Pnt beside;
    std::vector<gp_Pnt> points;
    bool parsed = modelPoint(a.at(1), beside);
    for (int i = 2; parsed && i < a.size(); ++i) {
      gp_Pnt point;
      parsed = modelPoint(a.at(i), point);
      points.push_back(point);
    }
    if (!parsed) {
      fail(line, QStringLiteral("capture-view-edge-contrast <var> <beside x,y,z> <x,y,z>..."));
      return;
    }
    const QString variable = a.at(0);
    const auto contrast = std::make_shared<double>(0.0);
    whenReady(
        [this, beside, points, contrast] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          const QPoint there = (view->toWidgetF(beside) * ratio).toPoint();
          if (frame.isNull() || !frame.rect().contains(there)) {
            m_waitDetail = QStringLiteral("the background's %1,%2 is outside the view's frame").arg(there.x()).arg(there.y());
            return false;
          }
          const QColor background = frame.pixelColor(there);
          const int reach = std::max(1, static_cast<int>(std::lround(2.0 * ratio)));
          double best = 0.0;
          QColor lineColour;
          QPoint found;
          for (const gp_Pnt& point : points) {
            const QPoint centre = (view->toWidgetF(point) * ratio).toPoint();
            for (int dy = -reach; dy <= reach; ++dy) {
              for (int dx = -reach; dx <= reach; ++dx) {
                const QPoint pixel = centre + QPoint(dx, dy);
                if (!frame.rect().contains(pixel)) {
                  continue;
                }
                const QColor colour = frame.pixelColor(pixel);
                const double ratioHere = contrastRatio(colour, background);
                if (ratioHere > best) {
                  best = ratioHere;
                  lineColour = colour;
                  found = pixel;
                }
              }
            }
          }
          if (best <= 0.0) {
            m_waitDetail = QStringLiteral("no point of the line inside the view's frame");
            return false;
          }
          *contrast = best;
          m_waitDetail = QStringLiteral("%1: %2 at %3,%4 on %5 at %6,%7")
                             .arg(best, 0, 'f', 2)
                             .arg(lineColour.name())
                             .arg(found.x())
                             .arg(found.y())
                             .arg(background.name())
                             .arg(there.x())
                             .arg(there.y());
          return true;
        },
        6, QStringLiteral("no line at %1").arg(a.mid(2).join(QLatin1Char(' '))),
        [this, variable, contrast] {
          m_vars.insert(variable, QString::number(*contrast, 'f', 2));
          qDebug().noquote() << QStringLiteral("TestDriver: view edge contrast %1 %2").arg(variable, m_waitDetail);
        });
  } else if (name == QLatin1String("expect-colors-near")) {
    // expect-colors-near <#rrggbb> <#rrggbb> <most> (mitcad#2569): two
    // colours (captured ones as ${var}) apart by at most that much, the
    // sum of their channels' differences.
    const QColor first(a.at(0));
    const QColor second(a.at(1));
    double most = 0.0;
    if (!first.isValid() || !second.isValid() || !toNumber(a.at(2), most) || most < 0.0) {
      fail(line, QStringLiteral("expect-colors-near <#rrggbb> <#rrggbb> <most>, not '%1'").arg(a.join(QLatin1Char(' '))));
      return;
    }
    const int off = std::abs(first.red() - second.red()) + std::abs(first.green() - second.green()) +
                    std::abs(first.blue() - second.blue());
    qDebug().noquote() << QStringLiteral("TestDriver: colors %1 and %2 off by %3").arg(first.name(), second.name()).arg(off);
    if (off > most) {
      fail(line, QStringLiteral("%1 and %2 are off by %3, more than %4")
                     .arg(first.name(), second.name())
                     .arg(off)
                     .arg(most));
    }
  } else if (name == QLatin1String("expect-view-line-solid")) {
    // expect-view-line-solid <x,y,z> <x,y,z> <line colour> <other colour>
    // (mitcad#3035): the line the view draws between two model points is
    // solid all along: in the view's own frame, every device pixel the
    // segment runs through on the screen, but for 8 logical pixels at each
    // end (the points' markers, the lines that meet there), lies nearer the
    // line's colour than the other one (or one of its neighbours one pixel
    // across the line does, for a line's edge on that pixel), but for lone
    // pixels: no run of others longer than one logical pixel, and no more
    // than 2 % of them (a line and its halo at one depth may round apart
    // at a pixel). Where a line loses the depth test
    // to what lies at its own depth (its halo, a profile's outline), what
    // is under it shows there instead: the halo's colour between the dashes
    // of its faint copy through the bodies.
    gp_Pnt from;
    gp_Pnt to;
    const QColor lineColor = namedViewColor(a.at(2));
    const QColor otherColor = namedViewColor(a.at(3));
    if (!modelPoint(a.at(0), from) || !modelPoint(a.at(1), to) || !lineColor.isValid() || !otherColor.isValid()) {
      fail(line, QStringLiteral("expect-view-line-solid <x,y,z> <x,y,z> <line colour> <other colour>"));
      return;
    }
    whenReady(
        [this, from, to, lineColor, otherColor] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          const QPointF start = view->toWidgetF(from) * ratio;
          const QPointF span = view->toWidgetF(to) * ratio - start;
          const double length = std::hypot(span.x(), span.y());
          const double skip = 8.0 * ratio;
          if (frame.isNull() || length < 2.0 * skip + 4.0) {
            m_waitDetail = QStringLiteral("the segment is %1 device pixels long on the screen").arg(length, 0, 'f', 1);
            return false;
          }
          const auto off = [](const QColor& seen, const QColor& wanted) {
            return std::abs(seen.red() - wanted.red()) + std::abs(seen.green() - wanted.green()) +
                   std::abs(seen.blue() - wanted.blue());
          };
          const int steps = static_cast<int>(std::floor(length - 2.0 * skip));
          int samples = 0;
          int wrong = 0;
          int run = 0;
          int longestRun = 0;
          QPoint firstWrong;
          QColor firstColour;
          double firstAlong = 0.0;
          // One device pixel across the line, either side.
          const QPointF across(-span.y() / length, span.x() / length);
          for (int step = 0; step <= steps; ++step) {
            const QPointF at = start + span * ((skip + step) / length);
            // The pixel the point lies in and its neighbours one pixel
            // across the line, the one nearest the line's colour: where the
            // rasterizer puts a line's edge on the point's own pixel (a
            // partly covered pixel, mitcad#3035) the line is still there,
            // while a stretch the line lost shows its wider halo in all
            // three.
            QPoint pixel;
            QColor seen;
            for (const QPoint& candidate : pixelsAcrossLine(at, across)) {
              if (!frame.rect().contains(candidate)) {
                m_waitDetail =
                    QStringLiteral("%1,%2 is outside the view's frame").arg(candidate.x()).arg(candidate.y());
                return false;
              }
              const QColor colour = frame.pixelColor(candidate);
              if (!seen.isValid() || off(colour, lineColor) < off(seen, lineColor)) {
                pixel = candidate;
                seen = colour;
              }
            }
            ++samples;
            if (off(seen, lineColor) >= off(seen, otherColor)) {
              if (wrong == 0) {
                firstWrong = pixel;
                firstColour = seen;
                firstAlong = (skip + step) / length;
              }
              ++wrong;
              longestRun = std::max(longestRun, ++run);
            } else {
              run = 0;
            }
          }
          // The defect is a stretch: a line that loses the depth test to
          // its halo along part of a segment. A lone pixel where the two,
          // drawn at one depth, round apart is not; a run of at most one
          // logical pixel, and at most 2 % of the line, is let through.
          const int mostRun = std::max(1, static_cast<int>(std::ceil(ratio)));
          const bool solid = longestRun <= mostRun && wrong * 50 <= samples;
          m_waitDetail = QStringLiteral("%1 of %2 pixels nearer %3 than %4")
                             .arg(samples - wrong)
                             .arg(samples)
                             .arg(lineColor.name(), otherColor.name());
          // Where the camera puts the line, in device pixels, and the sizes
          // and the target that place comes from (mitcad#6673): a line drawn
          // beside it is told from one not drawn. First, as a test runner
          // quotes only the start of a long line.
          const QPointF end = start + span;
          const gp_Pnt target = view->camera().target;
          m_waitDetail += QStringLiteral(" (line %1,%2 to %3,%4, frame %5x%6, view %7x%8, target %9)")
                              .arg(start.x(), 0, 'f', 2)
                              .arg(start.y(), 0, 'f', 2)
                              .arg(end.x(), 0, 'f', 2)
                              .arg(end.y(), 0, 'f', 2)
                              .arg(frame.width())
                              .arg(frame.height())
                              .arg(qRound(view->width() * ratio))
                              .arg(qRound(view->height() * ratio))
                              .arg(QStringLiteral("%1,%2,%3")
                                       .arg(target.X(), 0, 'f', 2)
                                       .arg(target.Y(), 0, 'f', 2)
                                       .arg(target.Z(), 0, 'f', 2));
          if (wrong > 0) {
            // The frame's pixels in a row, 3 columns either side of the
            // first other one.
            const auto rowAround = [&frame, &firstWrong](int dy) {
              QStringList row;
              for (int dx = -3; dx <= 3; ++dx) {
                const QPoint around = firstWrong + QPoint(dx, dy);
                row << (frame.rect().contains(around) ? frame.pixelColor(around).name() : QStringLiteral("-"));
              }
              return row.join(QLatin1Char(' '));
            };
            m_waitDetail += QStringLiteral(", the first other one %1 at %2,%3, in its row %4")
                                .arg(firstColour.name())
                                .arg(firstWrong.x())
                                .arg(firstWrong.y())
                                .arg(rowAround(0));
            m_waitDetail += QStringLiteral(", the longest run %1 pixel(s), at most %2 let through")
                                .arg(longestRun)
                                .arg(mostRun);
            // Where it is and what the frame shows around it, to tell what
            // drew there: a row of colours per frame row, 4 above to 4 below,
            // 3 columns either side.
            const gp_XYZ place = from.XYZ() + (to.XYZ() - from.XYZ()) * firstAlong;
            m_waitDetail += QStringLiteral(" (the model point %1,%2,%3); around it")
                                .arg(place.X(), 0, 'f', 3)
                                .arg(place.Y(), 0, 'f', 3)
                                .arg(place.Z(), 0, 'f', 3);
            for (int dy = -4; dy <= 4; ++dy) {
              m_waitDetail += QStringLiteral("; row %1: %2").arg(firstWrong.y() + dy).arg(rowAround(dy));
            }
          }
          return solid;
        },
        6, QStringLiteral("the view's line from %1 to %2 is not solid").arg(a.at(0), a.at(1)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view line solid: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("view-point-size")) {
    // view-point-size <framebuffer px>|none|own (mitcad#3761): the size the
    // renderer gets for every shown point cloud, below Point Cloud
    // Display's one-pixel floor too; none draws no points (the frame behind
    // them), own each cloud's size again. Logs "Point cloud marker size:
    // ..." with the GL context's point sizes, without the driver's prefix:
    // the driver's own lines are not searched (record), and the script
    // waits for this one.
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (view == nullptr) {
      fail(line, QStringLiteral("OCCT viewport missing"));
      return;
    }
    double size = 0.0;
    if (a.at(0) == QLatin1String("none")) {
      size = -1.0;
    } else if (a.at(0) != QLatin1String("own") && (!toNumber(a.at(0), size) || !(size > 0.0))) {
      fail(line, QStringLiteral("view-point-size <framebuffer px>|none|own"));
      return;
    }
    qDebug().noquote() << view->setTestPointSize(size);
  } else if (name == QLatin1String("view-point-footprint")) {
    // view-point-footprint <var> <x,y,z> [<background image>] (mitcad#3761):
    // the device pixels a point drawn at the model point lights in the
    // OCCT framebuffer, within 2 pixels of where it projects: each pixel's
    // contrast with the background (the sum of the channels' differences
    // over 765), lit from 0.02. The background is the picture given (the
    // same view without the points, view-point-size none), else the median
    // of the pixels 5 and 7 away. The lit count into ${var}; logs
    // "TestDriver: view point footprint ...".
    gp_Pnt point;
    if (!modelPoint(a.at(1), point)) {
      fail(line, QStringLiteral("view-point-footprint <var> <x,y,z> [<background image>]"));
      return;
    }
    QImage background;
    if (a.size() > 2) {
      background = QImage(a.at(2));
      if (background.isNull()) {
        fail(line, QStringLiteral("view-point-footprint: no picture %1").arg(a.at(2)));
        return;
      }
    }
    const QString variable = a.at(0);
    const QString where = a.at(1);
    const auto lit = std::make_shared<int>(0);
    whenReady(
        [this, point, where, background, lit] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          // The device pixel the point projects into, unrounded until then.
          const QPointF projected = view->toWidgetF(point) * ratio;
          const QPoint pixel(static_cast<int>(std::floor(projected.x())), static_cast<int>(std::floor(projected.y())));
          constexpr int kWithin = 2;
          if (frame.isNull() || !frame.rect().adjusted(kWithin, kWithin, -kWithin, -kWithin).contains(pixel)) {
            m_waitDetail = QStringLiteral("%1,%2 is outside the view's frame").arg(pixel.x()).arg(pixel.y());
            return false;
          }
          if (!background.isNull() && background.size() != frame.size()) {
            m_waitDetail = QStringLiteral("the background picture is %1x%2, the frame %3x%4")
                               .arg(background.width())
                               .arg(background.height())
                               .arg(frame.width())
                               .arg(frame.height());
            return false;
          }
          // The median of 16 pixels around, per channel, when no picture.
          QColor around;
          if (background.isNull()) {
            std::array<std::vector<int>, 3> channels;
            for (const int reach : {5, 7}) {
              for (int dy = -1; dy <= 1; ++dy) {
                for (int dx = -1; dx <= 1; ++dx) {
                  if (dx == 0 && dy == 0) {
                    continue;
                  }
                  const QPoint at(std::clamp(pixel.x() + dx * reach, 0, frame.width() - 1),
                                  std::clamp(pixel.y() + dy * reach, 0, frame.height() - 1));
                  const QColor c = frame.pixelColor(at);
                  channels[0].push_back(c.red());
                  channels[1].push_back(c.green());
                  channels[2].push_back(c.blue());
                }
              }
            }
            int rgb[3] = {0, 0, 0};
            for (std::size_t k = 0; k < 3; ++k) {
              std::vector<int>& values = channels[k];
              std::nth_element(values.begin(), values.begin() + static_cast<std::ptrdiff_t>(values.size() / 2),
                               values.end());
              rgb[k] = values[values.size() / 2];
            }
            around = QColor(rgb[0], rgb[1], rgb[2]);
          }
          int count = 0;
          double summed = 0.0;
          double peak = 0.0;
          QPoint peakAt = pixel;
          for (int dy = -kWithin; dy <= kWithin; ++dy) {
            for (int dx = -kWithin; dx <= kWithin; ++dx) {
              const QPoint at = pixel + QPoint(dx, dy);
              const QColor c = frame.pixelColor(at);
              const QColor b = background.isNull() ? around : background.pixelColor(at);
              const double contrast =
                  (std::abs(c.red() - b.red()) + std::abs(c.green() - b.green()) + std::abs(c.blue() - b.blue())) /
                  765.0;
              if (contrast >= 0.02) {
                ++count;
                summed += contrast;
              }
              if (contrast > peak) {
                peak = contrast;
                peakAt = at;
              }
            }
          }
          *lit = count;
          m_waitDetail = QStringLiteral("at %1: %2 device pixels lit (%3 logical pixels at ratio %4), "
                                        "summed contrast %5, peak %6 at %7,%8, against %9")
                             .arg(where)
                             .arg(count)
                             .arg(count / (ratio * ratio), 0, 'g', 3)
                             .arg(ratio)
                             .arg(summed, 0, 'f', 3)
                             .arg(peak, 0, 'f', 3)
                             .arg(peakAt.x())
                             .arg(peakAt.y())
                             .arg(background.isNull() ? QStringLiteral("the pixels around it")
                                                      : QStringLiteral("the background picture"));
          return true;
        },
        6, QStringLiteral("no view pixels at %1").arg(where),
        [this, variable, lit] {
          m_vars.insert(variable, QString::number(*lit));
          qDebug().noquote() << QStringLiteral("TestDriver: view point footprint %1").arg(m_waitDetail);
        });
  } else if (name == QLatin1String("view-image-difference")) {
    // view-image-difference <image> (mitcad#3761): how the OCCT framebuffer
    // differs from a picture of capture-view-image, pixel by pixel; logs
    // "TestDriver: view image difference: ..." (a record, not a check).
    const QImage original(a.at(0));
    if (original.isNull()) {
      fail(line, QStringLiteral("view-image-difference: no picture %1").arg(a.at(0)));
      return;
    }
    const QString file = QFileInfo(a.at(0)).fileName();
    whenReady(
        [this, original, file] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage current = view->grabInFull();
          if (current.size() != original.size()) {
            m_waitDetail = QStringLiteral("the frame is %1x%2, the picture %3x%4")
                               .arg(current.width())
                               .arg(current.height())
                               .arg(original.width())
                               .arg(original.height());
            return false;
          }
          int differ = 0;
          int clearly = 0;
          int largest = 0;
          for (int y = 0; y < current.height(); ++y) {
            for (int x = 0; x < current.width(); ++x) {
              const QColor p = original.pixelColor(x, y);
              const QColor c = current.pixelColor(x, y);
              const int off =
                  std::abs(p.red() - c.red()) + std::abs(p.green() - c.green()) + std::abs(p.blue() - c.blue());
              if (off > 0) {
                ++differ;
              }
              if (off > 30) {
                ++clearly;
              }
              largest = std::max(largest, off);
            }
          }
          m_waitDetail = QStringLiteral("from %1: %2 of %3x%4 framebuffer pixels differ, %5 by more than 30, "
                                        "the largest by %6 (of 765)")
                             .arg(file)
                             .arg(differ)
                             .arg(current.width())
                             .arg(current.height())
                             .arg(clearly)
                             .arg(largest);
          return true;
        },
        6, QStringLiteral("the view's frame cannot be compared with %1").arg(file),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view image difference %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("capture-view-luminance") || name == QLatin1String("expect-view-luminance")) {
    // capture-view-luminance <var> <x0,y0,x1,y1> and expect-view-luminance
    // <luminance> <x0,y0,x1,y1> <percent> (mitcad#5172): the mean relative
    // luminance of the view's own frame inside a rectangle in fractions of
    // it, into a variable, or waited for until it is within that percentage
    // of a captured one (Anaglyph 3D as bright as the mono picture).
    const bool capture = name == QLatin1String("capture-view-luminance");
    QRectF area;
    double wanted = 0.0;
    double percent = 0.0;
    if (!fractionRect(a.at(1), area) ||
        (!capture && (!toNumber(a.at(0), wanted) || !(wanted > 0.0) || !toNumber(a.at(2), percent) ||
                      !(percent >= 0.0)))) {
      fail(line, capture ? QStringLiteral("capture-view-luminance <var> <x0,y0,x1,y1> (fractions of the view)")
                         : QStringLiteral("expect-view-luminance <luminance> <x0,y0,x1,y1> <percent>"));
      return;
    }
    const QString variable = capture ? a.at(0) : QString();
    const QString where = a.at(1);
    const auto seen = std::make_shared<double>(-1.0);
    whenReady(
        [this, area, where, seen, capture, wanted, percent] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          int pixels = 0;
          *seen = frame.isNull() ? -1.0 : meanLuminance(frame, area, pixels);
          if (*seen < 0.0) {
            m_waitDetail = QStringLiteral("no pixels at %1").arg(where);
            return false;
          }
          m_waitDetail = QStringLiteral("%1 over %2 pixels at %3").arg(*seen, 0, 'f', 4).arg(pixels).arg(where);
          if (capture) {
            return true;
          }
          const double off = 100.0 * (*seen - wanted) / wanted;
          m_waitDetail += QStringLiteral(", wanted %1, off by %2 %").arg(wanted, 0, 'f', 4).arg(off, 0, 'f', 1);
          return std::abs(off) <= percent;
        },
        6,
        capture ? QStringLiteral("no view luminance at %1").arg(where)
                : QStringLiteral("the view's luminance at %1 is not within %2 % of %3").arg(where, a.at(2), a.at(0)),
        [this, variable, seen, capture] {
          if (capture) {
            m_vars.insert(variable, QString::number(*seen, 'g', 9));
          }
          qDebug().noquote() << QStringLiteral("TestDriver: view luminance %1").arg(m_waitDetail);
        });
  } else if (name == QLatin1String("expect-view-line-color")) {
    // expect-view-line-color <x,y,z> <x,y,z> <beside x,y,z> <line colour>
    // <other colour> (mitcad#6972): the line the view draws between the
    // first two model points is in the line's colour. A line one pixel wide
    // covers only some of a pixel's samples, and a pale share of one colour
    // over a gray face can be nearer another, grayer colour than its own.
    // So each pixel along the segment (but for 8 logical pixels at each
    // end) is read as either colour covering a share of it over the face,
    // whose own colour is the pixel at the third point; of the pixel the
    // point lies in and its neighbours one pixel across the line, the one
    // least like the face. Three in four must be covered by two fifths or
    // more (a sloping line passes between two pixels now and then), and none
    // of those may fit the other colour better.
    gp_Pnt from;
    gp_Pnt to;
    gp_Pnt beside;
    const QColor lineColor = namedViewColor(a.at(3));
    const QColor otherColor = namedViewColor(a.at(4));
    if (!modelPoint(a.at(0), from) || !modelPoint(a.at(1), to) || !modelPoint(a.at(2), beside) ||
        !lineColor.isValid() || !otherColor.isValid() || lineColor == otherColor) {
      fail(line, QStringLiteral("expect-view-line-color <x,y,z> <x,y,z> <beside x,y,z> <line colour> <other colour>"));
      return;
    }
    whenReady(
        [this, from, to, beside, lineColor, otherColor] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          const auto pixelAt = [](const QPointF& at) {
            return QPoint(static_cast<int>(std::floor(at.x())), static_cast<int>(std::floor(at.y())));
          };
          const QPointF start = view->toWidgetF(from) * ratio;
          const QPointF span = view->toWidgetF(to) * ratio - start;
          const QPoint facePixel = pixelAt(view->toWidgetF(beside) * ratio);
          const double length = std::hypot(span.x(), span.y());
          const double skip = 8.0 * ratio;
          if (frame.isNull() || length < 2.0 * skip + 4.0) {
            m_waitDetail = QStringLiteral("the segment is %1 device pixels long on the screen").arg(length, 0, 'f', 1);
            return false;
          }
          if (!frame.rect().contains(facePixel)) {
            m_waitDetail = QStringLiteral("the point beside the line is outside the view's frame");
            return false;
          }
          const QColor face = frame.pixelColor(facePixel);
          const std::array<double, 3> faceLight = linearColor(face);
          const auto unlikeFace = [&faceLight](const QColor& seen) {
            const std::array<double, 3> light = linearColor(seen);
            double off = 0.0;
            for (std::size_t i = 0; i < light.size(); ++i) {
              off += (light[i] - faceLight[i]) * (light[i] - faceLight[i]);
            }
            return off;
          };
          const QPointF across(-span.y() / length, span.x() / length);
          const int steps = static_cast<int>(std::floor(length - 2.0 * skip));
          int samples = 0;
          int covered = 0;
          int others = 0;
          QString firstOther;
          QColor strongest = face;
          for (int step = 0; step <= steps; ++step) {
            const QPointF at = start + span * ((skip + step) / length);
            QColor seen;
            double most = -1.0;
            QPoint pixel;
            for (const QPoint& candidate : pixelsAcrossLine(at, across)) {
              if (!frame.rect().contains(candidate)) {
                m_waitDetail =
                    QStringLiteral("%1,%2 is outside the view's frame").arg(candidate.x()).arg(candidate.y());
                return false;
              }
              const QColor colour = frame.pixelColor(candidate);
              if (const double off = unlikeFace(colour); off > most) {
                most = off;
                seen = colour;
                pixel = candidate;
              }
            }
            ++samples;
            if (unlikeFace(seen) > unlikeFace(strongest)) {
              strongest = seen;
            }
            const LineCover own = lineCover(seen, face, lineColor);
            const LineCover other = lineCover(seen, face, otherColor);
            constexpr double kCovered = 0.4;
            if (other.off <= own.off && other.share >= kCovered) {
              if (others == 0) {
                firstOther = QStringLiteral("%1 at %2,%3").arg(seen.name()).arg(pixel.x()).arg(pixel.y());
              }
              ++others;
            } else if (own.off < other.off && own.share >= kCovered) {
              ++covered;
            }
          }
          m_waitDetail = QStringLiteral("%1 of %2 pixels in %3, %4 in %5, over the face's %6; the strongest %7")
                             .arg(covered)
                             .arg(samples)
                             .arg(lineColor.name())
                             .arg(others)
                             .arg(otherColor.name(), face.name(), strongest.name());
          if (others > 0) {
            m_waitDetail += QStringLiteral("; the first of those %1").arg(firstOther);
          }
          return others == 0 && covered * 4 >= samples * 3;
        },
        6,
        QStringLiteral("the line from %1 to %2 is not drawn in %3").arg(a.at(0), a.at(1), a.at(3)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view line color: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-view-line-beside")) {
    // expect-view-line-beside <x,y,z> <x,y,z> <x,y,z> <line colour> <other
    // colour> (mitcad#5450): the line the view draws between the first two
    // model points is drawn on the side of the third one too. In the
    // view's own frame, the device pixels whose centres lie on that side,
    // 0.15 to 0.35 of a pixel from the line's centre (but for 8 logical
    // pixels at each end), are pixels the line covers with a pixel's
    // width: without multisampling the line's own pixels (within half a
    // pixel of its centre along both axes), with it pixels most of whose
    // samples lie within the line. Each counts by how far its colour lies
    // from the other colour (the side's, captured away from the line)
    // towards the line's, 0 to 1; their mean must be at least 0.35. A line
    // drawn over its other side only leaves them nearly the side's colour
    // (none of a pixel's samples on that side drawn): about 0 without
    // multisampling, about 0.1 to 0.25 with four samples, while a line
    // drawn across its width gives 1 without multisampling and about 0.5
    // to 0.75 with four samples.
    gp_Pnt from;
    gp_Pnt to;
    gp_Pnt side;
    const QColor lineColor = namedViewColor(a.at(3));
    const QColor otherColor = namedViewColor(a.at(4));
    if (!modelPoint(a.at(0), from) || !modelPoint(a.at(1), to) || !modelPoint(a.at(2), side) ||
        !lineColor.isValid() || !otherColor.isValid() || lineColor == otherColor) {
      fail(line, QStringLiteral("expect-view-line-beside <x,y,z> <x,y,z> <side x,y,z> <line colour> <other colour>"));
      return;
    }
    whenReady(
        [this, from, to, side, lineColor, otherColor] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          const QPointF start = view->toWidgetF(from) * ratio;
          const QPointF span = view->toWidgetF(to) * ratio - start;
          const double length = std::hypot(span.x(), span.y());
          const double skip = 8.0 * ratio;
          if (frame.isNull() || length < 2.0 * skip + 4.0) {
            m_waitDetail = QStringLiteral("the segment is %1 device pixels long on the screen").arg(length, 0, 'f', 1);
            return false;
          }
          const QPointF along(span.x() / length, span.y() / length);
          QPointF across(-along.y(), along.x());
          const QPointF towards = view->toWidgetF(side) * ratio - start;
          const double sideDistance = towards.x() * across.x() + towards.y() * across.y();
          if (std::abs(sideDistance) < 1.0) {
            m_waitDetail = QStringLiteral("the side's point lies on the line on the screen");
            return false;
          }
          if (sideDistance < 0.0) {
            across = -across;
          }
          // The colour's place between the other colour (0) and the line's (1).
          const double lr = lineColor.redF() - otherColor.redF();
          const double lg = lineColor.greenF() - otherColor.greenF();
          const double lb = lineColor.blueF() - otherColor.blueF();
          const double scale = lr * lr + lg * lg + lb * lb;
          const auto towardsLine = [&](const QColor& seen) {
            const double t = ((seen.redF() - otherColor.redF()) * lr + (seen.greenF() - otherColor.greenF()) * lg +
                              (seen.blueF() - otherColor.blueF()) * lb) /
                             scale;
            return std::clamp(t, 0.0, 1.0);
          };
          const QRectF box = QRectF(start, start + span).normalized().adjusted(-2.0, -2.0, 2.0, 2.0);
          int pixels = 0;
          double sum = 0.0;
          int nearer = 0;
          for (int y = static_cast<int>(std::floor(box.top())); y <= static_cast<int>(std::ceil(box.bottom())); ++y) {
            for (int x = static_cast<int>(std::floor(box.left())); x <= static_cast<int>(std::ceil(box.right()));
                 ++x) {
              const QPointF centre(x + 0.5 - start.x(), y + 0.5 - start.y());
              const double t = centre.x() * along.x() + centre.y() * along.y();
              const double d = centre.x() * across.x() + centre.y() * across.y();
              if (t < skip || t > length - skip || d < 0.15 || d > 0.35) {
                continue;
              }
              if (!frame.rect().contains(x, y)) {
                m_waitDetail = QStringLiteral("%1,%2 is outside the view's frame").arg(x).arg(y);
                return false;
              }
              const double share = towardsLine(frame.pixelColor(x, y));
              sum += share;
              nearer += share > 0.5 ? 1 : 0;
              ++pixels;
            }
          }
          if (pixels < 10) {
            m_waitDetail = QStringLiteral("%1 pixels beside the line").arg(pixels);
            return false;
          }
          const double mean = sum / pixels;
          m_waitDetail = QStringLiteral("%1 pixels beside the line, %2 of the way from %3 to %4 on average, %5 nearer %4")
                             .arg(pixels)
                             .arg(mean, 0, 'f', 2)
                             .arg(otherColor.name(), lineColor.name())
                             .arg(nearer);
          return mean >= 0.35;
        },
        6, QStringLiteral("the line is not drawn on its side towards %1").arg(a.at(2)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view line beside %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("save-library-preview")) {
    // Publish to Library's preview of the design as it would take it now
    // (OcctViewer::libraryPreview, mitcad#5612), saved as a PNG.
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("OCCT viewport missing")); return; }
    const QImage preview = view->libraryPreview();
    if (preview.isNull()) { fail(line, QStringLiteral("no library preview: no body shown")); return; }
    QDir().mkpath(QFileInfo(a.at(0)).absolutePath());
    if (!preview.save(a.at(0))) { fail(line, QStringLiteral("cannot save the library preview")); return; }
    qDebug().noquote() << QStringLiteral("TestDriver: library preview %1 x %2 saved as %3")
                              .arg(preview.width())
                              .arg(preview.height())
                              .arg(a.at(0));
  } else if (name == QLatin1String("save-view-picture")) {
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("OCCT viewport missing")); return; }
    if (!view->grabPicture().save(a.at(0))) fail(line, QStringLiteral("cannot save the view's picture"));
  } else if (name == QLatin1String("expect-drawn-looks")) {
    // expect-drawn-looks <least bodies> [<least instanced copies>]
    // (mitcad#6848): each body of the design drawn in the look it asks for,
    // read from the object that draws it (a copy's: its set's); a body that
    // is not is named. At once, not waited for: a body that comes right
    // later was wrong on the screen.
    double bodies = 0;
    double copies = 0;
    if (!toNumber(a.at(0), bodies) || (a.size() > 1 && !toNumber(a.at(1), copies)) || bodies < 1) {
      fail(line, QStringLiteral("expect-drawn-looks <least bodies> [<least instanced copies>]"));
      return;
    }
    const auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("OCCT viewport missing")); return; }
    const OcctViewer::DrawnLooks drawn = view->drawnLooks();
    qDebug().noquote() << QStringLiteral("TestDriver: drawn looks: %1 bodies, %2 of them instanced copies: %3")
                              .arg(drawn.bodies)
                              .arg(drawn.copies)
                              .arg(drawn.looks.join(QStringLiteral("; ")));
    qDebug().noquote() << QStringLiteral("TestDriver: drawn over the bodies: %1").arg(drawn.over);
    if (!drawn.shaded) {
      fail(line, QStringLiteral("the visual style draws no faces in their colors"));
      return;
    }
    if (!drawn.faults.isEmpty()) {
      fail(line, QStringLiteral("drawn in another look than its own: %1").arg(drawn.faults.join(QStringLiteral("; "))));
      return;
    }
    if (drawn.bodies < bodies || drawn.copies < copies) {
      fail(line, QStringLiteral("%1 bodies and %2 instanced copies drawn, fewer than %3 and %4")
                     .arg(drawn.bodies)
                     .arg(drawn.copies)
                     .arg(bodies)
                     .arg(copies));
      return;
    }
  } else if (name == QLatin1String("stain-drawn-looks")) {
    // stain-drawn-looks <regex of bodies> <#rrggbb> (mitcad#6848).
    auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("OCCT viewport missing")); return; }
    const QRegularExpression bodies(a.at(0));
    const QColor color(a.at(1));
    if (!bodies.isValid() || !color.isValid()) {
      fail(line, QStringLiteral("stain-drawn-looks <regex of bodies> <#rrggbb>"));
      return;
    }
    if (view->stainDrawnLooks(bodies, color) == 0) {
      fail(line, QStringLiteral("no body matches %1").arg(a.at(0)));
      return;
    }
  } else if (name == QLatin1String("expect-drawn-looks-differ")) {
    // expect-drawn-looks-differ <count> <regex> (mitcad#6848): that many
    // bodies, no more, named as drawn in another look, each as the regex.
    double count = 0;
    const QRegularExpression named(a.at(1));
    if (!toNumber(a.at(0), count) || !named.isValid()) {
      fail(line, QStringLiteral("expect-drawn-looks-differ <count> <regex>"));
      return;
    }
    const auto* view = qobject_cast<OcctViewer*>(viewer());
    if (!view) { fail(line, QStringLiteral("OCCT viewport missing")); return; }
    const QStringList faults = view->drawnLooks().faults;
    qDebug().noquote() << QStringLiteral("TestDriver: drawn looks that differ: %1")
                              .arg(faults.isEmpty() ? QStringLiteral("none") : faults.join(QStringLiteral("; ")));
    if (faults.size() != count || faults.filter(named).size() != faults.size()) {
      fail(line, QStringLiteral("not %1 bodies named as %2: %3")
                     .arg(count)
                     .arg(a.at(1), faults.isEmpty() ? QStringLiteral("none") : faults.join(QStringLiteral("; "))));
      return;
    }
  } else if (name == QLatin1String("expect-view-face-unstepped")) {
    // expect-view-face-unstepped <picture> <x,y,z> <half> <most %>
    // (mitcad#5809): a selected face filled without a pattern of its
    // triangles. In the view's frame, a square of `half` logical pixels
    // each way round the model point's place (inside the face, clear of
    // its boundaries, also of those the selection shows through the body,
    // which the picture lacks): the share of pixels where the brightness steps (its
    // second difference across or down over kStep levels, as
    // expect-view-smooth counts them) among those where the picture of the
    // same view without the selection (capture-view-image, same camera)
    // is flat. A face's shading varies smoothly, with or without the
    // selection's fill over it; a fill blended twice in blocks along its
    // triangle edges steps at each block's side (13 levels in the reported
    // frame). The real edges, which step in both, are left out: a pixel
    // within kNear pixels of a step of the picture is not counted. The
    // frame must differ from the picture there by at least kTint (the fill
    // drawn), so that an unselected face never passes.
    const QImage bare = QImage(a.at(0)).convertToFormat(QImage::Format_RGB32);
    gp_Pnt at;
    double half = 0.0;
    double limit = 0.0;
    if (bare.isNull() || !modelPoint(a.at(1), at) || !toNumber(a.at(2), half) || half < 3.0 ||
        !toNumber(a.at(3), limit) || limit < 0.0) {
      fail(line, QStringLiteral("expect-view-face-unstepped <picture> <x,y,z> <half size, logical pixels> "
                                "<most stepped pixels, %>"));
      return;
    }
    const QString file = QFileInfo(a.at(0)).fileName();
    whenReady(
        [this, bare, at, half, limit, file] {
          constexpr double kStep = 4.0;
          constexpr double kBareStep = 2.0;
          constexpr double kTint = 6.0;
          constexpr int kNear = 2;
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull().convertToFormat(QImage::Format_RGB32);
          if (frame.isNull() || frame.size() != bare.size()) {
            m_waitDetail = QStringLiteral("the frame is %1x%2, the picture %3 %4x%5")
                               .arg(frame.width())
                               .arg(frame.height())
                               .arg(file)
                               .arg(bare.width())
                               .arg(bare.height());
            return false;
          }
          const qreal ratio = view->devicePixelRatioF();
          const QPointF middle = view->toWidgetF(at) * ratio;
          const double reach = half * ratio;
          const QRect area = QRectF(middle.x() - reach, middle.y() - reach, 2.0 * reach, 2.0 * reach)
                                 .toAlignedRect()
                                 .intersected(frame.rect().adjusted(kNear + 1, kNear + 1, -kNear - 1, -kNear - 1));
          if (area.width() < 8 || area.height() < 8) {
            m_waitDetail = QStringLiteral("only %1 x %2 pixels round %3,%4 in the frame")
                               .arg(area.width())
                               .arg(area.height())
                               .arg(middle.x(), 0, 'f', 0)
                               .arg(middle.y(), 0, 'f', 0);
            return false;
          }
          const auto brightness = [](const QImage& image, int x, int y) {
            const QRgb c = image.pixel(x, y);
            return 0.299 * qRed(c) + 0.587 * qGreen(c) + 0.114 * qBlue(c);
          };
          const auto step = [&brightness](const QImage& image, int x, int y) {
            const double here = brightness(image, x, y);
            const double across = std::abs(brightness(image, x - 1, y) - 2.0 * here + brightness(image, x + 1, y));
            const double down = std::abs(brightness(image, x, y - 1) - 2.0 * here + brightness(image, x, y + 1));
            return std::max(across, down);
          };
          // The picture's steps (the real edges), kNear pixels wide on each
          // side.
          const int width = area.width() + 2 * kNear;
          const int height = area.height() + 2 * kNear;
          std::vector<char> busy(static_cast<std::size_t>(width) * static_cast<std::size_t>(height), 0);
          for (int y = 0; y < height; ++y) {
            for (int x = 0; x < width; ++x) {
              if (step(bare, area.left() - kNear + x, area.top() - kNear + y) <= kBareStep) {
                continue;
              }
              for (int dy = -kNear; dy <= kNear; ++dy) {
                for (int dx = -kNear; dx <= kNear; ++dx) {
                  const int nx = x + dx;
                  const int ny = y + dy;
                  if (nx >= 0 && ny >= 0 && nx < width && ny < height) {
                    busy[static_cast<std::size_t>(ny) * static_cast<std::size_t>(width) + static_cast<std::size_t>(nx)] = 1;
                  }
                }
              }
            }
          }
          long long stepped = 0;
          long long counted = 0;
          double tint = 0.0;
          // Each pixel of the square as counted (mitcad#6037, for the
          // pictures of a failure): stepped red, left out (near a step of
          // the picture) gray, flat black.
          QImage counts(area.size(), QImage::Format_RGB32);
          const QRgb steppedMark = QColor(Qt::red).rgb();
          const QRgb leftOutMark = QColor(Qt::gray).rgb();
          const QRgb flatMark = QColor(Qt::black).rgb();
          for (int y = area.top(); y <= area.bottom(); ++y) {
            for (int x = area.left(); x <= area.right(); ++x) {
              const QRgb drawn = frame.pixel(x, y);
              const QRgb plain = bare.pixel(x, y);
              tint += (std::abs(qRed(drawn) - qRed(plain)) + std::abs(qGreen(drawn) - qGreen(plain)) +
                       std::abs(qBlue(drawn) - qBlue(plain))) /
                      3.0;
              const std::size_t index = static_cast<std::size_t>(y - area.top() + kNear) * static_cast<std::size_t>(width) +
                                        static_cast<std::size_t>(x - area.left() + kNear);
              if (busy[index] != 0) {
                counts.setPixel(x - area.left(), y - area.top(), leftOutMark);
                continue;
              }
              const bool steps = step(frame, x, y) > kStep;
              counts.setPixel(x - area.left(), y - area.top(), steps ? steppedMark : flatMark);
              stepped += steps ? 1 : 0;
              ++counted;
            }
          }
          const long long all = static_cast<long long>(area.width()) * area.height();
          tint /= static_cast<double>(all);
          // For a failure (mitcad#6037): the frame as checked, and the
          // square enlarged (the picture's, the frame's, its counts).
          m_failurePictures = [frame, bare, counts, area](const QString& prefix) {
            saveFaceSquarePictures(prefix, frame, bare, counts, area);
          };
          if (counted * 2 < all) {
            m_waitDetail = QStringLiteral("only %1 of %2 pixels are flat in %3 (edges there: not inside a face)")
                               .arg(counted)
                               .arg(all)
                               .arg(file);
            return false;
          }
          const double share = 100.0 * static_cast<double>(stepped) / static_cast<double>(counted);
          m_waitDetail = QStringLiteral("%1 % of %2 pixels stepped (most %3 %), %4 from %5 on average, "
                                        "%6 x %7 pixels at %8,%9")
                             .arg(share, 0, 'f', 3)
                             .arg(counted)
                             .arg(limit)
                             .arg(tint, 0, 'f', 1)
                             .arg(file)
                             .arg(area.width())
                             .arg(area.height())
                             .arg(area.left())
                             .arg(area.top());
          return tint >= kTint && share <= limit;
        },
        6,
        QStringLiteral("the selected face steps in brightness inside (a pattern of its triangles), or is not filled"),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view face unstepped: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-view-color-absent") ||
             name == QLatin1String("expect-view-color-present")) {
    // expect-view-color-absent <colour> <x,y,z> <x,y,z> <x,y,z> [<x,y,z> …]
    // (mitcad#5779): in the view's own frame, no device pixel whose centre
    // lies inside the polygon the model points make on the screen (in
    // their order; its part inside the frame) is in the colour or near it
    // (the three channels' differences adding up to at most 40). The
    // colour as namedViewColor reads it (a view colour role's name or
    // #rrggbb). For a region's blue outline that showed in stretches along
    // a fully constrained curve of another colour as the view turned.
    // expect-view-color-present, with the same arguments (mitcad#6991): at
    // least kLeast pixels there are. For a marker drawn as rings, a selected
    // vertex's ball, whose middle pixel is not in its colour.
    const bool present = name == QLatin1String("expect-view-color-present");
    const QColor color = namedViewColor(a.at(0));
    std::vector<gp_Pnt> corners;
    bool parsed = color.isValid();
    for (int i = 1; parsed && i < a.size(); ++i) {
      gp_Pnt point;
      parsed = modelPoint(a.at(i), point);
      corners.push_back(point);
    }
    if (!parsed) {
      fail(line, QStringLiteral("%1 <colour> <x,y,z> <x,y,z> <x,y,z> [<x,y,z> …]").arg(name));
      return;
    }
    whenReady(
        [this, color, corners, present] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          QPolygonF polygon;
          for (const gp_Pnt& corner : corners) {
            polygon << view->toWidgetF(corner) * ratio;
          }
          const QRect bounds = polygon.boundingRect().toAlignedRect().intersected(frame.rect());
          if (frame.isNull() || bounds.isEmpty()) {
            m_waitDetail = QStringLiteral("the polygon lies outside the view's frame");
            return false;
          }
          constexpr int kNear = 40;
          constexpr int kLeast = 10;
          int inside = 0;
          int found = 0;
          QPoint first;
          QColor firstColour;
          for (int y = bounds.top(); y <= bounds.bottom(); ++y) {
            for (int x = bounds.left(); x <= bounds.right(); ++x) {
              if (!polygon.containsPoint(QPointF(x + 0.5, y + 0.5), Qt::OddEvenFill)) {
                continue;
              }
              ++inside;
              const QColor seen = frame.pixelColor(x, y);
              const int off = std::abs(seen.red() - color.red()) + std::abs(seen.green() - color.green()) +
                              std::abs(seen.blue() - color.blue());
              if (off <= kNear) {
                if (found == 0) {
                  first = QPoint(x, y);
                  firstColour = seen;
                }
                ++found;
              }
            }
          }
          m_waitDetail =
              QStringLiteral("%1 pixels inside, %2 in or near %3").arg(inside).arg(found).arg(color.name());
          if (found > 0) {
            m_waitDetail += QStringLiteral(", the first %1 at %2,%3")
                                .arg(firstColour.name())
                                .arg(first.x())
                                .arg(first.y());
          }
          return inside > 0 && (present ? found >= kLeast : found == 0);
        },
        6,
        (present ? QStringLiteral("the view does not show %1 inside the polygon")
                 : QStringLiteral("the view shows %1 inside the polygon"))
            .arg(a.at(0)),
        [this, present] {
          qDebug().noquote() << QStringLiteral("TestDriver: view color %1: %2")
                                    .arg(present ? QStringLiteral("present") : QStringLiteral("absent"), m_waitDetail);
        });
  } else if (name == QLatin1String("expect-view-area")) {
    // expect-view-area near <colour> <most> <x,y,z> <x,y,z> <x,y,z> […] |
    // expect-view-area no-bluer <most> <x,y,z> <x,y,z> <x,y,z> […] |
    // expect-view-area bluer <least> <x,y,z> <x,y,z> <x,y,z> […]
    // (mitcad#7104): in the view's own frame, every device pixel whose
    // centre lies inside the polygon the model points make on the screen (in
    // their order; its part inside the frame) is off the colour by at most
    // <most> (the three channels' differences added up), or has its blue
    // above its red by at most <most>, or by at least <least> (mitcad#7107: a
    // blue fill without gaps). A selection or an edge that shows
    // through a face covers a sample or two of a pixel here and there, which
    // one probed pixel can miss; the selection's blue adds 30 and more to a
    // pixel's blue over its red with one sample of four, the grey faces and
    // their edges stay under 20.
    const bool byColor = a.at(0) == QLatin1String("near");
    const bool bluer = a.at(0) == QLatin1String("bluer");
    const int numberAt = byColor ? 2 : 1;
    const QColor color = byColor ? namedViewColor(a.at(1)) : QColor(Qt::black);
    std::vector<gp_Pnt> corners;
    double most = 0.0;
    bool parsed = (byColor || bluer || a.at(0) == QLatin1String("no-bluer")) && color.isValid() &&
                  toNumber(a.at(numberAt), most) && most >= 0.0;
    for (int i = numberAt + 1; parsed && i < a.size(); ++i) {
      gp_Pnt point;
      parsed = modelPoint(a.at(i), point);
      corners.push_back(point);
    }
    if (!parsed || corners.size() < 3) {
      fail(line, QStringLiteral("expect-view-area near <colour> <most> | no-bluer <most> | bluer <least>, "
                                "<x,y,z> <x,y,z> <x,y,z> [<x,y,z> …]"));
      return;
    }
    whenReady(
        [this, byColor, bluer, color, most = bluer ? -most : most, corners] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          QPolygonF polygon;
          for (const gp_Pnt& corner : corners) {
            polygon << view->toWidgetF(corner) * ratio;
          }
          const QRect bounds = polygon.boundingRect().toAlignedRect().intersected(frame.rect());
          if (frame.isNull() || bounds.isEmpty()) {
            m_waitDetail = QStringLiteral("the polygon lies outside the view's frame");
            return false;
          }
          int inside = 0;
          int over = 0;
          int worst = std::numeric_limits<int>::min();
          QPoint worstAt;
          QColor worstColor;
          for (int y = bounds.top(); y <= bounds.bottom(); ++y) {
            for (int x = bounds.left(); x <= bounds.right(); ++x) {
              if (!polygon.containsPoint(QPointF(x + 0.5, y + 0.5), Qt::OddEvenFill)) {
                continue;
              }
              ++inside;
              const QColor seen = frame.pixelColor(x, y);
              const int off = byColor ? std::abs(seen.red() - color.red()) + std::abs(seen.green() - color.green()) +
                                            std::abs(seen.blue() - color.blue())
                              : bluer ? seen.red() - seen.blue()
                                      : seen.blue() - seen.red();
              over += off > most ? 1 : 0;
              if (off > worst) {
                worst = off;
                worstAt = QPoint(x, y);
                worstColor = seen;
              }
            }
          }
          m_waitDetail = QStringLiteral("%1 pixels inside, %2 over %3, the most %4: %5 at %6,%7")
                             .arg(inside)
                             .arg(over)
                             .arg(most)
                             .arg(inside > 0 ? worst : 0)
                             .arg(worstColor.name())
                             .arg(worstAt.x())
                             .arg(worstAt.y());
          return inside > 0 && over == 0;
        },
        6, QStringLiteral("the view's pixels inside the polygon are not %1 %2").arg(a.at(0), a.at(numberAt)),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: view area: %1").arg(m_waitDetail); });
  } else if (name == QLatin1String("expect-axis-letters")) {
    // expect-axis-letters X|Y|Z … (mitcad#7300): in the view's own frame,
    // where each of the orientation cube's axis letters is written
    // (OcctViewer::cubeAxisLetterBoxes, two pixels more on every side), at
    // least kLeast device pixels are in the axis' color or near it (the
    // three channels' differences adding up to at most kNear: a letter's
    // strokes are a pixel or two wide, their edges blended with what lies
    // behind). The axis itself ends before its letter.
    static const QHash<QString, ColorRole> roles{{QStringLiteral("X"), ColorRole::AxisX},
                                                 {QStringLiteral("Y"), ColorRole::AxisY},
                                                 {QStringLiteral("Z"), ColorRole::AxisZ}};
    if (!std::all_of(a.begin(), a.end(), [](const QString& letter) { return roles.contains(letter); })) {
      fail(line, QStringLiteral("expect-axis-letters X|Y|Z …"));
      return;
    }
    whenReady(
        [this, letters = a] {
          auto* view = qobject_cast<OcctViewer*>(viewer());
          if (view == nullptr || m_main.isNull()) {
            m_waitDetail = QStringLiteral("no 3D view");
            return false;
          }
          view->settleCamera();
          const QImage frame = view->grabInFull();
          const qreal ratio = view->devicePixelRatioF();
          constexpr int kNear = 120;
          constexpr int kLeast = 8;
          int drawn = 0;
          QStringList counts;
          for (const auto& [letter, box] : view->cubeAxisLetterBoxes()) {
            if (!letters.contains(letter)) {
              continue;
            }
            const QColor color = viewColor(roles.value(letter), false);
            const QRectF around = box.adjusted(-2.0, -2.0, 2.0, 2.0);
            const QRect area =
                QRectF(around.topLeft() * ratio, around.size() * ratio).toAlignedRect().intersected(frame.rect());
            int found = 0;
            for (int y = area.top(); y <= area.bottom(); ++y) {
              for (int x = area.left(); x <= area.right(); ++x) {
                const QColor seen = frame.pixelColor(x, y);
                const int off = std::abs(seen.red() - color.red()) + std::abs(seen.green() - color.green()) +
                                std::abs(seen.blue() - color.blue());
                found += off <= kNear ? 1 : 0;
              }
            }
            drawn += found >= kLeast ? 1 : 0;
            counts << QStringLiteral("%1 %2 pixels").arg(letter).arg(found);
          }
          m_waitDetail = counts.isEmpty() ? QStringLiteral("no orientation cube") : counts.join(QStringLiteral(", "));
          return drawn == letters.size();
        },
        6, QStringLiteral("the axes' letters %1 are not drawn at the orientation cube").arg(a.join(QLatin1Char(' '))),
        [this] { qDebug().noquote() << QStringLiteral("TestDriver: axis letters: %1").arg(m_waitDetail); });
  }
}

} // namespace mitcad
