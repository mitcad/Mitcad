// SPDX-License-Identifier: MIT
//
// The letters X, Y and Z at the axes in the 3D view: the orientation cube's
// (view/ViewCube.cpp) and the CAM work zeros' (view/CamStockOverlay.cpp).
// They are the only text OCCT draws there; everything else written in the
// view is a picture.
//
// OCCT writes them as text of its own (OpenGl_Text: a font's glyphs in one
// large texture, their corners in two small vertex buffers). On Windows
// with Intel's OpenGL 4.3 driver (HD Graphics 4200 to 5000 and Iris 5100 and
// 5200, ig75icd64.dll) MitCad 0.97.0 ended in that text's glDrawArrays, in
// the driver, as another design was opened (mitcad#7300, GitHub
// mitcad/Mitcad#2024). There the letters are pictures instead, drawn as the
// sketch points' markers are: the same font, height, colour and place.
//
// MITCAD_VIEWPORT_AXIS_LETTERS decides when set, for a diagnosis: "text" or
// "pictures", on every driver.
#pragma once

#include <QString>

#include <AIS_Trihedron.hxx>
#include <Geom_Axis2Placement.hxx>
#include <Prs3d_Presentation.hxx>
#include <Prs3d_TextAspect.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

struct AxisLetters {
  bool pictures = false;
  // MITCAD_VIEWPORT_AXIS_LETTERS was unset, empty or one of its values.
  bool knownValue = true;
  // The session log's line; empty where OCCT's text is drawn as ever.
  QString line;
};

// How the letters are drawn, for MITCAD_VIEWPORT_AXIS_LETTERS's value
// (empty when unset) and the driver's GL_VENDOR, GL_RENDERER and GL_VERSION
// ("4.3.0 - Build 20.19.15.5171"); `windows` is the platform.
AxisLetters axisLetters(const QString& variable, const QString& vendor, const QString& renderer,
                        const QString& version, bool windows);

// Adds a letter to the presentation, in a group of its own: its bottom left
// at `at`, upright on the screen at the aspect's height in pixels. As OCCT's
// text, or as a picture in the aspect's colour.
void addAxisLetter(const occ::handle<Prs3d_Presentation>& presentation, const occ::handle<Prs3d_TextAspect>& aspect,
                   const QString& letter, const gp_Pnt& at, bool picture);

// OCCT's trihedron whose letters can be pictures.
class LetteredTrihedron : public AIS_Trihedron {
  DEFINE_STANDARD_RTTI_INLINE(LetteredTrihedron, AIS_Trihedron)
public:
  LetteredTrihedron(const occ::handle<Geom_Axis2Placement>& axes, bool pictures)
      : AIS_Trihedron(axes), m_pictures(pictures) {}

  // True when it changed: the caller then redisplays it.
  bool setLetterPictures(bool pictures);

protected:
  void Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
               const occ::handle<Prs3d_Presentation>& presentation, const int mode) override;

private:
  bool m_pictures = false;
};

} // namespace mitcad
