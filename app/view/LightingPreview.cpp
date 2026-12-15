// SPDX-License-Identifier: MIT
#include "view/LightingPreview.hpp"

#include <algorithm>
#include <array>
#include <cmath>

#include <QLinearGradient>
#include <QPaintEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPolygonF>

#include "framework/Theme.hpp"

namespace mitcad {
namespace {

// The box's faces seen from an isometric view, in the camera's frame.
constexpr std::array<double, 3> kTopFace = {0.0, 0.816497, 0.57735};
constexpr std::array<double, 3> kRightFace = {0.707107, -0.408248, 0.57735};
constexpr std::array<double, 3> kLeftFace = {-0.707107, -0.408248, 0.57735};

int channel(double linear) { return int(std::lround(srgbFromLinear(linear) * 255.0)); }

} // namespace

LightingPreview::LightingPreview(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("lightingPreview"));
  setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  const QColor mid = palette().color(QPalette::Mid);
  m_top = mid;
  m_bottom = mid;
  m_body = viewColor(ColorRole::Body, false);
}

void LightingPreview::setLighting(const ViewLighting& lighting) {
  if (lighting == m_lighting) {
    return;
  }
  m_lighting = lighting;
  changed();
}

void LightingPreview::setBrightness(double scale) {
  if (scale == m_brightness) {
    return;
  }
  m_brightness = scale;
  changed();
}

void LightingPreview::setBackground(const QColor& top, const QColor& bottom) {
  if (top == m_top && bottom == m_bottom) {
    return;
  }
  m_top = top;
  m_bottom = bottom;
  changed();
}

void LightingPreview::setBodyColor(const QColor& color) {
  if (color == m_body) {
    return;
  }
  m_body = color;
  changed();
}

void LightingPreview::changed() {
  m_image = QImage();
  update();
}

QSize LightingPreview::sizeHint() const { return {360, 150}; }

QSize LightingPreview::minimumSizeHint() const { return {240, 120}; }

QImage LightingPreview::render(const QSize& size, double ratio) const {
  const double scale = ratio > 0.0 ? ratio : 1.0;
  const int width = std::max(1, int(std::lround(size.width() * scale)));
  const int height = std::max(1, int(std::lround(size.height() * scale)));
  QImage image(width, height, QImage::Format_ARGB32_Premultiplied);
  const double body[3] = {linearFromSrgb(m_body.redF()), linearFromSrgb(m_body.greenF()),
                          linearFromSrgb(m_body.blueF())};
  // A face of `normal` lit as the view lights a body: the body color times
  // the light, and the body material's highlight over it (kBodySpecular);
  // each channel clipped at white.
  const auto shade = [this, &body](const std::array<double, 3>& normal) {
    const LinearRgb light = lightReaching(m_lighting, normal, m_brightness);
    const LinearRgb shine = highlightReaching(m_lighting, normal, kBodyShininess, m_brightness);
    return qRgb(channel(body[0] * light.red + kBodySpecular[0] * shine.red),
                channel(body[1] * light.green + kBodySpecular[1] * shine.green),
                channel(body[2] * light.blue + kBodySpecular[2] * shine.blue));
  };
  {
    QPainter painter(&image);
    QLinearGradient gradient(0.0, 0.0, 0.0, double(height));
    gradient.setColorAt(0.0, m_top);
    gradient.setColorAt(1.0, m_bottom);
    painter.fillRect(QRect(0, 0, width, height), gradient);
  }
  // The sphere, a pixel at a time, its outline blended into the background.
  const double radius = std::max(4.0, std::min(height * 0.4, width * 0.2));
  const double cx = width * 0.3;
  const double cy = height * 0.5;
  for (int y = std::max(0, int(cy - radius) - 1); y < std::min(height, int(cy + radius) + 2); ++y) {
    auto* row = reinterpret_cast<QRgb*>(image.scanLine(y));
    for (int x = std::max(0, int(cx - radius) - 1); x < std::min(width, int(cx + radius) + 2); ++x) {
      const double dx = (x + 0.5 - cx) / radius;
      const double dy = (y + 0.5 - cy) / radius;
      const double distance = std::sqrt(dx * dx + dy * dy);
      const double cover = std::clamp((1.0 - distance) * radius + 0.5, 0.0, 1.0);
      if (cover <= 0.0) {
        continue;
      }
      const double inside = std::min(distance, 1.0);
      const double nx = distance > 0.0 ? dx / distance * inside : 0.0;
      const double ny = distance > 0.0 ? -dy / distance * inside : 0.0;
      const double nz = std::sqrt(std::max(0.0, 1.0 - nx * nx - ny * ny));
      const QRgb lit = shade({nx, ny, nz});
      const QRgb under = row[x];
      const auto mix = [cover](int a, int b) { return int(std::lround(a * cover + b * (1.0 - cover))); };
      row[x] = qRgb(mix(qRed(lit), qRed(under)), mix(qGreen(lit), qGreen(under)), mix(qBlue(lit), qBlue(under)));
    }
  }
  // The box: its three faces flat, with the bodies' edges around them.
  {
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    const double side = radius * 0.95;
    const QPointF center(width * 0.72, height * 0.5);
    const double across = side * 0.866025;
    const QPointF top(center.x(), center.y() - side);
    const QPointF upperRight(center.x() + across, center.y() - side * 0.5);
    const QPointF lowerRight(center.x() + across, center.y() + side * 0.5);
    const QPointF bottom(center.x(), center.y() + side);
    const QPointF lowerLeft(center.x() - across, center.y() + side * 0.5);
    const QPointF upperLeft(center.x() - across, center.y() - side * 0.5);
    const bool dark = (m_top.lightnessF() + m_bottom.lightnessF()) * 0.5 < 0.5;
    QPen edge(viewColor(ColorRole::Edge, dark));
    edge.setWidthF(scale);
    edge.setJoinStyle(Qt::RoundJoin);
    painter.setPen(edge);
    const auto face = [&painter, &shade](const QPolygonF& outline, const std::array<double, 3>& normal) {
      painter.setBrush(QColor(shade(normal)));
      painter.drawPolygon(outline);
    };
    face(QPolygonF({top, upperRight, center, upperLeft}), kTopFace);
    face(QPolygonF({center, upperRight, lowerRight, bottom}), kRightFace);
    face(QPolygonF({upperLeft, center, bottom, lowerLeft}), kLeftFace);
  }
  image.setDevicePixelRatio(scale);
  return image;
}

void LightingPreview::paintEvent(QPaintEvent* event) {
  Q_UNUSED(event);
  const double ratio = devicePixelRatioF();
  if (m_image.isNull() || m_image.devicePixelRatio() != ratio ||
      m_image.size() != QSize(int(std::lround(width() * ratio)), int(std::lround(height() * ratio)))) {
    m_image = render(size(), ratio);
  }
  QPainter painter(this);
  painter.drawImage(QPointF(0.0, 0.0), m_image);
}

} // namespace mitcad
