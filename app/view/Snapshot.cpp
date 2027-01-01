// SPDX-License-Identifier: MIT
// A snapshot of the view (mitcad#649, app/COMMANDS.md "Measurement
// objects"): OcctViewer::snapshot renders the view offscreen at a chosen
// size through OCCT's V3d_View::ToPixMap (a framebuffer of that size, so
// the picture is sharp, not the view's pixels scaled), without the
// orientation cube, and draws the shown measurements over it at the
// picture's scale. A transparent background is worked out from two renders,
// one over black and one over white: where they differ is the background,
// and how much tells each pixel's coverage (its edges stay smooth).
// A rendered view's image is in the picture only when the picture has its
// camera and the view's aspect; otherwise the bodies are drawn as under no
// image (mitcad#4886: it was stretched over every turntable frame).
// OcctViewer::offscreenFrame is a snapshot in place of the view's own frame
// while the view is not on the screen (mitcad#6143).
#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <vector>

#include <QColor>
#include <QImage>
#include <QPainter>
#include <QtLogging>

#include <Aspect_GradientFillMethod.hxx>
#include <Graphic3d_BufferType.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_CameraTile.hxx>
#include <Image_PixMap.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <Standard_Failure.hxx>
#include <V3d_ImageDumpOptions.hxx>

#include "../OcctViewer.hpp"
#include "FrameRateLine.hpp"
#include "MeasurementDrawing.hpp"
#include "PickCloseUpPlace.hpp"
#include "ViewPaintLayer.hpp"

namespace mitcad {
namespace {

// The bytes of a pixel's red, green and blue in a pixmap's format, and
// its size; none for formats read through PixelColor.
struct Layout {
  int size = 0;
  int red = 0;
  int green = 1;
  int blue = 2;
};

std::optional<Layout> layoutOf(Image_Format format) {
  switch (format) {
  case Image_Format_RGB:
    return Layout{3, 0, 1, 2};
  case Image_Format_BGR:
    return Layout{3, 2, 1, 0};
  case Image_Format_RGB32:
  case Image_Format_RGBA:
    return Layout{4, 0, 1, 2};
  case Image_Format_BGR32:
  case Image_Format_BGRA:
    return Layout{4, 2, 1, 0};
  default:
    return std::nullopt;
  }
}

// A pixmap as an opaque image, its top row first.
QImage imageOf(const Image_PixMap& pixmap) {
  const int width = static_cast<int>(pixmap.SizeX());
  const int height = static_cast<int>(pixmap.SizeY());
  QImage image(width, height, QImage::Format_RGB32);
  if (image.isNull()) {
    return image;
  }
  const std::optional<Layout> layout = layoutOf(pixmap.Format());
  for (int y = 0; y < height; ++y) {
    auto* out = reinterpret_cast<QRgb*>(image.scanLine(y));
    // Row(0) is the top row whichever way the pixmap's rows are stored.
    const std::uint8_t* row = pixmap.Row(static_cast<std::size_t>(y));
    for (int x = 0; x < width; ++x) {
      if (layout) {
        const std::uint8_t* p = row + static_cast<std::ptrdiff_t>(x) * layout->size;
        out[x] = qRgb(p[layout->red], p[layout->green], p[layout->blue]);
      } else {
        const Quantity_ColorRGBA rgba = pixmap.PixelColor(x, y);
        const Quantity_Color& c = rgba.GetRGB();
        const auto byte = [](double v) { return static_cast<int>(std::clamp(v, 0.0, 1.0) * 255.0 + 0.5); };
        out[x] = qRgb(byte(c.Red()), byte(c.Green()), byte(c.Blue()));
      }
    }
  }
  return image;
}

// The view rendered offscreen at `size`; null when it could not be.
// `adjustAspect`: the camera takes the picture's aspect (a whole view); not
// for a tile of the view, which keeps the view's (closeUpPicture).
QImage dump(const occ::handle<V3d_View>& view, const QSize& size, bool adjustAspect = true) {
  Image_PixMap pixmap;
  V3d_ImageDumpOptions options;
  options.Width = size.width();
  options.Height = size.height();
  options.BufferType = Graphic3d_BT_RGB;
  options.ToAdjustAspect = adjustAspect;
  if (!view->ToPixMap(pixmap, options) || pixmap.IsEmpty()) {
    return QImage();
  }
  return imageOf(pixmap);
}

// The picture with an alpha channel from the same render over black and
// over white: over white each channel is lighter by what the background
// shows through, (1 - alpha) * 255; over black the colour is premultiplied.
QImage matte(const QImage& black, const QImage& white) {
  if (black.size() != white.size() || black.isNull()) {
    return black;
  }
  QImage out(black.size(), QImage::Format_ARGB32);
  for (int y = 0; y < black.height(); ++y) {
    const auto* b = reinterpret_cast<const QRgb*>(black.constScanLine(y));
    const auto* w = reinterpret_cast<const QRgb*>(white.constScanLine(y));
    auto* o = reinterpret_cast<QRgb*>(out.scanLine(y));
    for (int x = 0; x < black.width(); ++x) {
      const int through = ((qRed(w[x]) - qRed(b[x])) + (qGreen(w[x]) - qGreen(b[x])) + (qBlue(w[x]) - qBlue(b[x]))) / 3;
      const int alpha = 255 - std::clamp(through, 0, 255);
      if (alpha <= 0) {
        o[x] = qRgba(0, 0, 0, 0);
        continue;
      }
      const auto straight = [alpha](int premultiplied) { return std::min(255, premultiplied * 255 / alpha); };
      o[x] = qRgba(straight(qRed(b[x])), straight(qGreen(b[x])), straight(qBlue(b[x])), alpha);
    }
  }
  return out;
}

} // namespace

QImage OcctViewer::snapshot(const QSize& size, bool transparent, bool withMeasurements, const QString& group) {
  // No picture after a graphics reset the view could not recover from
  // (mitcad#5587): its context is lost until MitCad restarts.
  if (m_glLostForGood || m_view.IsNull() || m_view->Window().IsNull() || size.width() <= 0 ||
      size.height() <= 0) {
    return QImage();
  }
  makeCurrent();
  // OCCT draws the picture in its context: the view's own EGL one where
  // Qt runs on GLX (mitcad#2292), Qt's made current again after.
  std::optional<ViewGlCurrent> current;
  current.emplace(*this);
  // The orientation cube stays out of the picture.
  const bool cube = !m_orientationCube.IsNull() && m_context->IsDisplayed(m_orientationCube);
  if (cube) {
    m_context->Erase(m_orientationCube, false);
  }
  // So do the drawings over the view it draws itself (mitcad#2296): a
  // picture of the view's pixels, never in a snapshot as widgets.
  const bool frameRate = m_frameRateLine != nullptr && m_frameRateLine->takeOut();
  std::vector<ViewPaintLayer*> layers;
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (layer && layer->takeOutPicture()) {
      layers.push_back(layer.data());
    }
  }
  // A rendered view's image only where it is of the picture's camera and
  // aspect (mitcad#4886): else the bodies are drawn, never the image
  // stretched over the picture.
  QString renderedWhy;
  const bool renderedOut = takeOutRenderedImage(size, renderedWhy);
  if (renderedOut) {
    qDebug().noquote() << QStringLiteral("Snapshot %1 x %2: the rendered image left out (%3)")
                              .arg(size.width())
                              .arg(size.height())
                              .arg(renderedWhy);
  }
  // No card lies over the picture: a flow's lines whole (mitcad#6074). The
  // next frame cuts them again.
  clipFlowPictures(false);
  orderImageReferences(); // for the picture's camera (mitcad#8110)
  QImage image;
  try {
    if (transparent) {
      m_view->SetBgGradientStyle(Aspect_GradientFillMethod_None);
      m_view->SetBackgroundColor(Quantity_Color(0.0, 0.0, 0.0, Quantity_TOC_RGB));
      const QImage black = dump(m_view, size);
      m_view->SetBackgroundColor(Quantity_Color(1.0, 1.0, 1.0, Quantity_TOC_RGB));
      const QImage white = dump(m_view, size);
      image = matte(black, white);
    } else {
      image = dump(m_view, size);
    }
  } catch (const Standard_Failure& failure) {
    qWarning().noquote() << QStringLiteral("Snapshot failed: %1").arg(QString::fromUtf8(failure.what()));
    image = QImage();
  }
  if (transparent) {
    applyBackground();
  }
  if (cube) {
    m_context->Display(m_orientationCube, 0, 0, false);
  }
  if (renderedOut) {
    putBackRenderedImage();
  }
  for (ViewPaintLayer* layer : layers) {
    layer->putBackPicture();
  }
  if (frameRate) {
    m_frameRateLine->putBack();
  }
  m_view->Invalidate();
  current.reset();
  doneCurrent();
  update();
  if (image.isNull() || !withMeasurements || m_measurements.empty() || width() <= 0) {
    return image;
  }
  // The measurements at the picture's scale: its pixels per view pixel.
  const double scale = static_cast<double>(image.width()) / width();
  const MeasurementProjection project = [this, scale](const gp_Pnt& p) -> std::optional<QPointF> {
    return toWidgetF(p) * scale;
  };
  std::vector<MeasurementShape> shapes;
  for (const MeasurementDisplay& m : m_measurements) {
    if (!group.isEmpty() && m.group != group) {
      continue; // another group's (mitcad#702)
    }
    shapes.push_back(layoutMeasurement(m, project, scale));
  }
  // In the tone of the picture's own background (mitcad#902); a transparent
  // one's that of the view.
  // Auto's ink against the picture itself (mitcad#902).
  const QColor tone = measurementPictureTone(image);
  const MeasurementBackdrop backdrop{image.convertToFormat(QImage::Format_ARGB32), 1.0};
  QPainter painter(&image);
  paintMeasurements(painter, shapes, tone.isValid() ? tone : sketchHaloColor(), measurementFont(font(), scale), scale,
                    transparent ? nullptr : &backdrop);
  return image;
}

QImage OcctViewer::offscreenFrame() {
  const qreal ratio = devicePixelRatioF();
  QImage frame = snapshot(size() * ratio, false, true);
  if (frame.isNull()) {
    return frame;
  }
  frame.setDevicePixelRatio(ratio);
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (layer) {
      layer->paintOver(frame);
    }
  }
  return frame;
}

QImage OcctViewer::snapshotFrom(const occ::handle<Graphic3d_Camera>& camera, const QSize& size, gp_Dir* direction) {
  if (m_view.IsNull() || camera.IsNull()) {
    return QImage();
  }
  // The view's camera object stays (its owners keep the handle): its
  // values are swapped for the frame's and back.
  const occ::handle<Graphic3d_Camera> own = new Graphic3d_Camera(m_view->Camera());
  m_view->Camera()->Copy(camera);
  if (direction != nullptr) {
    *direction = m_view->Camera()->Direction();
  }
  // Drawn about the group the frame's camera looks at, as a frame of the
  // view is (mitcad#7100): the view may look at another one.
  followViewGroup();
  QImage image = snapshot(size, false, false);
  m_view->Camera()->Copy(own);
  followViewGroup();
  m_view->Invalidate();
  update();
  return image;
}

QImage OcctViewer::camSetupPicture(const occ::handle<Graphic3d_Camera>& camera, const QSize& size) {
  if (m_view.IsNull() || camera.IsNull()) {
    return QImage();
  }
  const WithoutShadingEffects bare(*this); // for a printed sheet (mitcad#8209)
  // The toolpaths and Simulate's tool out of the picture, shown again as
  // they are shown (mode 0, never picked) after it.
  std::vector<occ::handle<AIS_InteractiveObject>> hidden;
  for (const occ::handle<AIS_InteractiveObject>& object : {m_camToolpaths, m_camToolpathTool, m_camToolSolid}) {
    if (!object.IsNull() && m_context->IsDisplayed(object)) {
      m_context->Erase(object, false);
      hidden.push_back(object);
    }
  }
  // The view's camera object stays (its owners keep the handle): its
  // values are swapped for the picture's and back.
  const occ::handle<Graphic3d_Camera> own = new Graphic3d_Camera(m_view->Camera());
  m_view->Camera()->Copy(camera);
  const QImage clear = snapshot(size, true, false);
  m_view->Camera()->Copy(own);
  for (const occ::handle<AIS_InteractiveObject>& object : hidden) {
    m_context->Display(object, 0, -1, false);
  }
  m_view->Invalidate();
  update();
  if (clear.isNull()) {
    return QImage();
  }
  // Over white, as printed.
  QImage image(clear.size(), QImage::Format_RGB32);
  image.fill(Qt::white);
  QPainter painter(&image);
  painter.drawImage(0, 0, clear);
  painter.end();
  return image;
}

QImage OcctViewer::closeUpPicture(const QRectF& source, double zoom, QRectF* drawn) {
  if (m_glLostForGood || m_view.IsNull() || m_view->Window().IsNull() || source.isEmpty() || zoom <= 0.0 ||
      width() <= 0 || height() <= 0) {
    return QImage();
  }
  // In device pixels: the view as large as `zoom` times its frame (the
  // tile's whole), and the source's part of it (closeUpTile, mitcad#3738).
  const qreal ratio = devicePixelRatioF();
  const std::optional<CloseUpTile> part = closeUpTile(source, size(), ratio, zoom);
  if (!part) {
    return QImage();
  }
  const int totalHeight = part->total.height();
  const int left = part->tile.left();
  const int top = part->tile.top();
  const int tileWidth = part->tile.width();
  const int tileHeight = part->tile.height();
  Graphic3d_CameraTile tile;
  tile.TotalSize = NCollection_Vec2<int>(part->total.width(), totalHeight);
  tile.TileSize = NCollection_Vec2<int>(tileWidth, tileHeight);
  // From the lower left corner, as OCCT counts it.
  tile.Offset = NCollection_Vec2<int>(left, totalHeight - top - tileHeight);
  tile.IsTopDown = false;
  makeCurrent();
  std::optional<ViewGlCurrent> current;
  current.emplace(*this);
  // Neither the orientation cube nor the drawings over the view.
  const bool cube = !m_orientationCube.IsNull() && m_context->IsDisplayed(m_orientationCube);
  if (cube) {
    m_context->Erase(m_orientationCube, false);
  }
  const bool frameRate = m_frameRateLine != nullptr && m_frameRateLine->takeOut();
  std::vector<ViewPaintLayer*> layers;
  for (const QPointer<ViewPaintLayer>& layer : m_paintLayers) {
    if (layer && layer->takeOutPicture()) {
      layers.push_back(layer.data());
    }
  }
  // The view's camera object stays (its owners keep the handle): the tile
  // is set on it for the picture and taken off again.
  const occ::handle<Graphic3d_Camera> own = new Graphic3d_Camera(m_view->Camera());
  orderImageReferences(); // no frame may have followed the camera yet (mitcad#8110)
  QImage image;
  try {
    m_view->Camera()->SetTile(tile);
    image = dump(m_view, QSize(tileWidth, tileHeight), false);
  } catch (const Standard_Failure& failure) {
    qWarning().noquote() << QStringLiteral("Close-up failed: %1").arg(QString::fromUtf8(failure.what()));
    image = QImage();
  }
  m_view->Camera()->SetTile(Graphic3d_CameraTile());
  m_view->Camera()->Copy(own);
  if (cube) {
    m_context->Display(m_orientationCube, 0, 0, false);
  }
  for (ViewPaintLayer* layer : layers) {
    layer->putBackPicture();
  }
  if (frameRate) {
    m_frameRateLine->putBack();
  }
  m_view->Invalidate();
  current.reset();
  doneCurrent();
  update();
  if (!image.isNull()) {
    image.setDevicePixelRatio(ratio);
    if (drawn != nullptr) {
      // What the tile shows, in the view's widget pixels (mitcad#3738), so
      // that marks placed by it lie on what it shows.
      *drawn = part->drawn;
    }
  }
  return image;
}

} // namespace mitcad
