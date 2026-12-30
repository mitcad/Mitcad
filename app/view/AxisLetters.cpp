// SPDX-License-Identifier: MIT
#include "AxisLetters.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <map>
#include <tuple>

#include <QColor>
#include <QFont>
#include <QFontMetricsF>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QPointF>
#include <QRegularExpression>

#include <Aspect_TypeOfMarker.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_AspectMarker3d.hxx>
#include <Graphic3d_AspectText3d.hxx>
#include <Graphic3d_Group.hxx>
#include <Graphic3d_MarkerImage.hxx>
#include <Image_PixMap.hxx>
#include <Prs3d_DatumAspect.hxx>
#include <Prs3d_DatumParts.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_Text.hxx>
#include <Quantity_Color.hxx>
#include <TCollection_ExtendedString.hxx>
#include <gp_Dir.hxx>

#include "ViewportSamples.hpp"

namespace mitcad {
namespace {

// Intel's OpenGL 4.3 driver for Windows: the one of the report. Its later
// processors' drivers give 4.4 and more, the earlier ones 4.0 and less, and
// Mesa's versions have no "- Build".
bool intelGl43(const QString& version) {
  static const QRegularExpression pattern(QStringLiteral("^4\\.3\\.\\d+ - Build "));
  return pattern.match(version).hasMatch();
}

// The letter in `color`, as high as OCCT's text of `height` (the font's em
// in pixels), its line's bottom left in the picture's middle: a marker's
// picture is drawn with its middle at its point. The colour is the
// picture's own: OCCT's unlit shader, which draws a point without a normal,
// shows a coloured picture as it is and leaves the marker's colour out
// (Graphic3d_ShaderManager::getStdProgramUnlit). One picture for a letter,
// a height and a colour, for every view.
occ::handle<Graphic3d_MarkerImage> letterPicture(const QString& letter, int height, const QColor& color) {
  static std::map<std::tuple<QString, int, QRgb>, occ::handle<Graphic3d_MarkerImage>> made;
  const std::tuple<QString, int, QRgb> key(letter, height, color.rgb());
  if (const auto found = made.find(key); found != made.end()) {
    return found->second;
  }
  // The cube's face names' fonts (viewCubeLabelPath).
  QFont font;
  font.setFamilies({QStringLiteral("Segoe UI"), QStringLiteral("Helvetica Neue"), QStringLiteral("Inter"),
                    QStringLiteral("DejaVu Sans")});
  font.setStyleHint(QFont::SansSerif);
  font.setWeight(QFont::Bold);
  font.setPixelSize(height);
  const QFontMetricsF metrics(font);
  const double reach = std::max(metrics.horizontalAdvance(letter), metrics.ascent() + metrics.descent());
  const int half = static_cast<int>(std::ceil(reach)) + 1;
  QImage drawn(2 * half, 2 * half, QImage::Format_ARGB32_Premultiplied);
  drawn.fill(Qt::transparent);
  {
    QPainterPath path;
    path.addText(QPointF(half, half - metrics.descent()), font, letter);
    QPainter painter(&drawn);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.fillPath(path, Qt::white);
  }
  occ::handle<Image_PixMap> pixels = new Image_PixMap();
  if (!pixels->InitTrash(Image_Format_RGBA, static_cast<std::size_t>(drawn.width()),
                         static_cast<std::size_t>(drawn.height()))) {
    return occ::handle<Graphic3d_MarkerImage>();
  }
  // A marker's picture is read from its bottom row up, whatever it says of
  // itself (Graphic3d_ShaderManager flips gl_PointCoord): the last row first.
  pixels->SetTopDown(false);
  for (int y = 0; y < drawn.height(); ++y) {
    std::uint8_t* row = pixels->ChangeRow(static_cast<std::size_t>(y));
    for (int x = 0; x < drawn.width(); ++x) {
      // The colour everywhere, also where nothing shows: no dark rim
      // where the picture is drawn between two pixels.
      *row++ = static_cast<std::uint8_t>(color.red());
      *row++ = static_cast<std::uint8_t>(color.green());
      *row++ = static_cast<std::uint8_t>(color.blue());
      *row++ = static_cast<std::uint8_t>(qAlpha(drawn.pixel(x, y)));
    }
  }
  occ::handle<Graphic3d_MarkerImage> picture = new Graphic3d_MarkerImage(pixels);
  made.emplace(key, picture);
  return picture;
}

} // namespace

AxisLetters axisLetters(const QString& variable, const QString& vendor, const QString& renderer,
                        const QString& version, bool windows) {
  AxisLetters chosen;
  const QString value = variable.trimmed().toLower();
  if (value == QLatin1String("pictures") || value == QLatin1String("text")) {
    chosen.pictures = value == QLatin1String("pictures");
    chosen.line = QStringLiteral("View axis letters drawn as %1 (MITCAD_VIEWPORT_AXIS_LETTERS=%1)").arg(value);
    return chosen;
  }
  chosen.knownValue = value.isEmpty();
  chosen.pictures = windows && intelGraphics(vendor, renderer) && intelGl43(version);
  if (chosen.pictures) {
    chosen.line = QStringLiteral("View axis letters drawn as pictures on Intel's OpenGL 4.3 driver (mitcad#7300); "
                                 "MITCAD_VIEWPORT_AXIS_LETTERS=text draws them as text");
  }
  return chosen;
}

void addAxisLetter(const occ::handle<Prs3d_Presentation>& presentation, const occ::handle<Prs3d_TextAspect>& aspect,
                   const QString& letter, const gp_Pnt& at, bool picture) {
  const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
  if (!picture) {
    Prs3d_Text::Draw(group, aspect, TCollection_ExtendedString(letter.toUtf8().constData(), true), at);
    return;
  }
  double red = 0.0;
  double green = 0.0;
  double blue = 0.0;
  aspect->Aspect()->Color().Values(red, green, blue, Quantity_TOC_sRGB);
  const QColor color = QColor::fromRgbF(static_cast<float>(red), static_cast<float>(green), static_cast<float>(blue));
  // OCCT's text takes the whole pixels of its height.
  const occ::handle<Graphic3d_MarkerImage> image =
      letterPicture(letter, std::max(2, static_cast<int>(aspect->Height())), color);
  if (image.IsNull()) {
    return;
  }
  // White as the marker's colour, as every picture in the view has it.
  occ::handle<Graphic3d_AspectMarker3d> marker =
      new Graphic3d_AspectMarker3d(Aspect_TOM_USERDEFINED, Quantity_Color(Quantity_NOC_WHITE), 1.0);
  marker->SetMarkerImage(image);
  group->SetGroupPrimitivesAspect(marker);
  occ::handle<Graphic3d_ArrayOfPoints> point = new Graphic3d_ArrayOfPoints(1);
  point->AddVertex(at);
  group->AddPrimitiveArray(point);
}

bool LetteredTrihedron::setLetterPictures(bool pictures) {
  if (pictures == m_pictures) {
    return false;
  }
  m_pictures = pictures;
  SetToUpdate();
  return true;
}

void LetteredTrihedron::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                                const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  setOwnDatumAspect(); // never the aspect every object shares
  const occ::handle<Prs3d_DatumAspect> datum = myDrawer->DatumAspect();
  datum->SetDrawLabels(!m_pictures);
  AIS_Trihedron::Compute(manager, presentation, mode);
  if (mode != 0 || !m_pictures) {
    return;
  }
  // Where AIS_Trihedron writes them: at the axes' ends.
  const occ::handle<Geom_Axis2Placement>& axes = Component();
  const auto add = [&](Prs3d_DatumParts part, const gp_Dir& direction, const QString& letter) {
    if (datum->DrawDatumPart(part)) {
      const gp_Pnt end(axes->Location().XYZ() + direction.XYZ() * datum->AxisLength(part));
      addAxisLetter(presentation, datum->TextAspect(part), letter, end, true);
    }
  };
  add(Prs3d_DatumParts_XAxis, axes->XDirection(), QStringLiteral("X"));
  add(Prs3d_DatumParts_YAxis, axes->YDirection(), QStringLiteral("Y"));
  add(Prs3d_DatumParts_ZAxis, axes->Direction(), QStringLiteral("Z"));
}

} // namespace mitcad
