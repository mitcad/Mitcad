// SPDX-License-Identifier: MIT
#include "DraftBackground.hpp"

#include <QVariant>

#include "../framework/Theme.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {

namespace {

const char* const kModel = "drafting/background/model";
const char* const kPaper = "drafting/background/paper";
const char* const kWorkspace = "drafting/background/workspace";

// A saved color: none when the key is absent or holds no color.
std::optional<QColor> loadColor(const QSettings& settings, const char* key) {
  const QColor color(settings.value(QLatin1String(key)).toString());
  if (!color.isValid()) {
    return std::nullopt;
  }
  return QColor(color.rgb()); // opaque
}

void saveColor(QSettings& settings, const char* key, const std::optional<QColor>& color) {
  if (color) {
    settings.setValue(QLatin1String(key), QColor(color->rgb()).name());
  } else {
    settings.remove(QLatin1String(key));
  }
}

bool sameColor(const std::optional<QColor>& a, const std::optional<QColor>& b) {
  return a.has_value() == b.has_value() && (!a || a->rgb() == b->rgb());
}

QString describeColor(const std::optional<QColor>& color, const QString& otherwise) {
  return color ? QColor(color->rgb()).name() : otherwise;
}

} // namespace

bool DraftBackgrounds::operator==(const DraftBackgrounds& other) const {
  return sameColor(model, other.model) && sameColor(paper, other.paper) && sameColor(workspace, other.workspace);
}

QString DraftBackgrounds::describe() const {
  return QStringLiteral("model %1, paper %2, workspace %3")
      .arg(describeColor(model, QStringLiteral("theme")), describeColor(paper, QStringLiteral("white")),
           describeColor(workspace, QStringLiteral("theme")));
}

DraftBackgrounds DraftBackgrounds::load(const QSettings& settings) {
  DraftBackgrounds backgrounds;
  backgrounds.model = loadColor(settings, kModel);
  backgrounds.paper = loadColor(settings, kPaper);
  backgrounds.workspace = loadColor(settings, kWorkspace);
  return backgrounds;
}

void DraftBackgrounds::save(QSettings& settings) const {
  saveColor(settings, kModel, model);
  saveColor(settings, kPaper, paper);
  saveColor(settings, kWorkspace, workspace);
}

DraftBackgrounds savedDraftBackgrounds() { return DraftBackgrounds::load(QSettings()); }

bool saveDraftBackgrounds(const DraftBackgrounds& backgrounds) {
  if (savedDraftBackgrounds() == backgrounds) {
    return false;
  }
  {
    QSettings settings;
    backgrounds.save(settings);
  }
  emit DraftBackgroundsNotifier::instance().changed();
  return true;
}

DraftBackgroundsNotifier& DraftBackgroundsNotifier::instance() {
  static DraftBackgroundsNotifier notifier;
  return notifier;
}

QColor draftThemeBackground(const QPalette& palette) { return DrawingSheetView::backgroundColor(palette); }

QColor draftModelBackground(const DraftBackgrounds& backgrounds, const QPalette& palette) {
  return backgrounds.model.value_or(draftThemeBackground(palette));
}

QColor draftWorkspaceBackground(const DraftBackgrounds& backgrounds, const QPalette& palette) {
  return backgrounds.workspace.value_or(draftThemeBackground(palette));
}

QColor draftPaperColor(const DraftBackgrounds& backgrounds) { return backgrounds.paper.value_or(QColor(Qt::white)); }

bool draftBackgroundIsDark(const QColor& background) { return background.lightness() < 128; }

QColor draftInk(const QColor& background) {
  return draftBackgroundIsDark(background) ? QColor(Qt::white) : QColor(Qt::black);
}

DraftMarkColors draftMarkColors(const QColor& background) {
  const bool dark = draftBackgroundIsDark(background);
  DraftMarkColors colors;
  colors.select = themeColor(ColorRole::Select, dark);
  colors.hover = themeColor(ColorRole::Hover, dark);
  colors.snap = themeColor(ColorRole::Handle, dark);
  colors.text = themeColor(ColorRole::Text, dark);
  return colors;
}

} // namespace mitcad::drawings
