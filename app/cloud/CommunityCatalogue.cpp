// SPDX-License-Identifier: MIT
#include "CommunityCatalogue.hpp"

#include <algorithm>
#include <utility>

#include <QJsonArray>
#include <QSet>
#include <QStringList>

namespace mitcad::cloudlibrary {
namespace {

QString componentKey(const Component& component) {
  return component.library + QLatin1Char('/') + component.key;
}

bool isListed(const Component& component, bool subscriber) {
  return subscriber || accessBadge(component.access).isEmpty();
}

} // namespace

PartGroupPath groupPathOf(const QString& path) {
  PartGroupPath group;
  for (const QString& name : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    if (!name.trimmed().isEmpty()) {
      group.names << name.trimmed();
      // After the groups of the libraries on this computer.
      group.order << 100000;
    }
  }
  group.category = group.names.join(QLatin1Char('/'));
  return group;
}

QHash<QString, QString> movedGroups(const QList<Group>& tree) {
  QSet<QString> now;
  for (const Group& group : tree) {
    now.insert(groupKey(groupPathOf(group.path).names));
  }
  QHash<QString, QString> moved;
  for (const Group& group : tree) {
    for (const QString& path : group.formerPaths) {
      const QString former = groupKey(groupPathOf(path).names);
      if (!former.isEmpty() && !now.contains(former) && !moved.contains(former)) {
        moved.insert(former, groupKey(groupPathOf(group.path).names));
      }
    }
  }
  return moved;
}

QString pathOfKey(const QList<Group>& tree, const QString& key) {
  for (const Group& group : tree) {
    if (groupKey(groupPathOf(group.path).names) == key) {
      return group.path;
    }
  }
  return {};
}

bool isCommunityPlace(const QString& path, const QList<Group>& tree) {
  const QString key = groupKey(groupPathOf(path).names);
  const auto leads = [&key](const QString& to) { return groupKey(groupPathOf(to).names) == key; };
  return !key.isEmpty() && std::any_of(tree.begin(), tree.end(), [&leads](const Group& group) {
    return leads(group.path) || std::any_of(group.formerPaths.begin(), group.formerPaths.end(), leads);
  });
}

bool SubscriberLibraries::listsInstalled(const QString& access) const {
  return !shown || selected || accessBadge(access).isEmpty();
}

QString accessToInsert(const QString& kept, const QList<LibraryVersion>& versions, const QString& toGet) {
  return toGet.isEmpty() ? kept : versionNamed(versions, toGet).access;
}

QString CommunityCatalogue::keyOf(const QString& asked, const QString& group, bool subscriber) {
  return asked + QLatin1Char('\n') + group + (subscriber ? QStringLiteral("\nsubscriber") : QString());
}

bool CommunityCatalogue::ended(const QString& asked, const QString& group, bool subscriber) const {
  // With the libraries for subscribers the answers hold the open ones too.
  return m_readings.value(keyOf(asked, group, subscriber)).ended ||
         (!subscriber && m_readings.value(keyOf(asked, group, true)).ended) || complete(asked, group, subscriber);
}

bool CommunityCatalogue::complete(const QString& asked, const QString& group, bool subscriber) const {
  QString at = group;
  for (;;) {
    if (m_readings.value(keyOf(asked, at, subscriber)).whole ||
        (!subscriber && m_readings.value(keyOf(asked, at, true)).whole)) {
      return true;
    }
    if (at.isEmpty()) {
      return false;
    }
    at = at.left(std::max<qsizetype>(0, at.lastIndexOf(QLatin1Char('/'))));
  }
}

std::optional<CommunityCatalogue::Question> CommunityCatalogue::next(const QString& text, const QString& group,
                                                                     bool subscriber, const QStringList& english) {
  const bool same = text == m_text;
  // The group shown by every search first, then the whole catalogue.
  struct Wanted {
    QString asked;
    QString group;
  };
  QList<Wanted> wanted;
  const QStringList searches = QStringList{text} + english;
  if (!group.isEmpty()) {
    for (const QString& search : searches) {
      wanted << Wanted{search, group};
    }
  }
  for (const QString& search : searches) {
    wanted << Wanted{search, QString()};
  }
  for (const Wanted& one : std::as_const(wanted)) {
    if (same && ended(one.asked, one.group, subscriber)) {
      continue;
    }
    Question question;
    question.text = text;
    question.asked = one.asked;
    question.group = one.group;
    question.subscriber = subscriber;
    if (same) {
      question.cursor = m_readings.value(keyOf(one.asked, one.group, subscriber)).cursor;
    }
    if (m_asked && m_asked->text == question.text && m_asked->asked == question.asked &&
        m_asked->group == question.group && m_asked->subscriber == question.subscriber &&
        m_asked->cursor == question.cursor) {
      return std::nullopt;
    }
    question.number = ++m_number;
    m_asked = question;
    return question;
  }
  m_asked.reset();
  return std::nullopt;
}

CommunityCatalogue::Taken CommunityCatalogue::take(const Question& question, const QJsonObject& answer) {
  if (!m_asked || m_asked->number != question.number) {
    return Taken::Dropped;
  }
  m_asked.reset();
  if (!errorText(answer).isEmpty()) {
    return Taken::Failed;
  }
  if (question.text != m_text) {
    m_text = question.text;
    m_components.clear();
    m_readings.clear();
  }
  const QString following = nextCursor(answer);
  const qsizetype count = answer.value(QStringLiteral("items")).toArray().size();
  Reading& reading = m_readings[keyOf(question.asked, question.group, question.subscriber)];
  // A page without components, or one that names itself as the next, ends
  // the reading too.
  reading.ended = following.isEmpty() || following == question.cursor || count == 0;
  // The service lists only so deep: a full last page may have left some out.
  reading.whole = following.isEmpty() && count < kPageComponents;
  reading.cursor = reading.ended ? QString() : following;
  QHash<QString, qsizetype> had;
  for (qsizetype i = 0; i < m_components.size(); ++i) {
    had.insert(componentKey(m_components.at(i)), i);
  }
  const QList<Component> found = readComponents(answer);
  for (const Component& component : found) {
    const QString key = componentKey(component);
    if (!had.contains(key)) {
      had.insert(key, m_components.size());
      m_components << component;
    }
    if (question.group.isEmpty()) {
      continue;
    }
    Component& listed = m_components[had.value(key)];
    QList<PartGroupPath> groups{groupPathOf(listed.groupPath)};
    for (const QString& path : std::as_const(listed.otherGroupPaths)) {
      groups << groupPathOf(path);
    }
    if (!inGroup(groups, question.group)) {
      listed.otherGroupPaths << question.group;
    }
  }
  return Taken::Read;
}

void CommunityCatalogue::clear() {
  m_text.clear();
  m_components.clear();
  m_readings.clear();
  m_asked.reset();
}

QList<Component> CommunityCatalogue::listed(bool subscriber) const {
  QList<Component> list;
  for (const Component& component : m_components) {
    if (isListed(component, subscriber)) {
      list << component;
    }
  }
  return list;
}

QList<PartGroupMore> CommunityCatalogue::toCome(const QList<Group>& tree, const QString& text, bool subscriber,
                                                const QList<Component>& installed, UnitsShown units,
                                                StandardsShown standards) const {
  QList<PartGroupMore> more;
  if (!text.isEmpty()) {
    return more;
  }
  QSet<QString> had;
  QList<QList<PartGroupPath>> grouped;
  QList<QList<PartGroupPath>> groupedShown; // of those the two filters show
  // The installed ones first: their tiles are listed, in all their groups.
  for (const QList<Component>* list : {&installed, &m_components}) {
    for (const Component& component : *list) {
      if (isListed(component, subscriber) && !had.contains(componentKey(component))) {
        had.insert(componentKey(component));
        QList<PartGroupPath> groups{groupPathOf(component.groupPath)};
        for (const QString& path : component.otherGroupPaths) {
          groups << groupPathOf(path);
        }
        grouped << groups;
        if (unitsShow(units, component.unitSystem) && standardsShow(standards, component.standardsRegions)) {
          groupedShown << groups;
        }
      }
    }
  }
  const QHash<QString, int> counted = groupCounts(grouped);
  const QHash<QString, int> countedShown = groupCounts(groupedShown);
  const bool same = text == m_text;
  for (const Group& group : tree) {
    const PartGroupPath path = groupPathOf(group.path);
    const QString key = groupKey(path.names);
    const int left = group.components - counted.value(key);
    if (left > 0 && !(same && complete(text, key, subscriber))) {
      const int shown = group.shown < 0 ? -1 : std::clamp(group.shown - countedShown.value(key), 0, left);
      more << PartGroupMore{path, left, shown};
    }
  }
  return more;
}

} // namespace mitcad::cloudlibrary
