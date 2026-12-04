// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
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

// The root's colour where every component is drawn in its own (mitcad#1876:
// the Browser's bars): the default orange the section caps and Component
// Colors give the root's bodies.
inline QColor rootComponentColor() { return viewColor(ColorRole::SectionCap, false); }

// The colour of a component's rows in the Browser (mitcad#1876): its
// timeline colour (componentColorIndex) on a light or a dark surface, the
// root's orange for the root; invalid for a component the snapshot does not
// have.
inline QColor componentRowColor(const QVector<DocumentSnapshot::Component>& components, const QString& uid,
                                bool dark = false) {
  if (uid == QLatin1String("C0") || (!components.isEmpty() && components.first().uid == uid)) {
    return rootComponentColor();
  }
  const int index = componentColorIndex(components, uid);
  return index >= 0 ? componentColor(index, dark) : QColor();
}

} // namespace mitcad
