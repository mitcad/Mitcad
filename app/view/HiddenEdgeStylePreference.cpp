// SPDX-License-Identifier: MIT
#include "view/HiddenEdgeStylePreference.hpp"

#include <initializer_list>

#include <QSettings>
#include <QVariant>

namespace mitcad {
namespace {

constexpr const char* kKey = "view/hiddenEdgeStyle";

} // namespace

QString hiddenEdgeStyleId(HiddenEdgeStyle style) {
  switch (style) {
  case HiddenEdgeStyle::WideDashes:
    return QStringLiteral("wide");
  case HiddenEdgeStyle::NormalDashes:
    break;
  case HiddenEdgeStyle::CloseDashes:
    return QStringLiteral("close");
  case HiddenEdgeStyle::SolidLine:
    return QStringLiteral("solid");
  }
  return QStringLiteral("normal");
}

std::optional<HiddenEdgeStyle> hiddenEdgeStyleFromId(const QString& id) {
  for (const HiddenEdgeStyle style : {HiddenEdgeStyle::WideDashes, HiddenEdgeStyle::NormalDashes,
                                      HiddenEdgeStyle::CloseDashes, HiddenEdgeStyle::SolidLine}) {
    if (id == hiddenEdgeStyleId(style)) {
      return style;
    }
  }
  return std::nullopt;
}

HiddenEdgeStyle savedHiddenEdgeStyle() {
  return hiddenEdgeStyleFromId(QSettings().value(QLatin1String(kKey)).toString())
      .value_or(HiddenEdgeStyle::NormalDashes);
}

bool saveHiddenEdgeStyle(HiddenEdgeStyle style) {
  if (savedHiddenEdgeStyle() == style) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(QLatin1String(kKey), hiddenEdgeStyleId(style));
  }
  emit HiddenEdgeStyleNotifier::instance().changed();
  return true;
}

HiddenEdgeStyleNotifier& HiddenEdgeStyleNotifier::instance() {
  static HiddenEdgeStyleNotifier notifier;
  return notifier;
}

} // namespace mitcad
