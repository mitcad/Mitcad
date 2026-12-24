// SPDX-License-Identifier: MIT
// Cards over the 3D view painted into images and drawn by the view itself
// (mitcad#768): Print Analysis' marker and legend (PrintOverlay.cpp) and
// the simulation results' legend (SimulationResultsOverlay.cpp,
// mitcad#1335). An image's pixels are the view's: the card keeps its size
// on the screen and faces it, and is not repainted at each frame the view
// draws, as a widget over the view would be.
#pragma once

#include <QImage>
#include <QPoint>
#include <QSizeF>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Graphic3d_MarkerImage.hxx>
#include <Graphic3d_Texture2D.hxx>
#include <Graphic3d_ZLayerId.hxx>

class QPainter;
class QPalette;
class QRectF;

namespace mitcad {

// A card over the view, as the view's banner draws one: the window's
// colour a little see-through, a rounded border.
void drawViewCard(QPainter& painter, const QRectF& rect, const QPalette& palette);

// An image of `size` (the view's logical pixels) at the ratio, cleared,
// for QPainter to paint in.
QImage viewCardImage(const QSizeF& size, qreal ratio);

// An image as OCCT's marker image, drawn pixel for pixel at a point; null for
// an empty image. The marker's aspect is white: OCCT multiplies the image's
// colors by its color.
occ::handle<Graphic3d_MarkerImage> viewMarkerImage(const QImage& image);

// A card painted into an image, drawn pixel for pixel where its transform
// persistence puts it. Not pickable, and not part of what a fit takes in.
class ViewCard : public AIS_InteractiveObject {
public:
  ViewCard() { SetInfiniteState(true); }

  // The image (any format) and where in it, in pixels from its top left
  // corner, the presentation's origin lies.
  void setImage(const QImage& image, const QPoint& origin);
  // The same image with its origin elsewhere, also outside of it (a label
  // beside its point); a card that is shown is displayed again.
  void setOrigin(const QPoint& origin) { m_origin = origin; }

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override;
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  occ::handle<Graphic3d_Texture2D> m_texture;
  int m_width = 0;
  int m_height = 0;
  QPoint m_origin;
};

// Shows the card in the layer as it is now, or takes it away.
void showViewCard(const occ::handle<AIS_InteractiveContext>& context, const occ::handle<AIS_InteractiveObject>& card,
                  bool shown, Graphic3d_ZLayerId layer);

} // namespace mitcad
