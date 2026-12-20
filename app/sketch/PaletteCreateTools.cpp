// SPDX-License-Identifier: MIT
#include "PaletteCreateTools.hpp"

#include <algorithm>
#include <utility>
#include <vector>

#include <QSettings>

#include "../framework/MenuSort.hpp"

namespace mitcad::sketch {

const QStringList& paletteCreateDefaults() {
  static const QStringList defaults = {
      QStringLiteral("sketch.line"),    QStringLiteral("sketch.rectangle"), QStringLiteral("sketch.circle"),
      QStringLiteral("sketch.arc"),     QStringLiteral("sketch.polygon"),   QStringLiteral("sketch.slot"),
      QStringLiteral("sketch.spline"),  QStringLiteral("sketch.point"),     QStringLiteral("sketch.trim"),
      QStringLiteral("sketch.extend"),  QStringLiteral("sketch.offset"),    QStringLiteral("sketch.fillet"),
      QStringLiteral("sketch.mirror"),  QStringLiteral("sketch.dimension")};
  return defaults;
}

PaletteCreateChoice choosePaletteCreateTools(const QStringList& ribbon, const QStringList& pinned,
                                             const QHash<QString, int>& counts, int limit) {
  PaletteCreateChoice choice;
  const auto take = [&ribbon, &choice, limit](const QString& id) {
    if (static_cast<int>(choice.ids.size()) < limit && ribbon.contains(id) && !choice.ids.contains(id)) {
      choice.ids.append(id);
    }
  };
  for (const QString& id : pinned) {
    take(id);
  }
  // The counted tools, the most started first; a tie in the ribbon's order.
  QList<std::pair<int, qsizetype>> counted; // count, place in the ribbon
  for (qsizetype i = 0; i < ribbon.size(); ++i) {
    const int count = counts.value(ribbon[i], 0);
    if (count > 0) {
      counted.append({count, i});
    }
  }
  std::stable_sort(counted.begin(), counted.end(),
                   [](const std::pair<int, qsizetype>& a, const std::pair<int, qsizetype>& b) {
                     return a.first > b.first;
                   });
  choice.fromCounts = !counted.isEmpty();
  for (const std::pair<int, qsizetype>& entry : counted) {
    take(ribbon[entry.second]);
  }
  for (const QString& id : paletteCreateDefaults()) {
    take(id);
  }
  std::sort(choice.ids.begin(), choice.ids.end(),
            [&ribbon](const QString& a, const QString& b) { return ribbon.indexOf(a) < ribbon.indexOf(b); });
  return choice;
}

QString paletteToolCountsGroup() { return QStringLiteral("sketchToolCounts"); }

QHash<QString, int> paletteToolCounts() {
  QSettings settings;
  settings.beginGroup(paletteToolCountsGroup());
  QHash<QString, int> counts;
  for (const QString& id : settings.childKeys()) {
    bool ok = false;
    const int count = settings.value(id).toInt(&ok);
    if (ok && count > 0) {
      counts.insert(id, count);
    }
  }
  return counts;
}

void countPaletteTool(const QString& id) {
  QSettings settings;
  const QString key = paletteToolCountsGroup() + QLatin1Char('/') + id;
  settings.setValue(key, settings.value(key, 0).toInt() + 1);
}

QString paletteToolName(const QString& id) {
  const QString prefix = QStringLiteral("sketch.");
  return id.startsWith(prefix) ? id.mid(prefix.size()) : id;
}

QStringList PaletteToolPlan::ids() const {
  QStringList all;
  for (const PaletteSectionPlan& section : sections) {
    for (const PaletteButtonPlan& button : section.buttons) {
      all.append(button.id);
    }
  }
  return all;
}

PaletteToolPlan planPaletteTools(const QList<PaletteGroup>& groups, const QStringList& pinned,
                                 const QHash<QString, int>& counts, int limit) {
  PaletteToolPlan plan;
  QStringList ribbon;       // every command, in the layout's order
  QStringList candidates;   // those that can be quick tools, likewise
  QStringList own;          // the commands of the groups' own buttons
  QList<QList<PaletteButtonPlan>> fixed; // by group
  int fixedCount = 0;
  for (const PaletteGroup& group : groups) {
    QList<PaletteButtonPlan> buttons;
    for (const PaletteGroupEntry& entry : group.entries) {
      QStringList ids;
      for (const QString& id : entry.ids) {
        if (!id.isEmpty() && !ribbon.contains(id)) {
          ids.append(id);
          ribbon.append(id);
        }
      }
      if (ids.isEmpty()) {
        continue;
      }
      const bool marked = !entry.button.isEmpty() && ids.contains(entry.button);
      if (marked && ids.size() > 1 && !entry.family.isEmpty()) {
        // A family: its button and its variants. A variant is a quick tool
        // only when pinned (below).
        buttons.append({entry.family, entry.button, ids});
        own.append(ids);
        for (const QString& id : std::as_const(ids)) {
          if (pinned.contains(id)) {
            candidates.append(id);
          }
        }
      } else if (marked) {
        buttons.append({QString(), entry.button, {}});
        own.append(entry.button);
        for (const QString& id : std::as_const(ids)) {
          if (id != entry.button) {
            candidates.append(id);
          }
        }
      } else {
        candidates.append(ids);
      }
    }
    fixedCount += static_cast<int>(buttons.size());
    fixed.append(buttons);
  }
  // A pinned command that is a group's own button needs no other.
  QStringList quickPinned;
  for (const QString& id : pinned) {
    if (!own.contains(id) || candidates.contains(id)) {
      quickPinned.append(id);
    }
  }
  plan.quick = choosePaletteCreateTools(candidates, quickPinned, counts, std::max(0, limit - fixedCount));
  const auto place = [&ribbon](const PaletteButtonPlan& button) {
    return ribbon.indexOf(button.variants.isEmpty() ? button.id : button.variants.constFirst());
  };
  QStringList placed; // the quick tools placed: each in the first group that has it
  for (qsizetype g = 0; g < groups.size(); ++g) {
    PaletteSectionPlan section;
    section.group = groups[g].group;
    section.buttons = fixed[g];
    for (const PaletteGroupEntry& entry : groups[g].entries) {
      for (const QString& id : entry.ids) {
        if (plan.quick.ids.contains(id) && !placed.contains(id)) {
          placed.append(id);
          section.buttons.append({QString(), id, {}});
        }
      }
    }
    std::stable_sort(section.buttons.begin(), section.buttons.end(),
                     [&place](const PaletteButtonPlan& a, const PaletteButtonPlan& b) { return place(a) < place(b); });
    if (!section.buttons.isEmpty()) {
      plan.sections.append(section);
    }
  }
  return plan;
}

PaletteGridCell paletteMoreCell(int buttons, int columns) {
  const int width = std::max(1, columns);
  // The last row's free last column, else (a full row) a new row's.
  return {std::max(0, buttons) / width, width - 1};
}

QStringList paletteMoreCommands(const QList<PaletteMoreEntry>& group, const PaletteSectionPlan& section,
                                const QLocale& locale) {
  QStringList reached; // the buttons' commands and the shown families' variants
  for (const PaletteButtonPlan& button : section.buttons) {
    reached.append(button.id);
    reached.append(button.variants);
  }
  QStringList taken;
  std::vector<MenuSortEntry> labels;
  for (const PaletteMoreEntry& entry : group) {
    if (entry.id.isEmpty() || reached.contains(entry.id) || taken.contains(entry.id)) {
      continue;
    }
    taken.append(entry.id);
    labels.push_back({menuSortLabel(entry.label), false});
  }
  QStringList sorted;
  for (const int index : menuSortOrder(labels, locale)) {
    sorted.append(taken[index]);
  }
  return sorted;
}

} // namespace mitcad::sketch
