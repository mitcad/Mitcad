// SPDX-License-Identifier: MIT
// Cards over the 3D view painted into images (mitcad#768): see ViewCard.hpp.
#include "ViewCard.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstring>

#include <QColor>
#include <QPainter>
#include <QPainterPath>
#include <QPalette>
#include <QPen>
#include <QRectF>

#include <Graphic3d_AlphaMode.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_TextureParams.hxx>
#include <Image_PixMap.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace mitcad {

void drawViewCard(QPainter& painter, const QRectF& rect, const QPalette& palette) {
  QColor background = palette.color(QPalette::Window);
  background.setAlpha(235);
  QPainterPath path;
  path.addRoundedRect(rect, 6.0, 6.0);
  painter.fillPath(path, background);
  painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
  painter.setBrush(Qt::NoBrush); // only its border: not the marker's dot's colour
  painter.drawPath(path);
}

void ViewCard::setImage(const QImage& image, const QPoint& origin) {
  const QImage straight = image.convertToFormat(QImage::Format_ARGB32);
  occ::handle<Image_PixMap> pixels = new Image_PixMap();
  pixels->InitZero(Image_Format_BGRA, static_cast<std::size_t>(straight.width()),
                   static_cast<std::size_t>(straight.height()));
  pixels->SetTopDown(true);
  // QImage's ARGB32 is B, G, R, A in memory on little-endian machines.
  for (int y = 0; y < straight.height(); ++y) {
    std::memcpy(pixels->ChangeRow(static_cast<std::size_t>(y)), straight.constScanLine(y),
                static_cast<std::size_t>(straight.width()) * 4);
  }
  // A new texture for each image: OCCT uploads a texture of an aspect once.
  m_texture = new Graphic3d_Texture2D(pixels);
  m_texture->GetParams()->SetModulate(false);
  m_texture->GetParams()->SetFilter(Graphic3d_TOTF_NEAREST); // texel for pixel
  m_width = straight.width();
  m_height = straight.height();
  m_origin = origin;
}

void ViewCard::Compute(const occ::handle<PrsMgr_PresentationManager>&,
                       const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  if (mode != 0 || m_texture.IsNull() || m_width <= 0 || m_height <= 0) {
    return;
  }
  // In pixels, y up, the origin at m_origin of the image.
  const double left = -m_origin.x();
  const double right = m_width - m_origin.x();
  const double top = m_origin.y();
  const double bottom = m_origin.y() - m_height;
  occ::handle<Graphic3d_ArrayOfTriangles> quad = new Graphic3d_ArrayOfTriangles(4, 6, Graphic3d_ArrayFlags_VertexTexel);
  quad->AddVertex(gp_Pnt(left, bottom, 0), gp_Pnt2d(0, 0));
  quad->AddVertex(gp_Pnt(right, bottom, 0), gp_Pnt2d(1, 0));
  quad->AddVertex(gp_Pnt(right, top, 0), gp_Pnt2d(1, 1));
  quad->AddVertex(gp_Pnt(left, top, 0), gp_Pnt2d(0, 1));
  quad->AddEdges(1, 2, 3);
  quad->AddEdges(1, 3, 4);
  occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
  aspect->SetInteriorStyle(Aspect_IS_SOLID);
  aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
  aspect->SetInteriorColor(Quantity_Color(Quantity_NOC_WHITE));
  aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
  aspect->SetAlphaMode(Graphic3d_AlphaMode_Blend);
  aspect->SetTextureMap(m_texture);
  aspect->SetTextureMapOn();
  const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
  group->SetGroupPrimitivesAspect(aspect);
  group->AddPrimitiveArray(quad);
}

QImage viewCardImage(const QSizeF& size, qreal ratio) {
  QImage image(std::max(1, static_cast<int>(std::ceil(size.width() * ratio))),
               std::max(1, static_cast<int>(std::ceil(size.height() * ratio))), QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::transparent);
  return image;
}

occ::handle<Graphic3d_MarkerImage> viewMarkerImage(const QImage& image) {
  // Straight alpha, rows top down.
  const QImage rgba = image.convertToFormat(QImage::Format_RGBA8888);
  occ::handle<Image_PixMap> pixels = new Image_PixMap();
  if (rgba.isNull() ||
      !pixels->InitTrash(Image_Format_RGBA, static_cast<std::size_t>(rgba.width()),
                         static_cast<std::size_t>(rgba.height()))) {
    return occ::handle<Graphic3d_MarkerImage>();
  }
  pixels->SetTopDown(true);
  for (int row = 0; row < rgba.height(); ++row) {
    std::memcpy(pixels->ChangeRow(static_cast<std::size_t>(row)), rgba.constScanLine(row),
                static_cast<std::size_t>(rgba.width()) * 4);
  }
  return new Graphic3d_MarkerImage(pixels);
}

void showViewCard(const occ::handle<AIS_InteractiveContext>& context, const occ::handle<AIS_InteractiveObject>& card,
                  bool shown, Graphic3d_ZLayerId layer) {
  if (!shown) {
    if (context->IsDisplayed(card)) {
      context->Erase(card, false);
    }
    return;
  }
  if (context->IsDisplayed(card)) {
    context->Redisplay(card, false);
    return;
  }
  // A card taken away keeps the presentation it had: without this the one
  // shown again had its old picture (mitcad#6074: a finished airflow's legend
  // still said "the flow so far").
  card->SetToUpdate();
  context->Display(card, 0, -1, false);
  context->SetZLayer(card, layer);
}

} // namespace mitcad
