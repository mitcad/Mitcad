// SPDX-License-Identifier: MIT
// Preferences › Display › Selection color and Selected line width
// (mitcad#1803): the selection role's blue and Normal by default; kept in
// the settings (view/selectionColor, view/selectedLineWidth) and read back,
// unknown values the defaults; the widths in logical pixels, every one
// wider than a plain edge, Thin under Normal under Thick. Hover color
// (mitcad#3270) under view/hoverColor, apart from them. Selected face color
// (mitcad#4295) under view/selectedFaceColor: no key follows Selection color.
#include "UnitTests.hpp"
#include "view/SelectionLook.hpp"

#include <cstdio>

#include <QSettings>
#include <QTemporaryDir>

#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selection_look.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int selectionLookTests() {
  using mitcad::SelectedLineWidth;
  using mitcad::SelectionLook;
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);

  // The defaults: the selection role's blue, Normal.
  const SelectionLook defaults = SelectionLook::load(settings);
  CHECK(defaults.color == mitcad::viewColor(mitcad::ColorRole::Select, false));
  CHECK(defaults.color == mitcad::defaultSelectionColor());
  CHECK(defaults.width == SelectedLineWidth::Normal);
  CHECK(defaults.describe() ==
        QStringLiteral("color %1, line width normal").arg(mitcad::defaultSelectionColor().name()));

  // Kept and read back under their keys.
  SelectionLook chosen;
  chosen.color = QColor(QStringLiteral("#d02090"));
  chosen.width = SelectedLineWidth::Thick;
  chosen.save(settings);
  settings.sync();
  CHECK(settings.value(QStringLiteral("view/selectionColor")).toString() == QStringLiteral("#d02090"));
  CHECK(settings.value(QStringLiteral("view/selectedLineWidth")).toString() == QStringLiteral("thick"));
  CHECK(SelectionLook::load(settings) == chosen);
  CHECK(SelectionLook::load(settings) != defaults);
  CHECK(chosen.describe() == QStringLiteral("color #d02090, line width thick"));

  // Unknown values are the defaults.
  settings.setValue(QStringLiteral("view/selectionColor"), QStringLiteral("not a color"));
  settings.setValue(QStringLiteral("view/selectedLineWidth"), QStringLiteral("huge"));
  CHECK(SelectionLook::load(settings) == defaults);

  // The ids round trip.
  for (const SelectedLineWidth width : {SelectedLineWidth::Thin, SelectedLineWidth::Normal, SelectedLineWidth::Thick}) {
    CHECK(mitcad::selectedLineWidthFromId(mitcad::selectedLineWidthId(width)) == width);
  }
  CHECK(!mitcad::selectedLineWidthFromId(QStringLiteral("medium")).has_value());

  // The widths: every one wider than a plain edge and than the one before,
  // a face's boundary narrower than an edge.
  double previous = mitcad::kPlainEdgeWidth;
  for (const SelectedLineWidth width : {SelectedLineWidth::Thin, SelectedLineWidth::Normal, SelectedLineWidth::Thick}) {
    CHECK(mitcad::selectedEdgeWidth(width) > previous);
    CHECK(mitcad::selectedBoundaryWidth(width) > mitcad::kPlainEdgeWidth);
    CHECK(mitcad::selectedBoundaryWidth(width) < mitcad::selectedEdgeWidth(width));
    previous = mitcad::selectedEdgeWidth(width);
  }
  CHECK(mitcad::selectedEdgeWidth(SelectedLineWidth::Normal) == 4.0);
  CHECK(mitcad::selectedBoundaryWidth(SelectedLineWidth::Normal) == 3.0);

  // Hover color (mitcad#3270): the hover role's by default, not the
  // selection's; kept under its own key and read back opaque; a value that
  // is not a colour is the default; the selection's settings stay as they
  // were, and the hover's when the selection's change.
  QSettings hoverSettings(directory.filePath(QStringLiteral("hover.ini")), QSettings::IniFormat);
  CHECK(mitcad::defaultHoverColor() == mitcad::viewColor(mitcad::ColorRole::Hover, false));
  CHECK(mitcad::defaultHoverColor().rgb() != mitcad::defaultSelectionColor().rgb());
  CHECK(mitcad::loadHoverColor(hoverSettings) == mitcad::defaultHoverColor());
  SelectionLook selectionBefore;
  selectionBefore.color = QColor(QStringLiteral("#d02090"));
  selectionBefore.save(hoverSettings);
  mitcad::storeHoverColor(hoverSettings, QColor(0x20, 0xc0, 0x40, 0x80));
  hoverSettings.sync();
  CHECK(hoverSettings.value(QStringLiteral("view/hoverColor")).toString() == QStringLiteral("#20c040"));
  CHECK(mitcad::loadHoverColor(hoverSettings) == QColor(QStringLiteral("#20c040")));
  CHECK(mitcad::loadHoverColor(hoverSettings).alpha() == 255);
  CHECK(SelectionLook::load(hoverSettings) == selectionBefore);
  SelectionLook selectionAfter = selectionBefore;
  selectionAfter.color = QColor(QStringLiteral("#3050a0"));
  selectionAfter.save(hoverSettings);
  CHECK(mitcad::loadHoverColor(hoverSettings) == QColor(QStringLiteral("#20c040")));
  hoverSettings.setValue(QStringLiteral("view/hoverColor"), QStringLiteral("not a color"));
  CHECK(mitcad::loadHoverColor(hoverSettings) == mitcad::defaultHoverColor());

  // Selected face color (mitcad#4295): no key follows Selection color;
  // kept under its own key and read back opaque; a value that is not a
  // colour is no colour of its own; Selection color, Hover color and the
  // face colour independent; without one the key is removed.
  QSettings faceSettings(directory.filePath(QStringLiteral("faces.ini")), QSettings::IniFormat);
  CHECK(!defaults.faceColor.has_value());
  CHECK(defaults.faceFill() == defaults.color);
  CHECK(defaults.describeFaces() == QStringLiteral("faces = selection"));
  SelectionLook following;
  following.color = QColor(QStringLiteral("#ffff00"));
  following.save(faceSettings);
  faceSettings.sync();
  CHECK(!faceSettings.contains(QStringLiteral("view/selectedFaceColor")));
  CHECK(!SelectionLook::load(faceSettings).faceColor.has_value());
  CHECK(SelectionLook::load(faceSettings).faceFill() == QColor(QStringLiteral("#ffff00")));
  SelectionLook ownFaces = following;
  ownFaces.faceColor = QColor(0x80, 0x60, 0x00, 0x40);
  CHECK(ownFaces != following);
  mitcad::storeHoverColor(faceSettings, QColor(QStringLiteral("#20c040")));
  ownFaces.save(faceSettings);
  faceSettings.sync();
  CHECK(faceSettings.value(QStringLiteral("view/selectedFaceColor")).toString() == QStringLiteral("#806000"));
  const SelectionLook readFaces = SelectionLook::load(faceSettings);
  CHECK(readFaces.faceColor.has_value());
  CHECK(readFaces.faceFill() == QColor(QStringLiteral("#806000")));
  CHECK(readFaces.faceFill().alpha() == 255);
  CHECK(readFaces.color == QColor(QStringLiteral("#ffff00")));
  CHECK(readFaces == ownFaces);
  CHECK(readFaces.describe() == QStringLiteral("color #ffff00, line width normal"));
  CHECK(readFaces.describeFaces() == QStringLiteral("faces #806000"));
  CHECK(mitcad::loadHoverColor(faceSettings) == QColor(QStringLiteral("#20c040")));
  // Another Selection color keeps the face colour, and the face colour the
  // selection's and the hover's.
  SelectionLook otherSelection = readFaces;
  otherSelection.color = QColor(QStringLiteral("#3050a0"));
  otherSelection.save(faceSettings);
  CHECK(SelectionLook::load(faceSettings).faceFill() == QColor(QStringLiteral("#806000")));
  mitcad::storeHoverColor(faceSettings, QColor(QStringLiteral("#e04000")));
  CHECK(SelectionLook::load(faceSettings) == otherSelection);
  // A value that is not a colour: none of its own, Selection color's.
  faceSettings.setValue(QStringLiteral("view/selectedFaceColor"), QStringLiteral("not a color"));
  CHECK(!SelectionLook::load(faceSettings).faceColor.has_value());
  CHECK(SelectionLook::load(faceSettings).faceFill() == QColor(QStringLiteral("#3050a0")));
  // Restore Defaults (the default look saved) removes the key.
  otherSelection.save(faceSettings);
  CHECK(faceSettings.contains(QStringLiteral("view/selectedFaceColor")));
  SelectionLook().save(faceSettings);
  CHECK(!faceSettings.contains(QStringLiteral("view/selectedFaceColor")));
  return failures;
}
MITCAD_UNIT_TEST(selectionLookTests);
