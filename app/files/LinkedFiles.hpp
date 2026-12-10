// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QString>

namespace mitcad {

// Linked designs (mitcad#1416, app/COMMANDS.md "Linked designs"): what the
// window reads from the model's words and paths, without the model.

// A component's refusal of an edit because it is linked from another file:
// the model's "<name> is linked from <path>; it changes only with that
// file", anywhere in an error message (after a command's own words too).
struct LinkedRefusal {
  QString component; // its name
  QString path;      // the link's path as the design saves it
  // The linked design's name (mitcad#3617): the component's own, or, for a
  // component of a design linked with its components ("<name> is part of
  // <design>, which is linked from <path>; …"), that design's.
  QString owner;
  // The name of that component of a design linked with its components
  // (mitcad#3894: the component Edit in Place makes active); empty for the
  // linked design itself.
  QString part;
  // The sentence the model adds after "…; it changes only with that file."
  // (mitcad#4005: "To move its parts in this design, select Flexible on
  // sub:1's row in the Browser …"), empty when none: the notice shows it.
  QString more;
};
std::optional<LinkedRefusal> linkedRefusal(const QString& message);

// The file a link's path names: a relative path from the folder of the
// design file `designFile`, cleaned (`..` taken out); empty for a relative
// path of a design without a file.
QString linkedFilePath(const QString& designFile, const QString& path);

// Whether two paths name the same file: their canonical paths when both
// exist (a link, a `..`, on Windows the case of the names), else their
// cleaned absolute paths.
bool sameFile(const QString& a, const QString& b);

} // namespace mitcad
