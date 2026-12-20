// SPDX-License-Identifier: MIT
// The fonts of 2D drafting's text styles (mitcad#4744; see DraftFonts.hpp);
// the shape font report is DraftFontReport.cpp.
#include "DraftFonts.hpp"

#include <QDir>
#include <QFileInfo>

#include "DraftingTiles.hpp"
#include "sketch/FontFiles.hpp"

namespace mitcad::drawings {
namespace {

bool isFontFile(const QString& name) {
  const QString suffix = QFileInfo(name).suffix().toLower();
  return suffix == QLatin1String("ttf") || suffix == QLatin1String("otf") || suffix == QLatin1String("ttc") ||
         suffix == QLatin1String("woff") || suffix == QLatin1String("woff2");
}

// An installed family of this name, without case.
std::optional<QFont> installedFamily(const QString& name) {
  if (name.isEmpty()) {
    return std::nullopt;
  }
  for (const QString& family : sketch::installedFontFamilies()) {
    if (family.compare(name, Qt::CaseInsensitive) == 0) {
      return QFont(family);
    }
  }
  return std::nullopt;
}

} // namespace

std::optional<QFont> draftingFontOf(const QString& font, const QStringList& folders) {
  const QString name = font.trimmed();
  if (name.isEmpty() || name.endsWith(QLatin1String(".shx"), Qt::CaseInsensitive)) {
    return std::nullopt;
  }
  if (isFontFile(name)) {
    const QString path = sketch::findFontFile(name, folders);
    if (QFileInfo(path).isFile()) {
      const QString family = sketch::fontFileFamily(path);
      if (!family.isEmpty()) {
        return QFont(family);
      }
    }
    // A file not found: an installed family of its name (arial.ttf, Arial).
    return installedFamily(QFileInfo(QDir::fromNativeSeparators(name)).completeBaseName());
  }
  return installedFamily(name);
}

void installDraftingFonts() {
  static bool installed = false;
  if (installed) {
    return;
  }
  installed = true;
  setDraftingFontResolver(
      [](const QString& font) { return draftingFontOf(font, sketch::savedFontFolders()); });
}

} // namespace mitcad::drawings
