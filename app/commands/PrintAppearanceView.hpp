// SPDX-License-Identifier: MIT
#pragma once

// The Print Appearance card (mitcad#6169, app/COMMANDS.md "Print
// Appearance") without its window: the picks as whole bodies and faces, the
// model's setting and queries made from them (reference/printing.md, "Print
// appearances"), the answers in words and in the log's line, and the relief
// as the view draws it over the bodies (the Print Analysis overlay,
// PrintAnalysis.hpp). Plain Qt: the window's side (MainWindowPrintAppearance
// .cpp, MainWindowPrintAnalysis.cpp) and the unit tests share it.

#include <array>
#include <optional>
#include <utility>

#include <QColor>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/Selection.hpp"
#include "PrintAnalysis.hpp"

namespace mitcad {

// The depth offered before an appearance's own is known, mm.
constexpr double kDefaultPrintDepth = 0.3;
// The detail at first, mm.
constexpr double kDefaultPrintDetail = 0.4;
// Over so many triangles on one body slicers get slow.
constexpr qint64 kManyPrintTriangles = 2000000;
// The triangles the view shows at most, all bodies together: the relief is
// shown coarser than it prints above them.
constexpr int kShownPrintTriangles = 80000;

// A kind of faces that stay smooth while its box is checked: the model's
// name, the box's label and tooltip, and whether it is checked at first.
struct PrintSmoothKind {
  QString id;
  QString label;
  QString tooltip;
  bool checked = false;
};
QVector<PrintSmoothKind> printSmoothKinds();
// The box's label with how many of the picked faces are of the kind:
// "Holes (3)"; the label alone for none.
QString printSmoothLabel(const QString& label, int faces);

// The card's Faces are bodies and faces: a body stands for all its faces, a
// face picked while its body is there for one that is left out, and any
// other face for itself.
//
// The picks after a click: a body picked after faces of its own takes them
// in, and a face picked again at another place of its body goes, as a face
// clicked twice does.
Selection normalizedPrintPicks(const Selection& picks);
// Whether a face is left out of its whole body.
bool leftOutOfBody(const SelectionItem& item, const Selection& picks);

// What the picks take of one body: all its faces but `faces`, or only them.
struct PrintPick {
  QString body;
  bool whole = false;
  QStringList faces;
};
// In the order the bodies were picked.
QVector<PrintPick> printPicksOf(const Selection& picks);
// A body's stored setting (the `bodies` query's `print_appearance`) as
// picks.
Selection printPicksOfSetting(const QString& body, const QString& occurrence, const QJsonObject& setting);
// The picks in words: "Body1 without 1 face, 2 faces of Body2".
QString printPicksText(const Selection& picks, const QHash<QString, QString>& names);

// The card's values, one for all the picked bodies.
struct PrintAppearanceValues {
  double depth = kDefaultPrintDepth;   // mm
  double detail = kDefaultPrintDetail; // mm
  QStringList exclude;                 // the kinds' model names
};
// The `setting` of `set_print_appearance` for one body.
QJsonObject printAppearanceSetting(const PrintPick& pick, const PrintAppearanceValues& values);
// The commands that set `appearance` on what is picked of one body, as Edit
// Appearances sets it: on the body and on its faces in appearances of their
// own when all of it is picked, else on the picked faces. `body` is its row
// of the `bodies` query, `faces` its `faces` query's.
QJsonArray printAppearanceLookCommands(const PrintPick& pick, const QString& appearance, const QJsonObject& body,
                                       const QJsonArray& faces);
// The `print_appearance` queries, one for each body: `appearance` another
// than the faces have (empty: theirs), `folder` the design file's, and
// `triangles` how many the view shows in all (0: the numbers only).
QVector<QJsonObject> printAppearanceQueries(const QVector<PrintPick>& picks, const PrintAppearanceValues& values,
                                            const QString& appearance, const QString& folder, int triangles);
// The same queries asking whether the print can have that relief
// (mitcad#6519): made as an export makes it, without triangles for the view.
QVector<QJsonObject> printAppearanceChecks(const QVector<QJsonObject>& queries);

// The answers of all bodies together.
struct PrintAppearanceReport {
  // An appearance by its id (empty: a face without one) and name.
  struct Look {
    QString id;
    QString name;
    bool operator==(const Look& other) const { return id == other.id && name == other.name; }
  };
  int picked = 0;
  int relief = 0;
  int leftOut = 0;
  int curved = 0;
  int noImage = 0;
  int flat = 0;
  QHash<QString, int> kinds; // picked faces of each kind, checked or not
  QVector<Look> withoutImage;
  QVector<Look> flatImages;
  QVector<Look> looks; // every appearance of the picked faces
  std::optional<double> amount; // the deepest relief of their images, mm
  qint64 triangles = 0;         // printed, all bodies
  qint64 most = 0;              // of one body
};
PrintAppearanceReport printAppearanceReport(const QVector<QJsonObject>& answers);

// "About 125,000 triangles in the print".
QString printTrianglesText(const PrintAppearanceReport& report);
// Why so many are a problem and what helps; empty up to
// kManyPrintTriangles.
QString printTrianglesWarning(const PrintAppearanceReport& report);
// The picked faces of a shape that gets no relief; empty for none.
QString printCurvedText(const PrintAppearanceReport& report);
// The appearances of picked faces that have no height image, and those
// whose image is all of one brightness; empty for none.
QString printNoImageText(const PrintAppearanceReport& report);
// The log's words: "relief on 5 of 9 faces, 3 left out, 1 curved, 0 without
// an image, 0 flat; 124998 triangles; kinds holes 2, print_bed_face 1".
QString printAppearanceLog(const PrintAppearanceReport& report);

// What an inspection carries for the view (Inspection::printOverlay): the
// answers' meshes; empty when they have none.
QJsonObject printAppearanceOverlayJson(const QVector<QJsonObject>& answers);
// Adds such an object's triangles to the overlay: the faces with relief in
// their own colors, the picked faces that stay smooth in `smooth`, both
// shaded by the way they face so that the relief shows, and the legend.
// The faces not picked are left to the bodies.
void addPrintAppearanceOverlay(const QJsonObject& json, const QColor& smooth, PrintOverlay& overlay);

} // namespace mitcad
