// SPDX-License-Identifier: MIT
// The axes' letters in the 3D view (view/AxisLetters.hpp, mitcad#7300,
// GitHub mitcad/Mitcad#2024): on the reported driver neither the orientation
// cube nor a CAM work zero's arrows hold any text of OCCT's, whose draw
// ended MitCad there, and each has its letters as pictures instead, the
// right way up; on any other driver they stay OCCT's text.
// OCCT's context without a window, a view or an OpenGL context.
#include "UnitTests.hpp"

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>

#include <OpenGl_Element.hxx>
#include <OpenGl_GraphicDriver.hxx>
#include <OpenGl_Group.hxx>

#include <AIS_InteractiveContext.hxx>
#include <AIS_ViewCube.hxx>
#include <Aspect_DisplayConnection.hxx>
#include <Aspect_TypeOfMarker.hxx>
#include <Geom_Axis2Placement.hxx>
#include <Graphic3d_Aspects.hxx>
#include <Graphic3d_FrameStatsData.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MarkerImage.hxx>
#include <Image_PixMap.hxx>
#include <Prs3d_DatumAspect.hxx>
#include <Prs3d_DatumParts.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_Presentation.hxx>
#include <Prs3d_TextAspect.hxx>
#include <PrsMgr_Presentation.hxx>
#include <PrsMgr_PresentationManager.hxx>
#include <Quantity_Color.hxx>
#include <V3d_Viewer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "view/AxisLetters.hpp"
#include "view/ViewCube.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "axis_letters.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

struct Letters {
  std::size_t texts = 0;    // OCCT's text elements
  std::size_t pictures = 0; // groups drawn with a picture at a point
  bool upright = true;      // every picture's ink above and right of its point
  bool colored = true;      // every picture in its own axis' text colour
};

// Whether the picture's ink is above and right of its middle as OpenGL
// draws it: a sprite's first row in memory is its lowest.
bool aboveAndRight(const Image_PixMap& image) {
  bool ink = false;
  for (std::size_t row = 0; row < image.SizeY(); ++row) {
    const std::uint8_t* pixel = image.Data() + row * image.SizeRowBytes();
    for (std::size_t column = 0; column < image.SizeX(); ++column) {
      if (pixel[column * image.SizePixelBytes() + 3] < 128) {
        continue;
      }
      if (row < image.SizeY() / 2 || column < image.SizeX() / 2) {
        return false;
      }
      ink = true;
    }
  }
  return ink;
}

// Whether the whole picture is in `color`. OCCT's unlit shader, which draws a
// point, shows a coloured picture as it is and leaves the marker's colour
// out: white letters could not be told from a light view.
bool inColor(const Image_PixMap& image, const Quantity_Color& color) {
  double wanted[3] = {0.0, 0.0, 0.0};
  color.Values(wanted[0], wanted[1], wanted[2], Quantity_TOC_sRGB);
  for (std::size_t row = 0; row < image.SizeY(); ++row) {
    const std::uint8_t* pixel = image.Data() + row * image.SizeRowBytes();
    for (std::size_t column = 0; column < image.SizeX(); ++column) {
      for (std::size_t channel = 0; channel < 3; ++channel) {
        if (std::abs(pixel[column * image.SizePixelBytes() + channel] - wanted[channel] * 255.0) > 1.0) {
          return false;
        }
      }
    }
  }
  return true;
}

// The letters in the object's presentation of mode 0, the one displayed. Not
// AIS_InteractiveObject::Presentation(): that is the one of the object's own
// display mode, which is -1 until it is set, and none.
Letters lettersOf(const occ::handle<AIS_InteractiveContext>& context,
                  const occ::handle<AIS_InteractiveObject>& object) {
  Letters letters;
  const occ::handle<Prs3d_Presentation> presentation = context->MainPrsMgr()->Presentation(object, 0);
  CHECK(!presentation.IsNull(), "the object is displayed");
  if (presentation.IsNull()) {
    return letters;
  }
  Graphic3d_FrameStatsDataTmp counted;
  counted.Reset();
  for (int i = 1; i <= presentation->Groups().Length(); ++i) {
    const occ::handle<OpenGl_Group> group = occ::handle<OpenGl_Group>::DownCast(presentation->Groups().Value(i));
    for (const OpenGl_ElementNode* node = group.IsNull() ? nullptr : group->FirstNode(); node != nullptr;
         node = node->next) {
      node->elem->UpdateDrawStats(counted, false);
    }
    const occ::handle<Graphic3d_Aspects> aspects =
        group.IsNull() ? occ::handle<Graphic3d_Aspects>() : group->Aspects();
    if (!aspects.IsNull() && aspects->MarkerType() == Aspect_TOM_USERDEFINED && !aspects->MarkerImage().IsNull()) {
      const Image_PixMap& image = *aspects->MarkerImage()->GetImage();
      letters.upright = letters.upright && aboveAndRight(image);
      // In the axes' order: X, Y, Z.
      constexpr Prs3d_DatumParts axes[3] = {Prs3d_DatumParts_XAxis, Prs3d_DatumParts_YAxis, Prs3d_DatumParts_ZAxis};
      letters.colored =
          letters.colored && letters.pictures < 3 &&
          inColor(image, object->Attributes()->DatumAspect()->TextAspect(axes[letters.pictures])->Aspect()->Color());
      ++letters.pictures;
    }
  }
  letters.texts = counted[Graphic3d_FrameStatsCounter_NbElemsTextNotCulled];
  return letters;
}

} // namespace

int axisLettersTests() {
  using namespace mitcad;
  failures = 0;

  // The report's driver, and its neighbours: another platform, a later Intel
  // driver, another vendor's of the same version.
  const QString intel = QStringLiteral("Intel");
  const QString hd4600 = QStringLiteral("Intel(R) HD Graphics 4600");
  const QString reported = QStringLiteral("4.3.0 - Build 20.19.15.5171");
  CHECK(axisLetters(QString(), intel, hd4600, reported, true).pictures, "pictures on the reported driver");
  CHECK(!axisLetters(QString(), intel, hd4600, reported, false).pictures, "text on another platform");
  CHECK(!axisLetters(QString(), intel, QStringLiteral("Intel(R) HD Graphics 620"),
                     QStringLiteral("4.5.0 - Build 31.0.101.2141"), true)
             .pictures,
        "text on a later Intel driver");
  CHECK(!axisLetters(QString(), QStringLiteral("NVIDIA Corporation"), QStringLiteral("GeForce GTX 1070/PCIe/SSE2"),
                     QStringLiteral("4.3.0 NVIDIA 580.88"), true)
             .pictures,
        "text on another vendor's driver");
  CHECK(!axisLetters(QStringLiteral("text"), intel, hd4600, reported, true).pictures, "the variable decides");

  const occ::handle<OpenGl_GraphicDriver> driver =
      new OpenGl_GraphicDriver(occ::handle<Aspect_DisplayConnection>(), false);
  const occ::handle<V3d_Viewer> viewer = new V3d_Viewer(driver);
  const occ::handle<AIS_InteractiveContext> context = new AIS_InteractiveContext(viewer);

  // Displayed first and changed then, as the view does once it knows its
  // driver: no text may stay behind.
  const occ::handle<AIS_ViewCube> cube = makeViewCube();
  context->Display(cube, 0, -1, false);
  Letters drawn = lettersOf(context, cube);
  CHECK(drawn.texts == 3 && drawn.pictures == 0, "the cube's three letters as text");
  CHECK(setViewCubeAxisPictures(*cube, true), "the cube's letters change");
  context->Redisplay(cube, false);
  drawn = lettersOf(context, cube);
  CHECK(drawn.texts == 0, "no text of OCCT's left in the cube");
  CHECK(drawn.pictures == 3 && drawn.upright, "the cube's three letters as pictures, upright at their points");
  CHECK(drawn.colored, "the cube's letters in their axes' colours");

  const occ::handle<LetteredTrihedron> arrows = new LetteredTrihedron(
      new Geom_Axis2Placement(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), false);
  context->Display(arrows, 0, -1, false);
  drawn = lettersOf(context, arrows);
  CHECK(drawn.texts == 3 && drawn.pictures == 0, "a work zero's three letters as text");
  CHECK(arrows->setLetterPictures(true), "a work zero's letters change");
  context->Redisplay(arrows, false);
  drawn = lettersOf(context, arrows);
  CHECK(drawn.texts == 0 && drawn.pictures == 3 && drawn.upright, "a work zero's three letters as pictures");
  CHECK(drawn.colored, "a work zero's letters in their axes' colours");
  return failures;
}
MITCAD_UNIT_TEST(axisLettersTests);
