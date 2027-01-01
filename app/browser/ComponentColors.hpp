// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QHash>
#include <QString>
#include <QVector>

#include "DocumentSnapshot.hpp"
#include "../framework/Theme.hpp"

namespace mitcad {

// The colours of the components as the timeline shows them (the band under
// each of a component's features); the root has none. Shared by the timeline,
// the viewer's section caps (mitcad#382), Component Colors and the Browser's
// bars (mitcad#1876): the component palette in effect (mitcad#1041,
// mitcad#3134: Preferences › Display › Component colors), so that they
// agree. `dark`: drawn on a dark surface (the chrome's palette, the view's
// background), which a pre-made accessible palette has lighter values for.
inline QColor componentColor(int index, bool dark = false) { return componentPaletteColor(index, dark); }

// The component whose colour a component takes: a variant (mitcad#2691,
// BrowserVariants.hpp: one component to the user) its family's first
// component, every other component itself. A colour chosen in the Browser
// (mitcad#3134) is stored with it.
inline QString componentColorOwner(const QVector<DocumentSnapshot::Component>& components, const QString& uid) {
  for (int i = 1; i < components.size(); ++i) {
    if (components[i].uid == uid) {
      return components[i].variantsOf.isEmpty() ? uid : components[i].variantsOf;
    }
  }
  return uid;
}

// The palette colour chosen for a component (mitcad#3134, its Browser
// menu's Color ▸; the `components` query's `color`), its family's for a
// variant: 0 to 7, or -1 while it takes the automatic one.
inline int componentChosenColor(const QVector<DocumentSnapshot::Component>& components, const QString& uid) {
  const QString own = componentColorOwner(components, uid);
  for (int i = 1; i < components.size(); ++i) {
    if (components[i].uid == own) {
      return components[i].color;
    }
  }
  return -1;
}

// A component's index into the palette: the colour chosen for it
// (componentChosenColor), else the automatic one, its position in the
// snapshot's components minus one (the root is first); -1 for the root or
// an unknown component. A variant takes its family's first component's,
// so that a family has one color everywhere.
inline int componentColorIndex(const QVector<DocumentSnapshot::Component>& components, const QString& uid) {
  const QString own = componentColorOwner(components, uid);
  for (int i = 1; i < components.size(); ++i) {
    if (components[i].uid == own) {
      return components[i].color >= 0 ? components[i].color : i - 1;
    }
  }
  return -1;
}

// componentColorIndex of every component but the root, by its uid, in one
// pass: for whoever asks for each body, row or cell (componentColorIndex
// searches the components each time). One that is not in it has none, -1.
inline QHash<QString, int> componentColorIndices(const QVector<DocumentSnapshot::Component>& components) {
  QHash<QString, int> indices;
  indices.reserve(components.size());
  for (int i = 1; i < components.size(); ++i) {
    indices.insert(components[i].uid, components[i].color >= 0 ? components[i].color : i - 1);
  }
  const QHash<QString, int> own = indices;
  for (int i = 1; i < components.size(); ++i) {
    if (!components[i].variantsOf.isEmpty()) {
      indices.insert(components[i].uid, own.value(components[i].variantsOf, -1));
    }
  }
  return indices;
}

// The root's colour where every component is drawn in its own (mitcad#1876:
// the Browser's bars): the default orange the section caps and Component
// Colors give the root's bodies.
inline QColor rootComponentColor() { return viewColor(ColorRole::SectionCap, false); }

// The colour of a component's rows in the Browser (mitcad#1876): its
// timeline colour (`index`, its componentColorIndex) on a light or a dark
// surface, the root's orange for the root; invalid for a component the
// snapshot does not have.
inline QColor componentRowColor(const QVector<DocumentSnapshot::Component>& components, const QString& uid, bool dark,
                                int index) {
  if (uid == QLatin1String("C0") || (!components.isEmpty() && components.first().uid == uid)) {
    return rootComponentColor();
  }
  return index >= 0 ? componentColor(index, dark) : QColor();
}
inline QColor componentRowColor(const QVector<DocumentSnapshot::Component>& components, const QString& uid,
                                bool dark = false) {
  return componentRowColor(components, uid, dark, componentColorIndex(components, uid));
}

// Component Colors' grouping (mitcad#5523, View › Component Colors): which
// bodies share a color. A view setting (`view/componentColorGrouping` by
// its id), never part of the design.
// - Component: every occurrence of a component in the component's color
//   (componentColorIndex), the default and the behaviour before the choice.
// - Occurrence: every occurrence of the body's owning component a color of
//   its own, by its place among all occurrences in the Browser's order
//   (depth first), so that two placements of one component differ.
// - TopLevelComponent: the color of the component of the root-level
//   occurrence the body sits under (componentColorIndex, so a color chosen
//   in the Browser holds); two placements of it share it.
// - TopLevelOccurrence: a color per root-level occurrence, by its place
//   among them.
// The root's own bodies keep the root's color (-1) in every grouping.
enum class ComponentColorGrouping { Component, Occurrence, TopLevelComponent, TopLevelOccurrence };

inline constexpr ComponentColorGrouping kComponentColorGroupings[] = {
    ComponentColorGrouping::Component, ComponentColorGrouping::Occurrence, ComponentColorGrouping::TopLevelComponent,
    ComponentColorGrouping::TopLevelOccurrence};

// The grouping's id in the settings and the log ("component", "occurrence",
// "top-level component", "top-level occurrence").
inline QString componentColorGroupingId(ComponentColorGrouping grouping) {
  switch (grouping) {
  case ComponentColorGrouping::Occurrence:
    return QStringLiteral("occurrence");
  case ComponentColorGrouping::TopLevelComponent:
    return QStringLiteral("top-level component");
  case ComponentColorGrouping::TopLevelOccurrence:
    return QStringLiteral("top-level occurrence");
  case ComponentColorGrouping::Component:
    break;
  }
  return QStringLiteral("component");
}

// The grouping an id names; Component for any other text (an older
// version's settings have none).
inline ComponentColorGrouping componentColorGroupingOf(const QString& id) {
  for (const ComponentColorGrouping grouping : kComponentColorGroupings) {
    if (componentColorGroupingId(grouping) == id) {
      return grouping;
    }
  }
  return ComponentColorGrouping::Component;
}

// The palette index of each shown body under a grouping (mitcad#5523), read
// once per display from the snapshot's components and occurrence tree.
class ComponentColorGroups {
public:
  ComponentColorGroups(const QVector<DocumentSnapshot::Component>& components,
                       const QVector<DocumentSnapshot::Occurrence>& occurrences, ComponentColorGrouping grouping)
      : m_indices(componentColorIndices(components)), m_grouping(grouping) {
    int place = 0;
    for (int i = 0; i < occurrences.size(); ++i) {
      const DocumentSnapshot::Occurrence& top = occurrences[i];
      const QString path = pathOf(top, QString());
      m_topComponent.insert(path, top.component);
      m_topPlace.insert(path, i);
      number(top, path, place);
    }
  }

  // The palette index (0 to 7, or -1 for the root's color) of a body of
  // `component` placed by the occurrence path `occurrence` (occurrence uids
  // from the root joined by '/', BodyDisplay::occurrence; empty in the
  // root). An occurrence the snapshot does not have keeps its component's
  // color.
  int index(const QString& component, const QString& occurrence) const {
    const int own = m_indices.value(component, -1);
    if (m_grouping == ComponentColorGrouping::Component || occurrence.isEmpty()) {
      return own;
    }
    const QString top = occurrence.section(QLatin1Char('/'), 0, 0);
    switch (m_grouping) {
    case ComponentColorGrouping::Occurrence: {
      const auto found = m_place.constFind(occurrence);
      return found != m_place.cend() ? cycled(found.value()) : own;
    }
    case ComponentColorGrouping::TopLevelComponent: {
      const auto found = m_topComponent.constFind(top);
      return found != m_topComponent.cend() ? m_indices.value(found.value(), -1) : own;
    }
    case ComponentColorGrouping::TopLevelOccurrence: {
      const auto found = m_topPlace.constFind(top);
      return found != m_topPlace.cend() ? cycled(found.value()) : own;
    }
    case ComponentColorGrouping::Component:
      break;
    }
    return own;
  }

private:
  static int cycled(int place) { return place % kComponentPaletteSize; }

  // An occurrence's path: the snapshot's, else its parent's and its uid.
  static QString pathOf(const DocumentSnapshot::Occurrence& occurrence, const QString& parent) {
    if (!occurrence.path.isEmpty()) {
      return occurrence.path;
    }
    return parent.isEmpty() ? occurrence.uid : parent + QLatin1Char('/') + occurrence.uid;
  }

  // Numbers an occurrence and those inside it, depth first, as the Browser
  // lists them.
  void number(const DocumentSnapshot::Occurrence& occurrence, const QString& path, int& place) {
    m_place.insert(path, place++);
    for (const DocumentSnapshot::Occurrence& child : occurrence.children) {
      number(child, pathOf(child, path), place);
    }
  }

  QHash<QString, int> m_indices;          // every component's index (componentColorIndices)
  ComponentColorGrouping m_grouping;
  QHash<QString, int> m_place;            // every occurrence's path: its place
  QHash<QString, QString> m_topComponent; // a root-level occurrence's uid: its component
  QHash<QString, int> m_topPlace;         // a root-level occurrence's uid: its place
};

} // namespace mitcad
