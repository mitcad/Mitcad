// SPDX-License-Identifier: MIT
// The plural forms of the model's message templates with a count (mitcad#3005,
// docs/translations.md "The model's messages"): a Rust message's
// {plural_count} as %n, so that each language gives its forms for the
// number. Generated, do not edit: `mitcad-translations messages --write`
// writes it with ModelMessageTemplates.cpp, and the ctest
// repo.model-messages fails while it differs from the sources.
#pragma once

#include <QCoreApplication>

namespace mitcad {

// Ends with nullptr.
inline const char* const kModelMessagePluralTemplates[] = {
    QT_TRANSLATE_N_NOOP("ModelMessage", "%1; %n edges the file no longer has left out"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%1; %n edges the file no longer has taken as the edges joining the others along their common face"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n bodies are not valid as the file has them: they came in as they are"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n constraints and dimensions of the block left out while it is edited here: a turned instance has no horizontal or vertical of its block; edit the block on its own to keep them"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n constraints and dimensions of the block left out: a turned instance has no horizontal or vertical of its block"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n constraints lost their geometry with the edit of the block"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n holes larger than the size to fill were left open"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n offsets are left out of the sketch"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n pieces of the mesh could not be oriented (a surface with one side only); left as they were"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n placed blocks do not match the shapes of their block (scaled, mirrored or changed after placing): each came in as a body where the file has it"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n sketch patterns are left out of the sketch"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "%n vertices were smoothed along sharp edges"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "A pattern: %n constraints follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "A pattern: %n dimensions follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "An offset: %n constraints follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "An offset: %n dimensions follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Combine needs meshes that do not cross themselves, and the target mesh does: %n pairs of its triangles cut through each other"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Combine needs meshes that do not cross themselves, and the tool mesh does: %n pairs of its triangles cut through each other"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Combine needs meshes that do not cross themselves, and tool mesh %1 does: %n pairs of its triangles cut through each other"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Cut %n meshes: a closed mesh enclosing %1 mm³ (triangles: %2)"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Decimated to %n triangles (from %1); the surface moved up to %2 mm"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Filled %n holes in the mesh"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Found %n regions of the mesh; planes: %1, cylinders: %2, free-form: %3"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Intersected %n meshes: a closed mesh enclosing %1 mm³ (triangles: %2)"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Joined %n meshes: a closed mesh enclosing %1 mm³ (triangles: %2)"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Merged %n meshes into one body (triangles: %1)"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Offset by %1 mm turns %n triangles over where the mesh curves tighter than that; a smaller distance works"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Redundant: %n constraints follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Redundant: %n dimensions follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Redundant: %n fixed entities follow from the others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Removed %n triangles at edges shared by more than two"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Removed %n triangles from the mesh"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Removed %n triangles lying on another"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Removed %n triangles without area"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Separated %n vertices where surfaces touched"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Shell by %1 mm turns %n triangles over where the mesh curves tighter than that; a smaller thickness works"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Smoothed %n vertices (passes: %1); moved up to %2 mm"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "The wall is open at %n rims"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Turned %n triangles to face the same way as their neighbors"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "Welded %n vertices to others"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "block %1 cannot be deleted: it has %n instances; explode or delete them first"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "its top follows %1's lower surface (%n slopes)"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "moves its %n bodies into %1 by a body transfer; the features that made them stay (%2)"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "moves its %n bodies into %1 with %2 features that made them"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n curves and points"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n dimensions"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n hatches"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n history records"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n layouts"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n pictures"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n point clouds"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n scan paths"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "not imported: %n texts"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "the best fit stopped after %n iterations before it settled; the mesh may lie a little off"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "the offset surface would cross itself: %n pairs of its triangles cut through each other (where the mesh's sides come closer than the distance); a smaller one works"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "the shell would cross itself: %n pairs of its triangles cut through each other (where the mesh's sides come closer than the thickness); a smaller one works"),
    QT_TRANSLATE_N_NOOP("ModelMessage", "this kind of annotation takes %n picks"),
    nullptr};

} // namespace mitcad
