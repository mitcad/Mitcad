// SPDX-License-Identifier: MIT
#include "view/ViewportAntialiasingPreference.hpp"

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/viewportAntialiasing";

} // namespace

ViewportAntialiasing savedViewportAntialiasing() {
  return viewportAntialiasingFromId(QSettings().value(QLatin1String(kKey)).toString())
      .value_or(ViewportAntialiasing::Auto);
}

bool saveViewportAntialiasing(ViewportAntialiasing choice) {
  if (savedViewportAntialiasing() == choice) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kKey), viewportAntialiasingId(choice));
  }
  emit ViewportAntialiasingNotifier::instance().changed(choice);
  return true;
}

void previewViewportAntialiasing(ViewportAntialiasing choice) {
  emit ViewportAntialiasingNotifier::instance().changed(choice);
}

ViewportAntialiasingNotifier& ViewportAntialiasingNotifier::instance() {
  static ViewportAntialiasingNotifier notifier;
  return notifier;
}

} // namespace mitcad
