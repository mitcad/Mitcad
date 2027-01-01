// SPDX-License-Identifier: MIT
// How opaque the 3D view draws the bodies outside the active component
// (mitcad#8085, GitHub mitcad/Mitcad#2128;
// app/command-notes/inactive-opacity.md): Preferences' Global opacity for
// every inactive component, and a component's own Individual Opacity over
// it. A component's own holds for all its occurrences and not for the
// components nested in it, and is kept while the design is open: it is
// neither saved nor in Undo.
//
// Plain Qt Core, no view.
#pragma once

#include <algorithm>
#include <optional>

#include <QHash>
#include <QString>

namespace mitcad {

class InactiveOpacity {
public:
  // In percent; the default is the look inactive components always had.
  static constexpr int kMin = 5;
  static constexpr int kMax = 95;
  static constexpr int kDefault = 20;
  static int bounded(int percent) { return std::clamp(percent, kMin, kMax); }

  int global() const { return m_global; }
  // False when it was so already.
  bool setGlobal(int percent) {
    const int level = bounded(percent);
    if (level == m_global) {
      return false;
    }
    m_global = level;
    return true;
  }
  // The component's own, by its uid; none while it takes the global one.
  std::optional<int> individual(const QString& component) const {
    const auto own = m_individual.constFind(component);
    return own == m_individual.constEnd() ? std::nullopt : std::optional<int>(own.value());
  }
  // Sets or (nullopt) clears it; false when it was so already. One equal to
  // the global one is kept: it stays when the global one changes.
  bool setIndividual(const QString& component, std::optional<int> percent) {
    if (!percent) {
      return m_individual.remove(component) > 0;
    }
    const int level = bounded(*percent);
    if (individual(component) == level) {
      return false;
    }
    m_individual.insert(component, level);
    return true;
  }
  // Every component's own cleared (a closed design); false without one.
  bool clearIndividual() {
    if (m_individual.isEmpty()) {
      return false;
    }
    m_individual.clear();
    return true;
  }

  // Every component's own at once, as individuals() gave them (the assembly
  // shown again after Edit in Place); false when they were so already.
  const QHash<QString, int>& individuals() const { return m_individual; }
  bool setIndividuals(const QHash<QString, int>& levels) {
    if (levels == m_individual) {
      return false;
    }
    m_individual = levels;
    return true;
  }
  // What the component's bodies are drawn with while it is inactive, as the
  // transparency (0 to 1) presentations take: the one place that converts.
  double transparency(const QString& component) const {
    return (100 - individual(component).value_or(m_global)) / 100.0;
  }

private:
  int m_global = kDefault;
  QHash<QString, int> m_individual;
};

} // namespace mitcad
