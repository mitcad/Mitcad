// SPDX-License-Identifier: MIT
// Image references in the 3D view (mitcad#782): each shown image a
// textured quad on its plane by its corners, see-through by its opacity,
// drawn with the bodies (hidden behind them) or over them; never picked.
//
// Among themselves the nearer covers the farther, whatever their order in
// the design (mitcad#8110). They are blended, and what is blended writes no
// depth, so they are drawn far to near for the camera of the frame
// (ImageDepthOrder), in one object for those with the bodies and one for
// those over them: the order between OCCT's objects is not ours to choose.
// An image with nothing see-through also leaves its depth, which hides what
// is drawn after it.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstring>
#include <utility>
#include <vector>

#include <QImage>
#include <QtLogging>

#include <AIS_InteractiveContext.hxx>
#include <AIS_InteractiveObject.hxx>
#include <Aspect_PolygonOffsetMode.hxx>
#include <Graphic3d_AlphaMode.hxx>
#include <Graphic3d_ArrayOfTriangles.hxx>
#include <Graphic3d_AspectFillArea3d.hxx>
#include <Graphic3d_Camera.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_Texture2D.hxx>
#include <Graphic3d_TextureParams.hxx>
#include <Graphic3d_ZLayerId.hxx>
#include <Image_PixMap.hxx>
#include <Prs3d_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <SelectMgr_Selection.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../OcctViewer.hpp"
#include "ImageDepthOrder.hpp"
#include "ImageReferences.hpp"

namespace mitcad {
namespace {

// The longest side of an image's texture (pixels): larger images are
// drawn from a smaller copy.
constexpr int kMaxTexture = 4096;

// A texture of the image, its alpha times the opacity (the view blends
// it); rows top down. `opaque`: whether no pixel of it is see-through.
occ::handle<Graphic3d_Texture2D> imageTexture(const QImage& source, double opacity, bool& opaque) {
  opaque = true;
  QImage image = source;
  if (std::max(image.width(), image.height()) > kMaxTexture) {
    image = image.scaled(kMaxTexture, kMaxTexture, Qt::KeepAspectRatio, Qt::SmoothTransformation);
  }
  const QImage straight = image.convertToFormat(QImage::Format_ARGB32);
  occ::handle<Image_PixMap> pixels = new Image_PixMap();
  pixels->InitZero(Image_Format_BGRA, static_cast<std::size_t>(straight.width()),
                   static_cast<std::size_t>(straight.height()));
  pixels->SetTopDown(true);
  const double alpha = std::clamp(opacity, 0.0, 1.0);
  for (int y = 0; y < straight.height(); ++y) {
    // QImage's ARGB32 is B, G, R, A in memory on little-endian machines.
    auto* row = static_cast<unsigned char*>(pixels->ChangeRow(static_cast<std::size_t>(y)));
    std::memcpy(row, straight.constScanLine(y), static_cast<std::size_t>(straight.width()) * 4);
    for (int x = 0; x < straight.width(); ++x) {
      unsigned char& a = row[static_cast<std::size_t>(x) * 4 + 3];
      a = static_cast<unsigned char>(std::lround(a * alpha));
      opaque = opaque && a == 255;
    }
  }
  occ::handle<Graphic3d_Texture2D> texture = new Graphic3d_Texture2D(pixels);
  texture->GetParams()->SetModulate(false);
  texture->GetParams()->SetFilter(Graphic3d_TOTF_BILINEAR);
  return texture;
}

// An image as ImageStack draws it.
struct StackedImage {
  occ::handle<Graphic3d_Texture2D> texture;
  bool depth = false; // leaves its depth
};

// The images of one layer on their planes: triangles between the corners of
// their pieces, both sides, unlit, blended, the farther first; nothing to
// pick.
class ImageStack : public AIS_InteractiveObject {
public:
  ImageStack(const std::vector<std::array<ImagePoint, 4>>& corners, std::vector<StackedImage> images)
      : m_images(std::move(images)), m_depths(corners) {}

  bool AcceptDisplayMode(const int mode) const override { return mode == 0; }

  // Ordered for a camera. Returns whether the order changes: the
  // presentation is to be computed again then.
  bool follow(const occ::handle<Graphic3d_Camera>& camera) {
    const gp_Pnt eye = camera->Eye();
    const gp_Dir direction = camera->Direction();
    std::vector<std::size_t> order =
        m_depths.farToNear(ImageEye{{eye.X(), eye.Y(), eye.Z()},
                                    {direction.X(), direction.Y(), direction.Z()},
                                    !camera->IsOrthographic()});
    if (order == m_order) {
      return false;
    }
    m_order = std::move(order);
    return true;
  }

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>&, const occ::handle<Prs3d_Presentation>& presentation,
               const int mode) override {
    if (mode != 0) {
      return;
    }
    for (const std::size_t index : m_order) {
      const ImagePiece& piece = m_depths.pieces()[index];
      const StackedImage& image = m_images[piece.image];
      if (image.depth) {
        // Drawn with the bodies' faces, and as deep as OCCT draws those: a
        // sketch traced on the image's plane stays in sight, as one on a
        // face does. The blended one below gives it its colour where a face
        // lies on the same plane.
        add(presentation, piece, image.texture, Graphic3d_AlphaMode_Opaque, 1.0f);
      }
      // In front of a face it lies on.
      add(presentation, piece, image.texture, Graphic3d_AlphaMode_Blend, -1.0f);
    }
  }
  void ComputeSelection(const occ::handle<SelectMgr_Selection>&, const int) override {}

private:
  static void add(const occ::handle<Prs3d_Presentation>& presentation, const ImagePiece& piece,
                  const occ::handle<Graphic3d_Texture2D>& texture, Graphic3d_AlphaMode alpha, float offset) {
    // A fan about the first corner: a piece is convex.
    const int corners = static_cast<int>(piece.corners.size());
    if (corners < 3) {
      return;
    }
    occ::handle<Graphic3d_ArrayOfTriangles> fan =
        new Graphic3d_ArrayOfTriangles(corners, (corners - 2) * 3, Graphic3d_ArrayFlags_VertexTexel);
    for (const ImagePiece::Corner& corner : piece.corners) {
      // The texture's rows run top down.
      fan->AddVertex(gp_Pnt(corner.at[0], corner.at[1], corner.at[2]), gp_Pnt2d(corner.across, corner.down));
    }
    for (int i = 3; i <= corners; ++i) {
      fan->AddEdges(1, i - 1, i);
    }
    occ::handle<Graphic3d_AspectFillArea3d> aspect = new Graphic3d_AspectFillArea3d();
    aspect->SetInteriorStyle(Aspect_IS_SOLID);
    aspect->SetShadingModel(Graphic3d_TypeOfShadingModel_Unlit);
    aspect->SetInteriorColor(Quantity_Color(Quantity_NOC_WHITE));
    aspect->SetFaceCulling(Graphic3d_TypeOfBackfacingModel_DoubleSided);
    aspect->SetAlphaMode(alpha);
    aspect->SetPolygonOffsets(Aspect_POM_Fill, offset, offset);
    aspect->SetTextureMap(texture);
    aspect->SetTextureMapOn();
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(aspect);
    group->AddPrimitiveArray(fan);
  }

  std::vector<StackedImage> m_images;
  ImageDepthOrder m_depths;
  std::vector<std::size_t> m_order;
};

} // namespace

void OcctViewer::setImageReferences(const std::vector<ImageReferenceShown>& shown,
                                    const QHash<QString, QImage>& images) {
  for (const occ::handle<AIS_InteractiveObject>& object : m_imageReferences) {
    m_context->Remove(object, false);
  }
  m_imageReferences.clear();
  QHash<QString, ImageTexture> textures;
  std::vector<ImageReferenceShown> drawn;
  // Those with the bodies, and those over them.
  struct Layer {
    std::vector<std::array<ImagePoint, 4>> corners;
    std::vector<StackedImage> images;
  };
  std::array<Layer, 2> layers;
  for (const ImageReferenceShown& image : shown) {
    const QImage picture = images.value(image.sha256);
    if (picture.isNull()) {
      continue; // not decoded: nothing to draw
    }
    // A texture of each image and opacity, kept while it is drawn.
    const QString key = QStringLiteral("%1/%2").arg(image.sha256).arg(image.opacity);
    ImageTexture texture = m_imageTextures.value(key);
    if (texture.texture.IsNull()) {
      texture.texture = imageTexture(picture, image.opacity, texture.opaque);
    }
    textures.insert(key, texture);
    Layer& layer = layers[image.through ? 1 : 0];
    layer.corners.push_back(image.corners);
    // Over the bodies no image leaves its depth: the layer has no depth
    // test, and the sketches after it meet the bodies' depth.
    layer.images.push_back(StackedImage{texture.texture, texture.opaque && !image.through});
    drawn.push_back(image);
  }
  for (std::size_t i = 0; i < layers.size(); ++i) {
    if (layers[i].images.empty()) {
      continue;
    }
    const occ::handle<ImageStack> stack = new ImageStack(layers[i].corners, std::move(layers[i].images));
    stack->follow(m_view->Camera());
    m_context->Display(stack, 0, -1, false);
    if (i == 1) {
      // Over the bodies, under the sketches traced on it (OcctViewer's
      // image layer, before the sketch halos and the top layer).
      m_context->SetZLayer(stack, m_imageLayer);
    }
    m_imageReferences.push_back(stack);
  }
  m_imageTextures = std::move(textures);
  // For UI tests: the layer the see-through ones are in.
  const bool through = std::any_of(drawn.begin(), drawn.end(), [](const ImageReferenceShown& image) { return image.through; });
  if (through && !m_loggedImageLayer) {
    m_loggedImageLayer = true;
    qDebug().noquote() << QStringLiteral("Image references through the bodies: in the image layer, before the sketch halos");
  }
  const QString logged = imageReferencesLog(drawn);
  if (logged != m_loggedImageReferences) {
    m_loggedImageReferences = logged;
    qDebug().noquote() << logged;
  }
  sceneChanged();
}

bool OcctViewer::orderImageReferences() {
  bool changed = false;
  for (const occ::handle<AIS_InteractiveObject>& object : m_imageReferences) {
    const occ::handle<ImageStack> stack = occ::handle<ImageStack>::DownCast(object);
    if (!stack.IsNull() && stack->follow(m_view->Camera())) {
      m_context->Redisplay(stack, false);
      changed = true;
    }
  }
  if (changed) {
    m_view->Invalidate();
  }
  return changed;
}

} // namespace mitcad
