// SPDX-License-Identifier: MIT
#pragma once

// The License filter's list and what each entry shows (mitcad#7929;
// app/command-notes/library-search.md): All first, then the licenses by
// name, No license last. Plain Qt Core, for the unit test part_picker_data.

#include <QString>
#include <QStringList>

namespace mitcad {

// The entry of the components without a license; an empty id is All.
QString noLicense();

// The list's ids: All, the licenses `known` in their order, any other that a
// component listed (`found`) has or that is chosen, by name, No license.
QStringList licenseChoices(const QStringList& known, const QStringList& found, const QString& chosen);

// Whether the entry `chosen` shows a component of `license`, "" none.
bool licenseShows(const QString& chosen, const QString& license);

} // namespace mitcad
