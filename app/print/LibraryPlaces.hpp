// SPDX-License-Identifier: MIT
#pragma once

// The places a library's items live in, in words (mitcad#1135): the print
// managers', the CNC Libraries window's (mitcad#7226) and the pickers'.
// Plain Qt Core.

#include <QString>
#include <QStringList>

namespace mitcad {

// The place of the bundled material dataset's materials in the Material
// tool's search (mitcad#7235): `dataset`.
QString datasetPlace();
// A place as the UI names it, the same in the managers' groups, the
// pickers' tags and the menus that ask where (mitcad#1135): This design,
// This project, My library, Built-in; Material Dataset (mitcad#7235).
QString placeName(const QString& place);
// A place's group heading in the managers with its count: "This design (2)".
QString placeHeading(const QString& place, int count);
// The places New, Duplicate, Copy to and Import from Slicer can put an
// item in, in the lists' order: This design (with a design), This project
// (in a project), My library.
QStringList writablePlaces(bool hasDesign, bool inProject);
// Where New, Duplicate and Import from Slicer put an item unless the user
// chooses another (mitcad#1135): This design with a design, else My
// library.
QString defaultPlace(bool hasDesign);

} // namespace mitcad
