// SPDX-License-Identifier: MIT
#include "SketchToolCycle.hpp"

#include "framework/CommandLayout.hpp"

namespace mitcad::sketch {

namespace {

struct Family {
  const char* command;
  const char* path;
};

constexpr Family kFamilies[] = {
    {"sketch.cycle_lines", "SKETCH/CREATE/Lines"},
    {"sketch.cycle_rectangles", "SKETCH/CREATE/Rectangles"},
    {"sketch.cycle_circles", "SKETCH/CREATE/Circles"},
    {"sketch.cycle_arcs", "SKETCH/CREATE/Arcs"},
};

} // namespace

QStringList toolCycleCommands() {
  QStringList commands;
  for (const Family& family : kFamilies) {
    commands << QString::fromLatin1(family.command);
  }
  return commands;
}

QString toolCycleFamilyPath(const QString& command) {
  for (const Family& family : kFamilies) {
    if (command == QLatin1String(family.command)) {
      return QString::fromLatin1(family.path);
    }
  }
  return QString();
}

bool isToolCycleCommand(const QString& id) {
  return !toolCycleFamilyPath(id).isEmpty() || id == QLatin1String(kNextSketchToolCommand) ||
         id == QLatin1String(kPreviousSketchToolCommand);
}

QStringList toolCycleVariants(const CommandLayout& layout, const QString& path) {
  QStringList variants;
  if (const std::vector<LayoutEntry>* entries = layout.entries(path)) {
    for (const LayoutEntry& entry : *entries) {
      if (entry.kind == LayoutEntry::Kind::Command && !entry.id.isEmpty() && !variants.contains(entry.id)) {
        variants << entry.id;
      }
    }
  }
  return variants;
}

QString toolCycleFamilyOf(const CommandLayout& layout, const QString& id) {
  if (id.isEmpty()) {
    return QString();
  }
  for (const Family& family : kFamilies) {
    const QString path = QString::fromLatin1(family.path);
    if (toolCycleVariants(layout, path).contains(id)) {
      return path;
    }
  }
  return QString();
}

QString toolCycleEntry(bool remember, bool shared, const QString& chosen) {
  return remember && shared ? chosen : QString();
}

QString toolCycleTarget(const QStringList& variants, const QString& active, const QString& entry, int step,
                        bool entering, const std::function<bool(const QString&)>& available) {
  const auto usable = [&available](const QString& id) { return !available || available(id); };
  const qsizetype count = variants.size();
  const qsizetype at = variants.indexOf(active);
  if (at >= 0) {
    const qsizetype direction = step < 0 ? -1 : 1;
    for (qsizetype i = 1; i < count; ++i) {
      const QString& candidate = variants.at(((at + direction * i) % count + count) % count);
      if (usable(candidate)) {
        return candidate;
      }
    }
    return QString(); // no other variant applies
  }
  if (!entering) {
    return QString();
  }
  if (variants.contains(entry) && usable(entry)) {
    return entry;
  }
  for (const QString& candidate : variants) {
    if (usable(candidate)) {
      return candidate;
    }
  }
  return QString();
}

} // namespace mitcad::sketch
