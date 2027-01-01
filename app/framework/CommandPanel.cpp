// SPDX-License-Identifier: MIT
#include "CommandPanel.hpp"

#include "Application.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <utility>
#include <vector>

#include <QAbstractButton>
#include <QAbstractScrollArea>
#include <QAbstractSpinBox>
#include <QAbstractTextDocumentLayout>
#include <QAction>
#include <QApplication>
#include <QBoxLayout>
#include <QCheckBox>
#include <QMenu>
#include <QSettings>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QEvent>
#include <QFocusEvent>
#include <QFont>
#include <QFontMetrics>
#include <QFormLayout>
#include <QGridLayout>
#include <QHash>
#include <QFrame>
#include <QHeaderView>
#include <QHBoxLayout>
#include <QIcon>
#include <QImage>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMouseEvent>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QList>
#include <QMargins>
#include <QRect>
#include <QStyle>
#include <QStyleOption>
#include <QStyleOptionComboBox>
#include <QTextDocument>
#include <QStylePainter>
#include <QListWidget>
#include <QPainter>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPoint>
#include <QPointer>
#include <QPushButton>
#include <QResizeEvent>
#include <QScrollArea>
#include <QScrollBar>
#include <QSlider>
#include <QSignalBlocker>
#include <QSizePolicy>
#include <QStandardItem>
#include <QStandardItemModel>
#include <QTextEdit>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QWindow>
#include <QtLogging>

#include "BusyMark.hpp"
#include "ChoiceDropDowns.hpp"
#include "ChoiceHeading.hpp"
#include "ChoiceTileButton.hpp"
#include "ChromeStyle.hpp"
#include "CommandMessage.hpp"
#include "CutTargetsPanel.hpp"
#include "Diagnostics.hpp"
#include "Dialogs.hpp"
#include "FeatureNameField.hpp"
#include "FittedColumns.hpp"
#include "FormulaEditor.hpp"
#include "GlassCard.hpp"
#include "ShownPart.hpp"
#include "Icons.hpp"
#include "InputPicks.hpp"
#include "ShownTargets.hpp"
#include "Language.hpp"
#include "KeyNames.hpp"
#include "KeyboardStop.hpp"
#include "ListLineLayout.hpp"
#include "MarkedSlider.hpp"
#include "ModelMessages.hpp"
#include "NoteRow.hpp"
#include "PanelTree.hpp"
#include "PanelDefaults.hpp"
#include "PanelIcons.hpp"
#include "ParameterField.hpp"
#include "RememberedValues.hpp"
#include "PickerComboBox.hpp"
#include "ResultRows.hpp"
#include "SelectChipStyle.hpp"
#include "TestSync.hpp"
#include "Theme.hpp"
#include "ValueFieldText.hpp"

#include "../agent/PrivateMark.hpp"
#include "../browser/LibraryPicker.hpp"
#include "../mcp/LogNames.hpp"
#include "../mcp/LogRing.hpp"
#include "../platform/MacDialogs.hpp"
#include "UiSizes.hpp"
#include "WrappingButtonBox.hpp" // three buttons (mitcad#7113)
#include "WrappedCheckText.hpp" // a check box's wrapping text (mitcad#4700, mitcad#5897)

namespace mitcad {
namespace {

// What OK does, with its key in parentheses. `okAgain`: Shift + click on it
// starts the next one.
QString okTooltip(const CommandDef& def, bool okAgain) {
  const QString label = def.okLabel.isEmpty() ? CommandPanel::tr("OK") : def.okLabel;
  const QString enter = nativeKeyText(Qt::Key_Return);
  const QString shift = nativeModifierText(Qt::ShiftModifier);
  if (def.apply && okAgain && def.okAgainKeepsPanel) {
    //: %1 a button's label, %2 a key's name, %3 a modifier's name: "Place (Enter; Shift-click: Place and keep …)".
    return CommandPanel::tr("%1 (%2; %3-click: %1 and keep the panel for the next one)").arg(label, enter, shift);
  }
  if (def.inspect && !def.apply) {
    //: %1 a key's name, such as Enter.
    return CommandPanel::tr("Close (%1)").arg(enter);
  }
  if (okAgain && !def.apply) {
    //: %1 a key's name, such as Enter, %2 a modifier's name, such as Shift.
    return CommandPanel::tr("Create the feature (%1; %2-click: create it and start another)").arg(enter, shift);
  }
  if (def.okLabel.isEmpty() && !def.apply) {
    //: %1 a key's name, such as Enter.
    return CommandPanel::tr("Create the feature (%1)").arg(enter);
  }
  return QStringLiteral("%1 (%2)").arg(label, enter);
}

// The ordinary value a form's value field shows whole at any width the
// panel can give it (mitcad#2688, GitHub mitcad/Mitcad#784): three digits,
// two decimals and the unit, as 125.50 mm, 12.50 mm or 7 mm; an inch
// value such as 12.500 in is no wider.
QString readableValueText(ValueKind kind) {
  switch (kind) {
  case ValueKind::Length:
    return QStringLiteral("000.00 mm");
  case ValueKind::Angle:
    return QStringLiteral("000.00") + QChar(0x00B0);
  case ValueKind::Unitless:
    return QStringLiteral("000.00");
  case ValueKind::Ratio:
    return QStringLiteral("000.00 %");
  }
  return QStringLiteral("000.00 mm");
}

// The widest value a form's value field holds that its minimum follows
// (mitcad#2759, GitHub mitcad/Mitcad#835): a signed value with four digits
// and three decimals and the unit, as a lathe's limit of -1234.56 mm or
// -780.125 mm. A wider text (a formula) counts as this one.
QString widestValueText(ValueKind kind) {
  switch (kind) {
  case ValueKind::Length:
    return QStringLiteral("-0000.000 mm");
  case ValueKind::Angle:
    return QStringLiteral("-0000.000") + QChar(0x00B0);
  case ValueKind::Unitless:
    return QStringLiteral("-0000.000");
  case ValueKind::Ratio:
    return QStringLiteral("-0000.000 %");
  }
  return QStringLiteral("-0000.000 mm");
}

// A field the user types text in, which a new message does not scroll out
// of view (revealMessage, mitcad#1884): an editable line, spin box, combo
// box or text. A choice, a button or a list with the keyboard does not hold
// the page (mitcad#2118).
bool takesTypedText(const QWidget* widget) {
  if (const auto* line = qobject_cast<const QLineEdit*>(widget)) {
    return !line->isReadOnly();
  }
  if (const auto* spin = qobject_cast<const QAbstractSpinBox*>(widget)) {
    return !spin->isReadOnly();
  }
  if (const auto* combo = qobject_cast<const QComboBox*>(widget)) {
    return combo->isEditable();
  }
  if (const auto* text = qobject_cast<const QTextEdit*>(widget)) {
    return !text->isReadOnly();
  }
  if (const auto* plain = qobject_cast<const QPlainTextEdit*>(widget)) {
    return !plain->isReadOnly();
  }
  return false;
}

// A fixed choice's label in the interface language (mitcad#1460): the
// command definitions give the labels of their fixed choices in English,
// often in lists made once, before the language is installed; the
// catalogues list those marked QT_TRANSLATE_NOOP("Choice", …), and a label
// translated in another context is found too (framework/Language). The
// choice's value, never its label, is what is chosen.
QString choiceLabel(const QString& label) {
  // A label the definition translated already (its tr()) is shown as it is,
  // also one translated as its English word (French "Horizontal").
  if (translatedText(label)) {
    return label;
  }
  const QByteArray source = label.toUtf8();
  return QCoreApplication::translate("Choice", source.constData());
}

// The fixed choices of the common commands (Extrude, Revolve, Fillet,
// Chamfer, the primitives, the operations and extents shared by the
// features, commands/CommandSupport.cpp), for the catalogues: their lists
// are made before the language is installed.
[[maybe_unused]] const char* const kChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Nylon"), // the material can have the same spelling in either context
    // Operations and extents.
    QT_TRANSLATE_NOOP("Choice", "New Body"), QT_TRANSLATE_NOOP("Choice", "Join"),
    QT_TRANSLATE_NOOP("Choice", "Cut"), QT_TRANSLATE_NOOP("Choice", "Intersect"),
    QT_TRANSLATE_NOOP("Choice", "New Component"), QT_TRANSLATE_NOOP("Choice", "To Selected Face"),
    QT_TRANSLATE_NOOP("Choice", "To Adjacent Faces"), QT_TRANSLATE_NOOP("Choice", "To Body"),
    QT_TRANSLATE_NOOP("Choice", "Through Body"), QT_TRANSLATE_NOOP("Choice", "Along Sketch Normal"),
    QT_TRANSLATE_NOOP("Choice", "Along Vector"),
    // Of each selected area, Extrude and Revolve (mitcad#7513).
    QT_TRANSLATE_NOOP("Choice", "New Bodies"), QT_TRANSLATE_NOOP("Choice", "New Components"),
    // Directions and distances.
    QT_TRANSLATE_NOOP("Choice", "One Side"), QT_TRANSLATE_NOOP("Choice", "Two Sides"),
    QT_TRANSLATE_NOOP("Choice", "Symmetric"), QT_TRANSLATE_NOOP("Choice", "Distance"),
    QT_TRANSLATE_NOOP("Choice", "To Object"), QT_TRANSLATE_NOOP("Choice", "All"),
    QT_TRANSLATE_NOOP("Choice", "Side 1"), QT_TRANSLATE_NOOP("Choice", "Center"),
    QT_TRANSLATE_NOOP("Choice", "Side 2"), QT_TRANSLATE_NOOP("Choice", "Inside"),
    QT_TRANSLATE_NOOP("Choice", "On Center"), QT_TRANSLATE_NOOP("Choice", "Outside"),
    // Fillet and Chamfer.
    QT_TRANSLATE_NOOP("Choice", "Constant"), QT_TRANSLATE_NOOP("Choice", "Chord Length"),
    QT_TRANSLATE_NOOP("Choice", "Variable"), QT_TRANSLATE_NOOP("Choice", "Asymmetric"),
    QT_TRANSLATE_NOOP("Choice", "Spline"), QT_TRANSLATE_NOOP("Choice", "Equal Distance"),
    QT_TRANSLATE_NOOP("Choice", "Two Distances"), QT_TRANSLATE_NOOP("Choice", "Distance and Angle"),
    QT_TRANSLATE_NOOP("Choice", "Tangent (G1)"), QT_TRANSLATE_NOOP("Choice", "Curvature (G2)"),
    QT_TRANSLATE_NOOP("Choice", "Rolling Ball"), QT_TRANSLATE_NOOP("Choice", "Setback"),
    QT_TRANSLATE_NOOP("Choice", "Chamfer"), QT_TRANSLATE_NOOP("Choice", "Miter"),
    QT_TRANSLATE_NOOP("Choice", "Blend"),
    // Fillet's Full Round (mitcad#2279).
    QT_TRANSLATE_NOOP("Choice", "Full Round"),
    // Rib's Direction (mitcad#1746).
    QT_TRANSLATE_NOOP("Choice", "Perpendicular to Chord"), QT_TRANSLATE_NOOP("Choice", "Sketch X"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Y"), QT_TRANSLATE_NOOP("Choice", "Along Line"),
    // New Component.
    QT_TRANSLATE_NOOP("Choice", "Empty Component"), QT_TRANSLATE_NOOP("Choice", "From Bodies"),
    // The other commands' fixed choices (mitcad#1473), by the file that defines
    // them first.
    // commands/BearingCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "608 (8 × 22 × 7)"), QT_TRANSLATE_NOOP("Choice", "Airsoft"),
    QT_TRANSLATE_NOOP("Choice", "Ball"), QT_TRANSLATE_NOOP("Choice", "Dumbbell"),
    QT_TRANSLATE_NOOP("Choice", "Roller"),
    // commands/BuildCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "+X"), QT_TRANSLATE_NOOP("Choice", "+Y"), QT_TRANSLATE_NOOP("Choice", "-X"),
    QT_TRANSLATE_NOOP("Choice", "-Y"), QT_TRANSLATE_NOOP("Choice", "0°"), QT_TRANSLATE_NOOP("Choice", "180°"),
    QT_TRANSLATE_NOOP("Choice", "270°"), QT_TRANSLATE_NOOP("Choice", "90°"), QT_TRANSLATE_NOOP("Choice", "Along X"),
    QT_TRANSLATE_NOOP("Choice", "Along Y"), QT_TRANSLATE_NOOP("Choice", "Along Z (standing)"),
    QT_TRANSLATE_NOOP("Choice", "Along -X"), QT_TRANSLATE_NOOP("Choice", "Along -Y"),
    QT_TRANSLATE_NOOP("Choice", "Along -Z (hanging)"),
    QT_TRANSLATE_NOOP("Choice", "Face normal: out of the picked face"),
    QT_TRANSLATE_NOOP("Choice", "Along an edge: on a face, flush with its edge"),
    QT_TRANSLATE_NOOP("Choice", "Auto"), QT_TRANSLATE_NOOP("Choice", "Auto: from the members"),
    QT_TRANSLATE_NOOP("Choice", "Auto: through"), QT_TRANSLATE_NOOP("Choice", "Auto: through it"),
    QT_TRANSLATE_NOOP("Choice", "Auto: to a face"),
    QT_TRANSLATE_NOOP("Choice", "Auto: to a face you pick, plus an offset"),
    QT_TRANSLATE_NOOP("Choice", "Auto: to its center"), QT_TRANSLATE_NOOP("Choice", "Auto: to the center"),
    QT_TRANSLATE_NOOP("Choice", "Auto: to the face"), QT_TRANSLATE_NOOP("Choice", "Auto: to the face it meets"),
    QT_TRANSLATE_NOOP("Choice", "Auto: to the wall it meets"),
    QT_TRANSLATE_NOOP("Choice", "Automatic: where the click is"),
    QT_TRANSLATE_NOOP("Choice", "Between two members: on a member's side, to the member it meets"),
    QT_TRANSLATE_NOOP("Choice", "Bound: through"), QT_TRANSLATE_NOOP("Choice", "Bound: to a face, plus an offset"),
    QT_TRANSLATE_NOOP("Choice", "Bound: to the center"),
    QT_TRANSLATE_NOOP("Choice", "Bound: to the face"), QT_TRANSLATE_NOOP("Choice", "Butt"),
    QT_TRANSLATE_NOOP("Choice", "Center distance"), QT_TRANSLATE_NOOP("Choice", "Cut the existing component"),
    QT_TRANSLATE_NOOP("Choice", "Cut the new component"), QT_TRANSLATE_NOOP("Choice", "Detached: this length"),
    QT_TRANSLATE_NOOP("Choice", "End A"), QT_TRANSLATE_NOOP("Choice", "End B"), QT_TRANSLATE_NOOP("Choice", "Flat"),
    QT_TRANSLATE_NOOP("Choice", "Floor or ceiling: joists within an outline"), QT_TRANSLATE_NOOP("Choice", "Gable"),
    QT_TRANSLATE_NOOP("Choice", "Gap: a board row"), QT_TRANSLATE_NOOP("Choice", "Lapped plates"),
    QT_TRANSLATE_NOOP("Choice", "Load-bearing: trimmer studs and a header on edge"),
    QT_TRANSLATE_NOOP("Choice", "Middle"), QT_TRANSLATE_NOOP("Choice", "Middle of Gap"),
    QT_TRANSLATE_NOOP("Choice", "Mono-pitch"),
    QT_TRANSLATE_NOOP("Choice", "Non-load-bearing: a flat header, no trimmers"),
    QT_TRANSLATE_NOOP("Choice", "None"), QT_TRANSLATE_NOOP("Choice", "On a member's side or end, or on a plane"),
    QT_TRANSLATE_NOOP("Choice", "On a plane (as the first part)"),
    QT_TRANSLATE_NOOP("Choice", "On a profile's end"), QT_TRANSLATE_NOOP("Choice", "On a profile's side"),
    QT_TRANSLATE_NOOP("Choice", "On edge"), QT_TRANSLATE_NOOP("Choice", "One"),
    QT_TRANSLATE_NOOP("Choice", "Over the supporting faces: a board row, battens"),
    QT_TRANSLATE_NOOP("Choice", "Roof: rafters on two wall frames"),
    QT_TRANSLATE_NOOP("Choice", "Shared: both on the bisector"),
    QT_TRANSLATE_NOOP("Choice", "Spacing: repeated at a center distance, or a board row with a gap"),
    QT_TRANSLATE_NOOP("Choice", "Straight"), QT_TRANSLATE_NOOP("Choice", "The gaps spread evenly"),
    QT_TRANSLATE_NOOP("Choice", "The last board cut to what is left"), QT_TRANSLATE_NOOP("Choice", "Two"),
    QT_TRANSLATE_NOOP("Choice", "Two points: from a click to a second click"),
    QT_TRANSLATE_NOOP("Choice", "Typed length"),
    // Belt profiles (Belt Drive, Pulley).
    QT_TRANSLATE_NOOP("Choice", "HTD 3M"), QT_TRANSLATE_NOOP("Choice", "HTD 5M"), QT_TRANSLATE_NOOP("Choice", "T5"),
    QT_TRANSLATE_NOOP("Choice", "XL"),
    // commands/ConvertMeshCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Analytic"), QT_TRANSLATE_NOOP("Choice", "Faceted Solid"),
    // commands/DogboneCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Along a Side"), QT_TRANSLATE_NOOP("Choice", "Diagonal"),
    QT_TRANSLATE_NOOP("Choice", "X"), QT_TRANSLATE_NOOP("Choice", "Y"), QT_TRANSLATE_NOOP("Choice", "Z"),
    // commands/DriveCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "All Standard"), QT_TRANSLATE_NOOP("Choice", "From To"),
    QT_TRANSLATE_NOOP("Choice", "GT2 2 mm"), QT_TRANSLATE_NOOP("Choice", "GT2 3 mm"),
    QT_TRANSLATE_NOOP("Choice", "Helical"), QT_TRANSLATE_NOOP("Choice", "Spur"),
    QT_TRANSLATE_NOOP("Choice", "Spur or Helical"),
    // commands/EmbossCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Projection"), QT_TRANSLATE_NOOP("Choice", "Raise"),
    QT_TRANSLATE_NOOP("Choice", "Sink"), QT_TRANSLATE_NOOP("Choice", "Wrap"),
    // commands/ExtrudeCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Extrude"), QT_TRANSLATE_NOOP("Choice", "Half Length"),
    QT_TRANSLATE_NOOP("Choice", "Object"), QT_TRANSLATE_NOOP("Choice", "Offset"),
    QT_TRANSLATE_NOOP("Choice", "Profile Plane"), QT_TRANSLATE_NOOP("Choice", "Thin Extrude"),
    QT_TRANSLATE_NOOP("Choice", "Whole Length"),
    // commands/FaceCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Both"), QT_TRANSLATE_NOOP("Choice", "Rounded"),
    QT_TRANSLATE_NOOP("Choice", "Sharp"),
    // commands/GearCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Bevel"), QT_TRANSLATE_NOOP("Choice", "Herringbone"),
    QT_TRANSLATE_NOOP("Choice", "Plain"), QT_TRANSLATE_NOOP("Choice", "Rack"), QT_TRANSLATE_NOOP("Choice", "Ring"),
    QT_TRANSLATE_NOOP("Choice", "Thread"), QT_TRANSLATE_NOOP("Choice", "14.5°"), QT_TRANSLATE_NOOP("Choice", "20°"),
    QT_TRANSLATE_NOOP("Choice", "25°"),
    // commands/HoleCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "ANSI Unified Screw Threads"), QT_TRANSLATE_NOOP("Choice", "Angle"),
    QT_TRANSLATE_NOOP("Choice", "By Pick"), QT_TRANSLATE_NOOP("Choice", "Clearance"),
    QT_TRANSLATE_NOOP("Choice", "Counterbore"), QT_TRANSLATE_NOOP("Choice", "Counterdrill"),
    QT_TRANSLATE_NOOP("Choice", "Countersink"), QT_TRANSLATE_NOOP("Choice", "Custom"),
    QT_TRANSLATE_NOOP("Choice", "End"), QT_TRANSLATE_NOOP("Choice", "From Sketch"),
    QT_TRANSLATE_NOOP("Choice", "From Thread Size"), QT_TRANSLATE_NOOP("Choice", "High End"),
    QT_TRANSLATE_NOOP("Choice", "ISO Metric profile"), QT_TRANSLATE_NOOP("Choice", "Left Hand"),
    QT_TRANSLATE_NOOP("Choice", "Low End"), QT_TRANSLATE_NOOP("Choice", "Right Hand"),
    QT_TRANSLATE_NOOP("Choice", "Simple"), QT_TRANSLATE_NOOP("Choice", "Start"),
    QT_TRANSLATE_NOOP("Choice", "Tapped"), QT_TRANSLATE_NOOP("Choice", "To"),
    // Press-fit holes (mitcad#1517).
    QT_TRANSLATE_NOOP("Choice", "Press Fit"), QT_TRANSLATE_NOOP("Choice", "Hex"),
    QT_TRANSLATE_NOOP("Choice", "Crush Ribs"),
    // Print shapes of holes printed lying (mitcad#1515; Round and Teardrop
    // are listed above).
    QT_TRANSLATE_NOOP("Choice", "Flat Roof"),
    // Thread's fit of its faces (mitcad#1632): the hidden choice its note's
    // button sets, and what the fit does with a shared parameter.
    QT_TRANSLATE_NOOP("Choice", "Keep"), QT_TRANSLATE_NOOP("Choice", "Fit"),
    QT_TRANSLATE_NOOP("Choice", "Own Value"), QT_TRANSLATE_NOOP("Choice", "Change the Parameter"),
    // The thread types of the model's thread table (ThreadStandard::title).
    QT_TRANSLATE_NOOP("Choice", "British Standard Whitworth"), QT_TRANSLATE_NOOP("Choice", "ANSI Taper Pipe Threads (NPT)"),
    QT_TRANSLATE_NOOP("Choice", "ISO Tyre Valve Threads"), QT_TRANSLATE_NOOP("Choice", "Metric Forming Screw Threads"),
    QT_TRANSLATE_NOOP("Choice", "ISO Metric Trapezoidal Threads"),
    QT_TRANSLATE_NOOP("Choice", "ISO Taper Pipe Threads (R, Rc)"),
    QT_TRANSLATE_NOOP("Choice", "ISO Parallel Pipe Threads (Rp)"),
    // commands/JointCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Align"), QT_TRANSLATE_NOOP("Choice", "Cam"),
    QT_TRANSLATE_NOOP("Choice", "Cylindrical"), QT_TRANSLATE_NOOP("Choice", "Flat Face"),
    QT_TRANSLATE_NOOP("Choice", "Foot on a grid"), QT_TRANSLATE_NOOP("Choice", "Gears"),
    QT_TRANSLATE_NOOP("Choice", "Grid of cells"), QT_TRANSLATE_NOOP("Choice", "Insert"),
    QT_TRANSLATE_NOOP("Choice", "Insert (Axis)"), QT_TRANSLATE_NOOP("Choice", "Into a hole (its shaft)"),
    QT_TRANSLATE_NOOP("Choice", "Knife Edge"), QT_TRANSLATE_NOOP("Choice", "On a face"),
    QT_TRANSLATE_NOOP("Choice", "Onto a shaft (its hole)"), QT_TRANSLATE_NOOP("Choice", "Pin-Slot"),
    QT_TRANSLATE_NOOP("Choice", "Planar"), QT_TRANSLATE_NOOP("Choice", "Rack and Pinion"),
    QT_TRANSLATE_NOOP("Choice", "Ratio"), QT_TRANSLATE_NOOP("Choice", "Revolute"),
    QT_TRANSLATE_NOOP("Choice", "Rigid"), QT_TRANSLATE_NOOP("Choice", "Screw"),
    QT_TRANSLATE_NOOP("Choice", "Slider"), QT_TRANSLATE_NOOP("Choice", "Tangent"),
    // commands/MortiseTenonCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Square"),
    // commands/MoveCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Bodies"), QT_TRANSLATE_NOOP("Choice", "Components"),
    QT_TRANSLATE_NOOP("Choice", "Free Move"), QT_TRANSLATE_NOOP("Choice", "Non Uniform"),
    QT_TRANSLATE_NOOP("Choice", "Point to Point"), QT_TRANSLATE_NOOP("Choice", "Point to Position"),
    QT_TRANSLATE_NOOP("Choice", "Rotate"), QT_TRANSLATE_NOOP("Choice", "Translate"),
    QT_TRANSLATE_NOOP("Choice", "Translate Along"), QT_TRANSLATE_NOOP("Choice", "Uniform"),
    // commands/PatternCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Adjust"), QT_TRANSLATE_NOOP("Choice", "Extent"),
    QT_TRANSLATE_NOOP("Choice", "Faces"), QT_TRANSLATE_NOOP("Choice", "Features"),
    QT_TRANSLATE_NOOP("Choice", "Identical"), QT_TRANSLATE_NOOP("Choice", "Optimized"),
    QT_TRANSLATE_NOOP("Choice", "Path Direction"), QT_TRANSLATE_NOOP("Choice", "Spacing"),
    QT_TRANSLATE_NOOP("Choice", "One Direction"),
    // commands/PlasticCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "+Z"), QT_TRANSLATE_NOOP("Choice", "-Z"), QT_TRANSLATE_NOOP("Choice", "1 mm"),
    QT_TRANSLATE_NOOP("Choice", "10 mm"), QT_TRANSLATE_NOOP("Choice", "12 mm"), QT_TRANSLATE_NOOP("Choice", "2 mm"),
    QT_TRANSLATE_NOOP("Choice", "3 mm"), QT_TRANSLATE_NOOP("Choice", "6 mm"), QT_TRANSLATE_NOOP("Choice", "8 mm"),
    QT_TRANSLATE_NOOP("Choice", "Along the Opening"), QT_TRANSLATE_NOOP("Choice", "Along the Outer Edge"),
    QT_TRANSLATE_NOOP("Choice", "Boss"), QT_TRANSLATE_NOOP("Choice", "Groove"), QT_TRANSLATE_NOOP("Choice", "Lip"),
    QT_TRANSLATE_NOOP("Choice", "Plastic Rule"), QT_TRANSLATE_NOOP("Choice", "Rectangle"),
    QT_TRANSLATE_NOOP("Choice", "Rest"), QT_TRANSLATE_NOOP("Choice", "Round"),
    QT_TRANSLATE_NOOP("Choice", "Snap Fit"),
    // A snap fit's catch and its window (mitcad#6982).
    QT_TRANSLATE_NOOP("Choice", "Square to a Face"), QT_TRANSLATE_NOOP("Choice", "As Deep as the Catch"),
    QT_TRANSLATE_NOOP("Choice", "Through the Wall"),
    // A boss's rib ends (mitcad#2511).
    QT_TRANSLATE_NOOP("Choice", "At Its Length"), QT_TRANSLATE_NOOP("Choice", "Up to the Wall"),
    // commands/PulleyCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Idler"), QT_TRANSLATE_NOOP("Choice", "Library"),
    QT_TRANSLATE_NOOP("Choice", "Toothed"), QT_TRANSLATE_NOOP("Choice", "Toothed Idler"),
    QT_TRANSLATE_NOOP("Choice", "Whole Teeth"),
    // commands/SheetCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "At Edge"), QT_TRANSLATE_NOOP("Choice", "Back"),
    QT_TRANSLATE_NOOP("Choice", "Bend"), QT_TRANSLATE_NOOP("Choice", "Bend End"),
    QT_TRANSLATE_NOOP("Choice", "Bend Line"),
    QT_TRANSLATE_NOOP("Choice", "Double"), QT_TRANSLATE_NOOP("Choice", "Double Bend"),
    QT_TRANSLATE_NOOP("Choice", "Fixed"), QT_TRANSLATE_NOOP("Choice", "From the Middle"),
    QT_TRANSLATE_NOOP("Choice", "Front"), QT_TRANSLATE_NOOP("Choice", "Half Open"),
    QT_TRANSLATE_NOOP("Choice", "Inner Length"), QT_TRANSLATE_NOOP("Choice", "Left of the Line"),
    QT_TRANSLATE_NOOP("Choice", "Moving"), QT_TRANSLATE_NOOP("Choice", "New Rules"),
    QT_TRANSLATE_NOOP("Choice", "Offsets from the Ends"), QT_TRANSLATE_NOOP("Choice", "Open"),
    QT_TRANSLATE_NOOP("Choice", "Outer Length"), QT_TRANSLATE_NOOP("Choice", "Outer Tangent Length"),
    QT_TRANSLATE_NOOP("Choice", "Rectangular"), QT_TRANSLATE_NOOP("Choice", "Right of the Line"),
    QT_TRANSLATE_NOOP("Choice", "Rope"), QT_TRANSLATE_NOOP("Choice", "Tangent Length"),
    QT_TRANSLATE_NOOP("Choice", "Tangent to Side"), QT_TRANSLATE_NOOP("Choice", "Tear"),
    QT_TRANSLATE_NOOP("Choice", "Teardrop"), QT_TRANSLATE_NOOP("Choice", "Whole Edge"),
    // commands/SketchCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "H (30 %)"), QT_TRANSLATE_NOOP("Choice", "L (7 %)"),
    QT_TRANSLATE_NOOP("Choice", "M (15 %)"), QT_TRANSLATE_NOOP("Choice", "Q (25 %)"),
    // commands/SurfaceCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Along Face"), QT_TRANSLATE_NOOP("Choice", "Normal to Plane"),
    QT_TRANSLATE_NOOP("Choice", "Curvature"), QT_TRANSLATE_NOOP("Choice", "Fill a Loop"),
    QT_TRANSLATE_NOOP("Choice", "G0 (through the edges)"), QT_TRANSLATE_NOOP("Choice", "G1 (tangent)"),
    QT_TRANSLATE_NOOP("Choice", "G2 (curvature)"),
    QT_TRANSLATE_NOOP("Choice", "Natural"), QT_TRANSLATE_NOOP("Choice", "Network"),
    QT_TRANSLATE_NOOP("Choice", "Normal"), QT_TRANSLATE_NOOP("Choice", "Parallel"),
    QT_TRANSLATE_NOOP("Choice", "Perpendicular"),
    // commands/SweepCommands.cpp.
    QT_TRANSLATE_NOOP("Choice", "Centerline"), QT_TRANSLATE_NOOP("Choice", "Circular"),
    QT_TRANSLATE_NOOP("Choice", "Clockwise"), QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "Depth"), QT_TRANSLATE_NOOP("Choice", "Direction"),
    QT_TRANSLATE_NOOP("Choice", "Fraction of Length"), QT_TRANSLATE_NOOP("Choice", "Free"),
    QT_TRANSLATE_NOOP("Choice", "Height and Pitch"), QT_TRANSLATE_NOOP("Choice", "Mitered"),
    QT_TRANSLATE_NOOP("Choice", "Path + Guide Rail"), QT_TRANSLATE_NOOP("Choice", "Path + Guide Surface"),
    QT_TRANSLATE_NOOP("Choice", "Point Sharp"), QT_TRANSLATE_NOOP("Choice", "Point Tangent"),
    QT_TRANSLATE_NOOP("Choice", "Perpendicular to Face"),
    QT_TRANSLATE_NOOP("Choice", "Rails"), QT_TRANSLATE_NOOP("Choice", "Revolution and Height"),
    QT_TRANSLATE_NOOP("Choice", "Revolution and Pitch"), QT_TRANSLATE_NOOP("Choice", "Scale"),
    QT_TRANSLATE_NOOP("Choice", "Single Path"), QT_TRANSLATE_NOOP("Choice", "Smooth"),
    QT_TRANSLATE_NOOP("Choice", "Spiral"), QT_TRANSLATE_NOOP("Choice", "Square to Path"),
    QT_TRANSLATE_NOOP("Choice", "Stretch"), QT_TRANSLATE_NOOP("Choice", "To Next"),
    QT_TRANSLATE_NOOP("Choice", "Triangular"), QT_TRANSLATE_NOOP("Choice", "Triangular (External)"),
    QT_TRANSLATE_NOOP("Choice", "Triangular (Internal)"),
    // 3D Print.
    QT_TRANSLATE_NOOP("Choice", "STL"), QT_TRANSLATE_NOOP("Choice", "3MF"),
    // Form and Edit Form (mitcad#1757).
    QT_TRANSLATE_NOOP("Choice", "Box"), QT_TRANSLATE_NOOP("Choice", "Cylinder"),
    QT_TRANSLATE_NOOP("Choice", "Sphere"), QT_TRANSLATE_NOOP("Choice", "Plane"),
    QT_TRANSLATE_NOOP("Choice", "Face"), QT_TRANSLATE_NOOP("Choice", "Move"),
    QT_TRANSLATE_NOOP("Choice", "Extrude Faces"), QT_TRANSLATE_NOOP("Choice", "Insert Edge Loop"),
    QT_TRANSLATE_NOOP("Choice", "Delete Edge Loop"), QT_TRANSLATE_NOOP("Choice", "Crease"),
    QT_TRANSLATE_NOOP("Choice", "Uncrease"), QT_TRANSLATE_NOOP("Choice", "Delete Faces"),
    QT_TRANSLATE_NOOP("Choice", "Symmetry"), QT_TRANSLATE_NOOP("Choice", "Edges"),
    QT_TRANSLATE_NOOP("Choice", "Vertices"),
    // Edit Form's crease type and its mirror plane (mitcad#1810).
    QT_TRANSLATE_NOOP("Choice", "Semi-Sharp"),
    QT_TRANSLATE_NOOP("Choice", "Picked Plane"),
    // Edit Form's Fill Hole and Bridge (mitcad#1941).
    QT_TRANSLATE_NOOP("Choice", "Fill Hole"), QT_TRANSLATE_NOOP("Choice", "Bridge"),
    // Edit Form's Slide Edge (mitcad#7440).
    QT_TRANSLATE_NOOP("Choice", "Slide Edge"),
    // commands/FilletCommands.cpp: Press Pull's Continue and Taper Type (mitcad#1850).
    QT_TRANSLATE_NOOP("Choice", "Along the Walls (Face Turns)"), QT_TRANSLATE_NOOP("Choice", "Draft"),
    // commands/SheetCommands.cpp: a flange on several edges' Miter (mitcad#1872).
    QT_TRANSLATE_NOOP("Choice", "Bisect"), QT_TRANSLATE_NOOP("Choice", "Earlier Edge Runs Past"),
    QT_TRANSLATE_NOOP("Choice", "Later Edge Runs Past"),
    // The Miter's labels since (mitcad#1872), BUILD's Linear Component and
    // Profile placements, and the sheet process profiles' rules, crease
    // rows and standard boxes (mitcad#1939).
    QT_TRANSLATE_NOOP("Choice", "Face normal: out of the picked face"),
    QT_TRANSLATE_NOOP("Choice", "Along -X"), QT_TRANSLATE_NOOP("Choice", "Along -Y"),
    QT_TRANSLATE_NOOP("Choice", "Along -Z (hanging)"),
    QT_TRANSLATE_NOOP("Choice", "By clicks: on a plane, a face, a side or an end"),
    QT_TRANSLATE_NOOP("Choice", "Along sketch lines: a profile on each line"),
    QT_TRANSLATE_NOOP("Choice", "Centered on the line"),
    QT_TRANSLATE_NOOP("Choice", "On top of the sketch plane"),
    QT_TRANSLATE_NOOP("Choice", "Under the sketch plane"),
    QT_TRANSLATE_NOOP("Choice", "Corner: left, on top"), QT_TRANSLATE_NOOP("Choice", "Corner: right, on top"),
    QT_TRANSLATE_NOOP("Choice", "Corner: left, under"), QT_TRANSLATE_NOOP("Choice", "Corner: right, under"),
    QT_TRANSLATE_NOOP("Choice", "Earlier Face Runs Past"),
    QT_TRANSLATE_NOOP("Choice", "Later Face Runs Past"), QT_TRANSLATE_NOOP("Choice", "Metal"),
    QT_TRANSLATE_NOOP("Choice", "Board"), QT_TRANSLATE_NOOP("Choice", "Laser Sheet"),
    QT_TRANSLATE_NOOP("Choice", "K-Factor"), QT_TRANSLATE_NOOP("Choice", "Bend Allowance"),
    QT_TRANSLATE_NOOP("Choice", "Bend Deduction"), QT_TRANSLATE_NOOP("Choice", "Crease Table"),
    QT_TRANSLATE_NOOP("Choice", "Kerf Bend"), QT_TRANSLATE_NOOP("Choice", "F"),
    QT_TRANSLATE_NOOP("Choice", "E"), QT_TRANSLATE_NOOP("Choice", "B"), QT_TRANSLATE_NOOP("Choice", "C"),
    QT_TRANSLATE_NOOP("Choice", "A"), QT_TRANSLATE_NOOP("Choice", "EB"), QT_TRANSLATE_NOOP("Choice", "BC"),
    QT_TRANSLATE_NOOP("Choice", "Any"), QT_TRANSLATE_NOOP("Choice", "Along the Flutes"),
    QT_TRANSLATE_NOOP("Choice", "Across the Flutes"), QT_TRANSLATE_NOOP("Choice", "Either Side"),
    QT_TRANSLATE_NOOP("Choice", "Inside the Fold"), QT_TRANSLATE_NOOP("Choice", "Outside the Fold"),
    QT_TRANSLATE_NOOP("Choice", "Deduction"), QT_TRANSLATE_NOOP("Choice", "Allowance"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0201 Slotted Box"),
    QT_TRANSLATE_NOOP("Choice", "ECMA A20 Reverse Tuck End"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0203 Full Overlap Slotted Box"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0206 Full Overlap Sides, Meeting Ends"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0421 Folder with Tuck Lid"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0426 Folder with Double Front Wall"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0427 Folder with Lid Ears"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0470 Folder, Ends on the Back Wall"),
    QT_TRANSLATE_NOOP("Choice", "FEFCO 0471 Folder, Ends on the Back, Front Flap"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated C flute 4 mm"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated B flute 3 mm"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated E flute 1.5 mm"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated BC double wall 7 mm"),
    QT_TRANSLATE_NOOP("Choice", "Folding carton 0.5 mm"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated polypropylene 3 mm"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated polypropylene 4 mm"),
    QT_TRANSLATE_NOOP("Choice", "Corrugated polypropylene 5 mm"),
    // commands/MeshToolsCommands.cpp: Decimate's target, Remove Region's
    // selection and Fit Surface's kinds (mitcad#1871).
    QT_TRANSLATE_NOOP("Choice", "Triangle Count"), QT_TRANSLATE_NOOP("Choice", "Tolerance"),
    QT_TRANSLATE_NOOP("Choice", "Lasso"), QT_TRANSLATE_NOOP("Choice", "Brush"),
    QT_TRANSLATE_NOOP("Choice", "Cone"), QT_TRANSLATE_NOOP("Choice", "B-Spline"),
    // commands/BuildCommands.cpp: Profile's Method and its alignment on
    // sketch lines (mitcad#1965).
    QT_TRANSLATE_NOOP("Choice", "By clicks: on a plane, a face, a side or an end"),
    QT_TRANSLATE_NOOP("Choice", "Along sketch lines: a profile on each line"),
    QT_TRANSLATE_NOOP("Choice", "Centered on the line"), QT_TRANSLATE_NOOP("Choice", "On top of the sketch plane"),
    QT_TRANSLATE_NOOP("Choice", "Under the sketch plane"), QT_TRANSLATE_NOOP("Choice", "Corner: left, on top"),
    QT_TRANSLATE_NOOP("Choice", "Corner: right, on top"), QT_TRANSLATE_NOOP("Choice", "Corner: left, under"),
    QT_TRANSLATE_NOOP("Choice", "Corner: right, under"),
    // commands/SheetCommands.cpp: Convert to Sheet Metal's Miter (mitcad#1949).
    QT_TRANSLATE_NOOP("Choice", "Earlier Face Runs Past"), QT_TRANSLATE_NOOP("Choice", "Later Face Runs Past"),
    // drawings/: a drawing's dimensioning Standard (mitcad#2047).
    QT_TRANSLATE_NOOP("Choice", "ISO"), QT_TRANSLATE_NOOP("Choice", "ASME"),
    // commands/SweepCommands.cpp, SurfaceCommands.cpp: a loft's Tangent Edges
    // (mitcad#2162; Keep is listed above).
    QT_TRANSLATE_NOOP("Choice", "Merge"),
    // commands/BuildCommands.cpp: Profile's Corners along sketch lines and
    // Ends' Joint and Runs Through (mitcad#2200).
    QT_TRANSLATE_NOOP("Choice", "Miter: the ends that meet cut on the bisector, to the outer corner"),
    QT_TRANSLATE_NOOP("Choice", "Butt: the line picked first runs through, the other stops at its side"),
    QT_TRANSLATE_NOOP("Choice", "Square: every end as drawn"), QT_TRANSLATE_NOOP("Choice", "As it is"),
    QT_TRANSLATE_NOOP("Choice", "Miter: both ends cut on the bisector, to the outer corner"),
    QT_TRANSLATE_NOOP("Choice", "Butt: one runs through to the outer corner, the other stops at its side"),
    QT_TRANSLATE_NOOP("Choice", "Square: as drawn"),
    QT_TRANSLATE_NOOP("Choice", "Near Side: to the side of the component it meets"),
    QT_TRANSLATE_NOOP("Choice", "Far Side: through to the far side of the component it meets"),
    QT_TRANSLATE_NOOP("Choice", "Cope: cut to the outer surface of the component it meets"),
    QT_TRANSLATE_NOOP("Choice", "This component"), QT_TRANSLATE_NOOP("Choice", "The component it meets"),
    // commands/BuildCommands.cpp: Profile's Parallel placement, its Across
    // and its length matching the target (mitcad#2201).
    QT_TRANSLATE_NOOP("Choice", "Parallel: along a profile, long faces in contact"),
    QT_TRANSLATE_NOOP("Choice", "Centered on the side"), QT_TRANSLATE_NOOP("Choice", "On the slot nearest the click"),
    QT_TRANSLATE_NOOP("Choice", "Match target: as long as the profile it lies along"),
    // commands/CellGridCommands.cpp: Cell Grid's Shape, Rows, Extent and
    // Edge Cells (mitcad#2238; Square, Distance, One Side and Symmetric
    // are above).
    QT_TRANSLATE_NOOP("Choice", "Hexagon"), QT_TRANSLATE_NOOP("Choice", "Triangle"),
    QT_TRANSLATE_NOOP("Choice", "Circle"), QT_TRANSLATE_NOOP("Choice", "Polygon"),
    QT_TRANSLATE_NOOP("Choice", "Staggered"), QT_TRANSLATE_NOOP("Choice", "Through All"),
    QT_TRANSLATE_NOOP("Choice", "Whole"), QT_TRANSLATE_NOOP("Choice", "Snapped"),
    QT_TRANSLATE_NOOP("Choice", "Trimmed"),
    // Its Keep-Out Edge Cells' default (mitcad#4775).
    QT_TRANSLATE_NOOP("Choice", "As Edge Cells"),
    // commands/LivingHingeCommand.cpp: Living Hinge's Edge Slits
    // (mitcad#7214; Whole is above).
    QT_TRANSLATE_NOOP("Choice", "Run Out"), QT_TRANSLATE_NOOP("Choice", "Shortened"),
    // commands/ExplodeCommands.cpp: Explode Step's Direction and Axis
    // (mitcad#2113; the axes' letters are not translated).
    QT_TRANSLATE_NOOP("Choice", "Picked Geometry"),
    // commands/MoveCommands.cpp: Point to Point's Along (mitcad#2339; the
    // labels are the icon buttons' tooltips).
    QT_TRANSLATE_NOOP("Choice", "All: the whole way to the Target Point"),
    QT_TRANSLATE_NOOP("Choice", "X: along X only"), QT_TRANSLATE_NOOP("Choice", "Y: along Y only"),
    QT_TRANSLATE_NOOP("Choice", "Z: along Z only"),
    // Found unmarked by tools/choice-labels (mitcad#2362): End Cap's
    // Direction (commands/BuildEndCapCommand.cpp), a flange's and Hem's
    // Rolled form (commands/SheetCommands.cpp) and the hole fits' labels
    // before the model's table is read (commands/HoleSizes.hpp; their
    // Normal, the medium fit, is translated with a disambiguation of its
    // own where it is shown, commands/HoleCommands.cpp, mitcad#5197).
    QT_TRANSLATE_NOOP("Choice", "Outward: past the end"),
    QT_TRANSLATE_NOOP("Choice", "Inward: the component cut back"), QT_TRANSLATE_NOOP("Choice", "Rolled"),
    QT_TRANSLATE_NOOP("Choice", "Fine"), QT_TRANSLATE_NOOP("Choice", "Coarse"),
    // Rib's Direction Normal to Curves (mitcad#2398); its Corners are
    // Sharp and Round, above.
    QT_TRANSLATE_NOOP("Choice", "Normal to Curves"),
    // Split Body's Keep (mitcad#2504).
    QT_TRANSLATE_NOOP("Choice", "All Pieces"), QT_TRANSLATE_NOOP("Choice", "Selected"),
    // commands/MeshShapeCommands.cpp: Smooth Mesh's region, Offset Mesh's
    // type and direction, Plane Cut's pieces (mitcad#2515; Brush, Join,
    // Cut, Intersect, Merge and None are above).
    QT_TRANSLATE_NOOP("Choice", "Whole Mesh"), QT_TRANSLATE_NOOP("Choice", "Offset Surface"),
    QT_TRANSLATE_NOOP("Choice", "Shell"), QT_TRANSLATE_NOOP("Choice", "Outward"),
    QT_TRANSLATE_NOOP("Choice", "Inward"), QT_TRANSLATE_NOOP("Choice", "Both Ways"),
    QT_TRANSLATE_NOOP("Choice", "Both Pieces"), QT_TRANSLATE_NOOP("Choice", "Above the Plane"),
    QT_TRANSLATE_NOOP("Choice", "Below the Plane"),
    // commands/WoodJointCommands.cpp: Joint's types (mitcad#2604).
    QT_TRANSLATE_NOOP("Choice", "Dado"), QT_TRANSLATE_NOOP("Choice", "Rabbet"),
    QT_TRANSLATE_NOOP("Choice", "Tongue and Groove"), QT_TRANSLATE_NOOP("Choice", "Bridle"),
    QT_TRANSLATE_NOOP("Choice", "Box Joint"), QT_TRANSLATE_NOOP("Choice", "Loose Tenon"),
    QT_TRANSLATE_NOOP("Choice", "Dowel"), QT_TRANSLATE_NOOP("Choice", "Mortise and Tenon"),
    QT_TRANSLATE_NOOP("Choice", "Dogbone"),
    // commands/SplitForBedCommands.cpp: Connector (mitcad#2691).
    QT_TRANSLATE_NOOP("Choice", "Pins"), QT_TRANSLATE_NOOP("Choice", "Dovetail"),
    // Its second round of types (mitcad#2604).
    QT_TRANSLATE_NOOP("Choice", "Through Dovetail"), QT_TRANSLATE_NOOP("Choice", "Half-Blind Dovetail"),
    QT_TRANSLATE_NOOP("Choice", "Sliding Dovetail"), QT_TRANSLATE_NOOP("Choice", "Half Lap"),
    QT_TRANSLATE_NOOP("Choice", "Cross Lap"), QT_TRANSLATE_NOOP("Choice", "Biscuit"),
    QT_TRANSLATE_NOOP("Choice", "Miter Spline"), QT_TRANSLATE_NOOP("Choice", "Miter Key"),
    QT_TRANSLATE_NOOP("Choice", "Pocket Hole"), QT_TRANSLATE_NOOP("Choice", "Scarf"),
    // commands/ShaftSplineCommands.cpp: Shaft Spline's Standard, Pressure
    // Angle, Root and Fit (mitcad#2646).
    QT_TRANSLATE_NOOP("Choice", "ISO 4156 Involute"), QT_TRANSLATE_NOOP("Choice", "DIN 5480 Involute"),
    QT_TRANSLATE_NOOP("Choice", "ISO 14 Straight-Sided"), QT_TRANSLATE_NOOP("Choice", "30°"),
    QT_TRANSLATE_NOOP("Choice", "37.5°"), QT_TRANSLATE_NOOP("Choice", "45°"),
    QT_TRANSLATE_NOOP("Choice", "Flat Root"), QT_TRANSLATE_NOOP("Choice", "Fillet Root"),
    QT_TRANSLATE_NOOP("Choice", "h: No Clearance"), QT_TRANSLATE_NOOP("Choice", "f: Close"),
    QT_TRANSLATE_NOOP("Choice", "e: Easy"), QT_TRANSLATE_NOOP("Choice", "d: Loose"),
    // commands/WeldCommands.cpp: Weld's types, sides and beads (mitcad#2644).
    QT_TRANSLATE_NOOP("Choice", "Fillet"), QT_TRANSLATE_NOOP("Choice", "Groove"),
    QT_TRANSLATE_NOOP("Choice", "Spot"), QT_TRANSLATE_NOOP("Choice", "Stake"),
    QT_TRANSLATE_NOOP("Choice", "Arrow Side"), QT_TRANSLATE_NOOP("Choice", "Other Side"),
    QT_TRANSLATE_NOOP("Choice", "Both Sides"), QT_TRANSLATE_NOOP("Choice", "Solid"),
    QT_TRANSLATE_NOOP("Choice", "Cosmetic"),
    // The model's hole_sizes table (commands/HoleSizes.cpp): a clearance
    // hole's Screw Standard and an inch screw's fits (mitcad#3034; their
    // Normal is the medium fit's, mitcad#5197).
    QT_TRANSLATE_NOOP("Choice", "Metric"), QT_TRANSLATE_NOOP("Choice", "Inch"),
    QT_TRANSLATE_NOOP("Choice", "Close"), QT_TRANSLATE_NOOP("Choice", "Loose"),
    // commands/HoleCommands.cpp: a thread's Fade Size (mitcad#3136; Custom,
    // End, Start and Both are above).
    QT_TRANSLATE_NOOP("Choice", "From Pitch"),
    // commands/HoleCommands.cpp: a thread's Undercut (mitcad#3137; None,
    // Normal, From Thread Size, Custom, End, Start and Both are above).
    QT_TRANSLATE_NOOP("Choice", "Short"),
    // commands/SketchCommands.cpp: Offset's Geometry Type (mitcad#3860;
    // Normal is above).
    QT_TRANSLATE_NOOP("Choice", "Construction"),
    // commands/LoftEnds.cpp: Surface Loft's end at a chain of edges
    // (mitcad#4438).
    QT_TRANSLATE_NOOP("Choice", "Tangent to Face"),
    // commands/KnurlCommands.cpp: Knurl's Form (mitcad#4614; High End,
    // Low End and Custom are above).
    QT_TRANSLATE_NOOP("Choice", "Straight (RAA)"), QT_TRANSLATE_NOOP("Choice", "Diagonal Left (RBL)"),
    QT_TRANSLATE_NOOP("Choice", "Diagonal Right (RBR)"), QT_TRANSLATE_NOOP("Choice", "Crossed, Raised Points (RGE)"),
    QT_TRANSLATE_NOOP("Choice", "Crossed, Sunken Points (RGV)"),
    // Edit Form's Transform (mitcad#5529).
    QT_TRANSLATE_NOOP("Choice", "Transform"),
    // commands/ShaftGrooveCommands.cpp: Shaft Groove's Type, Standard,
    // Offset To, Ends and Fit (mitcad#6397).
    QT_TRANSLATE_NOOP("Choice", "DIN 471"), QT_TRANSLATE_NOOP("Choice", "DIN 6799"),
    QT_TRANSLATE_NOOP("Choice", "DIN 6885-1"), QT_TRANSLATE_NOOP("Choice", "ASME B17.1"),
    QT_TRANSLATE_NOOP("Choice", "Retaining Ring"), QT_TRANSLATE_NOOP("Choice", "Keyway"),
    QT_TRANSLATE_NOOP("Choice", "Custom Ring Groove"), QT_TRANSLATE_NOOP("Choice", "Near Side"),
    QT_TRANSLATE_NOOP("Choice", "Far Side"), QT_TRANSLATE_NOOP("Choice", "Round"),
    QT_TRANSLATE_NOOP("Choice", "Square"), QT_TRANSLATE_NOOP("Choice", "Normal (N9 / JS9)"),
    QT_TRANSLATE_NOOP("Choice", "Tight (P9)"), QT_TRANSLATE_NOOP("Choice", "Free (H9 / D10)"),
    // A Trace's Sideways Compensation and a Thread Milling's Depth per Pass.
    QT_TRANSLATE_NOOP("Choice", "Off (Center)"), QT_TRANSLATE_NOOP("Choice", "Left (Climb)"),
    QT_TRANSLATE_NOOP("Choice", "Right (Conventional)"), QT_TRANSLATE_NOOP("Choice", "Equal"),
    QT_TRANSLATE_NOOP("Choice", "Decreasing"),
    // commands/SweepCommands.cpp: Projected Curve's Projection (mitcad#6977).
    QT_TRANSLATE_NOOP("Choice", "Along Direction"), QT_TRANSLATE_NOOP("Choice", "Normal to Faces"),
    // commands/SheetCommands.cpp: Contour Flange's Measured and Position (mitcad#7307).
    QT_TRANSLATE_NOOP("Choice", "Virtual Sharp"), QT_TRANSLATE_NOOP("Choice", "Section Start"),
    // commands/BuildTrimExtendCommand.cpp: Trim/Extend's End (mitcad#8196).
    QT_TRANSLATE_NOOP("Choice", "Nearer to the Face"), QT_TRANSLATE_NOOP("Choice", "Nearer to the Click")};

// The accessible name of a control that shows what is chosen in its own text:
// its label and that (mitcad#7923).
QString labelledName(const QString& label, const QString& shown) {
  return label.isEmpty()   ? shown
         : shown.isEmpty() ? label
                           : QStringLiteral("%1: %2").arg(label, shown);
}

// A drop-down without a label beside it that names it (a list's line, mitcad#7923)
// has one of its own, never shown: on Linux Qt says what a drop-down is for
// by its label alone. An empty name takes it back.
void nameUnlabelledDropDown(QComboBox* combo, const QString& name) {
  const QString id = QStringLiteral("spokenLabel");
  auto* label = combo->findChild<QLabel*>(id, Qt::FindDirectChildrenOnly);
  if (label == nullptr) {
    if (name.isEmpty()) {
      return;
    }
    label = new QLabel(combo);
    label->setObjectName(id);
    label->hide();
  }
  // Named, not given a text: an "&" in a text would make a key.
  label->setAccessibleName(name);
  QWidget* const buddy = name.isEmpty() ? nullptr : combo;
  if (label->buddy() != buddy) {
    label->setBuddy(buddy);
  }
}

// Colours of the selection inputs in order, unless an input sets its own
// (the role table's, shared with the AppKit panel).
QString countText(const InputDef& input, int count, bool shownOnly) {
  if (input.targetScope) {
    // An operation's target bodies: none is every eligible one (mitcad#3545),
    // or every shown one (mitcad#8054).
    return targetScopeText(count, shownOnly);
  }
  if (count == 0) {
    // An optional pick of one item is just none (mitcad#656: Align to
    // Edge); none of several takes them all (a cut's objects).
    return input.min > 0 ? QObject::tr("Select") : input.max == 1 ? QObject::tr("None") : QObject::tr("None (all)");
  }
  return QObject::tr("%1 selected").arg(count);
}

// A line of text that ends in "…" where its room ends, whole in its
// tooltip: a folded section's line after its heading (mitcad#2691).
class ElidedLine : public QLabel {
public:
  ElidedLine() { setTextFormat(Qt::PlainText); }
  void setFullText(const QString& text) {
    m_full = text;
    setToolTip(text);
    updateGeometry();
    showElided();
  }
  QSize sizeHint() const override {
    return {fontMetrics().horizontalAdvance(m_full) + 2, QLabel::sizeHint().height()};
  }
  QSize minimumSizeHint() const override { return {0, QLabel::minimumSizeHint().height()}; }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QLabel::resizeEvent(event);
    showElided();
  }

private:
  void showElided() { setText(fontMetrics().elidedText(m_full, Qt::ElideRight, std::max(0, width()))); }

  QString m_full;
};

// A font at the section headings' size, 0.85 of the base
// (docs/ui-conventions.md, Typography).
QFont headingSized(QFont font) {
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * 0.85);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(std::max(1, static_cast<int>(std::lround(font.pixelSize() * 0.85))));
  }
  return font;
}

bool isShown(const InputDef& input, const CommandState& state) {
  // A field in a window beside the panel has no row (mitcad#1800).
  if (input.windowPick) {
    return false;
  }
  return !input.visible || input.visible(state);
}

// Gives a value field the keyboard. With native glass the panel's card is a
// window of its own, and so is the Docked layout's Command panel floated
// (mitcad#2391), so the field's window is activated first when another
// window of the same main window has the keys (the main window itself, the
// timeline card); a popup, a dialog or another application keeps them.
void focusField(QLineEdit* edit) {
  QWidget* window = edit->window();
  const QWidget* active = QApplication::activeWindow();
  const bool activate = active != nullptr && active != window && QApplication::activePopupWidget() == nullptr &&
                        GlassCard::keyboardHost(active) == GlassCard::keyboardHost(window);
  const bool logging = TestInputTime::loggingFocus(); // MITCAD_LOG_X_FOCUS (mitcad#4381)
  if (logging) {
    TestInputTime::logFocus(QStringLiteral("value field %1 in window %2 (%3): %4")
                                .arg(edit->objectName(), window->objectName(),
                                     window->windowHandle() != nullptr && window->windowHandle()->isExposed()
                                         ? QStringLiteral("exposed")
                                         : QStringLiteral("not exposed"),
                                     activate ? QStringLiteral("its window activated")
                                              : QStringLiteral("its window not activated")));
  }
  if (activate) {
    window->activateWindow();
    TestInputTime::activated(window);
  }
  edit->setFocus();
  edit->selectAll();
  if (logging) {
    for (const int ms : {50, 200, 600}) {
      QTimer::singleShot(ms, edit,
                         [ms] { TestInputTime::logFocus(QStringLiteral("value field %1 ms after").arg(ms)); });
    }
  }
}

// A value field the panel gave the keyboard by itself (focusFirstValue: as
// the panel opens, or once its picks are there, mitcad#338) keeps this
// property until it is typed into, clicked, reached with Tab or left; the
// session asks for it too (keyboardGiven, mitcad#6689). Meanwhile the keys of
// the window's actions marked kPassesUntouchedFields pass it by and run the
// action (mitcad#3236: V, Hide/Show Bodies, over a sketch command's panel);
// a field the user typed into or chose takes them as letters.
const char* const kAutoFocused = "mitcadAutoFocused";

// A value field the panel or the session gave the keyboard (focusFirstValue,
// focusValueGiven after a drag's handoff), until it is typed into, clicked,
// left, or a key other than a modifier is pressed in it (mitcad#4142): its
// first key that types (typesIntoValue) goes to the session
// (Actions::givenValueTyped), which opens the value editor at the input's
// arrow or ring in the 3D View with the key in it.
const char* const kGivenField = "mitcadGivenField";

// The end of a slider that follows the state (InputDef::withSliderTo,
// mitcad#6152), kept with it as a property.
const char* const kSliderEnd = "mitcadSliderEnd";

// A key that types into a value field (mitcad#4142): a digit, a sign, a
// decimal separator, a letter of a parameter's name. Not a command's key
// (with Ctrl or Cmd, or Meta; AltGr, which Windows sends as Ctrl+Alt,
// types), not Space, a control character or a modifier alone.
bool typesIntoValue(const QKeyEvent* key) {
  const QString text = key->text();
  if (text.isEmpty()) {
    return false;
  }
  const Qt::KeyboardModifiers modifiers = key->modifiers();
  if (modifiers.testAnyFlags(Qt::ControlModifier | Qt::MetaModifier) && !modifiers.testFlag(Qt::AltModifier)) {
    return false;
  }
  return std::all_of(text.begin(), text.end(), [](QChar each) { return each.isPrint() && !each.isSpace(); });
}

bool modifierKey(int key) {
  return key == Qt::Key_Shift || key == Qt::Key_Control || key == Qt::Key_Alt || key == Qt::Key_AltGr ||
         key == Qt::Key_Meta || key == Qt::Key_CapsLock || key == Qt::Key_NumLock || key == Qt::Key_unknown;
}

bool passesUntouchedField(const QWidget* field, const QKeyEvent* key) {
  const QKeySequence pressed(key->keyCombination());
  // The actions of the field's own design window, which is a page of a
  // DocumentFrame (not a top-level widget): those of the widgets around the
  // field, out to its window and the frame.
  for (const QWidget* around = field; around != nullptr; around = around->parentWidget()) {
    for (const QAction* action : around->actions()) {
      if (!action->property(kPassesUntouchedFields).toBool() || !action->isEnabled()) {
        continue;
      }
      const QList<QKeySequence> keys = action->shortcuts();
      if (std::any_of(keys.begin(), keys.end(), [&pressed](const QKeySequence& own) { return own == pressed; })) {
        return true;
      }
    }
  }
  return false;
}

// What has the keyboard, for the log: its class and its object name.
QString describeFocus(const QWidget* widget) {
  if (widget == nullptr) {
    return QStringLiteral("none");
  }
  const QString type = QString::fromLatin1(widget->metaObject()->className());
  return widget->objectName().isEmpty() ? type : QStringLiteral("%1 '%2'").arg(type, widget->objectName());
}

// A value field the panel gave the keyboard, watched for a second
// (mitcad#2391): once the panel is shown it logs what has the keys and
// whether the field's window is active, and later any move of the keys away
// from the field. Its text is shown selected only while the field has the
// keys: when another widget keeps them (the platform did not activate the
// field's window, and digits typed would turn the 3D view), the value is
// shown plain, and selected again if the keys come to the field within that
// second (a panel's window that the platform activates a moment later).
class FieldKeysWatch : public QObject {
public:
  FieldKeysWatch(QLineEdit* edit, QString panel, QString field)
      : QObject(edit), m_edit(edit), m_panel(std::move(panel)), m_field(std::move(field)) {
    setObjectName(QStringLiteral("fieldKeysWatch"));
    connect(qApp, &QApplication::focusChanged, this,
            [this](QWidget* old, QWidget* now) { focusChanged(old, now); });
    QTimer::singleShot(0, this, [this] { report(); });
    QTimer::singleShot(1000, this, [this] { deleteLater(); });
  }

private:
  void report() {
    const QWidget* focused = QApplication::focusWidget();
    qDebug().noquote() << QStringLiteral("Panel %1: %2 focused; focus widget %3, window active %4")
                              .arg(m_panel, m_field,
                                   focused == m_edit ? QStringLiteral("the field") : describeFocus(focused),
                                   m_edit->window()->isActiveWindow() ? QStringLiteral("yes") : QStringLiteral("no"));
    // No widget at all has the keys while no window of the application is
    // active: the field gets them with its window, still selected.
    if (focused != nullptr && focused != m_edit && m_edit->hasSelectedText()) {
      m_edit->deselect();
      m_deselected = true;
      qDebug().noquote() << QStringLiteral("Panel %1: %2 does not have the keyboard; its text is not shown selected")
                                .arg(m_panel, m_field);
    }
  }

  void focusChanged(const QWidget* old, const QWidget* now) {
    if (now == m_edit) {
      if (m_deselected) {
        m_deselected = false;
        m_edit->selectAll();
        qDebug().noquote() << QStringLiteral("Panel %1: %2 got the keyboard; its text selected").arg(m_panel, m_field);
      }
      return;
    }
    if (old == m_edit && now != nullptr) {
      qDebug().noquote() << QStringLiteral("Panel %1: the keyboard moved from %2 to %3")
                                .arg(m_panel, m_field, describeFocus(now));
    }
  }

  QLineEdit* m_edit;
  QString m_panel;
  QString m_field;
  bool m_deselected = false;
};

// Watches the field the panel just gave the keyboard; an earlier field's
// watch ends (the picks done move the keys to another field, mitcad#338).
void watchFieldKeys(QWidget* panel, QLineEdit* edit, const QString& panelName, const QString& field) {
  const QList<QObject*> earlier = panel->findChildren<QObject*>(QStringLiteral("fieldKeysWatch"));
  for (QObject* watch : earlier) {
    delete watch;
  }
  new FieldKeysWatch(edit, panelName, field);
}

QToolButton* smallButton(const QString& text, const QString& tip) {
  auto* button = new QToolButton;
  button->setText(text);
  button->setToolTip(tip);
  button->setFocusPolicy(Qt::NoFocus);
  button->setAutoRaise(true);
  if (text == QStringLiteral("▲")) {
    mac::styleIconToggle(button, QStringLiteral("arrow.up"));
  } else if (text == QStringLiteral("▼")) {
    mac::styleIconToggle(button, QStringLiteral("arrow.down"));
  } else if (text == QStringLiteral("✕")) {
    mac::styleIconToggle(button, QStringLiteral("xmark"));
  }
  button->setAccessibleName(tip);
  if (chromeStyle() == ChromeStyle::Floating) {
    setFlatCardButton(button);
    // Its text (✕, ▲, ▼) whole in the font as it is (mitcad#2956).
    const int side = uiTextRoomSize(24, button->fontMetrics().height(), 8);
    button->setFixedSize(side, side);
  }
  return button;
}

// The panel's form (mitcad#2956): no minimum width of its own in the panel's
// column. The panel may be narrower than its rows' minimum (it squeezes them
// rather than growing past its page, mitcad#198), and QBoxLayout gives a
// child with a height for width the height for its minimum width where the
// column is narrower: fewer rows go under their labels there, and the rows,
// laid out at the real width, were cut in height (the Hole panel's fields by
// 1 to 4 px at the default sizes) while the stretch under them took the rest.
// The rows' own minimums still decide where a field goes under its label.
class PanelFormLayout : public QFormLayout {
public:
  QSize minimumSize() const override { return {0, QFormLayout::minimumSize().height()}; }
};

// Whether a command has an input of this id, of its own or of a list's
// rows (an icon button's object name, mitcad#4784).
bool hasInputId(const QVector<InputDef>& inputs, const QString& id) {
  for (const InputDef& input : inputs) {
    if (input.id == id) {
      return true;
    }
    for (const InputDef& child : input.children) {
      if (child.id == id) {
        return true;
      }
    }
  }
  return false;
}

// A choice's icon buttons (InputDef::choiceIcons) in lines that wrap at the
// field's width (mitcad#2990, GitHub mitcad/Mitcad#993): in one line,
// Gear's fourteen types were wider than the Command panel, and the types
// past its right edge were cut off where no click could reach them. Each
// button at its own size, left to right, the next line where one does not
// fit; a button not offered now (hidden) takes no place. Its size hint is
// the buttons in one line, as before; its minimum the widest button, and
// its height follows the width it gets.
// In a form that wraps long rows (setWholeLineMinimum, mitcad#4845) its
// minimum is the buttons in one line instead: the form keeps the row
// beside its label only while all its buttons fit there in one line, and
// puts it under its label across the panel otherwise (Extrude's four
// Extent options went three beside the label and one alone under them in
// the 300 px Docked panel), where it still wraps if the panel is narrower
// than the line (Gear's fourteen types). The form gives a field under its
// label the form's width even where that is less than this minimum, and
// the lines follow that width. As with ReadableFieldBox, the minimum holds
// the form's spacing between a label and its field too: Qt tests the label
// column and the field's minimum against the form's width without it, and
// gives the field the width less it.
class IconFlowLayout : public QLayout {
public:
  IconFlowLayout(QWidget* parent, int gap) : QLayout(parent), m_gap(gap) { setContentsMargins(0, 0, 0, 0); }
  // The form the row is a field of; none, or a form that does not wrap long
  // rows: the minimum stays the widest button.
  void setWholeLineMinimum(QFormLayout* form) {
    m_wholeLineForm = form != nullptr && form->rowWrapPolicy() == QFormLayout::WrapLongRows ? form : nullptr;
    invalidate();
  }
  ~IconFlowLayout() override {
    while (QLayoutItem* item = takeAt(0)) {
      delete item;
    }
  }

  void addItem(QLayoutItem* item) override { m_items.append(item); }
  int count() const override { return static_cast<int>(m_items.size()); }
  QLayoutItem* itemAt(int index) const override {
    return index >= 0 && index < m_items.size() ? m_items.at(index) : nullptr;
  }
  QLayoutItem* takeAt(int index) override {
    return index >= 0 && index < m_items.size() ? m_items.takeAt(index) : nullptr;
  }
  Qt::Orientations expandingDirections() const override { return {}; }
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override { return arrange(QRect(0, 0, width, 0), false); }
  void setGeometry(const QRect& rect) override {
    QLayout::setGeometry(rect);
    const int needed = arrange(rect, true);
    // Given less height than its lines take, the field asks for its
    // height again (mitcad#3329): the panel's layout pass when its message
    // box appeared gave Gear's Type row the height of one line while its
    // icons took four, the Module and Teeth fields lay over the types'
    // second to fourth lines (a click on Rack went to Module), and the row
    // kept that height until another change laid the panel out again. A
    // pass with the height-for-width cache emptied gives the row its lines.
    // Once for a given size, so a panel that truly cannot give the height
    // (squeezed, not scrolling) is not laid out over and over.
    if (needed <= rect.height()) {
      m_shortSize = QSize();
      return;
    }
    QWidget* field = parentWidget();
    if (field == nullptr || m_askPending || rect.size() == m_shortSize) {
      return;
    }
    m_shortSize = rect.size();
    m_askPending = true;
    // Watched: UI tests' sync waits for the row's new height and its
    // places logged again (CommandPanel's moved check).
    TestSync::singleShot(0, field, [this, field] {
      m_askPending = false;
      field->updateGeometry();
    });
  }
  QSize sizeHint() const override {
    int width = 0;
    int height = 0;
    int shown = 0;
    for (const QLayoutItem* item : m_items) {
      if (item->isEmpty()) {
        continue;
      }
      const QSize hint = item->sizeHint();
      height = std::max(height, hint.height());
      width += hint.width();
      ++shown;
    }
    width += m_gap * std::max(0, shown - 1);
    const QMargins margins = contentsMargins();
    return {width + margins.left() + margins.right(), height + margins.top() + margins.bottom()};
  }
  QSize minimumSize() const override {
    if (m_wholeLineForm != nullptr) {
      // The buttons shown in one line, and the form's spacing.
      return sizeHint() + QSize(std::max(0, m_wholeLineForm->horizontalSpacing()), 0);
    }
    QSize size(0, 0);
    for (const QLayoutItem* item : m_items) {
      if (!item->isEmpty()) {
        size = size.expandedTo(item->minimumSize());
      }
    }
    const QMargins margins = contentsMargins();
    return size + QSize(margins.left() + margins.right(), margins.top() + margins.bottom());
  }

private:
  // The buttons placed (when `apply`) in `rect`; the height they take.
  int arrange(const QRect& rect, bool apply) const {
    const QMargins margins = contentsMargins();
    const QRect area = rect.marginsRemoved(margins);
    int x = area.x();
    int y = area.y();
    int line = 0;
    bool started = false; // a button on the current line already
    for (QLayoutItem* item : m_items) {
      if (item->isEmpty()) {
        continue;
      }
      const QSize hint = item->sizeHint();
      if (started && x + hint.width() > area.x() + area.width()) {
        x = area.x();
        y += line + m_gap;
        line = 0;
      }
      if (apply) {
        item->setGeometry(QRect(QPoint(x, y), hint));
      }
      x += hint.width() + m_gap;
      line = std::max(line, hint.height());
      started = true;
    }
    return started ? y + line - area.y() + margins.top() + margins.bottom() : 0;
  }

  QList<QLayoutItem*> m_items;
  int m_gap;
  QSize m_shortSize;         // the size last given too low, its height asked again
  bool m_askPending = false; // the ask posted, not handled yet
  // The form whose rows wrap: the minimum is the buttons in one line (mitcad#4845).
  QPointer<QFormLayout> m_wholeLineForm;
};

// A drop-down's least height: its current text's line in its own font with
// the frame round it (mitcad#2956, GitHub mitcad/Mitcad#960). A style's own
// height may hold only the default font, and a larger system text size
// (Windows' Text size at 175 %) cut Measure's Selection Filter in half.
// The style's height where it is larger, as before.
void fitChoiceHeight(QComboBox* combo) { combo->setMinimumHeight(combo->fontMetrics().height() + 6); }

// The look of the controls in a floating card: flat and rounded like the
// ribbon's buttons. A checked toggle is outlined in the accent colour, which
// is the system's on macOS and so is not palette(highlight); the styles are
// set again when the palette changes (CommandPanel::applyControlStyles).
void styleToggle(QToolButton* button, const QColor& accent) {
  button->setAutoRaise(true);
  // Room for a 20-pixel icon and its padding at Text and Icon size
  // (mitcad#1556), at the panel's own icon size where one is chosen
  // (mitcad#7665). The fx toggle has no icon.
  const bool artwork = !button->icon().isNull();
  button->setFixedSize(artwork ? panelRoomSize(30) : uiRoomSize(30), artwork ? panelRoomSize(26) : uiRoomSize(26));
#ifdef MITCAD_MAC_UI
  Q_UNUSED(accent);
  setFlatCardButton(button);
#else
  button->setStyleSheet(QStringLiteral(
      "QToolButton { border: 1px solid rgba(128, 128, 128, 70); background: rgba(128, 128, 128, 25);"
      " border-radius: %2px; padding: 1px; }"
      "QToolButton:hover { background: rgba(128, 128, 128, 55); }"
      "QToolButton:pressed { background: rgba(128, 128, 128, 90); }"
      "QToolButton:checked { border: 1px solid %1; background: rgba(128, 128, 128, 55); }")
                            .arg(accent.name())
                            .arg(kControlRadius));
#endif
}

// A selection input's button (mitcad#3541): sized for its own text (the
// count, Select, None: the panel lays out as it did before), it shows the
// longest of its texts that fits the width it gets (Selecting… (1
// selected), else Selecting… (1), else Selecting…), and its own text where
// none of them fits. Taking the picks never moves a row, grows the panel or
// puts a field under its label (bundle-dev-551: Measure's History went out
// of the panel's view, a Fillet set's rows were cut in height). Measured
// as QPushButton measures its own text, in the style's (and the style
// sheet's) margins. Its room is never less than the shortest Selecting…
// text needs (mitcad#5732: Place Component's Place On, sized for None
// beside a short label, said None while it took the picks): a row too
// narrow for it puts the field under its label, in both states alike. In
// the Docked layout, whose controls take the platform's style, it draws
// the accent fill itself while it is checked (the platform's checked
// button was the plain gray one, mitcad#5732); the Floating card's style
// sheet draws it there (styleSelect).
class SelectionButton : public QPushButton {
public:
  SelectionButton(const QIcon& swatch, const QString& caption) : QPushButton(swatch, caption) {}

  // The shortest text it shows while it takes the picks (Selecting…).
  void setLeast(const QString& least) {
    if (least != m_least) {
      m_least = least;
      updateGeometry();
      fit();
    }
  }
  // Whether `accent` covers most of it as it draws itself (for the panel's
  // log, mitcad#5732): the fill a test reads. Empty when it does, else what
  // it showed instead, for the log. The accent is the panel's, the one the
  // Floating style sheet is given (styleSelect), not one read from the
  // button's own palette, which its style sheet changes.
  QString accentFillMiss(const QColor& accent) const {
    const QImage image = const_cast<SelectionButton*>(this)->grab().toImage();
    if (image.isNull() || image.width() <= 0 || image.height() <= 0) {
      return QStringLiteral("nothing drawn");
    }
    qint64 accentPixels = 0;
    QHash<QRgb, int> counts;
    QRgb most = 0;
    int mostCount = 0;
    for (int py = 0; py < image.height(); ++py) {
      for (int px = 0; px < image.width(); ++px) {
        const QColor seen = image.pixelColor(px, py);
        const int off = std::abs(seen.red() - accent.red()) + std::abs(seen.green() - accent.green()) +
                        std::abs(seen.blue() - accent.blue());
        if (seen.alpha() > 200 && off <= 30) {
          ++accentPixels;
        }
        const QRgb rgba = seen.rgba();
        const int count = ++counts[rgba];
        if (count > mostCount) {
          most = rgba;
          mostCount = count;
        }
      }
    }
    // Its text and swatch cover the rest.
    const qint64 total = static_cast<qint64>(image.width()) * image.height();
    if (accentPixels * 5 >= total * 2) {
      return QString();
    }
    return QStringLiteral("%1 of %2 pixels in the accent %3, mostly %4 alpha %5")
        .arg(accentPixels)
        .arg(total)
        .arg(accent.name(), QColor::fromRgba(most).name())
        .arg(qAlpha(most));
  }

  // `texts` longest first; `own` the text it is sized for and falls back to.
  void setTexts(const QStringList& texts, const QString& own) {
    if (texts == m_texts && own == m_own) {
      fit();
      return;
    }
    const bool resized = own != m_own;
    m_texts = texts;
    m_own = own;
    if (resized) {
      updateGeometry();
    }
    fit();
  }
  // The width the shown text needs.
  int neededWidth() const { return hintFor(text()).width(); }
  // Whether it shows its own text (not a Selecting… one).
  bool showsOwn() const { return m_own.isNull() || text() == m_own; }
  QSize sizeHint() const override {
    const QSize own = hintFor(m_own.isNull() ? text() : m_own);
    return m_least.isEmpty() ? own : own.expandedTo(hintFor(m_least));
  }
  QSize minimumSizeHint() const override { return sizeHint(); }

protected:
  void paintEvent(QPaintEvent* event) override {
    if (!isChecked() || chromeStyle() == ChromeStyle::Floating) {
      QPushButton::paintEvent(event);
      return;
    }
    // The Docked layout's button taking the picks: the accent fill in the
    // control radius over the platform's frame, its swatch and text in
    // AccentText (as the Floating card's style sheet draws it). The colors
    // from the row's palette, which no style sheet of the button changes
    // (an error one sets its text color).
    const QPalette rowPalette = parentWidget() != nullptr ? parentWidget()->palette() : palette();
    QStylePainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(accentColor(rowPalette));
    painter.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), kControlRadius, kControlRadius);
    QStyleOptionButton option;
    initStyleOption(&option);
    const QRect contents = style()->subElementRect(QStyle::SE_PushButtonContents, &option, this);
    const QColor textColor = accentTextColor(rowPalette);
    painter.setPen(textColor);
    int needed = fontMetrics().horizontalAdvance(option.text);
    const bool swatch = !option.icon.isNull();
    if (swatch) {
      needed += option.iconSize.width() + 4;
    }
    int at = contents.left() + std::max(0, (contents.width() - needed) / 2);
    if (swatch) {
      const QPixmap pixmap = option.icon.pixmap(option.iconSize, devicePixelRatioF());
      painter.drawPixmap(QPoint(at, contents.top() + (contents.height() - option.iconSize.height()) / 2), pixmap);
      at += option.iconSize.width() + 4;
    }
    painter.drawText(QRect(at, contents.top(), contents.right() + 1 - at, contents.height()),
                     Qt::AlignLeft | Qt::AlignVCenter | Qt::TextSingleLine | Qt::TextShowMnemonic, option.text);
  }
  void resizeEvent(QResizeEvent* event) override {
    QPushButton::resizeEvent(event);
    fit();
  }
  void changeEvent(QEvent* event) override {
    QPushButton::changeEvent(event);
    if (event->type() == QEvent::FontChange || event->type() == QEvent::StyleChange) {
      updateGeometry();
      fit();
    }
  }

private:
  QSize hintFor(const QString& shown) const {
    QStyleOptionButton option;
    initStyleOption(&option);
    option.text = shown;
    int w = 0;
    int h = 0;
    if (!icon().isNull()) {
      w += option.iconSize.width() + 4;
      h = std::max(h, option.iconSize.height());
    }
    const QSize textSize =
        fontMetrics().size(Qt::TextShowMnemonic, shown.isEmpty() ? QStringLiteral("XXXX") : shown);
    if (!shown.isEmpty() || w == 0) {
      w += textSize.width();
    }
    if (!shown.isEmpty() || h == 0) {
      h = std::max(h, textSize.height());
    }
    option.rect.setSize(QSize(w, h));
    return style()->sizeFromContents(QStyle::CT_PushButton, &option, QSize(w, h), this);
  }
  // The longest text that fits, else its own text.
  void fit() {
    if (m_texts.isEmpty()) {
      return;
    }
    QString shown = m_own.isNull() ? m_texts.last() : m_own;
    for (const QString& candidate : std::as_const(m_texts)) {
      if (hintFor(candidate).width() <= width()) {
        shown = candidate;
        break;
      }
    }
    if (text() != shown) {
      setText(shown);
    }
  }

  QStringList m_texts;
  QString m_own;
  QString m_least;
};

// The selection button: a control of the control radius, filled with the accent colour
// while its input is the one that takes the picks, its text and border in
// the error colour while picks of it are gone (mitcad#1780) or an error is
// about them, in the warning colour while a warning is (mitcad#5895); all
// of them the colours of `palette`, the panel's (mitcad#5965,
// selectChipStyleSheet).
void styleSelect(QPushButton* button, const QPalette& palette) {
  // Its text whole in the font as it is: a larger system text size makes
  // the font larger than Text size says (mitcad#2956, GitHub
  // mitcad/Mitcad#960: "1 selected" cut at Windows' 175 %).
  button->setFixedHeight(uiTextRoomSize(26, button->fontMetrics().height(), 10));
  button->setStyleSheet(selectChipStyleSheet(palette, kControlRadius));
}

// The text fields: rounded with a subtle fill like the combo boxes next to
// them, and the accent colour as the focus ring (QMacStyle's own ring does not
// follow a style sheet). The selection colours stay the palette's.
// The style sheet of a text field of the given class and padding (in pixels,
// at least 1, above and below its text and at its sides), shared by the
// one-line and the several-line fields. Qt lays the focus ring's 1.5 px out
// as 2, one more than the plain border at each side: the ring takes that
// pixel from the padding, so that the text keeps its place and its room when
// the field gets the keyboard. A field placed beside its label with just the
// room its value needs would else cut it while focused (mitcad#7484: New
// Pattern's Quantity).
QString textFieldStyleSheet(const QString& widget, int above, int beside, const QString& more, const QColor& accent,
                            const QColor& error) {
  const QString padding = QStringLiteral("padding: %1px %2px;").arg(above).arg(beside);
  const QString ringed = QStringLiteral("padding: %1px %2px;").arg(above - 1).arg(beside - 1);
  return QStringLiteral("%1 { border: 1px solid rgba(128, 128, 128, 70); background: rgba(128, 128, 128, 25);"
                        " border-radius: %5px; %2 %6 }"
                        "%1:focus { border: 1.5px solid %3; %7 }"
                        "%1[invalid=\"true\"] { border: 1px solid %4; %2 }"
                        "%1:disabled { background: rgba(128, 128, 128, 12); }")
      .arg(widget, padding, accent.name(), error.name(), QString::number(kControlRadius), more, ringed);
}

void styleLineEdit(QLineEdit* edit, const QColor& accent, const QColor& error) {
  edit->setStyleSheet(
      textFieldStyleSheet(QStringLiteral("QLineEdit"), 3, 6, QStringLiteral("min-height: 18px;"), accent, error));
}

// A text field of several lines as the text fields are styled.
void styleLinesEdit(QPlainTextEdit* edit, const QColor& accent, const QColor& error) {
  edit->setStyleSheet(textFieldStyleSheet(QStringLiteral("QPlainTextEdit"), 1, 3, QString(), accent, error));
}

// A text field of several lines (InputDef::multiLine, mitcad#2029: Edit
// Text's Text), as the note and formula editors are: three lines tall,
// growing with its content up to eight and scrolling beyond. Enter starts
// a new line; Tab moves to the next field (the panel's filter steps the
// fields, and the box itself does not take a tab character).
class LinesEdit : public QPlainTextEdit {
public:
  static constexpr int kFewestLines = 3;
  static constexpr int kMostLines = 8;

  explicit LinesEdit(const QString& text) : QPlainTextEdit(text) {
    setTabChangesFocus(true);
    setLineWrapMode(QPlainTextEdit::WidgetWidth);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    connect(document()->documentLayout(), &QAbstractTextDocumentLayout::documentSizeChanged, this,
            [this] { fit(); });
    fit();
  }

private:
  // The height of the lines it shows: QPlainTextEdit's document size is
  // its count of laid out lines.
  void fit() {
    const int lines = std::clamp(static_cast<int>(std::ceil(document()->size().height())), kFewestLines, kMostLines);
    const int height = lines * fontMetrics().lineSpacing() + static_cast<int>(std::ceil(2 * document()->documentMargin())) +
                       2 * frameWidth() + 6;
    if (height != maximumHeight() || height != minimumHeight()) {
      setFixedHeight(height);
    }
  }
};

// What a drop-down's closed field shows of its chosen option.
QString shownChoiceText(const QComboBox* combo) {
  const auto* elided = dynamic_cast<const MiddleElideComboBox*>(combo);
  return elided != nullptr ? elided->shownText() : combo->currentText();
}

// The row of a choice's list under the pointer (mitcad#1794: what its option
// is about is painted meanwhile), watched on the list's viewport: each move
// over another row calls `hovered` with its option, leaving the list (or
// the rows) with an empty one. Read from the moves themselves, not from the
// view's entered signal, so that posted moves (the UI tests' driver, a
// session without a desktop) count as the pointer's do.
class RowHoverWatch : public QObject {
public:
  RowHoverWatch(QTreeWidget* table, std::function<void(const QString&)> hovered)
      : QObject(table), m_table(table), m_hovered(std::move(hovered)) {}

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::MouseMove: {
      const QTreeWidgetItem* item = m_table->itemAt(static_cast<QMouseEvent*>(event)->position().toPoint());
      update(item != nullptr ? item->data(0, Qt::UserRole).toString() : QString());
      break;
    }
    case QEvent::Leave:
      update(QString());
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void update(const QString& option) {
    if (option != m_option) {
      m_option = option;
      m_hovered(option);
    }
  }

  QTreeWidget* m_table;
  std::function<void(const QString&)> m_hovered;
  QString m_option;
};

// A text field's own tooltip: a value field's says what it takes when the
// input gives none.
QString fieldTooltip(const InputDef& input) {
  if (input.type == InputDef::Type::Value && input.tooltip.isEmpty()) {
    return CommandPanel::tr("A value or an expression, such as 20, 2 in or d1 * 2");
  }
  return input.tooltip;
}

// The band behind a row whose value arrow the pointer is on in the 3D view
// (CommandPanel::setInputHighlighted, mitcad#3833): the row hover's
// HoverFill (docs/ui-conventions.md, "17. States") of the control radius,
// under the row's label and field. Not in a layout, so the panel keeps its
// size; it takes no mouse and no keyboard.
class InputHoverBand : public QWidget {
public:
  explicit InputHoverBand(QWidget* parent) : QWidget(parent) {
    setObjectName(QStringLiteral("inputHoverBand"));
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setAttribute(Qt::WA_NoSystemBackground);
    setFocusPolicy(Qt::NoFocus);
  }

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(themeColor(ColorRole::HoverFill, palette())); // follows a theme change
    painter.drawRoundedRect(QRectF(rect()), kControlRadius, kControlRadius);
  }
};

// The panel's title: `name`, and `more` after it where the title row's
// buttons leave the room or the title goes on in a second line.
class PanelTitle : public QLabel {
public:
  PanelTitle(const QString& name, const QString& more) : m_name(name), m_more(more) {
    setText(name + more);
    m_whole = QLabel::sizeHint().width();
  }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QLabel::resizeEvent(event);
    const QString text = wordWrap() || m_whole <= width() ? m_name + m_more : m_name;
    if (text != this->text()) {
      setText(text);
    }
  }

private:
  QString m_name;
  QString m_more;
  int m_whole = 0;
};

} // namespace

CommandPanel::CommandPanel(const CommandDef& def, const CommandState& state, bool editing,
                           QWidget* parent)
    : QWidget(parent), m_def(def), m_editing(editing),
      m_picksState(std::any_of(def.inputs.cbegin(), def.inputs.cend(),
                               [](const InputDef& input) { return input.picksListed; })) {
  setObjectName(QStringLiteral("commandPanel"));
  Application::keepFieldWheelHandling(*this);
  // Keep the widget signals for existing test and UI callers, and forward
  // them through the same presenter actions the native inspector uses.
  // Whether the latest change of the inputs was typed (m_typed, mitcad#2118):
  // a text field holds the page for a new message only then.
  connect(this, &CommandPanel::textEdited, this, [this](const QString& key, const QString& value) {
    m_typed = true;
    auto call = CommandPresenter::actions().textEdited;
    if (call) {
      call(key, value);
    }
  });
  connect(this, &CommandPanel::valueCommitted, this, [this](const QString& key) {
    auto call = CommandPresenter::actions().valueCommitted;
    if (call) {
      call(key);
    }
  });
  connect(this, &CommandPanel::choiceChanged, this, [this](const QString& key, const QString& value) {
    m_typed = false;
    auto call = CommandPresenter::actions().choiceChanged;
    if (call) {
      call(key, value);
    }
  });
  connect(this, &CommandPanel::checkChanged, this, [this](const QString& key, bool value) {
    m_typed = false;
    auto call = CommandPresenter::actions().checkChanged;
    if (call) {
      call(key, value);
    }
  });
  connect(this, &CommandPanel::selectionActivated, this, [this](const QString& key) {
    m_typed = false;
    auto call = CommandPresenter::actions().selectionActivated;
    if (call) {
      call(key);
    }
  });
  connect(this, &CommandPanel::selectionCleared, this, [this](const QString& key) {
    m_typed = false;
    auto call = CommandPresenter::actions().selectionCleared;
    if (call) {
      call(key);
    }
  });
  connect(this, &CommandPanel::itemMoved, this, [this](const QString& key, int from, int to) {
    auto call = CommandPresenter::actions().itemMoved;
    if (call) {
      call(key, from, to);
    }
  });
  connect(this, &CommandPanel::itemRemoved, this, [this](const QString& key, int index) {
    auto call = CommandPresenter::actions().itemRemoved;
    if (call) {
      call(key, index);
    }
  });
  connect(this, &CommandPanel::rowAdded, this, [this](const QString& key) {
    auto call = CommandPresenter::actions().rowAdded;
    if (call) {
      call(key);
    }
  });
  connect(this, &CommandPanel::rowRemoved, this, [this](const QString& key, int index) {
    auto call = CommandPresenter::actions().rowRemoved;
    if (call) {
      call(key, index);
    }
  });
  connect(this, &CommandPanel::rowMoved, this, [this](const QString& key, int from, int to) {
    auto call = CommandPresenter::actions().rowMoved;
    if (call) {
      call(key, from, to);
    }
  });
  connect(this, &CommandPanel::buttonClicked, this, [this](const QString& key) {
    auto call = CommandPresenter::actions().buttonClicked;
    if (call) {
      call(key);
    }
  });
  connect(this, &CommandPanel::noteActionClicked, this, [this](const QString& key, int index) {
    auto call = CommandPresenter::actions().noteAction;
    if (call) {
      call(key, index);
    }
  });
  connect(this, &CommandPanel::accepted, this, [this] {
    auto call = CommandPresenter::actions().accepted;
    if (call) {
      call();
    }
  });
  connect(this, &CommandPanel::acceptedAgain, this, [this] {
    auto call = CommandPresenter::actions().acceptedAgain;
    if (call) {
      call();
    }
  });
  connect(this, &CommandPanel::acceptedThen, this, [this] {
    auto call = CommandPresenter::actions().acceptedThen;
    if (call) {
      call();
    }
  });
  connect(this, &CommandPanel::rejected, this, [this] {
    auto call = CommandPresenter::actions().rejected;
    if (call) {
      call();
    }
  });

  // The panel is as wide as the page shows it (the scroll area's viewport,
  // which never scrolls sideways), whatever its rows ask for: a row that
  // would want more is squeezed rather than pushing the fields and OK and
  // Cancel out of sight (mitcad#198).
  setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
  // Its icons at Command panel icon size (mitcad#7665), before its rows ask.
  markPanelIcons(this);
  auto* layout = new QVBoxLayout(this);
  if (chromeStyle() == ChromeStyle::Floating) {
    layout->setContentsMargins(4, 4, 4, 4); // the card has its own margins
    layout->setSpacing(10);
  }

  auto* header = new QHBoxLayout;
  auto* icon = new QLabel;
  icon->setObjectName(QStringLiteral("commandSymbol"));
  icon->setPixmap(themeIcon(def.icon).pixmap(panelIconSize(24, 24), devicePixelRatioF()));
  auto* title = new PanelTitle(QStringLiteral("<b>%1</b>").arg(def.name.toHtmlEscaped()),
                               editing ? QStringLiteral(" <span style='color:%1'>%2</span>")
                                             .arg(themeColor(quietTextRole()).name(), tr("(edit)"))
                                       : QString());
  // Beside larger icons a long name goes on under itself in a narrow panel
  // rather than being cut (mitcad#7665).
  title->setWordWrap(panelIconSizeChosen());
  header->addWidget(icon);
  header->addWidget(title, 1);
  m_titleRow = header;
  m_title = title;
  if (def.pickPromptAbove) {
    // What to pick next under the title (mitcad#3467): the prompt of an
    // input still to be picked, 4 px below it, in the window's text (not
    // the secondary text of the hints under the fields: a deliberate
    // exception for this prompt, docs/ui-conventions.md "Messages and
    // severity") at body size in DemiBold, wrapped in a narrow panel;
    // hidden while every input has its picks.
    auto* top = new QVBoxLayout;
    top->setSpacing(4);
    top->addLayout(header);
    m_titleColumn = top;
    m_pickPrompt = new QLabel(this);
    m_pickPrompt->setObjectName(QStringLiteral("commandPickPrompt"));
    m_pickPrompt->setWordWrap(true);
    m_pickPrompt->setTextFormat(Qt::PlainText);
    QFont prompt = m_pickPrompt->font();
    prompt.setWeight(QFont::DemiBold);
    m_pickPrompt->setFont(prompt);
    // (The weight in the style sheet too: a style sheet's font rules
    // would else win over the label's own font.)
    setRoleStyleSheet(m_pickPrompt, ColorRole::Text,
                      QStringLiteral("QLabel { color: %1; background: transparent; font-weight: 600; }"));
    m_pickPrompt->hide();
    top->addWidget(m_pickPrompt);
    layout->addLayout(top);
  } else {
    layout->addLayout(header);
    m_titleColumn = layout;
  }

  m_form = new PanelFormLayout;
  m_form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  // A field goes under its label where the two do not fit side by side, so
  // that a label is never cut (a larger Text size in a narrow dock,
  // mitcad#1556).
  m_form->setRowWrapPolicy(QFormLayout::WrapLongRows);
  if (chromeStyle() == ChromeStyle::Floating) {
    m_form->setVerticalSpacing(8);
    m_form->setHorizontalSpacing(10);
    m_form->setLabelAlignment(Qt::AlignLeft | Qt::AlignVCenter);
  }
  refreshInputColors(m_def, state);
  Row* previous = nullptr;
  // The section the rows are in (mitcad#2691): from an input with a heading
  // to the next one, or to an input that shows its own title (a list, a
  // choice's columns).
  QString section;
  startTabs();
  for (const InputDef& input : def.inputs) {
    if (!input.tab.isEmpty() && m_tabTitle == nullptr) {
      m_tabTitle = new QLabel;
      m_tabTitle->setObjectName(QStringLiteral("panelTabTitle"));
      m_form->addRow(m_tabTitle);
    }
    const bool flat = input.type != InputDef::Type::List && input.type != InputDef::Type::CutTargets;
    if (!input.heading.isEmpty()) {
      section = input.id;
    } else if (!flat || (input.type == InputDef::Type::Choice && !input.choiceColumns.isEmpty())) {
      section.clear();
    }
    if (input.besidePrevious && flat && previous != nullptr && previous->form != nullptr &&
        previous->field != nullptr && previous->field->layout() != nullptr) {
      // On the previous row's line, after its field (InputDef::besidePrevious,
      // mitcad#656): the line gets a box of its own the first time.
      Row* cell = createRow(input, input.id, nullptr, state, QString(), -1);
      cell->section = section;
      delete cell->label;
      cell->label = nullptr;
      auto* column = qobject_cast<QVBoxLayout*>(previous->field->layout());
      if (column != nullptr && column->count() > 0) {
        QWidget* first = column->itemAt(0)->widget();
        QWidget* line = first != nullptr && first->objectName() == QStringLiteral("besideLine") ? first : nullptr;
        if (line == nullptr) {
          line = new QWidget;
          line->setObjectName(QStringLiteral("besideLine"));
          auto* box = new QHBoxLayout(line);
          box->setContentsMargins(0, 0, 0, 0);
          box->setSpacing(4);
          if (first != nullptr) {
            column->removeWidget(first);
            box->addWidget(first, 1);
          }
          column->insertWidget(0, line);
        }
        if (input.fxToggle) {
          // An fx button as small as its text (mitcad#1059).
          static_cast<QHBoxLayout*>(line->layout())->addWidget(cell->field, 0);
          continue;
        }
        if (input.type == InputDef::Type::Check && input.textBeside && !input.textWraps && cell->check != nullptr) {
          // A box with its text ("Pick" beside a height), no wider: the
          // field before it keeps the line's room for its value.
          cell->check->setText(input.label);
          if (previous->edit != nullptr) {
            // Its automatic value whole, beside its fx and step buttons: a
            // panel too narrow for that has the row's label above.
            previous->edit->setMinimumWidth(
                previous->edit->fontMetrics().horizontalAdvance(QStringLiteral("Auto (-100 mm)")) +
                2 * ParameterField::stepButtonsRoom(previous->edit) + 12);
          }
          static_cast<QHBoxLayout*>(line->layout())->addWidget(cell->field, 0);
          continue;
        }
        // Wide enough to type in beside its fx button (mitcad#656: Hole's
        // distances beside their references) and its step buttons
        // (mitcad#2327).
        const ParameterField* stepping = cell->edit != nullptr ? ParameterField::of(cell->edit) : nullptr;
        cell->field->setMinimumWidth(100 + (stepping != nullptr && stepping->stepButtons() != nullptr
                                                ? ParameterField::stepButtonsRoom(cell->edit)
                                                : 0));
        static_cast<QHBoxLayout*>(line->layout())->addWidget(cell->field, 1);
      }
      continue;
    }
    previous = createRow(input, input.id, m_form, state, QString(), -1);
    previous->section = section;
  }
  layout->addLayout(m_form);

  // In the panel before it is shown: shown without a parent, the label
  // would be a window of its own for a moment, which takes the activation
  // from the main window, and when it goes the system may hand it to
  // another application's window, so that Enter no longer reaches the
  // command's OK (mitcad#255).
  m_result = new QLabel(this);
  m_result->setObjectName(QStringLiteral("commandResult"));
  m_result->setWordWrap(true);
  m_result->setTextFormat(Qt::RichText);
  m_result->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::LinksAccessibleByMouse);
  m_result->setFrameShape(QFrame::StyledPanel);
  m_result->setMargin(4);
  // A link in the result (Print Analysis' thinnest wall, mitcad#620) shows
  // what it points at.
  connect(m_result, &QLabel::linkActivated, this, [this](const QString& link) {
    const auto call = CommandPresenter::actions().resultLinkActivated;
    if (call) {
      call(link);
    }
  });
  layout->addWidget(m_result);
  // Shown once there is a text (a panel with only Close, mitcad#1010; any
  // inspection, mitcad#5567: no empty box on the card).
  m_result->hide();
  // The answer as rows of names and values in its place, when the
  // inspection gives them (Measure, mitcad#1010).
  m_resultRows = new ResultRows(def.name, this);
  m_resultRows->setFloatingStyle(chromeStyle() == ChromeStyle::Floating);
  // The pointer over a row that has places paints them (mitcad#1979:
  // Measure's distance between its points).
  m_resultRows->setRowHovered([this](const QString& key, bool on) {
    if (CommandPresenter::actions().resultHovered) {
      CommandPresenter::actions().resultHovered(key, on);
    }
  });
  // A click on a row that has a link shows what it points at, as a link
  // of the result's text does (mitcad#2638: Accessibility Analysis' faces).
  m_resultRows->setRowClicked([this](const QString& link) {
    const auto call = CommandPresenter::actions().resultLinkActivated;
    if (call) {
      call(link);
    }
  });
  // Make Parameter… in a row's context menu (mitcad#4708: Measure's
  // values, as a parameter later features use).
  m_resultRows->setRowParameter([this](const QString& key) {
    const auto call = CommandPresenter::actions().resultMakeParameter;
    if (call) {
      call(key);
    }
  });
  // A click on a row with an emphasis or marks chooses it (mitcad#5423:
  // Interference's pair), and a button under the rows does its action
  // (Interference's Isolate).
  m_resultRows->setRowChosen([this](const QString& key, bool beside) {
    const auto call = CommandPresenter::actions().resultChosen;
    if (call) {
      call(key, beside);
    }
  });
  // The rows' own commands (mitcad#7242: Accept Overlap…).
  m_resultRows->setRowCommand([this](const QString& id, const QStringList& keys) {
    const auto call = CommandPresenter::actions().resultRowCommand;
    if (call) {
      call(id, keys);
    }
  });
  // Tab from a row, a group's header or a button there goes on in the
  // panel's order (mitcad#7579).
  m_resultRows->setTabPressed([this](QWidget* from, bool back) { return stepFocus(from, back); });
  m_resultRows->setActionClicked([this](int index) {
    const auto call = CommandPresenter::actions().resultAction;
    if (call) {
      call(index);
    }
  });
  layout->addWidget(m_resultRows);
  // A group folded or unfolded moves its rows and what is under them: the
  // places again (mitcad#528).
  m_resultRows->installEventFilter(this);

  // Errors and hints (mitcad#198): within the panel's width however long
  // their words, scrolling after a few lines, hidden when there is none.
  m_message = new CommandMessage;
  m_message->setObjectName(QStringLiteral("commandMessage"));
  layout->addWidget(m_message);
  // The pointer over it paints the places its notices name (mitcad#1327).
  connect(m_message, &CommandMessage::hovered, this, [this](bool hovered) {
    if (CommandPresenter::actions().messageHovered) {
      CommandPresenter::actions().messageHovered(hovered);
    }
  });
  // What the panel offers beside its message (mitcad#1634: Activate
  // <component> beside the refusal of another component's body), hidden
  // while it offers nothing. The keyboard stays in the value fields.
  m_messageAction = new QPushButton(this);
  m_messageAction->setObjectName(QStringLiteral("commandMessageAction"));
  m_messageAction->setFocusPolicy(Qt::NoFocus);
  m_messageAction->setAutoDefault(false);
  m_messageAction->hide();
  layout->addWidget(m_messageAction, 0, Qt::AlignLeft);
  connect(m_messageAction, &QPushButton::clicked, this, [this] {
    qDebug().noquote() << QStringLiteral("Panel %1 message action clicked: %2")
                              .arg(m_def.name, logname::text(m_messageActionText));
    if (CommandPresenter::actions().messageAction) {
      CommandPresenter::actions().messageAction();
    }
  });
  // Its moves move what it logs (mitcad#528), as the rows' do.
  m_messageAction->installEventFilter(this);
  // A new problem's message held back to keep the field typed in in view
  // (revealMessage, mitcad#1884): shown whole once that field lets the
  // keyboard go (to another field, the view, another window).
  connect(qApp, &QApplication::focusChanged, this, [this](QWidget* old, QWidget*) {
    if (m_revealMessage && old != nullptr && isAncestorOf(old)) {
      TestSync::singleShot(0, this, [this] { revealMessage(); });
    }
  });

  auto* buttons = new QDialogButtonBox;
  m_buttonBox = buttons;
  if (def.closeOnly) {
    // A panel that only shows something (Measure, mitcad#1010): Close,
    // which OK and Cancel both were; Enter and Esc close it too.
    m_ok = new QPushButton(tr("Close"));
    m_ok->setObjectName(QStringLiteral("commandClose"));
    m_ok->setFocusPolicy(Qt::NoFocus);
    m_ok->setAutoDefault(false);
    //: %1 and %2 keys' names, such as Enter and Esc.
    m_ok->setToolTip(tr("Close (%1, %2)").arg(nativeKeyText(Qt::Key_Return), nativeKeyText(Qt::Key_Escape)));
    connect(m_ok, &QPushButton::clicked, this, [this] {
      qDebug().noquote() << QStringLiteral("Panel %1 Close clicked").arg(m_def.name);
      emit accepted();
    });
    buttons->addButton(m_ok, QDialogButtonBox::AcceptRole);
  } else {
    m_ok = new QPushButton(def.okLabel.isEmpty() ? tr("OK") : def.okLabel);
    m_ok->setObjectName(QStringLiteral("commandOk"));
    // A command that repeats (BUILD's Place, mitcad#375) keeps what it
    // applied: its Cancel only closes it.
    auto* cancel = new QPushButton(def.staysOpen() ? tr("Close") : tr("Cancel"));
    cancel->setObjectName(QStringLiteral("commandCancel"));
    m_cancel = cancel;
    for (QPushButton* button : {m_ok, cancel}) {
      // The keyboard stays in the value fields; Enter and Esc work anywhere.
      button->setFocusPolicy(Qt::NoFocus);
      button->setAutoDefault(false);
    }
    // In a floating card OK is the accent-coloured default button.
    m_ok->setDefault(chromeStyle() == ChromeStyle::Floating);
    // Shift + click on OK starts the next one (CommandDef::okAgain,
    // mitcad#2670): a new feature's, and an edit's that offers a copy
    // (CommandDef::editCopy, mitcad#7314).
    const bool copiesEdit = editing && def.copiesEdit(state);
    const bool okAgain = def.okAgain && (!editing || copiesEdit);
    m_ok->setToolTip(copiesEdit ? def.editCopy.tooltip : okToolTip(okAgain));
    //: %1 a key's name, such as Esc.
    cancel->setToolTip((def.staysOpen() ? tr("Close; what was placed stays (%1)")
                                        //: %1 a key's name, such as Esc.
                                        : tr("Close without changes (%1)"))
                           .arg(QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
    if (okAgain) {
      // The button's click: Shift held with it asks for the next one.
      // Disabled, it sends no click; its other mouse buttons do nothing.
      m_ok->installEventFilter(this);
      connect(m_ok, &QPushButton::clicked, this, [this] {
        if (std::exchange(m_okShift, false)) {
          qDebug().noquote() << QStringLiteral("Panel %1 OK Shift-clicked").arg(m_def.name);
          emit acceptedAgain();
        } else {
          emit accepted();
        }
      });
    } else {
      connect(m_ok, &QPushButton::clicked, this, &CommandPanel::accepted);
    }
    connect(cancel, &QPushButton::clicked, this, &CommandPanel::rejected);
    buttons->addButton(m_ok, QDialogButtonBox::AcceptRole);
    buttons->addButton(cancel, QDialogButtonBox::RejectRole);
    if (def.hasOkThen(editing)) {
      // The third button (CommandDef::okThen, mitcad#7113): pressed by the
      // user only, with the pointer or its own keys; Enter stays OK's, and an
      // agent's click on it or its keys are refused (MainWindow::mcpClick
      // and mcpType). Never with the keyboard: a space typed after a Tab
      // would press it.
      QString text = def.okThen.label;
      m_okThen = new QPushButton(text.replace(QLatin1Char('&'), QStringLiteral("&&")));
      m_okThen->setObjectName(QStringLiteral("commandOkThen"));
      m_okThen->setFocusPolicy(Qt::NoFocus);
      m_okThen->setAutoDefault(false);
      const QString refusal = QStringLiteral("%1 %2").arg(def.okThen.label, def.okThen.agentRefusal);
      agent::markUserOnly(m_okThen, refusal);
      connect(m_okThen, &QPushButton::clicked, this, &CommandPanel::acceptedThen);
      QString tip = def.okThen.tooltip;
      if (!def.okThen.keys.isEmpty()) {
        tip += QStringLiteral(" (%1)").arg(def.okThen.keys.first().toString(QKeySequence::NativeText));
        // The window's while the panel is open (okThenKeys), and gone with
        // it. As a click on the button, while that is shown and on.
        m_okThenKeys = new QAction(def.okThen.label, this);
        m_okThenKeys->setObjectName(QStringLiteral("commandOkThenKeys"));
        m_okThenKeys->setShortcuts(def.okThen.keys);
        m_okThenKeys->setAutoRepeat(false);
        agent::markUserOnly(m_okThenKeys, refusal);
        connect(m_okThenKeys, &QAction::triggered, this, [this] {
          if (m_okThen->isVisible()) {
            m_okThen->click();
          }
        });
      }
      m_okThen->setToolTip(tip);
      // Before OK and Cancel, above them where the panel is too narrow.
      m_wrapping = new WrappingButtonBox(buttons, m_okThen);
    }
  }
  // The busy mark just before OK and Cancel (mitcad#1907, GitHub
  // mitcad/Mitcad#361): a preview being computed shows there, in room the
  // row keeps whether it shows or not, instead of on a message line that
  // made the panel grow and shrink with each preview. The row goes with OK
  // and Cancel where a page lays them out itself (takeButtons).
  auto* buttonRow = new QWidget(this);
  buttonRow->setObjectName(QStringLiteral("commandButtons"));
  auto* buttonRowBox = new QHBoxLayout(buttonRow);
  buttonRowBox->setContentsMargins(0, 0, 0, 0);
  m_busy = new BusyMark(buttonRow);
  m_busy->setObjectName(QStringLiteral("commandBusy"));
  // OK and Cancel at the row's end as before, the mark right before them.
  buttons->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  buttonRowBox->addStretch(1);
  buttonRowBox->addWidget(m_busy, 0, Qt::AlignVCenter);
  buttonRowBox->addWidget(m_wrapping != nullptr ? static_cast<QWidget*>(m_wrapping) : buttons, 0);
  connect(m_busy, &BusyMark::shownChanged, this, [this](bool shown, qint64 ms) {
    if (shown) {
      qDebug().noquote() << QStringLiteral("Panel %1 busy mark shown after %2 ms: %3, %4")
                                .arg(m_def.name)
                                .arg(ms)
                                .arg(m_busy->toolTip(), busySize());
    } else {
      qDebug().noquote() << QStringLiteral("Panel %1 busy mark hidden after %2 ms, %3")
                                .arg(m_def.name)
                                .arg(ms)
                                .arg(busySize());
    }
  });
  m_buttonBox = buttonRow;
  layout->addWidget(buttonRow);
  layout->addStretch();

  applyControlStyles();
  styleHeadings();
  refresh(state);
  // The choices' icon buttons or lists as Preferences says, at once
  // (mitcad#7660).
  connect(&ChoiceDropDownsNotifier::instance(), &ChoiceDropDownsNotifier::choiceDropDownsChanged, this,
          &CommandPanel::followChoiceDropDowns);
}

void CommandPanel::applyControlStyles() {
  if (chromeStyle() != ChromeStyle::Floating) {
    return;
  }
  const QColor accent = accentColor(palette());
  m_result->setFrameShape(QFrame::NoFrame);
  m_result->setMargin(10);
  m_result->setStyleSheet(QStringLiteral(
      "QLabel { background: rgba(128, 128, 128, 18); border: none; border-radius: %1px; }")
                              .arg(kControlRadius));
  for (const auto& row : m_rows) {
    if (row->select != nullptr) {
      // Each of its colours the panel's (mitcad#5965), the warning's too.
      styleSelect(row->select, palette());
    }
    if (row->edit != nullptr) {
      styleLineEdit(row->edit, accent, errorColor(palette()));
    }
    if (row->lines != nullptr) {
      styleLinesEdit(row->lines, accent, errorColor(palette()));
    }
    if (auto* toggle = qobject_cast<QToolButton*>(row->check); toggle != nullptr && !row->input->disclosure) {
      styleToggle(toggle, accent);
    }
    for (QToolButton* button : row->choiceButtons) {
      styleToggle(button, accent);
    }
    if (row->tile != nullptr) {
      // A tile: rounded like the fields, the accent colour as its focus ring.
      row->tile->setStyleSheet(QStringLiteral(
          "QToolButton { border: 1px solid rgba(128, 128, 128, 70); background: rgba(128, 128, 128, 25);"
          " border-radius: %2px; }"
          "QToolButton:hover { background: rgba(128, 128, 128, 55); }"
          "QToolButton:pressed { background: rgba(128, 128, 128, 90); }"
          "QToolButton:focus { border: 1.5px solid %1; }")
                                   .arg(accent.name())
                                   .arg(kControlRadius));
    }
  }
}

void CommandPanel::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if (event->type() == QEvent::ApplicationPaletteChange || event->type() == QEvent::PaletteChange) {
    applyControlStyles();
  }
  // The heights that hold a line of text follow the font (mitcad#2956):
  // the selection buttons' (applyControlStyles) and the drop-downs'.
  // Not while the constructor still builds the rows (m_result comes after
  // them; the constructor styles them at its end).
  if ((event->type() == QEvent::FontChange || event->type() == QEvent::ApplicationFontChange) &&
      m_result != nullptr) {
    applyControlStyles();
    for (const auto& row : m_rows) {
      if (row->combo != nullptr) {
        fitChoiceHeight(row->combo);
      }
    }
  }
}

CommandPanel::~CommandPanel() {
  // The lists' hover watches go first: a list that goes from under the
  // pointer as the widgets are deleted would report its pick left through
  // the presenter's actions, which are gone by then (mitcad#2064).
  for (const auto& row : m_rows) {
    delete row->pickHover;
    row->pickHover = nullptr;
    // The field buttons' too (mitcad#4636).
    delete row->fieldHover;
    row->fieldHover = nullptr;
  }
}

CommandPanel::Row* CommandPanel::createRow(const InputDef& input, const QString& key,
                                           QFormLayout* form, const CommandState& state,
                                           const QString& list, int index) {
  auto owned = std::make_unique<Row>();
  Row& row = *owned;
  row.input = &input;
  row.key = key;
  row.list = list;
  row.index = index;
  row.form = form;
  m_byKey.insert(key, owned.get());
  m_rows.push_back(std::move(owned));

  // A value field's box keeps the value readable in the form (mitcad#2688).
  auto* container = new ReadableFieldBox;
  auto* column = new QVBoxLayout(container);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(1);
  QWidget* field = nullptr;
  const CommandState scope = list.isEmpty() ? state : state.row(list, index);

  switch (input.type) {
  case InputDef::Type::Selection: {
    auto* line = new QWidget;
    auto* box = new QHBoxLayout(line);
    box->setContentsMargins(0, 0, 0, 0);
    if (m_def.compactSelectionRows) {
      box->setSpacing(4); // as a choice and the button beside it (mitcad#6089)
    }
    auto* selectButton = new SelectionButton(swatchIcon(colorOf(key)), QString());
    // Room for Selecting… in either state (mitcad#5732).
    selectButton->setLeast(tr("Selecting…"));
    row.select = selectButton;
    markPanelIcons(row.select, false); // its color swatch stays at Icon size (mitcad#7665)
    row.select->setObjectName(QStringLiteral("select_") + key);
    row.select->setCheckable(true);
    row.select->setFocusPolicy(Qt::NoFocus);
    row.select->setToolTip(input.tooltip.isEmpty() ? tr("Click to pick %1").arg(input.label)
                                                   : input.tooltip);
    row.clear = smallButton(QStringLiteral("✕"), tr("Clear the selection"));
    row.clear->setObjectName(QStringLiteral("clear_") + key);
    connect(row.select, &QPushButton::clicked, this, [this, key] { emit selectionActivated(key); });
    connect(row.clear, &QToolButton::clicked, this, [this, key] { emit selectionCleared(key); });
    // The pointer over the field's button (mitcad#4636, GitHub
    // mitcad/Mitcad#1520): its picks drawn in its colour in the view, over
    // the colour of an earlier input that shares them, in the form of the
    // list's hover in the log.
    QPushButton* fieldButton = row.select;
    row.fieldHover = new FieldHoverWatch(row.select, [this, key, fieldButton](bool on) {
      if (on) {
        qDebug().noquote()
            << QStringLiteral("Panel %1 pick %2 hovered: field %3").arg(m_def.name, key, fieldButton->text());
      } else {
        qDebug().noquote() << QStringLiteral("Panel %1 pick %2 left").arg(m_def.name, key);
      }
      if (CommandPresenter::actions().fieldHovered) {
        CommandPresenter::actions().fieldHovered(key, on);
      }
    });
    box->addWidget(row.select, 1);
    // An input of several picks that is not ordered lists them on demand
    // (mitcad#2064): the button opens or closes the lists of this panel
    // only, closed when the panel is made (m_picksState, mitcad#4783).
    if (!input.ordered && input.maxWhen(m_editing) != 1) {
      // An operation's target bodies have a list state of their own
      // (mitcad#3545): their ▸ opens the list under their row only.
      const bool target = input.targetScope;
      const bool open = m_picksState.shown(target);
      row.picksToggle = smallButton(open ? QStringLiteral("▾") : QStringLiteral("▸"),
                                    target ? tr("List the target bodies") : tr("List the picks"));
      row.picksToggle->setObjectName(QStringLiteral("picks_") + key);
      connect(row.picksToggle, &QToolButton::clicked, this, [this, key, target] {
        const bool shown = m_picksState.toggle(target);
        qDebug().noquote() << QStringLiteral("Panel %1 picks %2 list %3")
                                  .arg(m_def.name, key, shown ? QStringLiteral("opened") : QStringLiteral("closed"));
        for (const auto& each : m_rows) {
          updatePicksShown(*each, false);
        }
      });
      box->addWidget(row.picksToggle);
    }
    box->addWidget(row.clear);
    field = line;
    // An ordered input's picks in order, with buttons that move and remove
    // them. Another input of several picks has the list under its line
    // while the lists are open (mitcad#2064) or one of its picks is gone
    // (mitcad#1780), its ✕ removing the pick chosen there.
    if (input.ordered || input.maxWhen(m_editing) != 1) {
      auto* ordered = new QWidget;
      row.picks = ordered;
#ifdef MITCAD_MAC_UI
      auto* orderedBox = new QVBoxLayout(ordered);
#else
      auto* orderedBox = new QHBoxLayout(ordered);
#endif
      orderedBox->setContentsMargins(0, 0, 0, 0);
      row.order = new QListWidget;
      row.order->setFocusPolicy(Qt::NoFocus);
      row.order->setMaximumHeight(90);
      // Its top level with the top of its ✕ (mitcad#5437, GitHub
      // mitcad/Mitcad#1735): a list expanding in height (a scroll area's
      // own policy) made its row take the panel's spare height, and the
      // list, never higher than 90 px, stood in the middle of that row, far
      // under its buttons. The list now asks for no spare height and stands
      // at the row's top (orderedBox below) whatever height the row gets.
      // (The macOS layout, the list over its buttons, as it was.)
#ifndef MITCAD_MAC_UI
      row.order->setSizePolicy(row.order->sizePolicy().horizontalPolicy(), QSizePolicy::Preferred);
#endif
      row.order->setObjectName(QStringLiteral("order_") + key);
      // The pick under the pointer highlighted in the view (mitcad#2064),
      // in the row's words in the log.
      QListWidget* shownPicks = row.order;
      row.pickHover = new PickHoverWatch(row.order, [this, key, shownPicks](int at) {
        const QListWidgetItem* item = at >= 0 ? shownPicks->item(at) : nullptr;
        if (item != nullptr && !item->flags().testFlag(Qt::ItemIsSelectable)) {
          item = nullptr; // a target row's automatic scope is no pick (mitcad#3545)
        }
        if (item != nullptr) {
          qDebug().noquote() << QStringLiteral("Panel %1 pick %2 hovered: %3").arg(m_def.name, key, item->text());
        } else {
          qDebug().noquote() << QStringLiteral("Panel %1 pick %2 left").arg(m_def.name, key);
        }
        if (CommandPresenter::actions().pickHovered) {
          CommandPresenter::actions().pickHovered(key, item != nullptr ? at : -1);
        }
      });
#ifdef MITCAD_MAC_UI
      auto* moves = new QHBoxLayout;
#else
      auto* moves = new QVBoxLayout;
#endif
      moves->setSpacing(0);
      QListWidget* items = row.order;
      if (input.ordered) {
        auto* up = smallButton(QStringLiteral("▲"), tr("Move up"));
        auto* down = smallButton(QStringLiteral("▼"), tr("Move down"));
        up->setObjectName(QStringLiteral("up_") + key);
        down->setObjectName(QStringLiteral("down_") + key);
        connect(up, &QToolButton::clicked, this, [this, key, items] {
          const int at = items->currentRow();
          if (at > 0) {
            emit itemMoved(key, at, at - 1);
          }
        });
        connect(down, &QToolButton::clicked, this, [this, key, items] {
          const int at = items->currentRow();
          if (at >= 0 && at + 1 < items->count()) {
            emit itemMoved(key, at, at + 1);
          }
        });
        moves->addWidget(up);
        moves->addWidget(down);
      }
      // The ✕ says what it removes (mitcad#5437, GitHub mitcad/Mitcad#1735)
      // and is enabled only while a pick's row is chosen
      // (updateRemovePick): not while none is, nor for a target row's
      // automatic scope, where its click would do nothing.
      auto* remove = smallButton(QStringLiteral("✕"), tr("Remove highlighted row from selection"));
      remove->setObjectName(QStringLiteral("remove_pick_") + key);
      row.removePick = remove;
      remove->setEnabled(false); // the list is empty yet
      connect(remove, &QToolButton::clicked, this, [this, key, items] {
        const QListWidgetItem* current = items->currentItem();
        // Not a target row's automatic scope, which is no pick (mitcad#3545).
        if (current != nullptr && current->flags().testFlag(Qt::ItemIsSelectable)) {
          emit itemRemoved(key, items->currentRow());
        }
      });
      connect(items, &QListWidget::currentRowChanged, this, [this, key](int) {
        if (Row* changedRow = m_byKey.value(key, nullptr)) {
          updateRemovePick(*changedRow);
        }
      });
      moves->addWidget(remove);
#ifdef MITCAD_MAC_UI
      moves->addStretch();
      orderedBox->addWidget(row.order, 1);
      orderedBox->addLayout(moves);
#else
      // The list's top and the buttons' top level (mitcad#5437): both at
      // the row's top, with no stretch under the buttons that would make
      // the row take the panel's spare height.
      orderedBox->addWidget(row.order, 1, Qt::AlignTop);
      orderedBox->addLayout(moves);
      orderedBox->setAlignment(moves, Qt::AlignTop);
#endif
      if (input.ordered) {
        column->addWidget(line);
        field = ordered;
      } else {
        ordered->hide(); // under the line (below), while shown (updatePicksShown)
      }
    }
    break;
  }
  case InputDef::Type::Value:
  case InputDef::Type::Text: {
    if (input.type == InputDef::Type::Text && input.multiLine) {
      // A box of several lines (mitcad#2029): Enter a new line, Ctrl+Enter
      // OK (eventFilter), Tab the next field.
      auto* lines = new LinesEdit(scope.text(input.id));
      lines->setToolTip(input.tooltip.isEmpty() ? tr("Enter starts a new line; %1 is OK")
                                                      .arg(nativeKeyText(Qt::CTRL | Qt::Key_Return))
                                                : input.tooltip);
      connect(lines, &QPlainTextEdit::textChanged, this,
              [this, key, lines] { emit textEdited(key, lines->toPlainText()); });
      lines->installEventFilter(this);
      row.lines = lines;
      field = lines;
      break;
    }
    row.edit = new QLineEdit(scope.text(input.id));
    markPanelIcons(row.edit); // its fx is drawn before it is in the panel (mitcad#7665)
    row.edit->setCursorPosition(0); // a long expression from its start
    row.edit->setToolTip(fieldTooltip(input));
    // Its own tooltip, which a text too long for the field puts its whole
    // text before (updateCutTip, mitcad#2691).
    row.edit->setProperty("mitcadTip", row.edit->toolTip());
    connect(row.edit, &QLineEdit::textEdited, this, [this, key, edit = row.edit](const QString& text) {
      edit->setProperty(kAutoFocused, false); // typed into (kPassesUntouchedFields)
      edit->setProperty(kGivenField, false);  // typed in the panel (mitcad#4142)
      emit textEdited(key, text);
    });
    if (input.type == InputDef::Type::Value && input.autoText && input.placeholder.isEmpty()) {
      // Empty: the model works it out (mitcad#656), shown once a preview has it.
      row.edit->setPlaceholderText(tr("Auto"));
    } else if (!input.placeholder.isEmpty()) {
      // What empty means (InputDef::placeholder, mitcad#2691).
      row.edit->setPlaceholderText(input.placeholder);
    }
    if (input.type == InputDef::Type::Value) {
      connect(row.edit, &QLineEdit::editingFinished, this, [this, key] { emit valueCommitted(key); });
      row.edit->installEventFilter(this); // its keyboard focus (mitcad#250)
      // Parameter suggestions while typing, the fx browser, name = value and
      // Add User Parameter (mitcad#567, mitcad#568).
      ParameterFieldOptions suggest;
      suggest.kind = input.valueKind == ValueKind::Angle      ? ParameterKind::Angle
                     : input.valueKind == ValueKind::Unitless ? ParameterKind::Unitless
                     : input.valueKind == ValueKind::Ratio    ? ParameterKind::Ratio
                                                              : ParameterKind::Length;
      suggest.own = scope.parameterName(input.id);
      // A value that uses the field's own parameter keeps it as a user
      // parameter (mitcad#1536): offered so, its dependents no cycle.
      suggest.keepOwn = !suggest.own.isEmpty();
      suggest.label = QStringLiteral("%1 %2").arg(m_def.name, input.label);
      suggest.naming = true;
      // Up, Down and the wheel step a plain value (mitcad#1254), and so do
      // the step buttons at the field's right end (mitcad#2327).
      suggest.steps = true;
      suggest.stepLimit = input.stepLimitIn(scope);
      // A grid's cell (InputDef::gridRows) has no step buttons: Up and Down
      // are the keys of a table there.
      const Row* owner = list.isEmpty() ? nullptr : m_byKey.value(list);
      const bool gridCell = owner != nullptr && owner->input->gridRows;
      suggest.steps = suggest.steps && !gridCell;
      if (input.makeDefault && key == input.id) {
        suggest.extendMenu = [this, key](QMenu* menu) { addDefaultActions(menu, key); };
      }
      ParameterField::attach(row.edit, suggest);
      if (gridCell) {
        compactGridCell(row.edit);
        field = row.edit;
        break;
      }
    } else {
      row.edit->installEventFilter(this); // Tab to the next field (mitcad#1181)
      const Row* owner = list.isEmpty() ? nullptr : m_byKey.value(list);
      if (owner != nullptr && owner->input->gridRows) {
        compactGridCell(row.edit);
      }
    }
    if (input.type == InputDef::Type::Value && input.markFor) {
      // A mark in the field (mitcad#980: a Hole field that no longer follows
      // the screw size), shown by refreshRow; a click does its action.
      // Added after the field's step buttons and fx (mitcad#2327): a line
      // edit lays its trailing buttons out from its right end in the order
      // they were added, and the step buttons stay at the end.
      row.mark = new QAction(row.edit);
      row.mark->setObjectName(QStringLiteral("mark_") + key);
      row.edit->addAction(row.mark, QLineEdit::TrailingPosition);
      // Hidden after it is added: a line edit shows the button of an action
      // it is given, also of a hidden one, and only a change of the action
      // hides it. Hidden before, the mark took an empty button's room from
      // the field's text until it had been shown once (mitcad#7516).
      row.mark->setVisible(false);
      connect(row.mark, &QAction::triggered, this, [this, key] {
        auto call = CommandPresenter::actions().markClicked;
        if (call) {
          call(key);
        }
      });
    }
    if (input.type == InputDef::Type::Text && !input.formulaVariable.isEmpty()) {
      // An equation curve's formula (mitcad#2237): the parameters while a
      // name is typed, and fx opens Edit Formula with the field's text,
      // its variable a known name there; OK puts the formula in the field
      // as typing it would.
      ParameterFieldOptions suggest;
      suggest.kind = ParameterKind::Length;
      suggest.label = QStringLiteral("%1 %2").arg(m_def.name, input.label);
      suggest.create = false;
      suggest.variable = input.formulaVariable;
      QLineEdit* edit = row.edit;
      const QString label = input.label;
      const QString variable = input.formulaVariable;
      const QString unitInput = input.formulaVariableUnit;
      suggest.formula = [this, key, edit, label, variable, unitInput](const QString& text) {
        QTimer::singleShot(0, this, [this, key, edit, label, variable, unitInput, text] {
          const ParameterSource* source = parameterSourceOf(this);
          if (source == nullptr || !source->query) {
            return;
          }
          ParameterFieldOptions options;
          options.kind = ParameterKind::Length;
          options.label = label;
          options.variable = variable;
          // What the variable is, as the panel's choice has it now
          // (mitcad#2264).
          if (const Row* unitRow = unitInput.isEmpty() ? nullptr : m_byKey.value(unitInput)) {
            if (unitRow->combo != nullptr) {
              options.variableUnit = unitRow->combo->currentData().toString();
            } else {
              for (auto it = unitRow->choiceButtons.cbegin(); it != unitRow->choiceButtons.cend(); ++it) {
                if (it.value()->isChecked()) {
                  options.variableUnit = it.key();
                }
              }
            }
          }
          // The units a copied curve keeps (mitcad#6908).
          if (m_lastState) {
            options.expressionUnits = m_lastState->object(QLatin1String(InputDef::kFormulaUnits));
          }
          FormulaEditor dialog(*source, options, text, this);
          qDebug().noquote() << QStringLiteral("Formula editor opened for %1 with: %2").arg(key, text);
          if (execDialog(&dialog) == QDialog::Accepted && edit != nullptr) {
            edit->setText(dialog.expression());
            emit textEdited(key, dialog.expression());
          }
        });
      };
      ParameterField::attach(row.edit, suggest);
    }
    field = row.edit;
    if (input.hasSlider()) {
      // A slider before the field (mitcad#1713: Let It Hang's Damping): a
      // drag writes its value into the field, as typing it would; the field
      // stays where a value is typed (placedWidget).
      auto* slider = input.sliderSpanFor ? new MarkedSlider : new QSlider(Qt::Horizontal);
      slider->setObjectName(QStringLiteral("slider_") + key);
      const double scale = std::pow(10.0, std::clamp(input.sliderDecimals, 0, 4));
      slider->setRange(0, std::clamp(static_cast<int>(std::lround((input.sliderMaximum - input.sliderMinimum) * scale)),
                                     1, 10000));
      if (input.sliderMaximumFor || input.sliderSpanFor) {
        // Its end: kSliderEnd, or its span: Row::sliderSpan, set as the row
        // is shown.
        slider->setRange(0, input.sliderToSteps);
      }
      slider->setToolTip(input.tooltip);
      row.slider = slider;
      const InputDef* def = &input;
      QLineEdit* edit = row.edit;
      connect(slider, &QSlider::valueChanged, this, [this, key, def, edit, slider, scale](int position) {
        if (def->sliderSpanFor) {
          // Where the span's ends are now (mitcad#7238).
          const Row* shown = m_byKey.value(key, nullptr);
          if (shown == nullptr || !def->sliderText) {
            return;
          }
          const InputDef::SliderSpan& span = shown->sliderSpan;
          const QString text =
              def->sliderText(span.least + (span.most - span.least) * position / def->sliderToSteps);
          edit->setText(text);
          emit textEdited(key, text);
          return;
        }
        const double value = def->sliderMaximumFor
                                 ? slider->property(kSliderEnd).toDouble() * position / def->sliderToSteps
                                 : std::min(def->sliderMinimum + position / scale, def->sliderMaximum);
        const QString text = def->sliderMaximumFor
                                 ? (value < 1000.0 ? QString::number(value, 'g', 4)
                                                    : QString::number(value, 'f', 0))
                                 : QString::number(value, 'f', std::clamp(def->sliderDecimals, 0, 4));
        edit->setText(text);
        emit textEdited(key, text);
      });
      auto* both = new QWidget;
      // A span's slider on a line of its own over the field (mitcad#7238):
      // beside a value with its unit it would have no way to go, and its
      // marks no room.
      const bool above = static_cast<bool>(input.sliderSpanFor);
      auto* line = new QBoxLayout(above ? QBoxLayout::TopToBottom : QBoxLayout::LeftToRight, both);
      line->setContentsMargins(0, 0, 0, 0);
      line->addWidget(slider, above ? 0 : 1);
      // Room for the value beside its fx and its step buttons (mitcad#2327).
      const ParameterField* stepping = ParameterField::of(row.edit);
      const int steps = stepping != nullptr && stepping->stepButtons() != nullptr
                            ? ParameterField::stepButtonsRoom(row.edit)
                            : 0;
      if (!above) {
        // An fx larger than its usual 16 by the panel's own icon size
        // (mitcad#7665).
        const int larger = panelIconSizeChosen() ? std::max(0, panelIconSize(16) - 16) : 0;
        row.edit->setMaximumWidth(row.edit->fontMetrics().horizontalAdvance(QStringLiteral("00.000")) + 24 + steps +
                                  larger);
      }
      line->addWidget(row.edit);
      field = both;
    }
    if (input.onButton || input.onButtonEdit) {
      // A button beside a text field, as beside a drop-down (mitcad#4503:
      // the custom thread's Designation and its Suggest), or beside a value
      // (Piping's Length and its To Next).
      auto* line = new QWidget;
      auto* box = new QHBoxLayout(line);
      box->setContentsMargins(0, 0, 0, 0);
      box->setSpacing(4);
      row.button = new QToolButton;
      if (input.buttonIcon.isEmpty()) {
        row.button->setText(input.buttonText);
      } else {
        row.button->setIcon(themeIcon(input.buttonIcon));
        row.button->setIconSize(panelIconSize(16, 16));
        row.button->setAutoRaise(true);
        row.button->setAccessibleName(input.buttonText);
      }
      row.button->setToolTip(input.buttonTooltip);
      row.button->setFocusPolicy(Qt::NoFocus);
      row.button->setObjectName(QStringLiteral("button_") + key);
      connect(row.button, &QToolButton::clicked, this, [this, key] { emit buttonClicked(key); });
      box->addWidget(field, 1);
      box->addWidget(row.button);
      field = line;
    }
    break;
  }
  case InputDef::Type::Choice: {
    if (input.choiceTile && input.onButton) {
      // A tile: the chosen option's picture and name; a click on it does
      // what the button would (mitcad#427: BUILD's part picker). Its
      // picture as large as the input says (mitcad#3104: a material's
      // swatch a line high), its texts wrapped whole.
      auto* tile =
          new ChoiceTileButton([this, key] { emit buttonClicked(key); }, input.choiceTileImageSize);
      tile->setToolTip(input.tooltip);
      row.tile = tile;
      tile->installEventFilter(this); // Tab to the next field (mitcad#1181)
      field = tile;
      break;
    }
    if (!input.choiceColumns.isEmpty()) {
      // Rows under column headings, the chosen one selected (mitcad#656:
      // Gear Pair's candidates); refreshRow fills them.
      QTreeWidget* table = input.fittedRows ? new FittedColumnsTable : new QTreeWidget;
      if (auto* fitted = dynamic_cast<FittedColumnsTable*>(table)) {
        fitted->setTextColumn(input.fittedText);
      }
      table->setColumnCount(static_cast<int>(input.choiceColumns.size()));
      table->setHeaderLabels(input.choiceColumns);
      table->setRootIsDecorated(false);
      table->setUniformRowHeights(true);
      table->setVerticalScrollMode(QAbstractItemView::ScrollPerItem); // a row per step: its logged place
      table->setSelectionMode(QAbstractItemView::SingleSelection);
      // The keyboard: a click gives it the list, the arrow keys step the
      // rows, each row chosen as it becomes the current one.
      table->setFocusPolicy(Qt::StrongFocus);
      table->setToolTip(input.tooltip);
      // Six rows and the headings in sight, floating or docked.
      if (!input.fittedRows) { // else as many as there are, refreshRow
        const int rowHeight = table->fontMetrics().height() + 8;
        table->setMinimumHeight(table->header()->sizeHint().height() + 6 * rowHeight + 2 * table->frameWidth() + 4);
      }
      // The columns share the panel's width: no scrolling sideways.
      table->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
      table->setTextElideMode(Qt::ElideRight);
      panel::setCompactIndentation(table, panel::Indent::Flat);
      if (input.fittedRows) {
        // Every column inside the panel, the widest elided where they do
        // not all fit (FittedColumnsTable, mitcad#7196).
        table->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
      } else {
        // Each column as wide as its cells (short ones, mitcad#656), the
        // list at least as wide as its columns: nothing clipped.
        table->header()->setStretchLastSection(false);
        table->header()->setSectionResizeMode(QHeaderView::ResizeToContents);
      }
      // The chosen row stands out also while the list has no keyboard.
      table->setStyleSheet(QStringLiteral("QTreeWidget::item:selected { background: palette(highlight);"
                                          " color: palette(highlighted-text); }"));
      connect(table, &QTreeWidget::currentItemChanged, this, [this, key](QTreeWidgetItem* item, QTreeWidgetItem*) {
        if (item != nullptr) {
          emit choiceChanged(key, item->data(0, Qt::UserRole).toString());
        }
      });
      // The pointer over a row paints what its option is about
      // (InputDef::choicePlaces, mitcad#1794); leaving the list ends it.
      if (input.choicePlaces) {
        // Moves without a button reach the viewport only with tracking on.
        table->setMouseTracking(true);
        table->viewport()->setMouseTracking(true);
        table->viewport()->installEventFilter(new RowHoverWatch(table, [this, key](const QString& option) {
          if (CommandPresenter::actions().choiceHovered) {
            CommandPresenter::actions().choiceHovered(key, option);
          }
        }));
      }
      row.table = table;
      table->installEventFilter(this); // Tab to the next field (mitcad#1181)
      field = table;
      break;
    }
    field = createChoiceField(row, form);
    break;
  }
  case InputDef::Type::Check: {
    if (input.disclosure) {
      // A small button that opens the inputs that follow it ("More",
      // mitcad#394).
      auto* more = new QToolButton;
      more->setCheckable(true);
      more->setAutoRaise(true);
      more->setFocusPolicy(Qt::NoFocus);
      more->setToolButtonStyle(Qt::ToolButtonTextOnly);
      more->setText(QStringLiteral("▸ %1").arg(input.label));
      more->setToolTip(input.tooltip);
      connect(more, &QToolButton::clicked, this, [this, key](bool on) { emit checkChanged(key, on); });
      row.check = more;
      field = more;
      break;
    }
    if (input.fxToggle) {
      // A small "fx" button (mitcad#1059): the value beside it varies with
      // an option while it is pressed.
      auto* fx = new QToolButton;
      fx->setCheckable(true);
      fx->setAutoRaise(true);
      fx->setFocusPolicy(Qt::NoFocus);
      fx->setToolButtonStyle(Qt::ToolButtonTextOnly);
      fx->setText(QStringLiteral("fx"));
      QFont font = fx->font();
      font.setBold(true);
      font.setItalic(true);
      fx->setFont(font);
      fx->setToolTip(input.tooltip.isEmpty() ? input.label : input.tooltip);
      fx->setAccessibleName(input.label);
      fx->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
      connect(fx, &QToolButton::clicked, this, [this, key](bool on) { emit checkChanged(key, on); });
      row.check = fx;
      field = fx;
      break;
    }
    if (input.textBeside && input.textWraps && form != nullptr) {
      // The box and its text on a line across the panel, the text wrapped
      // at the panel's width (InputDef::textWraps, mitcad#4700): a long
      // label stays whole without widening the panel.
      auto* line = new QWidget;
      auto* lineLayout = new QHBoxLayout(line);
      lineLayout->setContentsMargins(0, 0, 0, 0);
      auto* box = new QCheckBox;
      box->setObjectName(QStringLiteral("box_") + key);
      box->setFocusPolicy(Qt::NoFocus);
      box->setToolTip(input.tooltip);
      box->setAccessibleName(input.label);
      box->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
      lineLayout->setSpacing(box->style()->pixelMetric(QStyle::PM_CheckBoxLabelSpacing, nullptr, box));
      // The box at the top of a column of its own, as far down as centres
      // it on the text's first line (WrappedCheckText::alignWithBox,
      // mitcad#5437): no stretch under it, so the line takes no more height
      // than its text or its box needs.
      auto* boxColumn = new QVBoxLayout;
      boxColumn->setContentsMargins(0, 0, 0, 0);
      boxColumn->setSpacing(0);
      boxColumn->addWidget(box, 0, Qt::AlignTop);
      auto* text = new WrappedCheckText(input.label, box, boxColumn);
      text->setObjectName(QStringLiteral("text_") + key);
      text->setToolTip(input.tooltip);
      text->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Preferred);
      lineLayout->addLayout(boxColumn);
      lineLayout->addWidget(text, 1);
      connect(box, &QCheckBox::clicked, this, [this, key](bool on) { emit checkChanged(key, on); });
      if (input.type == InputDef::Type::Check && input.makeDefault && key == input.id) {
        // Right-click › Make Default (D16), on the box and its text.
        for (QWidget* target : {static_cast<QWidget*>(box), static_cast<QWidget*>(text)}) {
          target->setContextMenuPolicy(Qt::CustomContextMenu);
          connect(target, &QWidget::customContextMenuRequested, this,
                  [this, key, target](const QPoint& at) { showDefaultMenu(key, target->mapToGlobal(at)); });
        }
      }
      row.check = box;
      field = line;
      break;
    }
    auto* check = new QCheckBox;
    check->setFocusPolicy(Qt::NoFocus);
    check->setToolTip(input.tooltip);
    if (input.textBeside && form != nullptr) {
      // Its label beside the box, a click there toggles it too
      // (InputDef::textBeside, mitcad#1162; a list's row keeps its label).
      check->setText(input.label);
    }
    // Only as wide as its box (and its text), which is where a click
    // toggles it.
    check->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    connect(check, &QCheckBox::clicked, this, [this, key](bool on) { emit checkChanged(key, on); });
    row.check = check;
    if (input.type == InputDef::Type::Check && input.makeDefault && key == input.id) {
      // Right-click › Make Default (D16).
      check->setContextMenuPolicy(Qt::CustomContextMenu);
      connect(check, &QWidget::customContextMenuRequested, this,
              [this, key, check](const QPoint& at) { showDefaultMenu(key, check->mapToGlobal(at)); });
    }
    field = check;
    break;
  }
  case InputDef::Type::Flip: {
    auto* flip = new QToolButton;
    flip->setIcon(themeIcon(QStringLiteral("flip")));
    flip->setIconSize(panelIconSize(20, 20));
    // An action (InputDef::flipAction, mitcad#3416) does not stay pressed:
    // each click reverses once.
    flip->setCheckable(!input.flipAction);
    flip->setFocusPolicy(Qt::NoFocus);
    flip->setToolTip(input.tooltip.isEmpty() ? tr("Flip the direction") : input.tooltip);
    // Its label as its name: beside another field (besidePrevious) it has
    // no label of its own to name it (mitcad#3416: Flip Start Offset).
    flip->setAccessibleName(input.label);
    connect(flip, &QToolButton::clicked, this, [this, key](bool on) { emit checkChanged(key, on); });
    row.check = flip;
    field = flip;
    break;
  }
  case InputDef::Type::CutTargets: {
    row.targets = new CutTargetsPanel;
    row.targets->setScope(scope.object(input.id));
    connect(row.targets, &CutTargetsPanel::scopeChanged, this, [this, key](const QJsonObject& value) {
      m_typed = false;
      auto call = CommandPresenter::actions().objectChanged;
      if (call) { call(key, value); }
    });
    connect(row.targets, &CutTargetsPanel::highlightChanged, this, [this](const Selection& items) {
      auto call = CommandPresenter::actions().highlightRequested;
      if (call) { call(items); }
    });
    // A failed row's places (mitcad#5895), painted as a notice's are.
    connect(row.targets, &CutTargetsPanel::placesHovered, this, [this](const QJsonArray& places) {
      auto call = CommandPresenter::actions().cutTargetPlacesHovered;
      if (call) { call(places); }
    });
    field = row.targets;
    break;
  }
  case InputDef::Type::List: {
    auto* box = new QWidget;
    auto* boxLayout = new QVBoxLayout(box);
    boxLayout->setContentsMargins(0, 0, 0, 0);
    boxLayout->setSpacing(2);
    row.rowsLayout = new QVBoxLayout;
    row.rowsLayout->setSpacing(2);
    boxLayout->addLayout(row.rowsLayout);
    if (!input.addLabel.isEmpty()) {
      row.add = new QPushButton(themeIcon(QStringLiteral("add")), input.addLabel);
      row.add->setFocusPolicy(Qt::NoFocus);
      mac::auxiliaryButton(row.add);
      mac::styleIconToggle(row.add, QStringLiteral("plus"));
      row.add->setObjectName(QStringLiteral("add_") + key);
      connect(row.add, &QPushButton::clicked, this, [this, key] { emit rowAdded(key); });
      boxLayout->addWidget(row.add, 0, Qt::AlignLeft);
    }
    field = box;
    break;
  }
  case InputDef::Type::Note: {
    // A line of text and its buttons (mitcad#655): 3D Print's update bar
    // and import line.
    row.noteRow = new NoteRow;
    markPanelIcons(row.noteRow); // mitcad#7665
    // The row's tooltip on its buttons (mitcad#2222).
    row.noteRow->setActionTooltip(input.tooltip);
    connect(row.noteRow, &NoteRow::actionClicked, this, [this, key](int index) { emit noteActionClicked(key, index); });
    // The pointer over the row paints what it is about (mitcad#1643).
    connect(row.noteRow, &NoteRow::hovered, this, [this, key](bool on) {
      if (CommandPresenter::actions().noteHovered) {
        CommandPresenter::actions().noteHovered(key, on);
      }
    });
    // Over a line of its table, what the line is about (mitcad#6149).
    connect(row.noteRow, &NoteRow::tableLineHovered, this, [this, key](int line) {
      auto call = CommandPresenter::actions().noteLineHovered;
      if (call) { call(key, line); }
    });
    field = row.noteRow;
    break;
  }
  }
  // The name is the text field's own where a button is beside it, not that
  // of the line holding both: what looks for the field by its name
  // (CommandSession::scriptInputs, the test driver) finds it
  // (mitcad#8219: Hole's Diameter and its ±).
  QWidget* named = row.button != nullptr && row.edit != nullptr ? row.edit : field;
  named->setObjectName(QStringLiteral("input_") + key);
  if (input.privateFromAgents) {
    // Not for agents (mitcad#6274): the text's field, or a note's text
    // without its buttons.
    if (row.noteRow != nullptr) {
      agent::markPrivateFromAgents(row.noteRow->textLabel());
      agent::markPrivateFromAgents(row.noteRow->noticeLabel());
    } else {
      agent::markPrivateFromAgents(field);
    }
  }
  // No settings button after a field (mitcad#5827): the preferences behind
  // the card's inputs are opened by its title row's settings button
  // (MainWindow::addSettingsButton), so that a field such as Extrude's
  // Distance keeps its label's row.
  if (field != container) {
    column->addWidget(field);
  }
  if (row.picks != nullptr && row.picks != field) {
    column->addWidget(row.picks); // the gone picks' list (mitcad#1780)
  }
  row.note = new QLabel;
  row.note->setWordWrap(true);
  row.note->hide();
  column->addWidget(row.note);
  row.field = container;
  if (input.type == InputDef::Type::Value && row.edit != nullptr && row.slider == nullptr && form != nullptr &&
      form->rowWrapPolicy() == QFormLayout::WrapLongRows) {
    // An ordinary value with its unit whole beside the field's buttons
    // (mitcad#2688, GitHub mitcad/Mitcad#784: Hole's Diameter and
    // Countersink Diameter, beside step buttons, fx and the size's mark,
    // showed two characters beside the widest label at the default width):
    // the form puts the field under its label where beside it that would
    // be cut. A value it holds that is wider, such as a signed limit of
    // -1234.56 mm, counts up to the widest value (mitcad#2759, GitHub
    // mitcad/Mitcad#835: Turn Roughing's limits).
    container->setReadable(row.edit, readableValueText(input.valueKind), form, widestValueText(input.valueKind));
    if (row.button != nullptr) {
      container->setBeside(row.button, 4);
    }
  } else if (input.type == InputDef::Type::Text && row.edit != nullptr && form != nullptr &&
             form->rowWrapPolicy() == QFormLayout::WrapLongRows) {
    // A text's placeholder whole too (mitcad#7516), beside its button.
    container->setReadable(row.edit, QString(), form);
    if (row.button != nullptr) {
      container->setBeside(row.button, 4);
    }
  } else if (input.type == InputDef::Type::Selection && m_def.compactSelectionRows && form != nullptr &&
             form->rowWrapPolicy() == QFormLayout::WrapLongRows) {
    // Beside its label only with room for "Selecting…" (mitcad#6089).
    container->setSpacingCounted(form);
  } else if (dynamic_cast<const FilledComboBox*>(row.combo) != nullptr) {
    // Beside its label only with room for its widest option (mitcad#7484).
    container->setSpacingCounted(form);
  }
  if (input.type == InputDef::Type::List || input.type == InputDef::Type::CutTargets ||
      (input.type == InputDef::Type::Choice && !input.choiceColumns.isEmpty() && form != nullptr)) {
    // A list's rows take the whole width, under its name (a choice's
    // columns too, mitcad#656: nothing clipped beside a label); under its
    // section's heading instead where it has one (mitcad#2691).
    if (!input.heading.isEmpty()) {
      form->addRow(makeHeading(row, input, state));
    } else {
      auto* title = new QLabel(QStringLiteral("<b>%1</b>").arg(input.label.toHtmlEscaped()));
      title->setToolTip(input.tooltip);
      row.title = title;
      form->addRow(title);
    }
    form->addRow(container);
  } else {
    if (!input.heading.isEmpty() && form != nullptr) {
      // The heading of a section of inputs, a row of its own above.
      form->addRow(makeHeading(row, input, state));
    }
    if (input.type == InputDef::Type::Note && input.label.isEmpty() && !input.fieldColumn && form != nullptr) {
      // A note row without a label takes the panel's whole width
      // (mitcad#655): its text is not squeezed beside the labels.
      form->addRow(container);
      updateNote(row);
      return &row;
    }
    if (input.type == InputDef::Type::Check && input.textBeside && !input.disclosure && !input.fxToggle &&
        form != nullptr) {
      // The box carries its label (InputDef::textBeside, mitcad#1162): a
      // row across the panel, none in the labels' column.
      form->addRow(container);
      updateNote(row);
      return &row;
    }
    // A disclosure button carries its label itself.
    row.label = new QLabel(input.disclosure ? QString() : input.label);
    // Named as its field, "label_<key>" beside "input_<key>", so a test
    // reads the label a row shows (mitcad#2945).
    row.label->setObjectName(QStringLiteral("label_") + key);
    row.label->setToolTip(input.tooltip);
    if (form != nullptr && input.fieldBelow && !input.disclosure) {
      // The field under its label, across the panel (mitcad#1010): shown
      // and hidden with it as a title row.
      row.title = row.label;
      form->addRow(row.label);
      form->addRow(container);
    } else if (form != nullptr) {
      if (row.noteRow != nullptr) {
        row.noteRow->setBesideLabelIn(form);
      }
      form->addRow(row.label, container);
    }
  }
  updateNote(row);
  return &row;
}

QWidget* CommandPanel::createChoiceField(Row& row, QFormLayout* form) {
  const InputDef& input = *row.input;
  const QString key = row.key;
  // Preferences › Design › Use drop-down lists for command options
  // (mitcad#5705, GitHub mitcad/Mitcad#1787; mitcad#7660, GitHub
  // mitcad/Mitcad#2063): a choice of icon buttons is a drop-down of the same
  // options instead, by their names.
  row.keyboardChoice = input.iconChoice() && choiceDropDownsPreferred();
  if (row.keyboardChoice) {
    qDebug().noquote() << QStringLiteral("Panel %1 input %2: drop-down (preference)").arg(m_def.name, key);
  }
  const bool icons = input.iconChoice() && !row.keyboardChoice;
  QWidget* choice = icons ? createChoiceIcons(row, form) : createChoiceDropDown(row, form);
  QWidget* field = choice;
  if (input.onButton || input.onButtonEdit) {
    // A button beside the drop-down (mitcad#418: BUILD's part picker) or
    // after the row of icon buttons (mitcad#5789: Joint's Animate and its
    // Play), which keeps its own wrapping lines, the button at their right.
    field = new QWidget;
    auto* box = new QHBoxLayout(field);
    box->setContentsMargins(0, 0, 0, 0);
    box->setSpacing(4);
    row.button = new QToolButton;
    if (input.buttonIcon.isEmpty()) {
      row.button->setText(input.buttonText);
    } else {
      // A small icon (mitcad#655): the text is its accessible name.
      row.button->setIcon(themeIcon(input.buttonIcon));
      row.button->setIconSize(panelIconSize(16, 16));
      row.button->setAutoRaise(true);
      row.button->setAccessibleName(input.buttonText);
    }
    row.button->setToolTip(input.buttonTooltip);
    row.button->setFocusPolicy(Qt::NoFocus);
    row.button->setObjectName(QStringLiteral("button_") + key);
    connect(row.button, &QToolButton::clicked, this, [this, key] { emit buttonClicked(key); });
    if (row.keyboardChoice) {
      // Hidden while the state offers nothing to choose (refreshChoiceList:
      // Animate of a joint of one motion), its room kept: the button stays
      // at the right, as after a row of no icon buttons.
      choice->setObjectName(QStringLiteral("list_") + key);
      QSizePolicy policy = choice->sizePolicy();
      policy.setRetainSizeWhenHidden(true);
      choice->setSizePolicy(policy);
    }
    box->addWidget(choice, 1);
    box->addWidget(row.button, 0, icons ? Qt::Alignment(Qt::AlignTop) : Qt::Alignment());
  }
  if (input.iconChoice()) {
    row.choiceField = field; // made again when the preference changes
  }
  return field;
}

QWidget* CommandPanel::createChoiceIcons(Row& row, QFormLayout* form) {
  const InputDef& input = *row.input;
  const QString key = row.key;
  // A row of icon buttons, the chosen one pressed (mitcad#394: BUILD's
  // X / Y / Z), in lines that wrap at the field's width (mitcad#2990).
  // Options that follow other inputs (InputDef::choicesFor, mitcad#4784:
  // Extrude's Start without Object for a body face) get a button for
  // each of the fixed options; refreshRow shows those offered.
  auto* line = new QWidget;
  auto* box = new IconFlowLayout(line, 4);
  // Beside its label only while the whole row fits there in one line,
  // under it otherwise (mitcad#4845), in a form that wraps long rows.
  box->setWholeLineMinimum(form);
  for (const auto& option : input.choices) {
    const QString value = option.first;
    const QString label = choiceLabel(option.second);
    auto* button = new QToolButton;
    button->setIcon(themeIcon(input.choiceIcons.value(value)));
    button->setIconSize(panelIconSize(20, 20));
    button->setCheckable(true);
    button->setAutoRaise(true);
    button->setFocusPolicy(Qt::NoFocus);
    button->setToolTip(input.tooltip.isEmpty() ? label : QStringLiteral("%1: %2").arg(label, input.tooltip));
    // input_<id>_<option>; input_<id>=<option> where another input
    // has the id <id>_<option> (Extrude's Start: its Offset value
    // start_offset and its pick start_object, mitcad#4784), so that a
    // name finds one widget.
    button->setObjectName((hasInputId(m_def.inputs, QStringLiteral("%1_%2").arg(input.id, value))
                               ? QStringLiteral("input_%1=%2")
                               : QStringLiteral("input_%1_%2"))
                              .arg(key, value));
    // The option's label, as a drop-down's row shows it: its accessible
    // name, and what UI tests choose it by (qt-choice, mitcad#4784).
    button->setAccessibleName(label);
    button->setProperty("choiceLabel", label);
    connect(button, &QToolButton::clicked, this, [this, key, value] {
      emit choiceChanged(key, value);
    });
    row.choiceButtons.insert(value, button);
    box->addWidget(button);
  }
  if (input.makeDefault && key == input.id) {
    // Right-click › Make Default (D16), as on a drop-down (mitcad#4784);
    // a button passes the click on to its row.
    line->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(line, &QWidget::customContextMenuRequested, this, [this, key, line](const QPoint& at) {
      showDefaultMenu(key, line->mapToGlobal(at));
    });
  }
  return line;
}

QWidget* CommandPanel::createChoiceDropDown(Row& row, QFormLayout* form) {
  const InputDef& input = *row.input;
  const QString key = row.key;
  if (input.choicePicker) {
    // Opened, a searchable picker (mitcad#1108).
    row.combo = new PickerComboBox(input.label);
  } else if (input.choiceIcon && input.choicesFor) {
    // Names of any length (a printer's); fixed options with icons, a
    // pattern's (mitcad#7112), keep the room of the longest below.
    row.combo = new MiddleElideComboBox;
  } else if (input.choiceShownLength > 0) {
    // Room for the chosen label's start beside its picture, a longer one
    // cut at its end (mitcad#2758: a font's family beside its sample and
    // File…); its minimum makes the form put it under its label where it
    // does not fit beside it.
    auto* combo = new MiddleElideComboBox;
    combo->setMinimumContentsLength(input.choiceShownLength);
    combo->setElideMode(Qt::ElideRight);
    combo->setShownLog(QStringLiteral("Panel %1 input %2 closed field").arg(m_def.name, key));
    row.combo = combo;
  } else if ((row.keyboardChoice || input.choicesFor || input.choiceOffered || input.choiceIcon) && form != nullptr &&
             form->rowWrapPolicy() == QFormLayout::WrapLongRows) {
    // Its options come with refreshRow, once the row is shown: its least
    // width follows them, so that the form puts it under its label where
    // its widest option does not fit beside it (mitcad#7484). Not in a
    // list's row, whose labels share a line with it.
    row.combo = new FilledComboBox;
  } else {
    row.combo = new QComboBox;
  }
  // No keyboard focus: choosing leaves it in the value field, where the
  // typed value goes. A drop-down chosen by the preference instead of
  // icon buttons (mitcad#5705, mitcad#7660) is reached by Tab (tabStop),
  // its options stepped with the arrow keys or opened with Alt+Down or F4,
  // a click still leaving the keyboard where it was. Screen readers name
  // either by the row's label (refreshRow).
  if (row.keyboardChoice) {
    row.combo->setFocusPolicy(Qt::TabFocus);
  } else {
    row.combo->setFocusPolicy(Qt::NoFocus);
  }
  if (input.makeDefault && key == input.id) {
    // Right-click › Make Default (D16).
    row.combo->setContextMenuPolicy(Qt::CustomContextMenu);
    QComboBox* combo = row.combo;
    connect(combo, &QWidget::customContextMenuRequested, this, [this, key, combo](const QPoint& at) {
      showDefaultMenu(key, combo->mapToGlobal(at));
    });
  }
  fitChoiceHeight(row.combo);
  row.combo->setToolTip(input.tooltip);
  if (input.choiceImage) {
    // The options' pictures (a material's swatch smaller, mitcad#1059).
    row.combo->setIconSize(uiIconSize(input.choiceImageSize, input.choiceImageSize));
  }
  // The wheel over it does not choose (mitcad#3593, eventFilter).
  row.combo->installEventFilter(this);
  // Options that follow other inputs, or have icons, are filled by
  // refreshRow; those shown instead of icon buttons by refreshChoiceList.
  if (!row.keyboardChoice && !input.choicesFor && !input.choiceIcon) {
    for (const auto& [value, label] : input.choices) {
      row.combo->addItem(choiceLabel(label), value);
    }
  }
  connect(row.combo, &QComboBox::activated, this, [this, key, combo = row.combo](int at) {
    emit choiceChanged(key, combo->itemData(at).toString());
  });
  return row.combo;
}

void CommandPanel::refreshChoiceList(Row& row, const CommandState& scope) {
  const InputDef& input = *row.input;
  QComboBox* combo = row.combo;
  const QVector<ChoiceListEntry> entries = choiceListEntries(input, scope);
  QStringList names;
  for (const ChoiceListEntry& entry : entries) {
    names << choiceLabel(entry.name);
  }
  const QSignalBlocker block(combo);
  bool same = combo->count() == entries.size();
  for (int i = 0; same && i < entries.size(); ++i) {
    same = combo->itemData(i).toString() == entries.at(i).value && combo->itemText(i) == names.at(i);
  }
  if (!same) {
    combo->clear();
    for (int i = 0; i < entries.size(); ++i) {
      combo->addItem(names.at(i), entries.at(i).value);
    }
    if (auto* filled = dynamic_cast<FilledComboBox*>(combo)) {
      filled->optionsChanged();
    }
    if (input.choicesFor || input.choiceOffered) {
      qDebug().noquote() << QStringLiteral("Panel %1 options %2: %3")
                                .arg(m_def.name, row.key, names.join(QStringLiteral(" | ")));
    }
  }
  // One that cannot be chosen now stays in the list, disabled, and says why
  // (InputDef::choiceRefused); one named shorter than its label has the
  // whole label as its tooltip.
  QStringList dimmed;
  bool dimmedChanged = false;
  auto* model = qobject_cast<QStandardItemModel*>(combo->model());
  for (int i = 0; i < entries.size(); ++i) {
    const ChoiceListEntry& entry = entries.at(i);
    const QString label = choiceLabel(entry.label);
    combo->setItemData(i,
                       !entry.refused.isEmpty() ? entry.refused
                       : label != names.at(i)   ? label
                                                : QString(),
                       Qt::ToolTipRole);
    combo->setItemData(i, entry.refused, Qt::AccessibleDescriptionRole);
    if (QStandardItem* item = model != nullptr ? model->item(i) : nullptr) {
      dimmedChanged = dimmedChanged || item->isEnabled() != entry.refused.isEmpty();
      item->setEnabled(entry.refused.isEmpty());
    }
    if (!entry.refused.isEmpty()) {
      dimmed << names.at(i);
    }
  }
  if (dimmedChanged) {
    qDebug().noquote() << QStringLiteral("Panel %1 dimmed %2: %3")
                              .arg(m_def.name, row.key, dimmed.join(QStringLiteral(" | ")));
  }
  // Nothing to choose: no list, and no Tab stop, as the icon row shows no
  // button then (Joint's Animate for a type of one motion: only Play).
  combo->setVisible(!entries.isEmpty());
  const int chosen = choiceListIndex(input, entries, scope);
  combo->setCurrentIndex(chosen);
  // The chosen option's whole label before the row's tooltip, as its icon
  // button's tooltip has it, where the list names it shorter.
  const QString label = chosen >= 0 ? choiceLabel(entries.at(chosen).label) : QString();
  combo->setToolTip(chosen < 0 || label == names.at(chosen) ? input.tooltip
                    : input.tooltip.isEmpty()               ? label
                                                            : QStringLiteral("%1: %2").arg(label, input.tooltip));
}

void CommandPanel::followChoiceDropDowns() {
  const bool lists = choiceDropDownsPreferred();
  // The keyboard the panel's window has or gets back (Preferences may have
  // it now), when it is in a row made again.
  const QWidget* keyboard = window()->focusWidget();
  const Row* keyboardRow = nullptr;
  std::vector<QWidget*> replaced;
  for (const auto& row : m_rows) {
    if (row->choiceField == nullptr || row->keyboardChoice == lists || row->choiceField->parentWidget() == nullptr ||
        row->choiceField->parentWidget()->layout() == nullptr) {
      continue;
    }
    QWidget* old = row->choiceField;
    if (keyboard != nullptr && (keyboard == old || old->isAncestorOf(keyboard))) {
      keyboardRow = row.get();
    }
    // A name finds the row's new widgets only.
    const QString name = old->objectName();
    for (QWidget* part : old->findChildren<QWidget*>()) {
      part->setObjectName(QString());
    }
    old->setObjectName(QString());
    row->combo = nullptr;
    row->button = nullptr;
    row->choiceButtons.clear();
    row->choiceShown.clear();
    row->field->setProperty("currentText", QVariant()); // an icon row's
    QWidget* made = createChoiceField(*row, row->form);
    made->setObjectName(name);
    if (row->input->privateFromAgents) {
      agent::markPrivateFromAgents(made);
    }
    delete old->parentWidget()->layout()->replaceWidget(old, made);
    made->show();
    if (auto* container = dynamic_cast<ReadableFieldBox*>(row->field)) {
      container->setSpacingCounted(dynamic_cast<const FilledComboBox*>(row->combo) != nullptr ? row->form : nullptr);
    }
    if (!lists) {
      qDebug().noquote() << QStringLiteral("Panel %1 input %2: icon buttons (preference)").arg(m_def.name, row->key);
    }
    replaced.push_back(old);
  }
  if (replaced.empty()) {
    return;
  }
  applyControlStyles();
  if (m_lastState) {
    refresh(*m_lastState); // the options and the chosen ones
  }
  if (keyboardRow != nullptr) {
    // To the row's new list; a row of icon buttons takes no keyboard: to the next field Tab goes to, and with none to the window,
    // never to the settings button, whose Return is not the panel's OK.
    // Before the old widgets go, which would hand it to the window's next
    // widget.
    const std::vector<const Row*> rows = orderedRows();
    const std::size_t from =
        static_cast<std::size_t>(std::find(rows.begin(), rows.end(), keyboardRow) - rows.begin());
    QWidget* next = nullptr;
    for (std::size_t i = 0; i < rows.size() && next == nullptr; ++i) {
      const Row* row = rows[(from + i) % rows.size()];
      QWidget* stop = tabStop(*row);
      if (stop != nullptr && stop->isVisibleTo(this) && stop->isEnabled() && row->field->isVisibleTo(this)) {
        next = stop;
      }
    }
    if (next != nullptr) {
      next->setFocus(Qt::OtherFocusReason);
    } else if (QWidget* had = window()->focusWidget()) {
      had->clearFocus();
    }
  }
  for (QWidget* old : replaced) {
    old->hide();
    old->deleteLater();
  }
  scheduleLogLayout();
}

void CommandPanel::rebuildList(Row& list, const CommandState& state) {
  const int count = state.rows(list.key);
  if (count == list.built) {
    return;
  }
  const bool first = list.built < 0;
  // The pointer is over none of the rows that go (mitcad#8087): a deleted
  // row tells no leaving, and the new one with its key may be another.
  std::vector<QPointer<NoteRow>> notes;
  for (const auto& row : m_rows) {
    if (row->list == list.key && row->noteRow != nullptr) {
      notes.emplace_back(row->noteRow);
    }
  }
  for (const QPointer<NoteRow>& note : notes) {
    if (note) {
      note->endHover();
    }
  }
  // The rows' frames go; their widgets may be sending the signal that got
  // here (a row's remove button), so they are deleted later.
  for (QWidget* frame : list.frames) {
    frame->hide();
    frame->deleteLater();
  }
  list.frames.clear();
  list.removes.clear();
  list.valueLines.clear(); // in the frames
  for (auto it = m_rows.begin(); it != m_rows.end();) {
    if ((*it)->list == list.key) {
      m_byKey.remove((*it)->key);
      it = m_rows.erase(it);
    } else {
      ++it;
    }
  }
  const InputDef& input = *list.input;
  if (input.gridRows) {
    rebuildGrid(list, state, count);
    list.built = count;
    applyControlStyles();
    setActiveSelection(m_active);
    if (!first) {
      scheduleLogLayout();
    }
    return;
  }
  // Rows of values only (positions) are lines of a table, and so are the
  // rows of a list that asks for one line (InputDef::rowsOnOneLine,
  // mitcad#2691); others are forms.
  const bool table = input.rowsOnOneLine ||
                     std::all_of(input.children.begin(), input.children.end(), [](const InputDef& child) {
                       return child.type == InputDef::Type::Value || child.type == InputDef::Type::Text;
                     });
  for (int i = 0; i < count; ++i) {
    auto* frame = new QFrame;
    frame->setFrameShape(table ? QFrame::NoFrame : QFrame::StyledPanel);
    auto* frameLayout = new QVBoxLayout(frame);
    frameLayout->setContentsMargins(table ? 0 : 4, table ? 0 : 2, table ? 0 : 4, table ? 0 : 2);
    frameLayout->setSpacing(1);
    // The row's name; none on a list of one line per row.
    QLabel* name = input.rowsOnOneLine || input.fixedRows
                       ? nullptr
                       : new QLabel(QStringLiteral("<span style='color:%1'>%2</span>")
                                        .arg(themeColor(quietTextRole()).name(),
                                             input.rowLabel.arg(i + 1).toHtmlEscaped()));
    QToolButton* remove = smallButton(QStringLiteral("✕"), tr("Remove this row"));
    remove->setObjectName(QStringLiteral("remove_%1.%2").arg(list.key).arg(i));
    remove->setEnabled(count > input.minRows);
    const QString key = list.key;
    connect(remove, &QToolButton::clicked, this, [this, key, i] { emit rowRemoved(key, i); });
    // Rows whose order matters (InputDef::orderedRows, mitcad#2506): Move
    // up and Move down before ✕, in one widget at the row's end.
    QWidget* trail = remove;
    if (input.orderedRows) {
      trail = new QWidget;
      auto* trailLayout = new QHBoxLayout(trail);
      trailLayout->setContentsMargins(0, 0, 0, 0);
      trailLayout->setSpacing(0);
      QToolButton* up = smallButton(QStringLiteral("▲"), tr("Move up"));
      QToolButton* down = smallButton(QStringLiteral("▼"), tr("Move down"));
      up->setObjectName(QStringLiteral("row_up_%1.%2").arg(list.key).arg(i));
      down->setObjectName(QStringLiteral("row_down_%1.%2").arg(list.key).arg(i));
      up->setEnabled(i > 0);
      down->setEnabled(i + 1 < count);
      connect(up, &QToolButton::clicked, this, [this, key, i] { emit rowMoved(key, i, i - 1); });
      connect(down, &QToolButton::clicked, this, [this, key, i] { emit rowMoved(key, i, i + 1); });
      trailLayout->addWidget(up);
      trailLayout->addWidget(down);
      trailLayout->addWidget(remove);
    }
    if (input.fixedRows) {
      // Neither added nor removed here (InputDef::fixedRows, mitcad#6149).
      trail->setParent(frame);
      trail->hide();
      trail = nullptr;
    }
    if (table) {
      // The name, the values and ✕ on one line while every field can be
      // read there; in a narrower panel each value on a line of its own
      // under them (mitcad#2421, GitHub mitcad/Mitcad#671: Fillet's three
      // Mid Radii fields were squeezed past reading in the 300 px panel).
      auto* line = new ListLineLayout;
      line->setLead(name);
      bool firstCell = true;
      for (const InputDef& child : input.children) {
        Row* cell = createRow(child, CommandState::rowKey(list.key, i, child.id), nullptr, state, list.key, i);
        if (input.rowsOnOneLine) {
          // Fields alone (mitcad#2691: Column → Parameter): a field's label
          // is its accessible name (refreshRow; here that of a cell of
          // several controls) and, without a tooltip of its own, its
          // tooltip; the joiner stands between two fields, shown and
          // hidden with the field after it.
          QWidget* control = cell->combo != nullptr ? static_cast<QWidget*>(cell->combo)
                             : cell->edit != nullptr ? static_cast<QWidget*>(cell->edit)
                                                     : cell->field;
          if (control == cell->field && cell->check == nullptr) {
            control->setAccessibleName(child.label);
          }
          if (control->toolTip().isEmpty()) {
            control->setToolTip(child.label);
          }
          const bool ownLabel = input.fixedRows && child.labelFor;
          if (!ownLabel) {
            delete cell->label;
            cell->label = nullptr;
          }
          if (!ownLabel && !firstCell && !input.rowJoiner.isEmpty()) {
            auto* joiner = new QLabel(input.rowJoiner);
            joiner->setObjectName(QStringLiteral("joiner_") + cell->key);
            cell->label = joiner;
          }
        }
        firstCell = false;
        line->addCell(cell->label, cell->field, cell->edit);
      }
      line->setTrail(trail);
      frameLayout->addLayout(line);
      list.valueLines.push_back(line);
    } else {
      auto* header = new QHBoxLayout;
      header->setSpacing(3);
      header->addWidget(name, 1);
      header->addWidget(trail);
      frameLayout->addLayout(header);
      // As the panel's own form (mitcad#7516): a field that is not whole
      // beside its label goes under it (Tolerance Stack's Dimension).
      auto* form = new PanelFormLayout;
      form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
      form->setRowWrapPolicy(QFormLayout::WrapLongRows);
      for (const InputDef& child : input.children) {
        createRow(child, CommandState::rowKey(list.key, i, child.id), form, state, list.key, i);
      }
      frameLayout->addLayout(form);
    }
    list.rowsLayout->addWidget(frame);
    list.frames.push_back(frame);
    if (!input.fixedRows) {
      list.removes.push_back(remove);
    }
  }
  list.built = count;
  applyControlStyles();
  setActiveSelection(m_active);
  if (!first) {
    // Where the new rows are, for UI tests.
    scheduleLogLayout();
  }
}

void CommandPanel::compactGridCell(QLineEdit* edit) {
  // No fx (the parameters are still offered as a name is typed, and by the
  // right-click menu): the cells share the panel's width.
  for (QAction* action : edit->actions()) {
    if (action->objectName() == QStringLiteral("parameterFx")) {
      action->setVisible(false);
    }
  }
  // Its worked-out value, once the session has it (refreshRowNotes).
  edit->setPlaceholderText(QString());
  edit->setMinimumWidth(edit->fontMetrics().horizontalAdvance(QStringLiteral("-123.45")) + 10);
  edit->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
}

void CommandPanel::rebuildGrid(Row& list, const CommandState& state, int count) {
  const InputDef& input = *list.input;
  auto* frame = new QFrame;
  frame->setFrameShape(QFrame::NoFrame);
  auto* grid = new QGridLayout(frame);
  grid->setContentsMargins(0, 0, 0, 0);
  grid->setHorizontalSpacing(2);
  grid->setVerticalSpacing(1);
  const QString secondary = themeColor(quietTextRole()).name();
  // The headings: the children's labels over their columns.
  const int columns = static_cast<int>(input.children.size());
  for (int c = 0; c < columns; ++c) {
    const InputDef& child = input.children[static_cast<std::size_t>(c)];
    auto* heading = new QLabel(QStringLiteral("<span style='color:%1'>%2</span>")
                                   .arg(secondary, child.label.toHtmlEscaped()));
    heading->setToolTip(child.tooltip);
    heading->setObjectName(QStringLiteral("heading_%1.%2").arg(list.key, child.id));
    grid->addWidget(heading, 0, c + 1);
    grid->setColumnStretch(c + 1, 1);
  }
  const QString key = list.key;
  for (int i = 0; i < count; ++i) {
    auto* number = new QLabel(QStringLiteral("<span style='color:%1'>%2</span>").arg(secondary).arg(i + 1));
    number->setToolTip(input.rowLabel.arg(i + 1));
    grid->addWidget(number, i + 1, 0, Qt::AlignRight | Qt::AlignTop);
    for (int c = 0; c < columns; ++c) {
      const InputDef& child = input.children[static_cast<std::size_t>(c)];
      Row* cell = createRow(child, CommandState::rowKey(list.key, i, child.id), nullptr, state, list.key, i);
      // The heading names the column: no label beside each field.
      delete cell->label;
      cell->label = nullptr;
      grid->addWidget(cell->field, i + 1, c + 1, Qt::AlignTop);
    }
    QToolButton* remove = smallButton(QStringLiteral("✕"), tr("Remove this row"));
    remove->setObjectName(QStringLiteral("remove_%1.%2").arg(list.key).arg(i));
    remove->setEnabled(count > input.minRows);
    connect(remove, &QToolButton::clicked, this, [this, key, i] { emit rowRemoved(key, i); });
    grid->addWidget(remove, i + 1, columns + 1, Qt::AlignTop);
    list.removes.push_back(remove);
  }
  list.rowsLayout->addWidget(frame);
  list.frames.push_back(frame);
}

void CommandPanel::refresh(const CommandState& state) {
  refreshInputColors(m_def, state);
  if (!m_lastState || &*m_lastState != &state) {
    m_lastState = state;
  }
  refreshRows(state);
  // A row that moves (one above it grew: a tile's picture, a note) logs
  // the places again (mitcad#528; eventFilter). Once per field.
  for (const auto& row : m_rows) {
    if (row->field != nullptr && !row->field->property("mitcadPlaceWatched").toBool()) {
      row->field->setProperty("mitcadPlaceWatched", true);
      row->field->installEventFilter(this);
    }
  }
  // Rows a choice showed or hid move the others: where they are now, for
  // UI tests.
  QStringList shown;
  for (const Row* row : orderedRows()) {
    if (!row->field->isHidden()) {
      // A mark shown or gone (mitcad#980) is a place more or less.
      shown << (row->mark != nullptr && row->mark->isVisible() ? row->key + QLatin1Char('*') : row->key);
    }
  }
  const QString layout = shown.join(QLatin1Char(','));
  if (!m_shownRows.isEmpty() && layout != m_shownRows) {
    scheduleLogLayout();
  }
  m_shownRows = layout;
  // A row shown or hidden changes what a section lined up with the rows
  // keeps room for (mitcad#5731; alignInputs).
  sayInputNeeds();
  followSayingRows();
  // The row of a value arrow the pointer is on, as the rows show now
  // (made again, shown or hidden; mitcad#3833).
  if (!m_highlightedInput.isEmpty()) {
    placeInputBand();
  }
}

void CommandPanel::scheduleLogLayout() {
  if (m_logTimer == nullptr) {
    m_logTimer = new QTimer(this);
    m_logTimer->setSingleShot(true);
    m_logTimer->setInterval(50);
    connect(m_logTimer, &QTimer::timeout, this, &CommandPanel::logLayout);
    TestSync::watch(m_logTimer);
  }
  m_logTimer->start();
}

void CommandPanel::refreshRows(const CommandState& state) {
  for (const InputDef& input : m_def.inputs) {
    Row* row = m_byKey.value(input.id);
    if (row == nullptr) {
      continue;
    }
    refreshRow(*row, state, state);
    if (input.type == InputDef::Type::List) {
      rebuildList(*row, state);
      for (int i = 0; i < row->built; ++i) {
        const CommandState scope = state.row(input.id, i);
        for (const InputDef& child : input.children) {
          if (Row* childRow = m_byKey.value(CommandState::rowKey(input.id, i, child.id))) {
            refreshRow(*childRow, scope, state);
          }
        }
      }
    }
  }
  // A heading shows while any row of its section is shown, not only its
  // own input: a section that starts folded whose first input is hidden
  // for this case keeps its heading to open it by.
  for (const std::unique_ptr<Row>& head : m_rows) {
    if (head->heading == nullptr || head->form == nullptr) {
      continue;
    }
    const bool any = head->shownNow ||
                     std::any_of(m_rows.begin(), m_rows.end(), [&head](const std::unique_ptr<Row>& other) {
                       return other->section == head->key && other->shownNow;
                     });
    head->form->setRowVisible(head->heading, headingShown(*head, any));
    // A heading that follows the state (InputDef::headingFor, mitcad#7196).
    if (any && head->input->headingFor && head->headingButton != nullptr) {
      const QString heading = head->input->headingFor(state);
      if (head->headingButton->text() != heading) {
        head->headingButton->setText(heading);
        head->headingButton->setToolTip(tr("Shows or hides %1").arg(heading));
        head->headingButton->setAccessibleName(heading);
        qDebug().noquote() << QStringLiteral("Panel %1 heading %2: %3").arg(m_def.name, head->key, heading);
      }
    }
  }
  if (keepTabShown()) {
    refreshRows(state);
  }
}

void CommandPanel::showSliderSpan(Row& row, const InputDef::SliderSpan& span, double value, int steps) {
  const double way = span.most - span.least;
  if (!(row.sliderSpan == span)) {
    row.sliderSpan = span;
    std::vector<std::pair<double, double>> marks;
    QStringList marked;
    if (way > 0.0) {
      for (const auto& [from, to] : span.marked) {
        marks.emplace_back((from - span.least) / way, (to - span.least) / way);
        marked << QStringLiteral("%1..%2").arg(QString::number(from, 'g', 6), QString::number(to, 'g', 6));
      }
    }
    static_cast<MarkedSlider*>(row.slider)->setMarks(std::move(marks));
    // For the UI tests: the ends and the marked stretches.
    qDebug().noquote() << QStringLiteral("Panel %1 slider %2 from %3 to %4, marked: %5")
                              .arg(m_def.name, row.key, QString::number(span.least, 'g', 6),
                                   QString::number(span.most, 'g', 6),
                                   marked.isEmpty() ? QStringLiteral("none") : marked.join(QStringLiteral(", ")));
  }
  row.slider->setEnabled(way > 0.0);
  if (row.slider->isSliderDown()) {
    return;
  }
  const double at = std::isfinite(value) ? value : span.resting;
  const QSignalBlocker blocker(row.slider);
  row.slider->setValue(
      way > 0.0 ? static_cast<int>(std::lround(std::clamp((at - span.least) / way, 0.0, 1.0) * steps)) : 0);
}

void CommandPanel::refreshRow(Row& row, const CommandState& scope, const CommandState& state) {
  const InputDef& input = *row.input;
  // A note row with nothing to say is hidden (mitcad#655).
  const InputNote note =
      input.type == InputDef::Type::Note && input.noteFor ? input.noteFor(scope) : InputNote();
  const bool shown = isShown(input, scope) && (input.type != InputDef::Type::Note || !note.isEmpty());
  row.shownNow = shown;
  // A section's heading is shown with its first input (and, after all the
  // rows, while any row of its section is: refreshRows); the inputs of a
  // folded section are not (mitcad#2691).
  const bool here = !inOtherTab(row);
  const bool open = shown && here && !inFoldedSection(row);
  if (input.type == InputDef::Type::List || input.type == InputDef::Type::CutTargets) {
    if (row.title != nullptr) {
      row.form->setRowVisible(row.title, shown && here);
    }
    if (row.heading != nullptr) {
      row.form->setRowVisible(row.heading, headingShown(row, shown));
    }
    row.form->setRowVisible(row.field, open);
    if (row.targets) { row.targets->setScope(scope.object(input.id)); }
    return;
  }
  if (row.form != nullptr) {
    row.form->setRowVisible(row.field, open);
    if (row.title != nullptr) {
      row.form->setRowVisible(row.title, open);
    }
    if (row.heading != nullptr) {
      row.form->setRowVisible(row.heading, headingShown(row, shown));
    }
  } else {
    if (row.label != nullptr) { // none on a line beside another (besidePrevious)
      row.label->setVisible(open);
    }
    row.field->setVisible(open);
  }
  // The button beside a field enabled while InputDef::buttonEnabled says so
  // (mitcad#655).
  if (input.buttonEnabled && row.button != nullptr) {
    row.button->setEnabled(input.buttonEnabled(scope));
  }
  // Its tooltip from the state (InputDef::buttonTooltipFor, mitcad#5789).
  if (input.buttonTooltipFor && row.button != nullptr) {
    const QString tip = input.buttonTooltipFor(scope);
    const QString shownTip = tip.isEmpty() ? input.buttonTooltip : tip;
    if (row.button->toolTip() != shownTip) {
      row.button->setToolTip(shownTip);
      qDebug().noquote() << QStringLiteral("Panel %1 button_%2 tooltip: %3").arg(m_def.name, row.key, shownTip);
    }
  }
  // Disabled rather than hidden while InputDef::enabled says no (mitcad#655).
  if (input.enabled && row.field != nullptr) {
    const bool on = input.enabled(scope);
    if (row.field->isEnabled() != on) {
      qDebug().noquote() << QStringLiteral("Panel %1 input %2 %3")
                                .arg(m_def.name, row.key, on ? QStringLiteral("enabled") : QStringLiteral("disabled"));
    }
    row.field->setEnabled(on);
    if (row.label != nullptr) {
      row.label->setEnabled(on);
    }
    if (row.title != nullptr) {
      row.title->setEnabled(on);
    }
  }
  // A step minimum that follows other inputs (InputDef::stepAboveMinimumWhen,
  // mitcad#3850): a Variable fillet's Radius steps down to 0, a Constant
  // one's stays above it.
  if ((input.stepAboveMinimumWhen || input.stepsFor) && row.edit != nullptr) {
    if (ParameterField* field = ParameterField::of(row.edit)) {
      field->setStepLimit(input.stepLimitIn(scope)); // its own steps too (mitcad#7161)
    }
  }
  const QString& id = input.id;
  // A label that follows other inputs (InputDef::labelFor, mitcad#545): a
  // pattern's length row says Spacing or Extent, with the parameter it
  // edits after it as below.
  if (input.labelFor && row.label != nullptr && !input.disclosure) {
    const bool valued = input.type == InputDef::Type::Value || input.type == InputDef::Type::Text;
    const QString name = valued ? scope.parameterName(id) : QString();
    const QString label = input.labelIn(scope);
    const QString text = name.isEmpty() ? label : QStringLiteral("%1 (%2)").arg(label, name);
    if (row.label->text() != text) {
      row.label->setText(text);
      if (row.labelBeside) {
        row.check->setText(text);
      }
      qDebug().noquote() << QStringLiteral("Panel %1 label %2: %3").arg(m_def.name, row.key, text);
    }
  }
  // The row's control is named as its label shows it, for screen readers: a
  // value's or a text's field (mitcad#7921) with the parameter it edits after
  // it, the slider beside it as the field, a drop-down and a check box
  // (mitcad#7922), a list of columns (mitcad#7923); the label that follows
  // other inputs, also a list's cell without a label beside it. A disclosure
  // button's text is its label. A selection's button and a tile say what they
  // show after it (showSelectCaption and below).
  {
    const bool withParameter = input.type == InputDef::Type::Value ||
                               (input.type == InputDef::Type::Text && input.labelFor); // as its label has it
    const QString parameter = withParameter ? scope.parameterName(id) : QString();
    const QString label = input.labelIn(scope);
    const QString name = parameter.isEmpty() ? label : QStringLiteral("%1 (%2)").arg(label, parameter);
    QWidget* const check = input.disclosure ? nullptr : row.check;
    for (QWidget* named :
         std::initializer_list<QWidget*>{row.edit, row.lines, row.slider, row.combo, row.table, check}) {
      if (named != nullptr) {
        named->setAccessibleName(name);
      }
    }
    row.spokenLabel = name;
    // On Linux Qt gives a drop-down's chosen option as its name and its label
    // by the label's buddy alone. Not a label with "&", which a buddy would
    // make a key of, nor the joiner of a list's line.
    if (row.combo != nullptr) {
      const bool names = row.label != nullptr && row.label->text() == name && !name.contains(QLatin1Char('&'));
      if (row.label != nullptr) {
        QWidget* const buddy = names ? row.combo : nullptr;
        if (row.label->buddy() != buddy) {
          row.label->setBuddy(buddy);
        }
      }
      nameUnlabelledDropDown(row.combo, names ? QString() : name);
    }
  }
  // A tooltip that follows other inputs (InputDef::tooltipFor,
  // mitcad#4819): the label's here, a selection's chip's below.
  if (input.tooltipFor && row.label != nullptr) {
    const QString tooltip = input.tooltipIn(scope);
    if (row.label->toolTip() != tooltip) {
      row.label->setToolTip(tooltip);
    }
  }
  // A value's field says it too (mitcad#6458: a length in the tooltip, in the
  // design's unit), and a text's (mitcad#7227); not one whose tooltip tells
  // its automatic value's source (setAutoSource).
  if (input.tooltipFor &&
      (input.type == InputDef::Type::Text || (input.type == InputDef::Type::Value && !input.autoSource))) {
    setFieldTip(row, input.tooltipIn(scope));
  }
  // A check box carries the tooltip that follows, e.g. why it is unavailable:
  // with its text beside it (InputDef::textBeside, mitcad#5564;
  // Row::labelBeside, mitcad#6893) and beside its label too, where the
  // pointer is over the box (mitcad#7227).
  if (input.tooltipFor && row.check != nullptr) {
    const QString tooltip = input.tooltipIn(scope);
    if (row.check->toolTip() != tooltip) {
      row.check->setToolTip(tooltip);
      qDebug().noquote() << QStringLiteral("Panel %1 input %2 tooltip: %3").arg(m_def.name, row.key, tooltip);
    }
  }
  switch (input.type) {
  case InputDef::Type::Selection: {
    const Selection& items = scope.items(id);
    // The picks by name where the input lists them (Combine's tools in
    // occurrences, mitcad#544), else their count.
    // In words where the input gives them (mitcad#1741).
    const QString words = scope.itemsWords(id);
    const QString listed = items.isEmpty() ? QString() : words.isEmpty() ? scope.itemsText(id) : words;
    const QString own = input.tooltipIn(scope);
    const QString tip = own.isEmpty() ? tr("Click to pick %1").arg(input.label) : own;
    // Each pick in words (mitcad#1741), its kind until the session has
    // named it: the list's rows and the chip's tooltip (mitcad#2064); a
    // name as the Browser spells it (mitcad#3823).
    const QStringList pickTexts = pickRowWords(items, scope.itemWords(id));
    const QString pickTip = inputPicksTooltip(pickTexts, tip);
    // An empty row may stand for something (InputDef::emptyShows): its
    // text and swatch then.
    const auto empty = items.isEmpty() && input.emptyShows ? input.emptyShows(scope) : std::pair<QString, QColor>();
    const QColor swatch = empty.first.isEmpty() || !empty.second.isValid() ? colorOf(row.key) : empty.second;
    if (row.select->property("swatch").toString() != swatch.name()) {
      row.select->setProperty("swatch", swatch.name());
      row.select->setIcon(swatchIcon(swatch));
    }
    // Picks that are gone from the model (mitcad#1780): counted on the chip
    // in the error colour, marked in the list of picks.
    const QList<int> missing = scope.missingItems(id);
    // Picks the preview's errors and warnings are about (mitcad#5895,
    // GitHub mitcad/Mitcad#1842): counted on the chip in their level's
    // colour, each marked in the list; a gone one is counted as gone.
    QList<PickNotice> noticed;
    int errored = 0;
    for (const PickNotice& pick : scope.pickNotices(id)) {
      if (!missing.contains(pick.index) && pick.index < items.size()) {
        noticed << pick;
        errored += pick.error ? 1 : 0;
      }
    }
    const int warned = static_cast<int>(noticed.size()) - errored;
    row.selectHasEmptyCaption = missing.isEmpty() && noticed.isEmpty() && !empty.first.isEmpty();
    if (!missing.isEmpty() || !noticed.isEmpty()) {
      // One whole sentence per count (mitcad#1675).
      const int count = static_cast<int>(items.size());
      const QString counted = !missing.isEmpty() ? tr("%1 selected, %2 missing").arg(count).arg(missing.size())
                              : errored == 1     ? tr("%1 selected, 1 with an error").arg(count)
                              : errored > 1      ? tr("%1 selected, %2 with errors").arg(count).arg(errored)
                              : warned == 1      ? tr("%1 selected, 1 with a warning").arg(count)
                                                 : tr("%1 selected, %2 with warnings").arg(count).arg(warned);
      if (row.selectCaption != counted) {
        qDebug().noquote() << QStringLiteral("Panel %1 %2: %3").arg(m_def.name, row.key, counted);
      }
      row.selectCaption = counted;
      row.selectEmpty = false;
      row.selectListed = false;
      // What the marked picks' notice says, under the picks (no ids: the
      // model's words, translated).
      QString about = pickTip;
      if (missing.isEmpty()) {
        QStringList messages;
        for (const PickNotice& pick : std::as_const(noticed)) {
          const QString noticeWords = modelMessage(pick.message);
          if (!noticeWords.isEmpty() && !messages.contains(noticeWords)) {
            messages << noticeWords;
          }
        }
        if (!messages.isEmpty()) {
          about += QLatin1Char('\n') + messages.join(QLatin1Char('\n'));
        }
      }
      row.select->setToolTip(about);
    } else if (row.selectHasEmptyCaption) {
      row.selectCaption = empty.first;
      row.selectEmpty = true;
      row.selectListed = false;
      row.select->setToolTip(tip);
    } else if (listed.isEmpty()) {
      // The count on the chip, the picks in its tooltip (mitcad#2064).
      const QString counted = countText(input, static_cast<int>(items.size()), hiddenTargetsLeftOut(scope));
      if (input.targetScope && row.selectCaption != counted) {
        // An operation's target bodies (mitcad#3545): "All eligible bodies"
        // or "N selected", as the UI tests read them (its own text, also
        // while the button says Selecting…, mitcad#3541).
        qDebug().noquote() << QStringLiteral("Panel %1 %2: %3").arg(m_def.name, row.key, counted);
      }
      row.selectCaption = counted;
      // An empty target scope stands for every eligible body: kept in the
      // Selecting… text (mitcad#3541).
      row.selectEmpty = items.isEmpty() && !input.targetScope;
      row.selectListed = false;
      row.select->setToolTip(pickTip);
    } else {
      row.selectCaption = listed;
      row.selectEmpty = false;
      row.selectListed = true;
      row.select->setToolTip(QStringLiteral("%1\n%2").arg(listed, tip));
    }
    row.selectCount = static_cast<int>(items.size());
    row.selectMissing = !missing.isEmpty() || !noticed.isEmpty();
    showSelectCaption(row);
    // Gone picks and those an error is about in the error colour, those a
    // warning is about in the warning colour (mitcad#5895); the list opens
    // by itself for either.
    row.missingShown = !missing.isEmpty() || !noticed.isEmpty();
    const QString mark = !missing.isEmpty() || errored > 0 ? QStringLiteral("error")
                         : warned > 0                      ? QStringLiteral("warning")
                                                           : QString();
    if (row.markShown != mark) {
      row.markShown = mark;
      if (chromeStyle() == ChromeStyle::Floating) {
        // The chip's style sheet is the card's (styleSelect), with the
        // level's colour for the property.
        row.select->setProperty("missing", mark == QStringLiteral("error"));
        row.select->setProperty("warned", mark == QStringLiteral("warning"));
        row.select->style()->unpolish(row.select);
        row.select->style()->polish(row.select);
      } else if (mark == QStringLiteral("warning")) {
        setWarningStyleSheet(row.select, QStringLiteral("QPushButton { color: %1; }"));
      } else {
        setErrorStyleSheet(row.select, mark.isEmpty() ? QString() : QStringLiteral("QPushButton { color: %1; }"));
      }
    }
    if (row.order != nullptr) {
      // Each pick in words, a gone one marked; an operation's target bodies
      // without picks, their automatic scope (mitcad#3545).
      const bool scopeOnly = input.targetScope && items.isEmpty();
      QStringList texts;
      if (scopeOnly) {
        texts = targetPickRows({}, hiddenTargetsLeftOut(scope));
      }
      // The pick a notice is about by its index (mitcad#5895).
      const auto noticeOf = [&noticed](int index) -> const PickNotice* {
        for (const PickNotice& pick : noticed) {
          if (pick.index == index) {
            return &pick;
          }
        }
        return nullptr;
      };
      for (int i = 0; i < pickTexts.size(); ++i) {
        const QString text = QStringLiteral("%1. %2").arg(i + 1).arg(pickTexts.at(i));
        const PickNotice* notice = noticeOf(i);
        // In words too, not by the colour and the icon alone.
        texts << (missing.contains(i)         ? tr("%1 (missing)").arg(text)
                  : notice == nullptr         ? text
                  : notice->error             ? tr("%1 (error)").arg(text)
                                              : tr("%1 (warning)").arg(text));
      }
      QStringList shownTexts;
      for (int i = 0; i < row.order->count(); ++i) {
        shownTexts << row.order->item(i)->text();
      }
      const bool changed = texts != shownTexts;
      if (changed) {
        const int current = row.order->currentRow();
        // The pick under the pointer is another one now, or none.
        row.pickHover->reset();
        row.order->clear();
        row.order->addItems(texts);
        for (const int index : missing) {
          if (QListWidgetItem* item = row.order->item(index)) {
            item->setForeground(errorColor(palette()));
          }
        }
        // A pick a notice is about (mitcad#5895): the level's icon and
        // colour, what the notice says in its tooltip; the pointer over it
        // still paints the pick (pickHovered).
        for (const PickNotice& pick : std::as_const(noticed)) {
          if (QListWidgetItem* item = row.order->item(pick.index)) {
            const NoticeLevel level = pick.error ? NoticeLevel::Error : NoticeLevel::Warning;
            item->setForeground(noticeColor(level, palette()));
            item->setIcon(noticeIcon(level));
            item->setToolTip(noticeLevelText(level, modelMessage(pick.message)));
          }
        }
        if (missing.isEmpty() && !noticed.isEmpty()) {
          // The first marked pick in sight in a long list (19 profiles).
          row.order->scrollToItem(row.order->item(noticed.first().index));
        }
        if (scopeOnly) {
          // The scope is no pick: drawn as disabled text, never chosen,
          // hovered or removed, apart from the picks that replace it.
          QListWidgetItem* scopeItem = row.order->item(0);
          scopeItem->setFlags(Qt::NoItemFlags);
          scopeItem->setToolTip(hiddenTargetsLeftOut(scope)
                                    ? tr("The operation acts on every shown body while none is picked")
                                    : tr("The operation acts on every eligible body while none is picked"));
          row.order->setCurrentRow(-1);
        } else {
          // The first gone pick chosen, for its ✕.
          row.order->setCurrentRow(missing.isEmpty() ? std::min(current, static_cast<int>(texts.size()) - 1)
                                                     : missing.first());
        }
        if (!missing.isEmpty() || !noticed.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Panel %1 picks %2: %3")
                                    .arg(m_def.name, row.key, texts.join(QStringLiteral("; ")));
        }
      }
      updateRemovePick(row); // the chosen row may be another one, or none
      updatePicksShown(row, changed);
    }
    break;
  }
  case InputDef::Type::Value:
  case InputDef::Type::Text:
    if (row.lines != nullptr) {
      // Its text set without a textEdited of its own.
      if (row.lines->toPlainText() != scope.text(id)) {
        const QSignalBlocker blocker(row.lines);
        row.lines->setPlainText(scope.text(id));
      }
      break;
    }
    showFieldText(*row.edit, scope.text(id)); // a whole selection stays (mitcad#6850)
    updateCutTip(row);
    // The slider beside it where its value is (InputDef::withSlider).
    if (row.slider != nullptr && input.sliderMaximumFor) {
      const double end = input.sliderMaximumFor(scope);
      if (row.slider->property(kSliderEnd) != QVariant(end)) {
        row.slider->setProperty(kSliderEnd, end);
        qDebug().noquote()
            << QStringLiteral("Panel %1 slider %2 to %3").arg(m_def.name, row.key, QString::number(end, 'g', 6));
      }
    }
    if (row.slider != nullptr && input.sliderSpanFor) {
      showSliderSpan(row, input.sliderSpanFor(scope), scope.value(id), input.sliderToSteps); // mitcad#7238
    } else if (row.slider != nullptr && !row.slider->isSliderDown()) {
      const double value = scope.value(id);
      if (std::isfinite(value) && input.sliderMaximumFor) {
        const double end = row.slider->property(kSliderEnd).toDouble();
        const QSignalBlocker blocker(row.slider);
        row.slider->setValue(
            end > 0.0 ? static_cast<int>(std::lround(std::clamp(value / end, 0.0, 1.0) * input.sliderToSteps)) : 0);
      } else if (std::isfinite(value)) {
        const double scale = std::pow(10.0, std::clamp(input.sliderDecimals, 0, 4));
        const double clamped = std::clamp(value, input.sliderMinimum, input.sliderMaximum);
        const QSignalBlocker blocker(row.slider);
        row.slider->setValue(static_cast<int>(std::lround((clamped - input.sliderMinimum) * scale)));
      }
    }
    // A field that no longer follows what fills it (InputDef::markFor,
    // mitcad#980): the mark's icon in it, its tooltip and action.
    if (row.mark != nullptr) {
      const FieldMark mark = input.markFor(scope);
      if (mark != row.shownMark) {
        row.shownMark = mark;
        row.mark->setVisible(!mark.isEmpty());
        // The field's trailing buttons placed again for the mark shown or
        // hidden now (mitcad#1924): the line edit lays them out when it is
        // resized, and a mark shown without that sat under the fx button,
        // whose browser then took the click meant for the mark. The panel's
        // own relayouts (a message line that came and went with each
        // preview, until mitcad#1907) used to hide this.
        QResizeEvent relayout(row.edit->size(), row.edit->size());
        QCoreApplication::sendEvent(row.edit, &relayout);
        // The value's room with the mark or without it: the form puts the
        // field under its label where beside it the value would be cut
        // (mitcad#2688, GitHub mitcad/Mitcad#784).
        row.edit->updateGeometry();
        row.field->updateGeometry();
        if (!mark.isEmpty()) {
          row.mark->setIcon(themeIcon(mark.icon));
          row.mark->setText(mark.action.isEmpty() ? mark.tooltip : mark.action);
          row.mark->setToolTip(mark.action.isEmpty() ? mark.tooltip
                                                     : tr("%1\nClick: %2").arg(mark.tooltip, mark.action));
        }
        // The field's buttons laid out again: showing the mark alone left it
        // under the fx button where it was laid out while hidden, until the
        // field was resized (on Windows a click on the mark opened the
        // parameter browser once the panel stopped resizing then, mitcad#1884).
        // QLineEdit lays out its side buttons on a resize.
        QResizeEvent resized(row.edit->size(), row.edit->size());
        QCoreApplication::sendEvent(row.edit, &resized);
      }
    }
    // Its own parameter is not offered to it (mitcad#567), but as kept as a
    // user parameter by a value that uses it (mitcad#1536).
    if (ParameterField* suggest = ParameterField::of(row.edit)) {
      const QString own = scope.parameterName(id);
      suggest->setOwnParameter(own);
      suggest->setKeepOwn(!own.isEmpty());
    }
    // The parameter the field edits, after its label: "Distance (d5)"
    // (mitcad#231).
    if (const QString name = scope.parameterName(id); row.label != nullptr && !name.isEmpty()) {
      const QString text = QStringLiteral("%1 (%2)").arg(input.labelIn(scope), name);
      row.parameterShown = true;
      if (row.label->text() != text) {
        row.label->setText(text);
        qDebug().noquote() << QStringLiteral("Panel %1 label: %2").arg(m_def.name, text);
      }
      // What the parameter is, as a sketch dimension's tooltip says
      // (mitcad#250): its name, expression, value and comment.
      const QString about = scope.parameterTooltip(id);
      const QString tip = (about.isEmpty() ? QStringLiteral("%1 = %2").arg(name, scope.text(id)) : about) +
                          QLatin1Char('\n') +
                          tr("Type name = value to rename it; a click on a dimension or a value in the view "
                             "inserts its name");
      if (row.edit->toolTip() != tip) {
        row.edit->setToolTip(tip);
        if (!about.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Panel %1 tooltip %2: %3").arg(m_def.name, row.key, about);
        }
      }
    } else if (row.parameterShown) {
      // It edits another row now, one without a parameter yet (mitcad#7196).
      row.parameterShown = false;
      row.label->setText(input.labelIn(scope));
      row.edit->setToolTip(row.edit->property("mitcadTip").toString());
      updateCutTip(row);
      qDebug().noquote() << QStringLiteral("Panel %1 label: %2").arg(m_def.name, row.label->text());
    }
    break;
  case InputDef::Type::Choice: {
    if (row.tile != nullptr) {
      // A tile: the chosen option as the input says it is.
      const ChoiceTile tile = input.choiceTile(scope);
      if (static_cast<ChoiceTileButton*>(row.tile)->setTile(tile.image, tile.title, tile.detail)) {
        qDebug().noquote() << QStringLiteral("Panel %1 tile %2: %3%4")
                                  .arg(m_def.name, row.key, tile.title,
                                       tile.detail.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(tile.detail));
      }
      // Its texts are labels in it, which a screen reader does not read as
      // the button's: named by its label and what it shows (mitcad#7923).
      QStringList words{tile.title, tile.detail};
      words.removeAll(QString());
      row.tile->setAccessibleName(labelledName(row.spokenLabel, words.join(QStringLiteral(", "))));
      break;
    }
    if (row.table != nullptr) {
      // Rows of columns (InputDef::choiceColumns, mitcad#656): filled
      // again when the options change, the chosen one selected.
      const QSignalBlocker blockTable(row.table);
      if (input.choiceColumnsFor) {
        // Headings with a value in them (InputDef::choiceColumnsFor).
        const QStringList headings = input.choiceColumnsFor(scope);
        if (headings.size() == row.table->columnCount()) {
          for (int column = 0; column < headings.size(); ++column) {
            if (row.table->headerItem()->text(column) != headings[column]) {
              row.table->headerItem()->setText(column, headings[column]);
            }
          }
        }
      }
      const QVector<QPair<QString, QString>> options = input.choicesIn(scope);
      bool same = row.table->topLevelItemCount() == options.size();
      for (int i = 0; same && i < options.size(); ++i) {
        const QTreeWidgetItem* item = row.table->topLevelItem(i);
        same = item->data(0, Qt::UserRole).toString() == options[i].first &&
               item->data(0, Qt::UserRole + 1).toString() == options[i].second;
      }
      // The same rows with other cells keep their items: the change can come
      // from the list's own click, and it stays scrolled (mitcad#7196).
      bool sameRows = input.fittedRows && row.table->topLevelItemCount() == options.size();
      for (int i = 0; sameRows && i < options.size(); ++i) {
        sameRows = row.table->topLevelItem(i)->data(0, Qt::UserRole).toString() == options[i].first;
      }
      if (!same) {
        if (!sameRows) {
          row.table->clear();
        }
        int place = 0;
        QStringList labels;
        const QChar warningSign(0x26A0);
        std::vector<bool> used(static_cast<std::size_t>(row.table->columnCount()), false);
        for (const auto& [value, label] : options) {
          QStringList cells = label.split(QLatin1Char('\t'));
          QTreeWidgetItem* item = sameRows ? row.table->topLevelItem(place++) : new QTreeWidgetItem;
          for (int column = 0; column < cells.size() && column < row.table->columnCount(); ++column) {
            QString cell = cells[column];
            if (sameRows) {
              item->setIcon(column, QIcon());
            }
            if (cell.startsWith(warningSign)) {
              // A warning sign leading a cell is shown as the warning icon
              // (mitcad#656: an undercut gear's teeth).
              item->setIcon(column, style()->standardIcon(QStyle::SP_MessageBoxWarning));
              cell = cell.mid(1).trimmed();
            }
            item->setText(column, cell);
            if (!cells[column].isEmpty()) {
              used[static_cast<std::size_t>(column)] = true;
            }
          }
          item->setData(0, Qt::UserRole, value);
          item->setData(0, Qt::UserRole + 1, label);
          if (!sameRows) {
            row.table->addTopLevelItem(item);
          }
          labels << QString(label).replace(QLatin1Char('\t'), QStringLiteral(", "));
        }
        for (int column = 0; column < row.table->columnCount(); ++column) {
          // A column empty in every row is left out (a ratio met exactly).
          row.table->setColumnHidden(column, !options.isEmpty() && !used[static_cast<std::size_t>(column)]);
        }
        if (auto* fitted = dynamic_cast<FittedColumnsTable*>(row.table)) {
          fitted->fitColumns(); // no wider than the panel, its rows' height below
        } else {
          int width = 2 * row.table->frameWidth() + row.table->verticalScrollBar()->sizeHint().width();
          for (int column = 0; column < row.table->columnCount(); ++column) {
            row.table->resizeColumnToContents(column);
            width += row.table->isColumnHidden(column) ? 0 : row.table->columnWidth(column);
          }
          row.table->setMinimumWidth(width);
        }
        if (input.fittedRows) {
          // As high as its rows, two to six in sight (mitcad#7196).
          const int rowHeight = std::max(row.table->sizeHintForRow(0), row.table->fontMetrics().height() + 4);
          const int lines = std::clamp(static_cast<int>(options.size()), 2, 6);
          row.table->setFixedHeight(row.table->header()->sizeHint().height() + lines * rowHeight +
                                    2 * row.table->frameWidth() + 2);
        }
        qDebug().noquote() << QStringLiteral("Panel %1 options %2: %3")
                                  .arg(m_def.name, row.key, labels.join(QStringLiteral(" | ")));
        scheduleLogLayout(); // where its rows are now, for UI tests
      }
      for (int i = 0; i < row.table->topLevelItemCount(); ++i) {
        QTreeWidgetItem* item = row.table->topLevelItem(i);
        const bool chosen = item->data(0, Qt::UserRole).toString() == scope.choice(id);
        item->setSelected(chosen);
        if (chosen) {
          row.table->setCurrentItem(item);
        }
      }
      break;
    }
    if (row.keyboardChoice) {
      refreshChoiceList(row, scope); // a list instead of icon buttons (mitcad#7660)
      break;
    }
    if (row.combo == nullptr) {
      // Icon buttons: the chosen one pressed; those not offered hidden
      // (InputDef::choiceOffered, mitcad#524), and of options that follow
      // other inputs those they leave out (InputDef::choicesFor,
      // mitcad#4784), never shown disabled.
      const QString current = scope.choice(id);
      QStringList listed;
      if (input.choicesFor) {
        for (const auto& option : input.choicesFor(scope)) {
          listed << option.first;
        }
      }
      QStringList labels;
      QString chosen;
      for (const auto& option : input.choices) {
        QToolButton* button = row.choiceButtons.value(option.first, nullptr);
        if (button == nullptr) {
          continue;
        }
        const bool offered = (!input.choicesFor || listed.contains(option.first)) &&
                             (!input.choiceOffered || input.choiceOffered(scope, option.first));
        const QString label = button->property("choiceLabel").toString();
        const QSignalBlocker blockButton(button);
        button->setChecked(option.first == current);
        button->setVisible(offered);
        if (offered) {
          labels << label;
        }
        if (option.first == current) {
          chosen = label;
        }
      }
      // Options that follow other inputs that leave the chosen one out (or
      // none chosen yet): the first offered pressed, as a drop-down of them
      // shows its first (mitcad#5789: Joint's Animate after its Type
      // changed, whose Play then plays that first motion).
      if (input.choicesFor && !listed.contains(current)) {
        for (const auto& option : input.choices) {
          QToolButton* button = row.choiceButtons.value(option.first, nullptr);
          if (button != nullptr && listed.contains(option.first) &&
              (!input.choiceOffered || input.choiceOffered(scope, option.first))) {
            const QSignalBlocker blockButton(button);
            button->setChecked(true);
            chosen = button->property("choiceLabel").toString();
            break;
          }
        }
      }
      // The chosen option's label, as a drop-down's currentText (UI tests:
      // expect-choice-text, expect-widget-property … currentText), on the
      // buttons' row (input_<id>).
      if (!row.choiceButtons.isEmpty()) {
        if (QWidget* line = row.choiceButtons.cbegin().value()->parentWidget(); line != nullptr) {
          line->setProperty("currentText", chosen);
        }
        // A row with a button after it (mitcad#5789) is a field of both:
        // the field named input_<id> says it too.
        if (row.field != nullptr) {
          row.field->setProperty("currentText", chosen);
        }
      }
      if (input.choicesFor && labels != row.choiceShown) {
        // The options offered now, logged as a drop-down's.
        row.choiceShown = labels;
        qDebug().noquote() << QStringLiteral("Panel %1 options %2: %3")
                                  .arg(m_def.name, row.key, labels.join(QStringLiteral(" | ")));
        scheduleLogLayout(); // where its buttons are now, for UI tests
      }
      break;
    }
    const QSignalBlocker block(row.combo);
    if (input.choicesFor || input.choiceOffered || input.choiceIcon) {
      const QString current = scope.choice(id);
      QVector<QPair<QString, QString>> options;
      if (input.choicesFor) {
        options = input.choicesFor(scope);
      } else {
        // Fixed options not offered now are left out of the drop-down, as
        // an icon row hides their buttons (InputDef::choiceOffered): Sheet
        // Walls' Square in Bends Only only for a cut saved before the
        // choice (mitcad#3376). The chosen one stays listed.
        for (const auto& [value, label] : input.choices) {
          if (!input.choiceOffered || value == current || input.choiceOffered(scope, value)) {
            options.append({value, choiceLabel(label)});
          }
        }
      }
      // A value the options lack (an edited thread's designation the table
      // writes otherwise) stays shown as it is.
      const bool listed = std::any_of(options.begin(), options.end(),
                                      [&current](const auto& option) { return option.first == current; });
      if (!listed && !current.isEmpty()) {
        options.append({current, current});
      }
      bool same = row.combo->count() == options.size();
      for (int i = 0; same && i < options.size(); ++i) {
        same = row.combo->itemData(i).toString() == options[i].first && row.combo->itemText(i) == options[i].second;
      }
      if (!same) {
        row.combo->clear();
        int pictures = 0;
        // With icons beside some options, the others have an empty one, so
        // that the names start in one line (mitcad#7112).
        QStringList icons;
        if (input.choiceIcon) {
          for (const auto& option : options) {
            const QString name = input.choiceIcon(option.first).icon;
            icons << (name.isEmpty() ? QStringLiteral("none") : name);
          }
        }
        const bool aligned = icons.count(QStringLiteral("none")) < icons.size();
        const QIcon noIcon = aligned ? blankIcon(row.combo->iconSize()) : QIcon();
        for (const auto& [value, label] : options) {
          if (isChoiceSeparator(value)) {
            // A line between the options (mitcad#828): disabled, so not
            // choosable and skipped by the keyboard; its value kept so the
            // next refresh finds the same options.
            row.combo->insertSeparator(row.combo->count());
            row.combo->setItemData(row.combo->count() - 1, value);
            continue;
          }
          // A picture beside each option that has one (InputDef::choiceImage).
          const QImage image = input.choiceImage ? input.choiceImage(value) : QImage();
          if (input.choiceIcon) {
            // A small icon and its tooltip (InputDef::choiceIcon, mitcad#655).
            const ChoiceIcon icon = input.choiceIcon(value);
            row.combo->addItem(icon.icon.isEmpty() ? noIcon : themeIcon(icon.icon), label, value);
            row.combo->setItemData(row.combo->count() - 1, icon.tooltip, Qt::ToolTipRole);
          } else if (image.isNull()) {
            row.combo->addItem(label, value);
          } else if (input.choiceImageMask) {
            // A mask in the text's colour, as the theme is when drawn
            // (mitcad#2758: a font's sample).
            row.combo->addItem(maskIcon(image), label, value);
            ++pictures;
          } else {
            row.combo->addItem(QIcon(QPixmap::fromImage(image)), label, value);
            ++pictures;
          }
          if (value.startsWith(choiceHeadingPrefix())) {
            // A heading of the options after it (mitcad#655): small, bold,
            // not a choice.
            makeChoiceHeading(row.combo, row.combo->count() - 1);
          }
        }
        if (auto* filled = dynamic_cast<FilledComboBox*>(row.combo)) {
          filled->optionsChanged();
        }
        QStringList labels;
        for (const auto& option : options) {
          labels << (isChoiceSeparator(option.first) ? QStringLiteral("---") : option.second);
        }
        qDebug().noquote() << QStringLiteral("Panel %1 options %2: %3")
                                  .arg(m_def.name, row.key, labels.join(QStringLiteral(" | ")));
        if (aligned) {
          qDebug().noquote() << QStringLiteral("Panel %1 option icons %2: %3")
                                    .arg(m_def.name, row.key, icons.join(QStringLiteral(" | ")));
        }
        if (input.choiceImage) {
          qDebug().noquote() << QStringLiteral("Panel %1 option pictures %2: %3 of %4")
                                    .arg(m_def.name, row.key)
                                    .arg(pictures)
                                    .arg(options.size());
        }
      }
    }
    row.combo->setCurrentIndex(qMax(0, row.combo->findData(scope.choice(id))));
    if (input.choiceShownLength > 0 && !input.choicePicker && input.tooltip.isEmpty()) {
      // The chosen label whole, also where the closed field cuts it
      // (mitcad#2758).
      row.combo->setToolTip(row.combo->currentText());
    }
    if (auto* picker = dynamic_cast<PickerComboBox*>(row.combo); picker != nullptr && input.choicePicker) {
      // The picker's rows now (mitcad#1108); the closed field shows the
      // chosen one's short label, its whole label the tooltip.
      picker->setRows(input.choicePicker(scope));
      const QString shortText = picker->shownText();
      picker->setToolTip(shortText != picker->currentText() ? picker->currentText() : input.tooltip);
      picker->logShown(m_def.name, row.key);
    }
    break;
  }
  case InputDef::Type::Check:
  case InputDef::Type::Flip: {
    const QSignalBlocker block(row.check);
    row.check->setChecked(scope.checked(id));
    if (input.disclosure) {
      row.check->setText(QStringLiteral("%1 %2").arg(scope.checked(id) ? QStringLiteral("▾") : QStringLiteral("▸"),
                                                     input.label));
    }
    break;
  }
  case InputDef::Type::Note:
    // Its table (mitcad#6123), logged as shown.
    if (row.noteRow->setTable(note.table) && !note.table.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Panel %1 table %2: %3").arg(m_def.name, row.key, tableLog(note.table));
      if (!m_shownRows.isEmpty()) {
        scheduleLogLayout();
      }
    }
    // Its chart (mitcad#3354), logged as drawn.
    if (row.noteRow->setChart(note.chart) && !note.chart.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Panel %1 chart %2: %3").arg(m_def.name, row.key, chartLog(note.chart));
      if (!m_shownRows.isEmpty()) {
        scheduleLogLayout();
      }
    }
    // Its figure (mitcad#6571), logged as drawn.
    if (row.noteRow->setFigure(note.figure) && !note.figure.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Panel %1 figure %2: %3").arg(m_def.name, row.key, figureLog(note.figure));
      if (!m_shownRows.isEmpty()) {
        scheduleLogLayout();
      }
    }
    if (row.noteRow->setNote(note.text, note.actions, note.icons, note.oneLine, note.notice, note.noticeLevel) &&
        !note.isEmpty()) {
      // A notice after the text and actions as "(<level>: <notice>)"
      // (mitcad#1062).
      const QString which = QStringLiteral("Panel %1 note %2: ").arg(m_def.name, row.key);
      const QString said =
          QStringLiteral("%1%2%3").arg(note.log.isEmpty() ? note.text : note.log,
                                       note.actions.isEmpty()
                                           ? QString()
                                           : QStringLiteral(" [%1]").arg(note.actions.join(QStringLiteral("] ["))),
                                       note.notice.isEmpty()
                                           ? QString()
                                           : QStringLiteral(" (%1: %2)")
                                                 .arg(noticeLevelName(note.noticeLevel), note.notice));
      if (input.privateFromAgents) {
        mcp::logWithheld(which, said, QtDebugMsg);
      } else {
        qDebug().noquote() << which + said;
      }
      // Its buttons' tooltip as they show it (mitcad#2222).
      if (!row.noteRow->buttons().empty() && !row.noteRow->buttons().front()->toolTip().isEmpty()) {
        qDebug().noquote() << QStringLiteral("Panel %1 tooltip %2: %3")
                                  .arg(m_def.name, row.key, row.noteRow->buttons().front()->toolTip());
      }
      if (!m_shownRows.isEmpty()) {
        scheduleLogLayout(); // its buttons moved or came
      }
    }
    // The buttons the note made are there now.
    row.noteRow->setUnavailable(note.unavailable);
    if (row.noteRow->saysError() != row.saidError) {
      row.saidError = !row.saidError;
      emit tabsChanged(); // its tab is marked, or no more
    }
    break;
  case InputDef::Type::List:
  case InputDef::Type::CutTargets:
    break;
  }
  Q_UNUSED(state);
}

void CommandPanel::setActiveSelection(const QString& key) {
  m_active = key;
  for (const auto& row : m_rows) {
    if (row->select != nullptr) {
      row->select->setChecked(row->key == key);
      showSelectCaption(*row);
    }
  }
}

void CommandPanel::showSelectCaption(Row& row) {
  if (row.select == nullptr) {
    return;
  }
  // The input taking the picks says so in words, not only by the accent
  // (mitcad#3541, GitHub mitcad/Mitcad#1181): Selecting… with its count
  // or picks, or what an empty input stands for (mitcad#4892).
  const bool active = !m_active.isEmpty() && row.key == m_active;
  // Picks by name end in "…" where their room ends, the same room in
  // both states (they were cut at 220 px before).
  constexpr int kListedRoom = 220;
  // Its own text, which the button is sized for and shows while another
  // input takes the picks.
  const QString own = row.selectListed
                          ? row.select->fontMetrics().elidedText(row.selectCaption, Qt::ElideRight, kListedRoom)
                          : row.selectCaption;
  // While it takes the picks, its texts longest first; the button shows the
  // longest that fits the room it has for its own text (SelectionButton):
  // where Selecting… with the count in words does not fit (a Fillet set's
  // Edges beside its ▸ and ✕, a longer language), Selecting… with the
  // number, else Selecting… alone, else its own text.
  QStringList texts;
  if (!active) {
    texts << own;
  } else if (row.selectEmpty && !row.selectHasEmptyCaption) {
    texts << tr("Selecting…");
  } else {
    const QString frame = tr("Selecting… (%1)");
    QString caption = row.selectCaption;
    if (row.selectListed) {
      const int room = std::max(60, kListedRoom - row.select->fontMetrics().horizontalAdvance(frame.arg(QString())));
      caption = row.select->fontMetrics().elidedText(caption, Qt::ElideRight, room);
    }
    texts << frame.arg(caption);
    // The number alone; picks that are gone keep their words (their own
    // text is the last resort, not a Selecting… without them).
    const QString counted = frame.arg(row.selectCount);
    // When the frame does not fit, keep what an empty row stands for in sight.
    if (!row.selectMissing && !row.selectHasEmptyCaption) {
      if (row.selectCount > 0 && counted != texts.first()) {
        texts << counted;
      }
      texts << tr("Selecting…");
    } else if (row.selectHasEmptyCaption && m_def.compactSelectionRows) {
      // Beside its label the row has no room for both: that it takes the
      // picks comes first there (mitcad#6089, Extrude's Along; what it
      // stands for shows again when another input takes them).
      texts << tr("Selecting…");
    }
  }
  // The text as logged: the longest, whatever the room.
  const QString text = texts.first();
  const QStringList given = QStringList(texts) << own;
  const bool changed = row.selectTexts != given;
  if (changed) {
    row.selectTexts = given;
    if (auto* button = dynamic_cast<SelectionButton*>(row.select)) {
      button->setTexts(texts, own);
    } else {
      row.select->setText(text);
    }
    if (isVisible()) {
      scheduleLogLayout(); // whether the longer text is whole, for UI tests
    }
  }
  // Screen readers name it by its label and what it says, whole where the
  // button has less room (mitcad#7923: "Curves: Selecting… (1 selected)").
  const QString said = !active                                          ? row.selectCaption
                       : row.selectEmpty && !row.selectHasEmptyCaption ? tr("Selecting…")
                                                                        : tr("Selecting… (%1)").arg(row.selectCaption);
  row.select->setAccessibleName(labelledName(row.spokenLabel, said));
  // They hear the state as well as the checked button (accessibility, not
  // the colour alone).
  const QString description = active ? tr("Taking the picks from the view") : QString();
  if (row.select->accessibleDescription() != description) {
    row.select->setAccessibleDescription(description);
  }
  // For UI tests: the input whose button says it takes the picks, and its
  // text as it changes while it does.
  const QVariant was = row.select->property("selecting");
  const bool became = !was.isValid() || was.toBool() != active;
  if (became) {
    row.select->setProperty("selecting", active);
  }
  if (active && (changed || became)) {
    qDebug().noquote() << QStringLiteral("Panel %1 selecting %2: %3").arg(m_def.name, row.key, text);
  }
}

void CommandPanel::setInputError(const QString& key, const QString& message) {
  if (!message.isEmpty() && !tabbed()) {
    revealInput(key); // an error under a folded section's input in sight
  }
  const bool changed = m_notes[key].first != message;
  m_notes[key].first = message;
  if (Row* row = m_byKey.value(key)) {
    updateNote(*row);
  }
  if (changed && tabbed()) {
    emit tabsChanged(); // its tab is marked instead: the tab shown stays
  }
}

void CommandPanel::setValueHint(const QString& key, const QString& hint) {
  m_notes[key].second = hint;
  if (Row* row = m_byKey.value(key)) {
    updateNote(*row);
  }
}

void CommandPanel::setNoteTip(const QString& key, const QString& tip) {
  m_noteTips[key] = tip;
  if (Row* row = m_byKey.value(key)) {
    updateNote(*row);
  }
}

void CommandPanel::setPlaceholder(const QString& key, const QString& text) {
  Row* row = m_byKey.value(key);
  if (row == nullptr || row->edit == nullptr || row->edit->placeholderText() == text) {
    return;
  }
  row->edit->setPlaceholderText(text);
  // Whole beside its label or under it (mitcad#7516).
  row->field->updateGeometry();
  scheduleLogLayout();
  qDebug().noquote() << QStringLiteral("Panel %1 placeholder %2: %3").arg(m_def.name, key, text);
}

QWidget* CommandPanel::makeHeading(Row& row, const InputDef& input, const CommandState& state) {
  // A flat heading with its folding arrow, in sentence case as the
  // definition writes it, at 0.85, DemiBold, in the quiet text's color
  // (docs/ui-conventions.md, Typography; mitcad#2691), and while folded the
  // line of what its section holds after it.
  auto* line = new QWidget;
  line->setObjectName(QStringLiteral("heading_") + row.key);
  auto* box = new QHBoxLayout(line);
  box->setContentsMargins(0, 4, 0, 0);
  box->setSpacing(8);
  auto* button = new QToolButton;
  button->setObjectName(QStringLiteral("headingButton_") + row.key);
  button->setText(input.heading);
  button->setToolTip(tr("Shows or hides %1").arg(input.heading));
  button->setAccessibleName(input.heading);
  row.folded = input.headingFolded && input.headingFolded(state);
  // As the user left it the last time, where remembered.
  if (!input.headingRemember.isEmpty()) {
    const QSettings settings;
    const QString saved = QStringLiteral("panelSections/") + input.headingRemember;
    if (settings.contains(saved)) {
      row.folded = !settings.value(saved).toBool();
    }
  }
  button->setCheckable(true);
  button->setChecked(!row.folded);
  button->setAutoRaise(true);
  button->setArrowType(row.folded ? Qt::RightArrow : Qt::DownArrow);
  button->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  button->setIconSize(QSize(9, 9));
  button->setFocusPolicy(Qt::TabFocus);
  QFont font = headingSized(button->font());
  font.setWeight(QFont::DemiBold);
  button->setFont(font);
  setRoleStyleSheet(button, quietTextRole(),
                    QStringLiteral("QToolButton { color: %1; border: none; background: transparent; "
                                   "padding: 2px 0px; }"));
  auto* summary = new ElidedLine;
  summary->setObjectName(QStringLiteral("headingSummary_") + row.key);
  summary->setFont(headingSized(summary->font()));
  setRoleStyleSheet(summary, quietTextRole());
  summary->hide();
  // At the labels' left edge whether its line shows or not (a lone button
  // in the row would be laid out across it, its text centred).
  box->addWidget(button, 0, Qt::AlignLeft | Qt::AlignVCenter);
  box->addWidget(summary, 1, Qt::AlignVCenter);
  box->addStretch(0);
  row.heading = line;
  row.headingButton = button;
  row.headingSummary = summary;
  const QString key = row.key;
  connect(button, &QToolButton::toggled, this, [this, key](bool open) { setSectionOpen(key, open, true); });
  if (row.folded) {
    qDebug().noquote() << QStringLiteral("Panel %1 section %2 folded at the start").arg(m_def.name, input.heading);
  }
  return line;
}

void CommandPanel::setSectionOpen(const QString& key, bool open, bool byUser) {
  Row* row = m_byKey.value(key);
  if (row == nullptr || row->headingButton == nullptr || row->folded == !open) {
    return;
  }
  if (byUser && !row->input->headingRemember.isEmpty()) {
    QSettings().setValue(QStringLiteral("panelSections/") + row->input->headingRemember, open);
  }
  row->folded = !open;
  {
    const QSignalBlocker blocker(row->headingButton);
    row->headingButton->setChecked(open);
  }
  row->headingButton->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
  updateHeadingSummary(*row);
  qDebug().noquote() << QStringLiteral("Panel %1 section %2 %3")
                            .arg(m_def.name, row->input->heading,
                                 open ? QStringLiteral("shown") : QStringLiteral("folded"));
  if (m_lastState) {
    const CommandState state = *m_lastState; // refresh keeps a copy of its own
    refresh(state);
  }
  // The message's lines this section's line says, left out or shown again.
  if (saidLinesLeftOut(m_givenMessage) != m_messageText) {
    const QString given = m_givenMessage;
    setMessage(given, m_givenLevel);
  }
  scheduleLogLayout();
}

QString CommandPanel::saidLinesLeftOut(const QString& message) const {
  if (message.isEmpty() || Qt::mightBeRichText(message)) {
    return message;
  }
  QStringList kept;
  bool left = false;
  for (const QString& line : message.split(QLatin1Char('\n'))) {
    const bool said = std::any_of(m_rows.begin(), m_rows.end(), [this, &line](const std::unique_ptr<Row>& row) {
      return !tabbed() && row->headingButton != nullptr && row->folded && row->input->headingSays &&
             !row->summaryText.isEmpty() && row->input->headingSays(line);
    });
    const Row* row = said ? nullptr : rowSaying(line);
    if (said || (row != nullptr && rowOpen(*row))) {
      left = true;
    } else {
      kept << line;
    }
  }
  return left ? kept.join(QLatin1Char('\n')) : message;
}

const CommandPanel::Row* CommandPanel::rowSaying(const QString& line) const {
  if (line.isEmpty()) {
    return nullptr;
  }
  const auto found = std::find_if(m_rows.begin(), m_rows.end(), [&line](const std::unique_ptr<Row>& row) {
    return row->noteRow != nullptr && row->input->noteSaysMessage &&
           row->noteRow->notice().split(QLatin1Char('\n')).contains(line);
  });
  return found != m_rows.end() ? found->get() : nullptr;
}

void CommandPanel::followSayingRows() {
  if (!m_saidByRow.isEmpty() && rowSaying(m_saidByRow) == nullptr) {
    // Put right, or something else is wrong now: the next preview says.
    setMessage(QString(), NoticeLevel::Hint);
  } else if (saidLinesLeftOut(m_givenMessage) != m_messageText) {
    const QString given = m_givenMessage;
    setMessage(given, m_givenLevel);
  }
}

void CommandPanel::updateHeadingSummary(Row& row) {
  auto* line = static_cast<ElidedLine*>(row.headingSummary);
  if (line == nullptr) {
    return;
  }
  line->setFullText(row.summaryText);
  line->setVisible(!tabbed() && row.folded && !row.summaryText.isEmpty());
}

void CommandPanel::setHeadingSummary(const QString& key, const QString& text) {
  Row* row = m_byKey.value(key);
  if (row == nullptr || row->headingSummary == nullptr || row->summaryText == text) {
    return;
  }
  row->summaryText = text;
  updateHeadingSummary(*row);
  qDebug().noquote() << QStringLiteral("Panel %1 section %2 summary: %3").arg(m_def.name, row->input->heading, text);
  if (saidLinesLeftOut(m_givenMessage) != m_messageText) {
    const QString given = m_givenMessage;
    setMessage(given, m_givenLevel);
  }
}

bool CommandPanel::inFoldedSection(const Row& row) const {
  if (row.section.isEmpty() || tabbed()) {
    return false; // (the tabs take the folding's place)
  }
  const Row* head = m_byKey.value(row.section);
  return head != nullptr && head->folded;
}

void CommandPanel::revealInput(const QString& key) {
  const Row* row = m_byKey.value(key);
  if (row != nullptr && !row->list.isEmpty()) {
    row = m_byKey.value(row->list); // a list's row: its list's section
  }
  showTabOf(key);
  if (row != nullptr && inFoldedSection(*row)) {
    setSectionOpen(row->section, true);
  }
}

void CommandPanel::updateCutTip(Row& row) {
  if (row.edit == nullptr || row.input == nullptr || row.input->type != InputDef::Type::Value) {
    return;
  }
  const QString text = row.edit->text();
  // The text against the room the field shows it in, measured as the
  // field lays it out (its contents, text margins and the buttons at its
  // ends), not from a short value's width: an estimate missed
  // connector_clearance cut by a few pixels (mitcad#2691).
  const bool cut = !text.isEmpty() && row.edit->width() > 0 &&
                   row.edit->fontMetrics().horizontalAdvance(text) > fieldTextRoom(row.edit);
  // While it has the keyboard the field scrolls its text as it is typed.
  if (setFieldElided(row.edit, cut && !row.edit->hasFocus())) {
    qDebug().noquote() << QStringLiteral("Panel %1 field %2 %3")
                              .arg(m_def.name, row.key,
                                   row.edit->property("mitcadElided").toBool() ? QStringLiteral("ends in …")
                                                                               : QStringLiteral("whole"));
  }
  // Only over the field's own tooltip: a parameter's (mitcad#250) stays.
  const QString base = row.edit->property("mitcadTip").toString();
  const QString shownCut = row.edit->property("mitcadCutTip").toString();
  const QString current = row.edit->toolTip();
  if (current != base && (shownCut.isEmpty() || current != shownCut)) {
    return;
  }
  const QString tip = cut ? QStringLiteral("%1: %2").arg(text, base) : base;
  row.edit->setProperty("mitcadCutTip", cut ? tip : QString());
  if (current != tip) {
    row.edit->setToolTip(tip);
  }
}

namespace {

// A line edit's frame as QLineEdit draws it (its style sheet's too),
// without its text.
QStyleOptionFrame fieldFrameOption(const QLineEdit* edit) {
  QStyleOptionFrame option;
  option.initFrom(edit);
  option.rect = edit->rect();
  option.lineWidth = edit->hasFrame() ? edit->style()->pixelMetric(QStyle::PM_DefaultFrameWidth, &option, edit) : 0;
  option.midLineWidth = 0;
  option.state |= QStyle::State_Sunken;
  if (edit->isReadOnly()) {
    option.state |= QStyle::State_ReadOnly;
  }
  option.features = QStyleOptionFrame::None;
  return option;
}

// The rectangle a line edit shows its text in: its contents as the style
// lays them out (a style sheet's padding too), less its text margins and
// QLineEdit's own 2 px at each side, and before the buttons at its ends
// (fx, the step arrows).
QRect fieldTextRect(const QLineEdit* edit) {
  const QStyleOptionFrame option = fieldFrameOption(edit);
  const QRect contents = edit->style()->subElementRect(QStyle::SE_LineEditContents, &option, edit);
  const QMargins margins = edit->textMargins();
  constexpr int kOwnMargin = 2; // QLineEdit's horizontal margin round its text
  int left = contents.left() + margins.left() + kOwnMargin;
  int right = contents.right() - margins.right() - kOwnMargin;
  const int iconMargin = edit->style()->pixelMetric(QStyle::PM_LineEditIconMargin, nullptr, edit);
  for (const QWidget* child : edit->findChildren<QWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (child->isHidden() || child->isWindow() || !edit->rect().contains(child->geometry())) {
      continue;
    }
    if (child->geometry().center().x() > edit->width() / 2) {
      right = std::min(right, child->x() - iconMargin);
    } else {
      left = std::max(left, child->geometry().right() + 1 + iconMargin);
    }
  }
  return QRect(QPoint(left, contents.top() + margins.top()),
               QPoint(std::max(left, right), contents.bottom() - margins.bottom()));
}

} // namespace

int CommandPanel::fieldTextRoom(const QLineEdit* edit) { return std::max(0, fieldTextRect(edit).width()); }

bool CommandPanel::setFieldElided(QLineEdit* edit, bool on) {
  // Drawn by the panel while so (paintElidedField, from the field's Paint
  // in eventFilter): QLineEdit's own clipping and scroll offset decide on
  // macOS where its text ends, and a wider text margin still left half a
  // glyph before the mark (mitcad#2691). The field keeps its text.
  if (edit->property("mitcadElided").toBool() == on) {
    return false;
  }
  edit->setProperty("mitcadElided", on);
  edit->update();
  return true;
}

void CommandPanel::paintElidedField(QLineEdit* edit) {
  // The field's frame and fill as it draws them, then its text elided with
  // "…" after a whole glyph (QFontMetrics::elidedText) in its text
  // rectangle, in its font, colour and alignment; its buttons are widgets
  // of their own and draw themselves.
  QPainter painter(edit);
  QStyleOptionFrame option = fieldFrameOption(edit);
  if (edit->underMouse()) {
    option.state |= QStyle::State_MouseOver;
  }
  edit->style()->drawPrimitive(QStyle::PE_PanelLineEdit, &option, &painter, edit);
  const QRect area = fieldTextRect(edit);
  const QFontMetrics metrics = edit->fontMetrics();
  painter.setFont(edit->font());
  painter.setPen(edit->palette().color(edit->isEnabled() ? QPalette::Active : QPalette::Disabled, QPalette::Text));
  const Qt::Alignment horizontal = QStyle::visualAlignment(edit->layoutDirection(), edit->alignment()) &
                                   Qt::AlignHorizontal_Mask;
  painter.setClipRect(area);
  painter.drawText(area, (horizontal | Qt::AlignVCenter).toInt(),
                   metrics.elidedText(edit->text(), Qt::ElideRight, area.width()));
}

void CommandPanel::setAutoSource(const QString& key, const QString& source) {
  Row* row = m_byKey.value(key);
  if (row == nullptr || row->edit == nullptr || row->input == nullptr) {
    return;
  }
  if (setFieldTip(*row, source.isEmpty() ? fieldTooltip(*row->input) : source)) {
    qDebug().noquote() << QStringLiteral("Panel %1 auto source %2: %3").arg(m_def.name, key, source);
  }
}

bool CommandPanel::setFieldTip(Row& row, const QString& tip) {
  if (row.edit == nullptr || row.edit->property("mitcadTip").toString() == tip) {
    return false;
  }
  // The field's own tooltip now (mitcad#2813), which a text too long for
  // the field still puts its whole text before (updateCutTip, mitcad#2691).
  row.edit->setProperty("mitcadTip", tip);
  row.edit->setProperty("mitcadCutTip", QString());
  row.edit->setToolTip(tip);
  updateCutTip(row);
  return true;
}

void CommandPanel::updatePicksShown(Row& row, bool changed) {
  if (row.input->ordered || row.picks == nullptr || row.order == nullptr) {
    return; // an ordered input's list is its field, always shown
  }
  // An operation's target bodies follow their own state (mitcad#3545); their
  // list always has a row, the automatic scope while none is picked.
  const bool open = m_picksState.shown(row.input->targetScope);
  if (row.picksToggle != nullptr) {
    row.picksToggle->setText(open ? QStringLiteral("▾") : QStringLiteral("▸"));
  }
  const bool shown = row.order->count() > 0 && (open || row.missingShown);
  if (!shown) {
    row.pickHover->reset(); // closing the list takes the highlight away
  }
  if (row.picks->isHidden() == shown || (shown && changed)) {
    QStringList texts;
    for (int i = 0; i < row.order->count(); ++i) {
      texts << row.order->item(i)->text();
    }
    if (shown) {
      qDebug().noquote() << QStringLiteral("Panel %1 picks %2 shown: %3")
                                .arg(m_def.name, row.key, texts.join(QStringLiteral("; ")));
    } else if (!row.picks->isHidden()) {
      qDebug().noquote() << QStringLiteral("Panel %1 picks %2 hidden").arg(m_def.name, row.key);
    }
  }
  if (row.picks->isHidden() == shown) {
    row.picks->setVisible(shown);
    scheduleLogLayout();
  }
}

void CommandPanel::updateRemovePick(Row& row) {
  if (row.removePick == nullptr || row.order == nullptr) {
    return;
  }
  const QListWidgetItem* current = row.order->currentItem();
  // A pick's row: not the automatic scope of a target row (mitcad#3545).
  const bool live = current != nullptr && current->flags().testFlag(Qt::ItemIsSelectable);
  // Its own state, not its parent's (a panel disabled meanwhile).
  if (live == !row.removePick->testAttribute(Qt::WA_ForceDisabled)) {
    return;
  }
  row.removePick->setEnabled(live);
  qDebug().noquote() << QStringLiteral("Panel %1 pick %2 remove %3")
                            .arg(m_def.name, row.key, live ? QStringLiteral("enabled") : QStringLiteral("disabled"));
}

void CommandPanel::updateNote(Row& row) {
  const auto [errorText, hint] = m_notes.value(row.key);
  const bool error = !errorText.isEmpty();
  const QString text = error ? errorText : hint;
  // A long name in an error (an unknown parameter) breaks rather than
  // widening the panel (mitcad#198).
  const QString shown = breakableText(text);
  if (row.note->text() != shown) {
    row.note->setText(shown);
    if (!m_shownRows.isEmpty()) {
      scheduleLogFit();
    }
  }
  row.note->setToolTip(error ? QString() : m_noteTips.value(row.key));
  if (error) {
    setErrorStyleSheet(row.note);
  } else {
    setRoleStyleSheet(row.note, quietTextRole());
  }
  if (row.note->isHidden() != text.isEmpty()) {
    // The rows below move.
    row.note->setVisible(!text.isEmpty());
    if (!m_shownRows.isEmpty()) {
      scheduleLogLayout();
    }
  }
  if (row.edit != nullptr && chromeStyle() == ChromeStyle::Floating) {
    // The field's style sheet is the card's (styleLineEdit), with the error
    // border for the property.
    row.edit->setProperty("invalid", error);
    row.edit->style()->unpolish(row.edit);
    row.edit->style()->polish(row.edit);
  } else if (row.edit != nullptr) {
    setErrorStyleSheet(row.edit, error ? QStringLiteral("border: 1px solid %1;") : QString());
  }
  if (row.lines != nullptr && chromeStyle() == ChromeStyle::Floating) {
    row.lines->setProperty("invalid", error);
    row.lines->style()->unpolish(row.lines);
    row.lines->style()->polish(row.lines);
  } else if (row.lines != nullptr) {
    setErrorStyleSheet(row.lines, error ? QStringLiteral("border: 1px solid %1;") : QString());
  }
}

void CommandPanel::setMessage(const QString& given, NoticeLevel level) {
  m_givenMessage = given;
  m_givenLevel = level;
  // Not twice: a line a folded section's line says is left out
  // (mitcad#2691), or a note row (InputDef::noteSaysMessage), which is
  // brought into view as the box would be.
  const QString message = saidLinesLeftOut(given);
  const QString byRow = message.isEmpty() && rowSaying(given) != nullptr ? given : QString();
  const bool revealRow = !byRow.isEmpty() && byRow != m_saidByRow;
  m_saidByRow = byRow;
  // One presentation per level (mitcad#1040, docs/ui-conventions.md
  // "Messages and severity"): an error or a warning in a highlight box the
  // panel's width, in the level's fill, with its icon and word, kept until
  // the next message (a fixed value, another selection) replaces it; a
  // hint, progress and information as plain grey text.
  const bool boxed = isProblem(level) && !message.isEmpty();
  if (boxed) {
    // Both colours follow the palette (mitcad#1152: the fill was the old
    // theme's under the new theme's text after a theme switch).
    const QString format = QStringLiteral("QTextEdit { color: %1; background: %2; border-radius: 6px; "
                                          "padding: 5px 6px; }");
    if (level == NoticeLevel::Error) {
      setErrorStyleSheet(m_message, format, ColorRole::ErrorFill);
    } else {
      setWarningStyleSheet(m_message, format, ColorRole::WarningFill);
    }
  } else {
    setRoleStyleSheet(m_message, quietTextRole(),
                      QStringLiteral("QTextEdit { color: %1; background: transparent; }"));
  }
  if (message == m_messageText && level == m_messageLevel) {
    if (revealRow) {
      m_revealMessage = true;
      scheduleLogFit();
    }
    // The same error again, OK off for it, after rows shown above it moved
    // the box (mitcad#2118: Operation Cut showed the Affected components
    // list over it, which put the box below the page's view and left OK
    // off with no word of why in sight): brought into view again. The same
    // message where it was moves nothing (a page the user scrolled stays).
    if (boxed && level == NoticeLevel::Error && !m_revealMessage && !m_message->isHidden()) {
      if (m_message->mapTo(this, QPoint(0, 0)).y() != m_revealedMessageTop) {
        m_revealMessage = true;
        qDebug().noquote() << QStringLiteral("Panel %1 message moved: brought into view again").arg(m_def.name);
        scheduleLogFit();
      }
    }
    return;
  }
  // An error the panel no longer shows, for UI tests (mitcad#2474: a file
  // chosen with Choose File… takes away "Choose a point cloud file.").
  if (m_messageLevel == NoticeLevel::Error && !m_messageText.isEmpty() &&
      (level != NoticeLevel::Error || message.isEmpty())) {
    qDebug().noquote() << QStringLiteral("Panel %1 message: error gone: %2")
                              .arg(m_def.name, logname::text(m_messageText));
  }
  m_messageText = message;
  m_messageLevel = level;
  // A new error or warning is brought into the page's view once laid out
  // (revealMessage, from the fit timer below, mitcad#1884); a hint is not.
  m_revealMessage = boxed || revealRow;
  // The model's messages in the interface language (mitcad#1284), before
  // the box's markup goes round it: in the box the whole text matched no
  // template and an error stayed English after the translated word
  // (mitcad#1674).
  const QString shown = modelMessage(message);
  if (boxed) {
    // The icon, then the level's word and the message, lines kept.
    QString text = shown.toHtmlEscaped();
    text.replace(QLatin1Char('\n'), QStringLiteral("<br>"));
    m_message->setMessage(QStringLiteral("%1&nbsp;<b>%2:</b> %3").arg(noticeIconHtml(level), noticeLevelWord(level), text));
  } else {
    m_message->setMessage(shown);
  }
  m_message->setProperty("noticeLevel", noticeLevelName(level));
  // Where it is now, for the UI tests' hover (mitcad#1327).
  scheduleMovedCheck();
  // What the panel says in its box, for UI tests (mitcad#531: the model's
  // refusal of a preview shown on the panel; mitcad#1040: its level).
  if (level == NoticeLevel::Error && !message.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 error: %2").arg(m_def.name, logname::text(message));
  }
  if (boxed) {
    qDebug().noquote() << QStringLiteral("Panel %1 message box: %2: %3")
                              .arg(m_def.name, noticeLevelName(level), logname::text(message));
  } else if (level == NoticeLevel::Information && !message.isEmpty()) {
    // Information as plain text (mitcad#1914: what the panel points out
    // while it is open, such as a short tangent chain), for UI tests.
    QString logged = message;
    logged.replace(QLatin1Char('\n'), QStringLiteral(" | "));
    qDebug().noquote() << QStringLiteral("Panel %1 message: information: %2")
                              .arg(m_def.name, logname::text(logged));
  } else if (level == NoticeLevel::Hint && !message.isEmpty()) {
    // A hint as plain grey text, no box, no icon (mitcad#4890: a pick
    // still to be made), for UI tests.
    QString logged = message;
    logged.replace(QLatin1Char('\n'), QStringLiteral(" | "));
    qDebug().noquote() << QStringLiteral("Panel %1 message: hint: %2").arg(m_def.name, logname::text(logged));
  }
  scheduleLogFit();
}

void CommandPanel::setMessageAction(const QString& text, const QString& tooltip) {
  if (text == m_messageActionText && m_messageAction->toolTip() == tooltip) {
    return;
  }
  m_messageActionText = text;
  // A component's own ampersands are no mnemonics.
  QString shown = text;
  shown.replace(QLatin1Char('&'), QStringLiteral("&&"));
  m_messageAction->setText(shown);
  m_messageAction->setToolTip(tooltip);
  m_messageAction->setVisible(!text.isEmpty());
  qDebug().noquote() << (text.isEmpty() ? QStringLiteral("Panel %1 message action hidden").arg(m_def.name)
                                        : QStringLiteral("Panel %1 message action: %2").arg(m_def.name, logname::text(text)));
  // Where it is now, and the rows it moved, for the UI tests.
  scheduleLogLayout();
}

bool CommandPanel::setPickPrompt(const QString& prompt) {
  if (m_pickPrompt == nullptr) {
    return false;
  }
  // In the interface language, as the messages are (mitcad#1284).
  const QString shown = modelMessage(prompt);
  if (shown == m_pickPrompt->text() && m_pickPrompt->isHidden() == shown.isEmpty()) {
    return true;
  }
  m_pickPrompt->setText(shown);
  m_pickPrompt->setVisible(!shown.isEmpty());
  qDebug().noquote() << (shown.isEmpty() ? QStringLiteral("Panel %1 prompt cleared").arg(m_def.name)
                                         : QStringLiteral("Panel %1 prompt: %2").arg(m_def.name, logname::text(shown)));
  // The rows it moved, and its own place, for the UI tests.
  scheduleLogLayout();
  return true;
}

void CommandPanel::scheduleLogFit() {
  if (m_fitTimer == nullptr) {
    m_fitTimer = new QTimer(this);
    m_fitTimer->setSingleShot(true);
    m_fitTimer->setInterval(50);
    connect(m_fitTimer, &QTimer::timeout, this, [this] {
      revealMessage();
      logFit();
    });
    TestSync::watch(m_fitTimer);
  }
  m_fitTimer->start();
}

void CommandPanel::settleLayout() const {
  // Each pass delivers the layout requests posted before it; those they
  // post, a level up (a choice's icon lines in their row's box, in the
  // form, in the panel: mitcad#2990), wait for the next pass. Read after
  // one pass, Gear's icon lines were laid out for a new width while their
  // row still had the height of the old one ("kind icons (2 of 14 cut)",
  // settled a moment later).
  for (int pass = 0; pass < 4; ++pass) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
  }
  // The scroll area the panel is in resizes the panel to the width the
  // page will have at once, but shows or hides its scroll bar, which
  // changes the page's width, one event later (Qt queues it). Read in
  // between, as a busy event loop can (mitcad#1456), the panel was 276 px
  // wide in a page still 262 px, the bar just no longer needed after the
  // floating card grew for an error. Delivered first, the widths logged are
  // the settled ones: the panel as wide as its page.
  QWidget* page = parentWidget();
  if (auto* area = page != nullptr ? qobject_cast<QScrollArea*>(page->parentWidget()) : nullptr) {
    QCoreApplication::sendPostedEvents(area, QEvent::MetaCall);
  }
}

void CommandPanel::logFit() const {
  settleLayout(); // for every user; the rest only makes the places
  if (!uiPlacesLogged()) {
    return;
  }
  // What the page shows of the panel: the scroll area's viewport.
  const QWidget* page = parentWidget() != nullptr ? parentWidget() : this;
  QString shown = QStringLiteral("hidden");
  if (!m_message->isHidden()) {
    shown = QStringLiteral("%1x%2").arg(m_message->width()).arg(m_message->height());
    const QScrollBar* bar = m_message->verticalScrollBar();
    if (bar != nullptr && bar->maximum() > 0) {
      // How far down its text it shows, in pixels: 0 with its first line
      // in sight at the top (mitcad#1430).
      shown += QStringLiteral(" scrolling, at %1 of %2").arg(bar->value()).arg(bar->maximum());
    }
  }
  qDebug().noquote() << QStringLiteral("Panel %1 message %2, panel width %3 of %4")
                            .arg(m_def.name, shown)
                            .arg(width())
                            .arg(page->width());
  // A message that changed its height moved the rows: their new places.
  const int messageHeight = m_message->isHidden() ? 0 : m_message->height();
  if (messageHeight != m_loggedMessageHeight) {
    logLayout();
  }
}

void CommandPanel::revealMessage() {
  // A panel higher than its page (mitcad#1884: Flange with a Corners row in
  // a Docked window of 1280 x 800) showed a new refusal under its rows,
  // below the page's view: unseen unless the user scrolled, and its places
  // painted only once the pointer could reach it. The page now scrolls just
  // far enough to show the box (and the button under it) whole, in every
  // layout (the Docked dock and the Floating card both put the panel in a
  // scroll area). The message comes with the preview's result, once the
  // typing paused; the field that has the keyboard stays in view all the
  // same, so the text being typed and its caret never leave the user's
  // sight. What that leaves out of view follows when the keyboard leaves
  // the field (the focus change connected in the constructor).
  if (!m_revealMessage || !isVisible()) {
    return; // while hidden, kept for showEvent
  }
  // Not while a mouse button is down: a press on another field of the panel
  // (its Start's select button) moves the keyboard there, and a scroll
  // before the release took the button away from under the pointer, so the
  // click did nothing (the field before it stayed active). The page scrolls
  // once the button is let go.
  if (QApplication::mouseButtons() != Qt::NoButton) {
    TestSync::singleShot(50, this, [this] { revealMessage(); });
    return;
  }
  auto* area = parentWidget() != nullptr ? qobject_cast<QScrollArea*>(parentWidget()->parentWidget()) : nullptr;
  // The note row that says it in the box's place (InputDef::noteSaysMessage).
  const Row* saying = rowSaying(m_saidByRow);
  const QWidget* box = saying != nullptr ? saying->field : m_message;
  if (area == nullptr || area->widget() != this || box->isHidden()) {
    m_revealMessage = false;
    m_revealedMessageTop = m_message->mapTo(this, QPoint(0, 0)).y();
    return;
  }
  settleLayout();
  QScrollBar* bar = area->verticalScrollBar();
  const int view = area->viewport()->height();
  if (view <= 0) {
    return;
  }
  // In the panel's coordinates; the page shows [value, value + view).
  QRect wanted(box->mapTo(this, QPoint(0, 0)), box->size());
  if (saying == nullptr && m_messageAction->isVisibleTo(this)) {
    wanted |= QRect(m_messageAction->mapTo(this, QPoint(0, 0)), m_messageAction->size());
  }
  constexpr int kRoom = 6; // a little of the panel round it
  const int was = bar->value();
  int value = was;
  if (wanted.bottom() + 1 + kRoom > value + view) {
    value = wanted.bottom() + 1 + kRoom - view;
  }
  if (wanted.top() - kRoom < value) {
    value = wanted.top() - kRoom; // higher than the page: from its first line
  }
  bool held = false;
  // Only a field the user is typing in holds the page (mitcad#2118): a
  // choice, a button or a list with the keyboard, or a text field that got
  // the keyboard when the panel opened (an edited Extrude's Offset at the
  // top) while the change came from a choice (Operation Cut), kept an error
  // under a list of cut targets out of view while OK was off for it. The
  // text typed last holds it until a choice, a check or a pick follows.
  const QWidget* focused = QApplication::focusWidget();
  if (m_typed && focused != nullptr && focused != m_message && isAncestorOf(focused) && focused->isVisible() &&
      takesTypedText(focused)) {
    const QRect field(focused->mapTo(this, QPoint(0, 0)), focused->size());
    // A field in sight now; one scrolled away is not being watched.
    if (field.bottom() >= was && field.top() < was + view) {
      if (value > was) {
        const int most = std::max(was, field.top());
        if (value > most) {
          value = most;
          held = true;
        }
      } else if (value < was) {
        const int least = std::min(was, field.bottom() + 1 - view);
        if (value < least) {
          value = least;
          held = true;
        }
      }
    }
  }
  value = std::clamp(value, bar->minimum(), bar->maximum());
  if (value != was) {
    bar->setValue(value); // MainWindow logs the places again
  }
  const bool whole = wanted.top() >= value && wanted.bottom() < value + view;
  m_revealMessage = held && !whole;
  m_revealedMessageTop = m_message->mapTo(this, QPoint(0, 0)).y();
  QString shown = QStringLiteral("in view");
  if (m_revealMessage) {
    shown = QStringLiteral("partly in view, the field typed in kept in view");
  } else if (!whole) {
    shown = QStringLiteral("in view from its first line");
  }
  qDebug().noquote() << QStringLiteral("Panel %1 %2 revealed: %3, scrolled %4 of %5")
                            .arg(m_def.name,
                                 saying != nullptr ? QStringLiteral("note %1").arg(saying->key) : QStringLiteral("message"),
                                 shown)
                            .arg(bar->value())
                            .arg(bar->maximum());
}

void CommandPanel::setResult(const QString& text) {
  Inspection result;
  result.text = text;
  setInspection(result);
}

void CommandPanel::setInspection(const Inspection& result) {
  // The text all the same: the panel's state for live MCP (shownState).
  m_result->setText(result.text);
  const bool rows = !result.values.empty() || !result.groups.empty();
  // The text's box while there are no rows and there is a text: a panel
  // with only Close (Measure, mitcad#1010) shows no empty box between its
  // picks and its actions, nor any other card (mitcad#5567: Place
  // Component's before a pick, whose view hint says what to do).
  const bool box = static_cast<bool>(m_def.inspect) && !rows && !result.text.isEmpty();
  if (m_result->isVisibleTo(this) != box) {
    m_result->setVisible(box);
    scheduleLogLayout();
  }
  if (!rows && m_resultRows->isEmpty()) {
    return;
  }
  m_resultRows->set(result);
  // The rows' places, and the section's under them, again.
  scheduleLogLayout();
}

void CommandPanel::setResultHighlighted(const QString& key) { m_resultRows->setHighlighted(key); }

void CommandPanel::setResultsChosen(const QStringList& keys) { m_resultRows->setChosen(keys); }

void CommandPanel::setInputHighlighted(const QString& key) {
  m_highlightedInput = key;
  placeInputBand();
}

void CommandPanel::placeInputBand() {
  const Row* row = m_highlightedInput.isEmpty() ? nullptr : m_byKey.value(m_highlightedInput, nullptr);
  QWidget* field = row != nullptr ? row->field : nullptr;
  QWidget* parent = field != nullptr ? field->parentWidget() : nullptr;
  // Only a row the panel shows: a folded section stays folded and the page
  // keeps its scroll position (a row scrolled out of view keeps its band
  // out of view with it).
  const bool shown = parent != nullptr && field->isVisible() && !inFoldedSection(*row);
  QString line;
  if (!shown) {
    if (m_inputBand) {
      m_inputBand->hide();
    }
    line = m_highlightedInput.isEmpty()
               ? QStringLiteral("Panel %1 input highlight none").arg(m_def.name)
               : QStringLiteral("Panel %1 input %2 highlighted, its row not shown").arg(m_def.name, m_highlightedInput);
  } else {
    // Across the row: its label and its field, where the two are side by
    // side or one under the other, a little beyond them.
    QRect area = field->geometry();
    if (row->label != nullptr && row->label->isVisible() && row->label->parentWidget() == parent) {
      area |= row->label->geometry();
    }
    area = area.adjusted(-4, -2, 4, 2) & parent->rect();
    if (!m_inputBand || m_inputBand->parentWidget() != parent) {
      if (m_inputBand) {
        m_inputBand->deleteLater();
      }
      m_inputBand = new InputHoverBand(parent);
    }
    m_inputBand->setGeometry(area);
    m_inputBand->lower(); // under the label and the field
    m_inputBand->show();
    line = QStringLiteral("Panel %1 input %2 highlighted").arg(m_def.name, m_highlightedInput);
  }
  // For UI tests: which row is drawn as hovered.
  if (line != m_loggedInputBand) {
    m_loggedInputBand = line;
    qDebug().noquote() << line;
  }
}

QString CommandPanel::okToolTip(bool okAgain) const {
  return okTooltip(m_def, okAgain);
}

void CommandPanel::editBecameNew() {
  // Its Shift + click on OK is a new one's from here (mitcad#7314).
  m_editing = false;
  m_ok->setToolTip(okToolTip(m_def.okAgain));
}

void CommandPanel::setOkEnabled(bool enabled) {
  m_ok->setEnabled(enabled || m_def.closeOnly);
  if (m_okThen != nullptr) {
    m_okThen->setEnabled(enabled);
  }
  if (m_okThenKeys != nullptr) {
    m_okThenKeys->setEnabled(enabled);
  }
}

void CommandPanel::setBusy(const QString& text) {
  const bool wasBusy = m_busy->busy();
  const qint64 ms = m_busy->busyMs();
  const bool wasShown = m_busy->shown();
  m_busy->setBusy(text);
  // For the UI tests (mitcad#1907): when work starts and when it ended
  // before the mark showed, with the panel's size, which the mark leaves
  // as it was (its own lines: the connection in the constructor).
  if (!wasBusy && !text.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 busy: %2, %3").arg(m_def.name, text, busySize());
  } else if (wasBusy && text.isEmpty() && !wasShown) {
    qDebug().noquote() << QStringLiteral("Panel %1 busy ended after %2 ms, mark not shown, %3")
                              .arg(m_def.name)
                              .arg(ms)
                              .arg(busySize());
  }
}

QString CommandPanel::busySize() const {
  return QStringLiteral("panel %1x%2, needs %3").arg(width()).arg(height()).arg(sizeHint().height());
}

QWidget* CommandPanel::takeButtons() {
  QWidget* buttons = m_buttonBox;
  m_buttonBox = nullptr;
  return buttons;
}

void CommandPanel::setPreviewReport(const QJsonObject& report) {
  // The whole report (mitcad#2118): a preview that failed before its cut's
  // targets were found says why on the list's line.
  for (const auto& row : m_rows) {
    if (row->targets != nullptr) { row->targets->setPreviewResult(report); }
  }
}

void CommandPanel::setPreviewComputing(bool computing) {
  for (const auto& row : m_rows) {
    if (row->targets != nullptr) { row->targets->setComputing(computing); }
  }
}

std::vector<const CommandPanel::Row*> CommandPanel::orderedRows() const {
  std::vector<const Row*> rows;
  for (const InputDef& input : m_def.inputs) {
    const Row* row = m_byKey.value(input.id);
    if (row == nullptr) {
      continue;
    }
    rows.push_back(row);
    if (input.type == InputDef::Type::List) {
      for (int i = 0; i < row->built; ++i) {
        for (const InputDef& child : input.children) {
          if (const Row* childRow = m_byKey.value(CommandState::rowKey(input.id, i, child.id))) {
            rows.push_back(childRow);
          }
        }
      }
    }
  }
  return rows;
}

bool CommandPanel::focusFirstValue() {
  const std::vector<const Row*> rows = orderedRows();
  // A value marked to take the keyboard first (mitcad#2098), else the
  // first visible one.
  for (const bool marked : {true, false}) {
    for (const Row* row : rows) {
      if (row->edit != nullptr && row->input->type == InputDef::Type::Value &&
          (!marked || row->input->keyboardFirst) && row->field->isVisibleTo(this)) {
        focusField(row->edit);
        // Given by the panel, not chosen (kPassesUntouchedFields); its first
        // typed key may open the value editor in the view (mitcad#4142).
        row->edit->setProperty(kAutoFocused, true);
        row->edit->setProperty(kGivenField, true);
        watchFieldKeys(this, row->edit, m_def.name, QStringLiteral("first value field (%1)").arg(row->input->id));
        return true;
      }
    }
  }
  return false;
}

bool CommandPanel::focusValue(const QString& key) {
  const Row* row = m_byKey.value(key);
  // A disabled field takes no keyboard (mitcad#3828): its section stays
  // as it is.
  if (row == nullptr || row->edit == nullptr || !row->edit->isEnabled()) {
    return false;
  }
  revealInput(key);
  if (!row->field->isVisibleTo(this)) {
    return false;
  }
  // Its typing stays in the panel (a value editor closed, mitcad#4142);
  // focusValueGiven marks it again.
  row->edit->setProperty(kGivenField, false);
  // Nor is it the first value's own hand-over any more, also where the
  // panel's window kept the mark while another window had the keys
  // (mitcad#6689).
  row->edit->setProperty(kAutoFocused, false);
  focusField(row->edit);
  watchFieldKeys(this, row->edit, m_def.name, QStringLiteral("value field %1").arg(key));
  return true;
}

bool CommandPanel::focusValueGiven(const QString& key) {
  if (!focusValue(key)) {
    return false;
  }
  if (const Row* row = m_byKey.value(key); row != nullptr && row->edit != nullptr) {
    row->edit->setProperty(kGivenField, true);
  }
  return true;
}

bool CommandPanel::keyboardGiven(const QString& key) const {
  const Row* row = m_byKey.value(key);
  return row != nullptr && row->edit != nullptr && row->edit->property(kAutoFocused).toBool();
}

void CommandPanel::setInputEditedInView(const QString& key, bool on) {
  const Row* row = m_byKey.value(key);
  QLabel* label = row != nullptr ? row->label : nullptr;
  if (label == nullptr || label->property("mitcadEditedInView").toBool() == on) {
    return;
  }
  label->setProperty("mitcadEditedInView", on);
  // The accent and an underline, not the colour alone (ui-conventions.md,
  // States: Edited in the 3D View); the weight as it is, so that the label
  // keeps its width and the row does not move.
  label->setStyleSheet(on ? QStringLiteral("color: %1; text-decoration: underline;").arg(accentColor().name())
                          : QString());
  if (on) {
    revealInput(key);
  }
  qDebug().noquote() << QStringLiteral("Panel %1 label %2 %3: %4")
                            .arg(m_def.name, key, on ? QStringLiteral("highlighted") : QStringLiteral("unhighlighted"),
                                 label->text());
}

void CommandPanel::logLayout() const {
  if (!uiPlacesLogged()) {
    settleLayout(); // as layoutLines does
    return;
  }
  const QStringList lines = layoutLines();
  m_loggedMessageHeight = m_message->isHidden() ? 0 : m_message->height();
  m_loggedLines = lines;
  for (const QString& line : lines) {
    qDebug().noquote() << line;
  }
}

void CommandPanel::scheduleMovedCheck() {
  if (m_movedTimer == nullptr) {
    m_movedTimer = new QTimer(this);
    m_movedTimer->setSingleShot(true);
    m_movedTimer->setInterval(50);
    // Where the inputs are now, when it is not what was logged last
    // (mitcad#528): a place logged before the layout settled (a tile's
    // picture read, the dock or the window laid out again) would else stay
    // the last one, and a test would click where the input was.
    connect(m_movedTimer, &QTimer::timeout, this, [this] {
      if (!m_loggedLines.isEmpty() && isVisible() && layoutLines() != m_loggedLines) {
        logLayout();
      }
    });
    TestSync::watch(m_movedTimer);
  }
  m_movedTimer->start();
}

void CommandPanel::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  // The panel and every widget it is in, up to the window: a move or a
  // resize of any of them moves the inputs (mitcad#528).
  for (QWidget* widget = this; widget != nullptr; widget = widget->parentWidget()) {
    widget->installEventFilter(this);
  }
  scheduleMovedCheck();
  if (m_revealMessage) {
    scheduleLogFit(); // a problem shown while hidden, in view once laid out (mitcad#1884)
  }
}

QPoint CommandPanel::placeOf(const QWidget* widget) {
  return GlassCard::mapToHost(widget, placeArea(widget).center());
}

QRect CommandPanel::placeArea(const QWidget* widget) {
  QRect area = widget->rect();
  if (const auto* edit = qobject_cast<const QLineEdit*>(widget)) {
    // The middle of where the text is typed: not on the field's trailing
    // buttons (the fx of a value, mitcad#656: a narrow distance field
    // beside its reference had its middle on it).
    // (A field's mark only while shown, mitcad#980.)
    const QList<QAction*> buttons = edit->actions();
    const int trailing =
        22 * static_cast<int>(std::count_if(buttons.begin(), buttons.end(), [](const QAction* button) {
          return button->isVisible();
        }));
    area.setWidth(std::max(8, area.width() - trailing));
  }
  return area;
}

const QWidget* CommandPanel::placedWidget(const Row& row) {
  return row.select != nullptr  ? static_cast<QWidget*>(row.select)
         : row.edit != nullptr  ? static_cast<QWidget*>(row.edit)
         : row.lines != nullptr ? static_cast<QWidget*>(row.lines)
         : row.combo != nullptr && !(row.keyboardChoice && row.combo->count() == 0) // hidden while empty
             ? static_cast<QWidget*>(row.combo)
         : row.table != nullptr ? static_cast<QWidget*>(row.table)
         : row.check != nullptr ? static_cast<QWidget*>(row.check)
         : row.add != nullptr   ? static_cast<QWidget*>(row.add)
                                : row.field;
}

const QWidget* CommandPanel::shownInput(const QString& key) const {
  // "key", or "key=value" for a choice's icon button (as logLayout logs them).
  QString rowKey = key;
  QString option;
  if (const qsizetype equals = key.indexOf(QLatin1Char('=')); equals >= 0) {
    rowKey = key.left(equals);
    option = key.mid(equals + 1);
  }
  const Row* row = m_byKey.value(rowKey, nullptr);
  if (row == nullptr || !isVisible() || !row->field->isVisibleTo(this)) {
    return nullptr;
  }
  settleLayout();
  const QWidget* widget = placedWidget(*row);
  if (!option.isEmpty()) {
    const QToolButton* button = row->choiceButtons.value(option, nullptr);
    if (button == nullptr || !button->isVisibleTo(this)) {
      return nullptr;
    }
    widget = button;
  }
  return widget;
}

std::optional<QPoint> CommandPanel::inputPlace(const QString& key) const {
  const QWidget* widget = shownInput(key);
  if (widget == nullptr) {
    return std::nullopt;
  }
  // Only a place the page shows (mitcad#3801): the middle of a control in
  // view as before, the middle of the part in view of one half scrolled
  // away, none for one scrolled out of the page's view. Its place there
  // lay on whatever is under the page (the timeline), which a click at it
  // reached instead of the input.
  const QRect area = placeArea(widget);
  const QRect shown = shownPart(widget, area);
  if (shown.isNull()) {
    return std::nullopt;
  }
  const QPoint middle = widget->mapToGlobal(area.center());
  return GlassCard::hostWindow(widget)->mapFromGlobal(shown.contains(middle) ? middle : shown.center());
}

QRect CommandPanel::inputShownRect(const QString& key) const {
  const QWidget* widget = shownInput(key);
  return widget != nullptr ? shownPart(widget, widget->rect()) : QRect();
}

QRect CommandPanel::okShownRect() const {
  return m_ok != nullptr ? shownPart(m_ok, m_ok->rect()) : QRect();
}

QRect CommandPanel::shownRect() const { return shownPart(this, rect()); }

bool CommandPanel::revealInputInView(const QString& key) {
  const QWidget* widget = shownInput(key);
  if (widget == nullptr) {
    return false;
  }
  constexpr int kRoom = 6; // a little of the panel round it, as revealMessage
  if (scrollIntoView(widget, kRoom)) {
    qDebug().noquote() << QStringLiteral("Panel %1 input %2 scrolled into view").arg(m_def.name, key);
  }
  return true;
}

QStringList CommandPanel::layoutLines() const {
  QStringList lines;
  // Rows made or shown just now are placed first, the page's scroll bar
  // shown or hidden (mitcad#1456).
  settleLayout();
  const auto position = [](const QWidget* widget) {
    const QPoint center = placeOf(widget);
    return QStringLiteral("%1,%2").arg(center.x()).arg(center.y());
  };
  // The prompt under the title while it shows (mitcad#3467): above the
  // inputs' places.
  if (m_pickPrompt != nullptr && m_pickPrompt->isVisibleTo(this)) {
    lines << QStringLiteral("Panel %1 prompt at %2").arg(m_def.name, position(m_pickPrompt));
  }
  for (const Row* row : orderedRows()) {
    const QWidget* widget = placedWidget(*row);
    const bool hidden = !row->field->isVisibleTo(this);
    lines << QStringLiteral("Panel %1 input %2 at %3%4")
                              .arg(m_def.name, row->key, position(widget),
                                   hidden ? QStringLiteral(" (hidden)") : QString());
    // A span's slider as it is drawn (mitcad#7238): its width and what of
    // it the marks take, in pixels.
    if (!hidden && row->slider != nullptr && row->input->sliderSpanFor) {
      int marked = 0;
      for (const QRect& mark : static_cast<const MarkedSlider*>(row->slider)->markRects()) {
        marked += mark.width();
      }
      lines << QStringLiteral("Panel %1 slider %2 at %3, %4 wide, %5 marked")
                   .arg(m_def.name, row->key, position(row->slider))
                   .arg(row->slider->width())
                   .arg(marked);
    }
    // The button taking the picks as it shows (mitcad#5732): whether the
    // accent covers it, read from what it draws, and the text it shows in
    // the room it has ("Panel <command> selecting <key>: <text>" names the
    // longest of its texts, whatever the room).
    if (!hidden && row->select != nullptr && !m_active.isEmpty() && row->key == m_active) {
      if (const auto* button = dynamic_cast<const SelectionButton*>(row->select)) {
        const QString miss = button->accentFillMiss(accentColor(palette()));
        lines << QStringLiteral("Panel %1 selecting %2 shows %3: %4")
                     .arg(m_def.name, row->key,
                          miss.isEmpty() ? QStringLiteral("the accent fill")
                                         : QStringLiteral("no accent fill (%1)").arg(miss),
                          button->text());
      }
    }
    if (!hidden) {
      // Each icon button of a choice (InputDef::choiceIcons).
      for (auto it = row->choiceButtons.cbegin(); it != row->choiceButtons.cend(); ++it) {
        if (!it.value()->isVisibleTo(this)) {
          continue; // not offered now (InputDef::choiceOffered)
        }
        lines << QStringLiteral("Panel %1 input %2=%3 at %4")
                                  .arg(m_def.name, row->key, it.key(), position(it.value()));
      }
      if (row->table != nullptr) {
        // Each row of a choice shown as rows of columns (mitcad#656), by
        // its value; the rows scrolled out of the list are not logged.
        // The list lays its rows out later by itself (a timer of the item
        // view): now, so that the rows have their places.
        // Before the list is shown its columns can still be 0 wide (an
        // empty item rect): a row's place is then the middle of the list's
        // width at the row's height (rows of one height, one per scroll
        // step).
        QTreeWidget* table = row->table;
        table->doItemsLayout();
        const QWidget* viewport = table->viewport();
        const int width = viewport->width() > 0 ? viewport->width() : table->width();
        const int height = viewport->height() > 0 ? viewport->height() : table->height() - table->header()->height();
        const int first = table->verticalScrollBar()->value();
        for (int i = 0; i < table->topLevelItemCount(); ++i) {
          const QTreeWidgetItem* item = table->topLevelItem(i);
          const QRect rect = table->visualItemRect(item);
          int y = rect.center().y();
          if (rect.height() <= 0) {
            const int step = std::max(table->sizeHintForRow(i), table->fontMetrics().height() + 4);
            y = (i - first) * step + step / 2;
          }
          if (y < 0 || y >= height) {
            continue;
          }
          const QPoint center = GlassCard::mapToHost(viewport, QPoint(width / 2, y));
          lines << QStringLiteral("Panel %1 input %2=%3 at %4,%5")
                       .arg(m_def.name, row->key, item->data(0, Qt::UserRole).toString())
                       .arg(center.x())
                       .arg(center.y());
        }
      }
      if (row->targets != nullptr) {
        // Affected components' rows and check boxes, where they are now
        // (the page scrolls to a message after the list logged them).
        lines << row->targets->places();
        // Select All and Select none (mitcad#4588): "Panel Extrude input
        // cut_scope.all at x,y" and "… cut_scope.none at x,y", also while
        // the page has them scrolled out of view (tests scroll them in).
        for (const auto& [button, word] : {std::pair{row->targets->selectAllButton(), QStringLiteral("all")},
                                           std::pair{row->targets->selectNoneButton(), QStringLiteral("none")}}) {
          if (button->isVisibleTo(this)) {
            lines << QStringLiteral("Panel %1 input %2.%3 at %4").arg(m_def.name, row->key, word, position(button));
          }
        }
      }
      // A selection's ✕ (mitcad#4552): "Panel Section Analysis input
      // plane.clear at x,y", for the UI tests that clear it with a click.
      if (row->clear != nullptr && row->clear->isVisibleTo(this)) {
        lines << QStringLiteral("Panel %1 input %2.clear at %3").arg(m_def.name, row->key, position(row->clear));
      }
      if (row->mark != nullptr && row->mark->isVisible()) {
        // A value field's mark (InputDef::markFor, mitcad#980): its button
        // in the field.
        for (const QToolButton* button : row->edit->findChildren<QToolButton*>()) {
          if (button->defaultAction() == row->mark && button->isVisibleTo(this)) {
            lines << QStringLiteral("Panel %1 mark %2 at %3").arg(m_def.name, row->key, position(button));
            break;
          }
        }
      }
      if (const ParameterField* stepping = row->edit != nullptr ? ParameterField::of(row->edit) : nullptr) {
        // A value field's step buttons (mitcad#2327): the up and the down
        // button at its right end.
        if (const QWidget* buttons = stepping->stepButtons(); buttons != nullptr && buttons->isVisibleTo(this)) {
          for (const bool up : {true, false}) {
            const QPoint at = GlassCard::mapToHost(buttons, ParameterField::stepButtonCentre(buttons, up));
            lines << QStringLiteral("Panel %1 step-%2 %3 at %4,%5")
                         .arg(m_def.name, up ? QStringLiteral("up") : QStringLiteral("down"), row->key)
                         .arg(at.x())
                         .arg(at.y());
          }
        }
      }
      if (row->picksToggle != nullptr) {
        // The button that opens and closes the lists of picks (mitcad#2064).
        lines << QStringLiteral("Panel %1 picks_%2 at %3").arg(m_def.name, row->key, position(row->picksToggle));
      }
      if (row->button != nullptr) {
        // The button beside a choice (InputDef::onButton).
        lines << QStringLiteral("Panel %1 button_%2 at %3")
                                  .arg(m_def.name, row->key, position(row->button));
      }
      if (row->noteRow != nullptr) {
        // A note row's buttons by their index (InputDef::onNoteAction).
        for (std::size_t i = 0; i < row->noteRow->buttons().size(); ++i) {
          lines << QStringLiteral("Panel %1 action %2.%3 at %4")
                       .arg(m_def.name, row->key)
                       .arg(i)
                       .arg(position(row->noteRow->buttons()[i]));
        }
        // The lines of its table (mitcad#6149).
        for (std::size_t i = 0; i < row->noteRow->table().lines.size(); ++i) {
          const QPoint line = row->noteRow->tableLineCenter(static_cast<int>(i));
          if (!line.isNull()) {
            const QPoint at = GlassCard::mapToHost(row->noteRow, line);
            lines << QStringLiteral("Panel %1 line %2.%3 at %4,%5")
                         .arg(m_def.name, row->key)
                         .arg(i)
                         .arg(at.x())
                         .arg(at.y());
          }
        }
        // Where its columns' decimal axes stand (mitcad#6998), one x where
        // the column's numbers share it.
        if (const NoteTable& noteTable = row->noteRow->table(); noteTable.decimalAxis) {
          QStringList axes;
          for (int column = 0; column < static_cast<int>(noteTable.columns.size()); ++column) {
            const std::vector<QPoint> numbers = row->noteRow->tableDecimalAxis(column);
            QStringList xs;
            for (const QPoint& number : numbers) {
              xs << QString::number(GlassCard::mapToHost(row->noteRow, number).x());
            }
            xs.removeDuplicates();
            axes << QStringLiteral("%1 x %2, %3 of %4 lines")
                        .arg(noteTable.columns.at(column),
                             xs.isEmpty() ? QStringLiteral("none") : xs.join(QLatin1Char(' ')),
                             QString::number(numbers.size()), QString::number(noteTable.lines.size()));
          }
          lines << QStringLiteral("Panel %1 decimal axis %2: %3")
                       .arg(m_def.name, row->key, axes.join(QStringLiteral("; ")));
        }
      }
    }
    if (row->order != nullptr && !hidden) {
      for (const char* button : {"up_", "down_"}) {
        if (const auto* move = findChild<QToolButton*>(QString::fromLatin1(button) + row->key)) {
          lines << QStringLiteral("Panel %1 %2%3 at %4")
                                    .arg(m_def.name, QString::fromLatin1(button), row->key,
                                         position(move));
        }
      }
    }
    if (row->rowsLayout != nullptr && !hidden) {
      if (row->add != nullptr) {
        lines << QStringLiteral("Panel %1 add %2 at %3")
                                  .arg(m_def.name, row->key, position(row->add));
      }
      for (std::size_t i = 0; i < row->removes.size(); ++i) {
        lines << QStringLiteral("Panel %1 remove %2.%3 at %4")
                                  .arg(m_def.name, row->key)
                                  .arg(i)
                                  .arg(position(row->removes[i]));
      }
      // How each row of a list of values is laid out at the panel's width
      // (mitcad#2421): "one line", "stacked" (each value on a line of its
      // own) or "under" (each field under its label).
      for (std::size_t i = 0; i < row->valueLines.size(); ++i) {
        lines << QStringLiteral("Panel %1 row %2.%3 %4")
                     .arg(m_def.name, row->key)
                     .arg(i)
                     .arg(QString::fromLatin1(ListLineLayout::arrangementName(row->valueLines[i]->arrangement())));
      }
    }
  }
  // The answer's rows (mitcad#1010), then the sections' own places
  // (addSection, mitcad#648).
  lines << m_resultRows->places();
  for (const auto& places : m_sectionPlaces) {
    lines << places();
  }
  lines << QStringLiteral("Panel %1 %2 at %3")
               .arg(m_def.name, m_def.closeOnly ? QStringLiteral("Close") : QStringLiteral("OK"), position(m_ok));
  if (m_cancel != nullptr) {
    // For a click with the system's own mouse (mitcad#2895).
    lines << QStringLiteral("Panel %1 Cancel at %2").arg(m_def.name, position(m_cancel));
  }
  if (m_okThen != nullptr) {
    // The third button (mitcad#7113), and whether it has a line of its own.
    lines << QStringLiteral("Panel %1 third button at %2, %3")
                 .arg(m_def.name, position(m_okThen),
                      m_wrapping->wrapped() ? QStringLiteral("on its own line") : QStringLiteral("on one line"));
  }
  // Wider than the page would cut its right side off (mitcad#198).
  const QWidget* page = parentWidget() != nullptr ? parentWidget() : this;
  lines << QStringLiteral("Panel %1 width %2 of %3").arg(m_def.name).arg(width()).arg(page->width());
  // Whether an input's label or a choice's text is cut at the panel's
  // width (mitcad#1010): "Panel Measure inputs: none clipped", or "Panel
  // Measure inputs clipped: filter label (95 of 70)".
  QStringList clipped;
  if (m_okThen != nullptr) {
    // Three buttons whole in their row and the row in its page (mitcad#7113).
    const QWidget* buttonRow = m_wrapping->parentWidget();
    const QWidget* under = buttonRow != nullptr ? buttonRow->parentWidget() : nullptr;
    for (const QPushButton* button : {static_cast<const QPushButton*>(m_ok), static_cast<const QPushButton*>(m_cancel),
                                      static_cast<const QPushButton*>(m_okThen)}) {
      const QSize needed = button->sizeHint();
      const bool within = m_wrapping->rect().contains(QRect(button->mapTo(m_wrapping, QPoint(0, 0)),
                                                              button->size())) &&
                          (under == nullptr || under->rect().contains(QRect(button->mapTo(under, QPoint(0, 0)),
                                                                            button->size())));
      if (button->width() < needed.width() || button->height() < needed.height() || !within) {
        clipped << QStringLiteral("%1 (%2x%3 of %4x%5%6)")
                       .arg(button->objectName())
                       .arg(button->width())
                       .arg(button->height())
                       .arg(needed.width())
                       .arg(needed.height())
                       .arg(within ? QString() : QStringLiteral(", past the row's edge"));
      }
    }
  }
  for (const Row* row : orderedRows()) {
    if (!row->field->isVisibleTo(this)) {
      continue;
    }
    for (const QWidget* widget : {static_cast<const QWidget*>(row->label), static_cast<const QWidget*>(row->title)}) {
      const auto* label = qobject_cast<const QLabel*>(widget);
      if (label != nullptr && label->isVisibleTo(this) && !label->wordWrap() && !label->text().isEmpty() &&
          label->width() < label->sizeHint().width()) {
        clipped << QStringLiteral("%1 label (%2 of %3)").arg(row->key).arg(label->sizeHint().width()).arg(label->width());
        break;
      }
    }
    if (row->combo != nullptr && row->combo->isVisibleTo(this)) {
      // The current text in the combo's text area, its icon before it.
      QStyleOptionComboBox option;
      option.initFrom(row->combo);
      option.editable = row->combo->isEditable();
      option.frame = row->combo->hasFrame();
      option.currentText = shownChoiceText(row->combo); // a picker's short label (mitcad#1108)
      option.currentIcon = row->combo->itemIcon(row->combo->currentIndex());
      option.iconSize = row->combo->iconSize();
      const int room =
          row->combo->style()->subControlRect(QStyle::CC_ComboBox, &option, QStyle::SC_ComboBoxEditField, row->combo).width();
      int needed = row->combo->fontMetrics().horizontalAdvance(option.currentText);
      if (!option.currentIcon.isNull()) {
        needed += option.iconSize.width() + 4;
      }
      if (room < needed) {
        clipped << QStringLiteral("%1 choice (%2 of %3)").arg(row->key).arg(needed).arg(room);
      }
      // Its text's height too (mitcad#2956): a drop-down lower than its
      // line and frame in its font.
      const int high = std::max(row->combo->minimumHeight(), row->combo->fontMetrics().height() + 2);
      if (row->combo->height() < high) {
        clipped << QStringLiteral("%1 choice height (%2 of %3)").arg(row->key).arg(high).arg(row->combo->height());
      }
    }
    // A selection button's text within its border (mitcad#2956, GitHub
    // mitcad/Mitcad#960: "1 selected" cut at Windows' text size 175 %).
    if (row->select != nullptr && row->select->isVisibleTo(this)) {
      const int high = row->select->fontMetrics().height() + 2;
      if (row->select->height() < high) {
        clipped << QStringLiteral("%1 selection height (%2 of %3)").arg(row->key).arg(high).arg(row->select->height());
      }
      // And in width: a Selecting… text it shows (mitcad#3541) whole. Its
      // own text is laid out as before the state existed, not checked here
      // (a row of several picks beside a long label may cut it).
      const auto* fitting = dynamic_cast<const SelectionButton*>(row->select);
      const int wide = fitting != nullptr && !fitting->showsOwn() ? fitting->neededWidth() : 0;
      if (row->select->width() < wide) {
        clipped << QStringLiteral("%1 selection (%2 of %3)").arg(row->key).arg(wide).arg(row->select->width());
      }
    }
    // A choice's icon buttons whole within their field and the panel
    // (mitcad#2990, GitHub mitcad/Mitcad#993: Gear's types past the
    // panel's right edge, cut off): "kind icons (7 of 14 cut)".
    if (!row->choiceButtons.isEmpty()) {
      int iconsShown = 0;
      int iconsCut = 0;
      const QRect fieldBox(row->field->mapTo(this, QPoint(0, 0)), row->field->size());
      for (const QToolButton* icon : std::as_const(row->choiceButtons)) {
        if (!icon->isVisibleTo(this)) {
          continue;
        }
        ++iconsShown;
        const QRect iconBox(icon->mapTo(this, QPoint(0, 0)), icon->size());
        if (!fieldBox.contains(iconBox) || !rect().contains(iconBox)) {
          ++iconsCut;
        }
      }
      if (iconsCut > 0) {
        clipped << QStringLiteral("%1 icons (%2 of %3 cut)").arg(row->key).arg(iconsCut).arg(iconsShown);
      }
    }
    // A list's columns inside it, and the list inside its row (mitcad#7196).
    if (const auto* fitted = dynamic_cast<const FittedColumnsTable*>(row->table);
        fitted != nullptr && fitted->isVisibleTo(this)) {
      const int past = fitted->columnsPastEdge() + std::max(0, fitted->width() - row->field->width());
      if (past > 0) {
        clipped << QStringLiteral("%1 columns (%2 past the edge)").arg(row->key).arg(past);
      }
    }
    // A note's buttons whole within its row, none over another (mitcad#7196).
    if (row->noteRow != nullptr && row->noteRow->isVisibleTo(this)) {
      const QRect fieldBox(row->field->mapTo(this, QPoint(0, 0)), row->field->size());
      QList<QRect> boxes;
      int cut = 0;
      for (const QPushButton* button : row->noteRow->buttons()) {
        if (!button->isVisibleTo(this)) {
          continue;
        }
        const QRect box(button->mapTo(this, QPoint(0, 0)), button->size());
        const bool over =
            std::any_of(boxes.cbegin(), boxes.cend(), [&box](const QRect& other) { return other.intersects(box); });
        if (over || !fieldBox.contains(box)) {
          ++cut;
        }
        boxes.append(box);
      }
      if (cut > 0) {
        clipped << QStringLiteral("%1 buttons (%2 of %3 cut)").arg(row->key).arg(cut).arg(boxes.size());
      }
    }
    // The field's box as high as what it holds needs: a form that gives a
    // row less cuts its controls at the box's bottom (mitcad#2956).
    if (const int high = row->field->minimumSizeHint().height(); row->form != nullptr && row->field->height() < high) {
      clipped << QStringLiteral("%1 field height (%2 of %3)").arg(row->key).arg(high).arg(row->field->height());
    }
    // A form's value field narrower than an ordinary value with its unit
    // needs beside its buttons (mitcad#2688, GitHub mitcad/Mitcad#784). Not
    // one with a field beside it on its line (InputDef::besidePrevious),
    // which shares the line.
    if (const auto* box = dynamic_cast<const ReadableFieldBox*>(row->field);
        box != nullptr && row->edit != nullptr && box->readableEdit() == row->edit && row->edit->isVisibleTo(this) &&
        row->field->findChild<QWidget*>(QStringLiteral("besideLine"), Qt::FindDirectChildrenOnly) == nullptr) {
      const int readable = box->readableWidth();
      if (row->edit->width() < readable) {
        clipped << QStringLiteral("%1 field (%2 of %3)").arg(row->key).arg(readable).arg(row->edit->width());
      }
    }
    // An empty field's placeholder, which says what empty means, whole
    // before the field's buttons (mitcad#7516).
    if (row->edit != nullptr && row->edit->isVisibleTo(this) && row->edit->text().isEmpty() &&
        !row->edit->placeholderText().isEmpty()) {
      const int needed = row->edit->fontMetrics().horizontalAdvance(row->edit->placeholderText());
      const int room = fieldTextRoom(row->edit);
      if (room < needed) {
        clipped << QStringLiteral("%1 placeholder (%2 of %3)").arg(row->key).arg(needed).arg(room);
      }
    }
    if (!row->list.isEmpty() && row->form == nullptr) {
      // A value in a list's line (mitcad#2421): its field narrower than a
      // short value needs beside its buttons, or its note (an error, a
      // value's hint) lower than its text.
      if (row->edit != nullptr && row->edit->isVisibleTo(this)) {
        const int readable = ListLineLayout::readableWidth(row->edit);
        if (row->edit->width() < readable) {
          clipped << QStringLiteral("%1 field (%2 of %3)").arg(row->key).arg(readable).arg(row->edit->width());
        }
      }
      if (row->note != nullptr && row->note->isVisibleTo(this) && !row->note->text().isEmpty()) {
        const int needed = row->note->heightForWidth(row->note->width());
        if (row->note->height() < needed) {
          clipped << QStringLiteral("%1 note (%2 of %3)").arg(row->key).arg(needed).arg(row->note->height());
        }
      }
    }
  }
  lines << (clipped.isEmpty() ? QStringLiteral("Panel %1 inputs: none clipped").arg(m_def.name)
                              : QStringLiteral("Panel %1 inputs clipped: %2")
                                    .arg(m_def.name, clipped.join(QStringLiteral(", "))));
  // The rows of the panel's form that do not fit beside their labels and
  // stand under them (mitcad#6089), each with the room its field asks for
  // and the room the form has for it beside the widest label of the others:
  // "Panel Extrude rows under their labels: profiles (175 of 172)", or
  // "none".
  int labelColumn = 0;
  std::vector<const Row*> wrapped;
  for (const Row* row : orderedRows()) {
    if (row->form != m_form || row->label == nullptr || row->title != nullptr || !row->field->isVisibleTo(this) ||
        !row->label->isVisibleTo(this)) {
      continue;
    }
    if (row->field->mapTo(this, QPoint(0, 0)).y() >=
        row->label->mapTo(this, QPoint(0, 0)).y() + row->label->height()) {
      wrapped.push_back(row);
    } else {
      labelColumn = std::max(labelColumn, row->label->sizeHint().width());
    }
  }
  QStringList under;
  for (const Row* row : wrapped) {
    under << QStringLiteral("%1 (%2 of %3)")
                 .arg(row->key)
                 .arg(row->field->minimumSizeHint().width())
                 .arg(m_form->contentsRect().width() - labelColumn);
  }
  lines << QStringLiteral("Panel %1 rows under their labels: %2")
               .arg(m_def.name, under.isEmpty() ? QStringLiteral("none") : under.join(QStringLiteral(", ")));
  // The check boxes that show their labels beside them there (mitcad#6893),
  // each with its row's height and its own: "Panel Place Component check
  // boxes with their labels: flip (18 high, box 18)". Only while there are.
  QStringList boxes;
  for (const Row* row : orderedRows()) {
    if (row->labelBeside && row->field->isVisibleTo(this)) {
      boxes << QStringLiteral("%1 (%2 high, box %3)").arg(row->key).arg(row->field->height()).arg(row->check->height());
    }
  }
  if (!boxes.isEmpty()) {
    lines << QStringLiteral("Panel %1 check boxes with their labels: %2")
                 .arg(m_def.name, boxes.join(QStringLiteral(", ")));
  }
  // Where its message is, while it shows one (mitcad#1327: the pointer
  // over it paints the places its notices name).
  if (m_message != nullptr && m_message->isVisibleTo(this)) {
    lines << QStringLiteral("Panel %1 message at %2").arg(m_def.name, position(m_message));
  }
  // The button beside it while it offers something (mitcad#1634).
  if (m_messageAction != nullptr && m_messageAction->isVisibleTo(this)) {
    lines << QStringLiteral("Panel %1 message action %2 at %3")
                 .arg(m_def.name, m_messageActionText, position(m_messageAction));
  }
  // What a long panel's page shows of it: a place outside the view is
  // scrolled away, and a wheel over the bar scrolls it (UI tests in a low
  // window; MainWindow logs the places again when it scrolls).
  const auto* area = parentWidget() != nullptr
                         ? qobject_cast<const QAbstractScrollArea*>(parentWidget()->parentWidget())
                         : nullptr;
  if (area != nullptr && area->viewport() == parentWidget()) {
    const QPoint top = GlassCard::mapToHost(page, QPoint(0, 0));
    const QScrollBar* bar = area->verticalScrollBar();
    QString line = QStringLiteral("Panel %1 view y %2 to %3, scrolled %4 of %5")
                       .arg(m_def.name)
                       .arg(top.y())
                       .arg(top.y() + page->height())
                       .arg(bar->value())
                       .arg(bar->maximum());
    if (bar->isVisible()) {
      line += QStringLiteral(", bar at %1").arg(position(bar));
    }
    lines << line;
  }
  return lines;
}

bool CommandPanel::eventFilter(QObject* watched, QEvent* event) {
  // The wheel over a closed drop-down of a choice row (mitcad#3593): not
  // QComboBox's, which steps the choice and reports each step as chosen,
  // so that a zoom with the pointer passing over a floating card turned
  // Extrude's Extent from Distance to To Object and its arrow went with
  // it. It goes on to the panel or card under the field, as a picker's
  // does (mitcad#2924); the open list still scrolls. Not in the Windows UI
  // tests (MITCAD_TEST_WHEEL_CHOOSES=1, tools/ui-windows-lib.ps1): in
  // session 0 a drop-down's list closes as soon as it opens, and they
  // choose with the wheel over the closed field instead (0.83.0-rc1).
  static const bool wheelChooses = qEnvironmentVariableIntValue("MITCAD_TEST_WHEEL_CHOOSES") == 1;
  if (event->type() == QEvent::Wheel && !wheelChooses && qobject_cast<QComboBox*>(watched) != nullptr) {
    event->ignore();
    return true;
  }
  // A value field the panel or the session gave the keyboard (mitcad#4142):
  // its first key that types opens the value editor at the input's arrow or
  // ring in the 3D View, the key typed there (the session decides; a field
  // whose input has no handle shown types it itself). A key that passes the
  // untouched field (kPassesUntouchedFields) never reaches here as a
  // press. Any other key but a modifier, a click or leaving the field keeps
  // its typing in the panel from then on.
  if (auto* edit = qobject_cast<QLineEdit*>(watched); edit != nullptr && edit->property(kGivenField).toBool()) {
    if (event->type() == QEvent::KeyPress) {
      const auto* key = static_cast<const QKeyEvent*>(event);
      if (typesIntoValue(key) && !passesUntouchedField(edit, key)) {
        edit->setProperty(kGivenField, false); // the first key only
        const auto row = std::find_if(m_rows.begin(), m_rows.end(),
                                      [edit](const auto& each) { return each->edit == edit; });
        const auto call = CommandPresenter::actions().givenValueTyped;
        if (row != m_rows.end() && call && call((*row)->key, key->text())) {
          edit->setProperty(kAutoFocused, false);
          return true;
        }
      } else if (!modifierKey(key->key())) {
        edit->setProperty(kGivenField, false);
      }
    }
    const bool left = event->type() == QEvent::FocusOut &&
                      static_cast<const QFocusEvent*>(event)->reason() != Qt::PopupFocusReason &&
                      static_cast<const QFocusEvent*>(event)->reason() != Qt::ActiveWindowFocusReason;
    if (event->type() == QEvent::MouseButtonPress || left) {
      edit->setProperty(kGivenField, false);
    }
  }
  // A value field the panel gave the keyboard by itself (mitcad#3236): an
  // action's key marked kPassesUntouchedFields runs the action instead of
  // typing, until the field is typed into, clicked or left.
  if (auto* edit = qobject_cast<QLineEdit*>(watched); edit != nullptr && edit->property(kAutoFocused).toBool()) {
    if (event->type() == QEvent::ShortcutOverride &&
        passesUntouchedField(edit, static_cast<const QKeyEvent*>(event))) {
      event->ignore();
      return true;
    }
    // Left for good: not for a popup or another window over it, after which
    // it has the keyboard again as it was. A drop-down gives its open list
    // the keyboard itself, with a reason that does not tell of the popup
    // (mitcad#6689): the widget that has it now does, which Qt sets before
    // it sends this event.
    bool left = event->type() == QEvent::FocusOut &&
                static_cast<const QFocusEvent*>(event)->reason() != Qt::PopupFocusReason &&
                static_cast<const QFocusEvent*>(event)->reason() != Qt::ActiveWindowFocusReason;
    if (left) {
      const QWidget* now = QApplication::focusWidget();
      left = now == nullptr || now->window()->windowType() != Qt::Popup;
    }
    // Reached by the user's Tab or click: chosen, also when the keyboard it
    // was given never arrived (its window was not activated, mitcad#6689).
    bool chosen = false;
    if (event->type() == QEvent::FocusIn) {
      const Qt::FocusReason reason = static_cast<const QFocusEvent*>(event)->reason();
      chosen = reason == Qt::MouseFocusReason || reason == Qt::TabFocusReason || reason == Qt::BacktabFocusReason;
    }
    if (event->type() == QEvent::MouseButtonPress || left || chosen) {
      edit->setProperty(kAutoFocused, false);
    }
  }
  if (event->type() == QEvent::Paint) {
    // A value field too narrow for its text ends it in "…" while it does
    // not have the keyboard (mitcad#2691): the field paints itself, its
    // text stopping short of the mark, then the mark.
    auto* edit = qobject_cast<QLineEdit*>(watched);
    if (edit != nullptr && edit->property("mitcadElided").toBool()) {
      paintElidedField(edit);
      return true;
    }
  }
  if ((event->type() == QEvent::FocusIn || event->type() == QEvent::FocusOut) &&
      qobject_cast<QLineEdit*>(watched) != nullptr) {
    // The whole text while it is typed in, the "…" again once left.
    for (const auto& row : m_rows) {
      if (row->edit == watched) {
        if (event->type() == QEvent::FocusIn) {
          setFieldElided(row->edit, false);
        } else {
          QTimer::singleShot(0, row->edit, [this, edit = QPointer<QLineEdit>(row->edit)] {
            for (const auto& shown : m_rows) {
              if (!edit.isNull() && shown->edit == edit.data()) {
                updateCutTip(*shown);
                break;
              }
            }
          });
        }
        break;
      }
    }
  }
  // Whether Shift is held with the release that clicks OK (CommandDef::
  // okAgain, mitcad#2670), from the event itself: posted test input
  // leaves the application's modifier state as it was.
  if (watched == m_ok &&
      (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonRelease)) {
    const auto* mouse = static_cast<const QMouseEvent*>(event);
    m_okShift = m_ok->isEnabled() && mouse->button() == Qt::LeftButton &&
                mouse->modifiers().testFlag(Qt::ShiftModifier);
  }
  switch (event->type()) {
  case QEvent::Move:
  case QEvent::Resize:
  case QEvent::Show:
  case QEvent::Hide:
    // The panel, a row's field or a widget the panel is in moved: its
    // inputs' places again once it settles, when they changed (mitcad#528).
    if (watched->isWidgetType()) {
      scheduleMovedCheck();
    }
    // The row of a value arrow the pointer is on keeps its band under it
    // (mitcad#3833).
    // Once the rows settle: a row made again deletes its widgets meanwhile.
    if (!m_highlightedInput.isEmpty() && watched->isWidgetType() && !m_inputBandQueued) {
      m_inputBandQueued = true;
      QTimer::singleShot(0, this, [this] {
        m_inputBandQueued = false;
        placeInputBand();
      });
    }
    if (event->type() == QEvent::Resize && qobject_cast<QLineEdit*>(watched) != nullptr) {
      // A value field's text ends in "…" and is whole in its tooltip while
      // it is too narrow for it (mitcad#2691): measured once the field has
      // placed its buttons, which it does after this filter sees the resize.
      QTimer::singleShot(0, watched, [this, edit = QPointer<QObject>(watched)] {
        for (const auto& row : m_rows) {
          if (!edit.isNull() && row->edit == edit.data()) {
            updateCutTip(*row);
            break;
          }
        }
      });
    }
    break;
  default:
    break;
  }
  if ((event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) &&
      qobject_cast<QPlainTextEdit*>(watched) != nullptr) {
    // A box of several lines (mitcad#2029): Enter is its own, a new line,
    // not the window's OK; Ctrl+Enter is OK (not Finish Sketch).
    const auto* key = static_cast<const QKeyEvent*>(event);
    const bool enter = key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter;
    const Qt::KeyboardModifiers held = key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
    if (enter && (held == Qt::NoModifier || held == Qt::ShiftModifier || held == Qt::ControlModifier) &&
        event->type() == QEvent::ShortcutOverride) {
      event->accept();
      return true;
    }
    if (enter && held == Qt::ShiftModifier) {
      // A plain line break, as Enter gives (the box's own is a line
      // separator).
      static_cast<QPlainTextEdit*>(watched)->insertPlainText(QStringLiteral("\n"));
      return true;
    }
    if (enter && held == Qt::ControlModifier) {
      qDebug().noquote() << QStringLiteral("Panel %1: Ctrl+Enter in a text box is OK").arg(m_def.name);
      // After the key, not inside the box's own event: OK may end the panel.
      QTimer::singleShot(0, this, [this] { emit accepted(); });
      return true;
    }
  }
  if ((event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) && watched->isWidgetType()) {
    // A grid's field (InputDef::gridRows): a table's keys, not the panel's
    // OK. Up and Down go to the row above or below in the same column,
    // Enter to the row below, adding a row at the last one (a point typed
    // after another); in an empty last row Enter is OK. A parameter list
    // open in the field keeps its keys.
    const Row* cell = nullptr;
    for (const auto& row : m_rows) {
      if (row->edit == watched && !row->list.isEmpty()) {
        cell = row.get();
        break;
      }
    }
    const Row* owner = cell != nullptr ? m_byKey.value(cell->list) : nullptr;
    const auto* key = static_cast<const QKeyEvent*>(event);
    const bool enter = key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter;
    const bool up = key->key() == Qt::Key_Up;
    // Enter in an empty last row is the panel's OK: the points typed, the
    // table done.
    bool emptyLast = owner != nullptr && cell->index + 1 == owner->built;
    if (emptyLast) {
      for (const InputDef& child : owner->input->children) {
        const Row* other = m_byKey.value(CommandState::rowKey(cell->list, cell->index, child.id));
        emptyLast = emptyLast && (other == nullptr || other->edit == nullptr || other->edit->text().trimmed().isEmpty());
      }
    }
    if (owner != nullptr && owner->input->gridRows && (enter || up || key->key() == Qt::Key_Down) &&
        !(enter && emptyLast) &&
        (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::NoModifier) {
      if (event->type() == QEvent::ShortcutOverride) {
        event->accept();
        return true;
      }
      const QString list = cell->list;
      // Up and Down keep the column; Enter starts the next row at its
      // first field (X, Z, the next point).
      const QString column = enter && !owner->input->children.empty() ? owner->input->children.front().id
                                                                      : cell->input->id;
      const int to = cell->index + (up ? -1 : 1);
      const auto focusCell = [this, list, column, to] {
        const Row* target = m_byKey.value(CommandState::rowKey(list, to, column));
        if (target != nullptr && target->edit != nullptr) {
          target->edit->setFocus(Qt::TabFocusReason);
          target->edit->selectAll();
        }
      };
      if (to >= 0 && to < owner->built) {
        focusCell();
      } else if (enter && to == owner->built) {
        emit rowAdded(list);
        // The new row's fields once the panel has built them.
        QTimer::singleShot(0, this, focusCell);
      }
      return true;
    }
  }
  if (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) {
    // A list's keys for its rows (InputDef::withRowKeys, mitcad#7196): the
    // note row's action, when its button can be clicked now.
    for (const auto& row : m_rows) {
      if (row->table == nullptr || row->table != watched || row->input->rowKeys.isEmpty()) {
        continue;
      }
      const auto* key = static_cast<const QKeyEvent*>(event);
      const Qt::KeyboardModifiers held = key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
      const int pressed = QKeyCombination(held, static_cast<Qt::Key>(key->key())).toCombined();
      for (const auto& [combination, action] : row->input->rowKeys) {
        if (combination != pressed) {
          continue;
        }
        event->accept();
        if (event->type() == QEvent::ShortcutOverride) {
          return true;
        }
        const Row* note = m_byKey.value(row->input->rowKeysNote);
        if (note != nullptr && note->noteRow != nullptr && note->noteRow->isVisibleTo(this) && action >= 0 &&
            static_cast<std::size_t>(action) < note->noteRow->buttons().size() &&
            note->noteRow->buttons()[static_cast<std::size_t>(action)]->isEnabled()) {
          const QString noteKey = note->key;
          emit noteActionClicked(noteKey, action);
        }
        return true;
      }
      break;
    }
  }
  if (event->type() == QEvent::KeyPress && watched->isWidgetType()) {
    // Tab and Shift+Tab step through the panel's own fields (mitcad#1181);
    // with Ctrl, Alt or Cmd held the key is not ours.
    const auto* key = static_cast<const QKeyEvent*>(event);
    const Qt::KeyboardModifiers held =
        key->modifiers() & ~Qt::KeyboardModifiers(Qt::ShiftModifier | Qt::KeypadModifier);
    if ((key->key() == Qt::Key_Tab || key->key() == Qt::Key_Backtab) && held == Qt::NoModifier &&
        stepFocus(static_cast<QWidget*>(watched),
                  key->key() == Qt::Key_Backtab || key->modifiers().testFlag(Qt::ShiftModifier))) {
      return true;
    }
  }
  // A click in a field counts as the user giving it the keyboard, also when
  // it has it already (the panel put it there as it opened, mitcad#587).
  const bool pressed = event->type() == QEvent::MouseButtonPress;
  if (event->type() == QEvent::FocusIn || event->type() == QEvent::FocusOut || pressed) {
    for (const auto& row : m_rows) {
      if (row->edit == watched && row->input->type != InputDef::Type::Value) {
        continue; // a text field: only Tab (above)
      }
      if (row->edit == watched && event->type() == QEvent::FocusOut) {
        // Left, a long expression shows from its start again (mitcad#656);
        // a name picked from the view still goes where the cursor was. Not
        // for the field's own context menu (mitcad#756).
        const int caret = leaveValueField(row->edit, *static_cast<QFocusEvent*>(event));
        if (caret >= 0) {
          row->leftAt = caret;
        }
      }
      if (row->edit == watched && row->input->type == InputDef::Type::Value) {
        auto call = CommandPresenter::actions().valueFocused;
        if (call && (!pressed || row->edit->hasFocus())) {
          call(row->key, event->type() != QEvent::FocusOut);
        }
        break;
      }
    }
  }
  return QWidget::eventFilter(watched, event);
}

QWidget* CommandPanel::tabStop(const Row& row) {
  if (row.edit != nullptr) {
    return row.edit;
  }
  if (row.lines != nullptr) {
    return row.lines;
  }
  if (row.tile != nullptr) {
    return row.tile;
  }
  if (row.keyboardChoice && row.combo != nullptr) {
    return row.combo; // a drop-down chosen by the preference (mitcad#5705)
  }
  return row.table;
}

bool CommandPanel::stepFocus(QWidget* from, bool back) {
  // The fields in the panel's order, not in the window's focus chain: that
  // follows the order in which the widgets got their parents and were
  // moved between them: a field on the line of the row before it
  // (InputDef::besidePrevious: Hole's Distance 1 and Distance 2 beside
  // their references) is moved there with that row's own widgets after
  // both were made, and Tab from Distance 2 did not reach the fields under
  // it (mitcad#1181). A floating card that is a window of its own (the
  // macOS glass) has a chain of its own too.
  std::vector<std::pair<QWidget*, QString>> stops;
  qsizetype at = -1;
  // The feature's name in the title row, above every field (mitcad#6699).
  if (m_nameField != nullptr && (m_nameField == from || (m_nameField->isVisibleTo(this) && m_nameField->isEnabled()))) {
    if (m_nameField == from) {
      at = 0;
    }
    stops.emplace_back(m_nameField, QStringLiteral("name"));
  }
  bool tabPassed = false;
  for (const Row* row : orderedRows()) {
    // The panel's tab before the inputs on the tabs: the arrow keys go to
    // the other tabs from there (PanelTabRail).
    if (!tabPassed && !tabOf(*row).isEmpty()) {
      tabPassed = true;
      if (QWidget* tab = m_tabStop.data(); tab != nullptr && (tab == from || tab->isVisible())) {
        if (tab == from) {
          at = static_cast<qsizetype>(stops.size());
        }
        stops.emplace_back(tab, QStringLiteral("tab ") + m_tab);
      }
    }
    QWidget* stop = tabStop(*row);
    if (stop == nullptr) {
      continue;
    }
    const bool current = stop == from;
    if (!current && (!stop->isVisibleTo(this) || !stop->isEnabled() || !row->field->isVisibleTo(this))) {
      continue;
    }
    if (current) {
      at = static_cast<qsizetype>(stops.size());
    }
    stops.emplace_back(stop, row->key);
  }
  // The rows of an answer with row commands, under the fields
  // (mitcad#7579).
  if (m_resultRows != nullptr) {
    for (const ResultRows::TabStop& stop : m_resultRows->tabStops()) {
      if (stop.widget == from) {
        at = static_cast<qsizetype>(stops.size());
      }
      stops.emplace_back(stop.widget, stop.id);
    }
  }
  // The title row's Tabs and settings buttons after every field
  // (mitcad#6317): Tab from a field goes to the next field first.
  for (const QPointer<QToolButton>& each : m_headerStops) {
    QToolButton* button = each.data();
    if (button == nullptr || (button != from && (!button->isVisibleTo(this) || !button->isEnabled()))) {
      continue;
    }
    if (button == from) {
      at = static_cast<qsizetype>(stops.size());
    }
    stops.emplace_back(button, button->objectName().section(QLatin1Char('_'), -1)); // "commandHeader_settings"
  }
  if (at < 0 || stops.size() < 2) {
    return false;
  }
  const qsizetype count = static_cast<qsizetype>(stops.size());
  const auto& [next, nextKey] = stops[static_cast<std::size_t>((at + (back ? count - 1 : 1)) % count)];
  // In sight in a long panel, as Qt's own Tab scrolls to the field.
  for (QWidget* above = parentWidget(); above != nullptr; above = above->parentWidget()) {
    if (auto* area = qobject_cast<QScrollArea*>(above)) {
      area->ensureWidgetVisible(next);
      break;
    }
  }
  next->setFocus(back ? Qt::BacktabFocusReason : Qt::TabFocusReason);
  if (auto* edit = qobject_cast<QLineEdit*>(next)) {
    edit->selectAll(); // typed over, as a field Tab reaches
  }
  qDebug().noquote() << QStringLiteral("Panel %1 %2: %3 -> %4")
                            .arg(m_def.name, back ? QStringLiteral("Shift+Tab") : QStringLiteral("Tab"),
                                 stops[static_cast<std::size_t>(at)].second, nextKey);
  return true;
}

std::vector<CommandPresenter::TabStop> CommandPanel::tabStops() const {
  // stepFocus's fields in its order, the ones it skips marked as not shown.
  std::vector<TabStop> stops;
  for (const Row* row : orderedRows()) {
    const QWidget* stop = tabStop(*row);
    if (stop == nullptr) {
      continue;
    }
    TabStop each;
    each.key = row->key;
    each.shown = stop->isVisibleTo(this) && stop->isEnabled() && row->field->isVisibleTo(this);
    stops.push_back(each);
  }
  return stops;
}

bool CommandPanel::focusTabStop(const TabStop& stop, bool back) {
  const Row* row = m_byKey.value(stop.key);
  if (row == nullptr) {
    return false;
  }
  QWidget* widget = tabStop(*row);
  if (widget == nullptr || !widget->isEnabled() || !widget->isVisibleTo(this) || !row->field->isVisibleTo(this)) {
    return false;
  }
  const QString tab = back ? QStringLiteral("Shift+Tab") : QStringLiteral("Tab");
  if (row->edit != nullptr && row->input->type == InputDef::Type::Value) {
    // Given, as the first value field is as the panel opens (mitcad#4142):
    // its first typed key may open the value editor at its arrow or ring.
    if (!focusValueGiven(stop.key)) {
      return false;
    }
    qDebug().noquote() << QStringLiteral("Panel %1 %2 from the 3D View: %3").arg(m_def.name, tab, stop.key);
    return true;
  }
  // In sight in a long panel, as stepFocus scrolls to it.
  for (QWidget* above = parentWidget(); above != nullptr; above = above->parentWidget()) {
    if (auto* area = qobject_cast<QScrollArea*>(above)) {
      area->ensureWidgetVisible(widget);
      break;
    }
  }
  giveKeyboard(widget, back ? Qt::BacktabFocusReason : Qt::TabFocusReason);
  if (auto* edit = qobject_cast<QLineEdit*>(widget)) {
    edit->selectAll(); // typed over, as a field Tab reaches
  }
  qDebug().noquote() << QStringLiteral("Panel %1 %2 from the 3D View: %3").arg(m_def.name, tab, stop.key);
  return true;
}

bool CommandPanel::focusResultRows() {
  const std::vector<ResultRows::TabStop> stops =
      m_resultRows != nullptr ? m_resultRows->tabStops() : std::vector<ResultRows::TabStop>();
  if (stops.empty() || !m_resultRows->isVisibleTo(this)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Panel %1 Tab from the 3D View: %2").arg(m_def.name, stops.front().id);
  giveKeyboard(stops.front().widget, Qt::TabFocusReason);
  return true;
}

void CommandPanel::giveKeyboard(QWidget* widget, Qt::FocusReason reason) {
  // The panel's window may be one of its own sharing the main window's
  // keyboard (a floating card, a torn-off dock): it takes the keys, as a
  // value field's does (focusField, mitcad#2391).
  QWidget* window = widget->window();
  keyboardstop::give(widget); // a tile keeps it as that window becomes active (mitcad#7863)
  const QWidget* active = QApplication::activeWindow();
  if (active != nullptr && active != window && QApplication::activePopupWidget() == nullptr &&
      GlassCard::keyboardHost(active) == GlassCard::keyboardHost(window)) {
    window->activateWindow();
    TestInputTime::activated(window);
  }
  widget->setFocus(reason);
}

bool CommandPanel::insertIntoValue(const QString& key, const QString& text) {
  Row* row = m_byKey.value(key);
  if (row == nullptr || row->edit == nullptr || !row->field->isVisibleTo(this)) {
    return false;
  }
  // Back where it was: the cursor stays where the view's click left it.
  const int at = row->edit->hasFocus() ? -1 : row->leftAt;
  row->edit->setProperty(kAutoFocused, false); // the user's choice, as typing (mitcad#6689)
  row->edit->setFocus(Qt::OtherFocusReason);
  if (at >= 0) {
    row->edit->setCursorPosition(std::min(at, static_cast<int>(row->edit->text().size())));
  }
  row->edit->insert(text);
  const QString now = row->edit->text();
  qDebug().noquote() << QStringLiteral("Panel %1 input %2: inserted %3, now %4").arg(m_def.name, key, text, now);
  emit textEdited(key, now);
  return true;
}

// Make Default (D16, framework/PanelDefaults.hpp): the input's value as
// it is now kept as where the command's new features start; Back to
// Built-in Default forgets it. A value keeps its expression, one whose unit
// the design gives in the unit it is kept in (InputDef::toKept) and a length
// typed without a unit with the design's, so that it is the same in every
// design; a choice keeps its option id, a check "on" or "off". An input that
// remembers its last OK forgets that too, so the next panel shows the made
// default.
void CommandPanel::addDefaultActions(QMenu* menu, const QString& key) {
  const InputDef* input = nullptr;
  for (const InputDef& candidate : m_def.inputs) {
    if (candidate.id == key) {
      input = &candidate;
    }
  }
  if (input == nullptr) {
    return;
  }
  const QString command = m_def.id;
  const QString label = input->label;
  const InputDef::Type type = input->type;
  const bool remembered = input->remembered;
  const bool length = type == InputDef::Type::Value && input->valueKind == ValueKind::Length;
  const std::function<QString(const QString&, const CommandState&)> toKept = input->toKept;
  QAction* make = menu->addAction(tr("Make Default"));
  make->setObjectName(QStringLiteral("make_default_") + key);
  connect(make, &QAction::triggered, this, [this, command, key, label, type, remembered, length, toKept] {
    const Row* row = m_byKey.value(key);
    if (row == nullptr) {
      return;
    }
    QString text;
    if (type == InputDef::Type::Choice && row->combo != nullptr) {
      text = row->combo->currentData().toString();
    } else if (type == InputDef::Type::Choice && !row->choiceButtons.isEmpty()) {
      // A row of icon buttons (mitcad#4784): the pressed one's option.
      for (auto it = row->choiceButtons.cbegin(); it != row->choiceButtons.cend(); ++it) {
        if (it.value()->isChecked()) {
          text = it.key();
        }
      }
      if (text.isEmpty()) {
        return;
      }
    } else if (type == InputDef::Type::Check && row->check != nullptr) {
      text = rememberedCheckText(row->check->isChecked());
    } else if (row->edit != nullptr) {
      text = rememberedText(row->edit->text(), QString());
      if (toKept) {
        text = toKept(text, m_lastState ? *m_lastState : CommandState());
      } else if (length && m_lastState && m_lastState->text(key) == row->edit->text()) {
        text = lengthDefaultText(text, m_lastState->value(key), m_lengthUnit);
      }
    } else {
      return;
    }
    makeDefault(command, key, text);
    if (remembered) {
      QSettings().remove(rememberedValueKey(command, key));
    }
    qDebug().noquote() << (text.isEmpty() ? QStringLiteral("Make Default %1 %2: back to the built-in default")
                                                .arg(m_def.name, label)
                                          : QStringLiteral("Make Default %1 %2: %3").arg(m_def.name, label, text));
  });
  QAction* back = menu->addAction(tr("Back to Built-in Default"));
  back->setObjectName(QStringLiteral("built_in_default_") + key);
  back->setEnabled(!madeDefault(command, key).isEmpty());
  connect(back, &QAction::triggered, this, [this, command, key, label] {
    clearMadeDefault(command, key);
    qDebug().noquote() << QStringLiteral("Make Default %1 %2: back to the built-in default").arg(m_def.name, label);
  });
}

void CommandPanel::showDefaultMenu(const QString& key, const QPoint& global) {
  QMenu menu(this);
  addDefaultActions(&menu, key);
  execMenu(&menu, global);
}

} // namespace mitcad
