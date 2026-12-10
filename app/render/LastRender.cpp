// SPDX-License-Identifier: MIT
#include "render/LastRender.hpp"

#include <QTemporaryDir>

namespace mitcad::render {

QString describeRender(const FinishedImage& image) {
  if (image.number == 0) {
    return QStringLiteral("no render");
  }
  return QStringLiteral("render %1 of %2 x %3 pixels, finished %4")
      .arg(image.number)
      .arg(image.size.width())
      .arg(image.size.height())
      .arg(image.finished.toString(QStringLiteral("yyyy-MM-dd hh:mm:ss")));
}

LastRender::LastRender(QObject* owner) : QObject(owner) {
  setObjectName(QStringLiteral("mitcadLastRender"));
}

LastRender& LastRender::of(QObject& owner) {
  const QObjectList& children = owner.children();
  for (QObject* child : children) {
    if (auto* last = dynamic_cast<LastRender*>(child)) {
      return *last;
    }
  }
  return *new LastRender(&owner);
}

void LastRender::set(FinishedImage image) {
  image.number = ++m_count;
  if (!image.finished.isValid()) {
    image.finished = QDateTime::currentDateTime();
  }
  m_image = std::move(image);
  // The watchers of panels that are gone are left out; a copy, as a
  // callback may add a watcher.
  std::vector<std::pair<QPointer<QObject>, std::function<void()>>> watchers;
  for (const auto& watcher : m_watchers) {
    if (watcher.first) {
      watchers.push_back(watcher);
    }
  }
  m_watchers = watchers;
  for (const auto& [receiver, callback] : watchers) {
    if (receiver) {
      callback();
    }
  }
}

void LastRender::watch(QObject* receiver, std::function<void()> callback) {
  m_watchers.emplace_back(QPointer<QObject>(receiver), std::move(callback));
}

} // namespace mitcad::render
