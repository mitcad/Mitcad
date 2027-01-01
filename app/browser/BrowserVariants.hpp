// SPDX-License-Identifier: MIT
#pragma once

#include <QString>
#include <QVector>

#include "DocumentSnapshot.hpp"

namespace mitcad {

// A component's variants in the Browser (mitcad#2691,
// docs/parameter-forms.md "Per-occurrence options"): a component inserted
// with options whose source keeps values per occurrence (a label's text)
// has a variant, a component of its own, for each other set of those
// values. To the user they are one component, so the Browser lists the
// occurrences of a family together under one row named after it, each
// occurrence named after the family with its number among the family's
// siblings and its own values after its name ("Cable box:2 — Label =
// Shelf A"), and every variant takes the family's color
// (ComponentColors.hpp). Plain Qt Core over a DocumentSnapshot.
namespace browser_variants {

// The per-occurrence values of a component as an occurrence's row shows
// them after its name: "Label = Shelf A, Slot = 2", the empty ones left
// out; empty for a component that keeps none.
QString valuesText(const DocumentSnapshot::Component& component);

// The name of a component's family of variants: the family's name, else
// its first component's; empty for a component without variants.
QString familyName(const DocumentSnapshot& snapshot, const DocumentSnapshot::Component& component);

// The number of each of `siblings` (the occurrences of one parent, in its
// order) within its component's family: 1, 2, 3 … in their order among
// the siblings of that family, whichever variant each places; 0 for an
// occurrence whose component has no variants.
QVector<int> familyNumbers(const DocumentSnapshot& snapshot, const QVector<DocumentSnapshot::Occurrence>& siblings);

// An occurrence's name as its row shows it: an occurrence of a variant
// that keeps the name MitCad gave it (its component's name and a number,
// "Cable box (Shelf A):1") is named after the family with its `number`
// there ("Cable box:2"); any other keeps its own name (a name the user
// gave, `number` 0).
QString shownName(const DocumentSnapshot& snapshot, const DocumentSnapshot::Occurrence& occurrence, int number);
// The same for the occurrence at `path` ("O1/O4"), numbered among its
// siblings as the Browser numbers it; empty when the path leads nowhere.
QString shownName(const DocumentSnapshot& snapshot, const QString& path);

// The name an occurrence's row shows: its shown name; under its family's
// row (`underFamily`) only what differs from the family's name, its number
// (":2"), while it is named after the family (the family's name is in the
// row above, the full name in the tooltip).
QString rowName(const DocumentSnapshot& snapshot, const DocumentSnapshot::Occurrence& occurrence, int number,
                bool underFamily);

// An occurrence row's text: its row's name (rowName), then its
// component's per-occurrence values after a dash ("Cable box:1 — Label =
// Shelf A"); under the family's row ":1 — Shelf A", a value of its own
// without its name when it has only one (":1 — Label = Shelf A, Slot = 2"
// with two); then the milestone of the linked design it shows, after a dot
// ("part:1 · Before fillets", mitcad#8118); the name alone without either.
QString rowText(const DocumentSnapshot& snapshot, const DocumentSnapshot::Occurrence& occurrence, int number = 0,
                bool underFamily = false);

// One entry among a group of sibling occurrences (those of one folder of
// their parent's, or those in none): one occurrence alone, or the
// occurrences of a component's variants under one row.
struct Entry {
  // The family's first component (`DocumentSnapshot::Component::variantsOf`);
  // empty for an occurrence alone.
  QString family;
  // The family's row's name; empty for an occurrence alone.
  QString name;
  // The occurrences' places in the group, in the group's order.
  QVector<int> occurrences;
};

// The entries of `group` in the Browser's order: a family two or more of
// whose occurrences are in the group gets one row, where the first of them
// is, with all of them under it; every other occurrence stands alone.
// A family's row's text: its name and how many of its occurrences are
// under it, "Cable box · 3", so that it reads as the family's row.
QString familyRowText(const Entry& entry);

QVector<Entry> entries(const DocumentSnapshot& snapshot, const QVector<const DocumentSnapshot::Occurrence*>& group);

} // namespace browser_variants
} // namespace mitcad
