// SPDX-License-Identifier: MIT
// A mount frame's joint origin in the Browser and the timeline
// (mitcad#7050): `mount:end_a` reads End A in its rows, tooltips and search
// results, `mount:LeftEdge` LeftEdge, and an origin with any other name
// (one renamed to left_pivot) as it is. Its path, its stored name and a
// rename's start text keep the name, and the timeline's search, which the
// Browser opens too, finds it by either. A BrowserPanel and a TimelineWidget
// (the strip and the History list) built from one snapshot, on Qt's
// offscreen platform. The other texts that name a feature (the pick list,
// the badges, Dependencies, the parameters, the bindings, the link marks)
// say it in words too.
#include "UnitTests.hpp"
#include "browser/BindingList.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/DependenciesDialog.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/FeaturePresentation.hpp"
#include "browser/TimelineWidget.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ParameterEdits.hpp"
#include "framework/Selection.hpp"

#include <cstdio>
#include <memory>

#include <QAbstractItemDelegate>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineEdit>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mount_origin_names.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model that answers every query with nothing: the names come from the
// snapshot.
class EmptyModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject&) const override { return QJsonObject(); }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

DocumentSnapshot::Feature feature(const char* uid, const char* name, const char* type, int index) {
  DocumentSnapshot::Feature made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.type = QString::fromLatin1(type);
  made.status = QStringLiteral("ok");
  made.component = QStringLiteral("C0");
  made.index = index;
  return made;
}

// The root with the frames' origins end_a (F1) and LeftEdge (F2), one
// renamed (F3) and a sketch with a frame's name (F4), which is no origin;
// F1 in the selection set Picks too.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  snapshot.components.append(root);
  snapshot.features.append(feature("F1", "mount:end_a", "joint_origin", 0));
  snapshot.features.append(feature("F2", "mount:LeftEdge", "joint_origin", 1));
  snapshot.features.append(feature("F3", "left_pivot", "joint_origin", 2));
  snapshot.features.append(feature("F4", "mount:end_a", "sketch", 3));
  snapshot.marker = 4;
  snapshot.activeComponent = QStringLiteral("C0");
  const QJsonObject member{{QStringLiteral("kind"), QStringLiteral("feature")},
                           {QStringLiteral("type"), QStringLiteral("joint_origin")},
                           {QStringLiteral("feature"), QStringLiteral("F1")},
                           {QStringLiteral("name"), QStringLiteral("mount:end_a")},
                           {QStringLiteral("component"), QStringLiteral("C0")},
                           {QStringLiteral("exists"), true},
                           {QStringLiteral("active"), true}};
  snapshot.selectionSets = QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Picks")},
                                                  {QStringLiteral("members"), QJsonArray{member}}}};
  return snapshot;
}

// The children's texts of the row with this text.
QStringList textsUnder(QTreeWidget* tree, const QString& parent) {
  QStringList texts;
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if ((*it)->text(0) == parent) {
      for (int i = 0; i < (*it)->childCount(); ++i) {
        texts << (*it)->child(i)->text(0);
      }
    }
  }
  return texts;
}

QTreeWidgetItem* rowWith(QTreeWidget* tree, const QString& text) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if ((*it)->text(0) == text) {
      return *it;
    }
  }
  return nullptr;
}

BrowserPanel::PresentationRow rowAt(const BrowserPanel& panel, const QString& path) {
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.path == path) {
      return row;
    }
  }
  return {};
}

// Return pressed with `text` in a row's editor.
void accept(QTreeWidget* tree, QLineEdit* editor, const QString& text) {
  editor->setText(text);
  QAbstractItemDelegate* delegate = tree->itemDelegate();
  emit delegate->commitData(editor);
  emit delegate->closeEditor(editor, QAbstractItemDelegate::NoHint);
}

QLineEdit* editorOf(QTreeWidget* tree) { return qobject_cast<QLineEdit*>(tree->indexWidget(tree->currentIndex())); }

void nameTests() {
  const DocumentSnapshot snapshot = design();
  CHECK(snapshot.features.at(0).shownName() == QStringLiteral("End A"));
  CHECK(snapshot.features.at(0).name == QStringLiteral("mount:end_a"));
  CHECK(snapshot.features.at(1).shownName() == QStringLiteral("LeftEdge"));
  CHECK(snapshot.features.at(2).shownName() == QStringLiteral("left_pivot"));
  // Only a joint origin is named after a mount frame.
  CHECK(snapshot.features.at(3).shownName() == QStringLiteral("mount:end_a"));
}

void browserTests() {
  BrowserPanel panel;
  QStringList renames;
  QObject::connect(&panel, &BrowserPanel::renamed, &panel, [&renames](const BrowserNode& node, const QString& name) {
    renames << QStringLiteral("%1 %2").arg(node.uid, name);
  });
  DocumentSnapshot snapshot = design();
  panel.rebuild(snapshot, false);
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  CHECK(textsUnder(tree, QStringLiteral("Joints")) ==
        QStringList({QStringLiteral("End A"), QStringLiteral("LeftEdge"), QStringLiteral("left_pivot")}));
  CHECK(textsUnder(tree, QStringLiteral("Picks")) == QStringList{QStringLiteral("End A")});
  // The paths, which the logs have, and the stored names as they are.
  const QString path = QStringLiteral("Root/Joints/mount:end_a");
  const BrowserPanel::PresentationRow end = rowAt(panel, path);
  CHECK(end.node.isValid() && end.node.name == QStringLiteral("mount:end_a"));
  CHECK(end.node.shownName() == QStringLiteral("End A") && end.node.renameText() == QStringLiteral("mount:end_a"));
  CHECK(end.tooltip == QStringLiteral("End A"));
  CHECK(rowAt(panel, QStringLiteral("Root/Joints/mount:LeftEdge")).tooltip == QStringLiteral("LeftEdge"));
  const BrowserPanel::PresentationRow pivot = rowAt(panel, QStringLiteral("Root/Joints/left_pivot"));
  CHECK(pivot.tooltip == QStringLiteral("left_pivot") && pivot.node.editName.isEmpty());

  // Rename starts with the stored name; the same name is no rename.
  panel.startRename(end.node);
  QLineEdit* editor = editorOf(tree);
  CHECK(editor != nullptr && editor->text() == QStringLiteral("mount:end_a"));
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("mount:end_a"));
  }
  CHECK(renames.isEmpty());
  CHECK(rowWith(tree, QStringLiteral("End A")) != nullptr);
  panel.startRename(end.node);
  editor = editorOf(tree);
  CHECK(editor != nullptr);
  if (editor != nullptr) {
    accept(tree, editor, QStringLiteral("left_pivot_2"));
  }
  CHECK(renames == QStringList{QStringLiteral("F1 left_pivot_2")});

  // Failed, or built with a warning: the tooltip's name in words too.
  for (const QString& status : {QStringLiteral("error"), QStringLiteral("warning")}) {
    snapshot.features[0].status = status;
    snapshot.features[0].error = QStringLiteral("The face is gone.");
    panel.rebuild(snapshot, false);
    const QString tip = rowAt(panel, path).tooltip;
    CHECK(tip.startsWith(QStringLiteral("End A: ")) && !tip.contains(QStringLiteral("mount:")));
  }
}

void timelineTests() {
  const EmptyModel model;
  const CommandRegistry registry;
  const DocumentSnapshot snapshot = design();
  TimelineWidget timeline(model);
  QStringList renames;
  QObject::connect(&timeline, &TimelineWidget::renamed, &timeline,
                   [&renames](const QString& uid, const QString& name) {
                     renames << QStringLiteral("%1 %2").arg(uid, name);
                   });
  timeline.setFilter(QString(), true, false);
  timeline.rebuild(snapshot);

  // The strip's tooltips: with no details, and with the app's.
  CHECK(timeline.featureToolTip(QStringLiteral("F1")).startsWith(QStringLiteral("<b>End A</b>")));
  CHECK(timeline.featureToolTip(QStringLiteral("F2")).startsWith(QStringLiteral("<b>LeftEdge</b>")));
  CHECK(timeline.featureToolTip(QStringLiteral("F3")).startsWith(QStringLiteral("<b>left_pivot</b>")));
  timeline.setFeatureDetailsProvider([&](const QString& uid) {
    return featurePresentation(*snapshot.feature(uid), snapshot, model, registry);
  });
  const QString details = timeline.featureToolTip(QStringLiteral("F1"));
  CHECK(details.contains(QStringLiteral(": End A</b>")) && !details.contains(QStringLiteral("mount:")));
  CHECK(timeline.featureToolTip(QStringLiteral("F3")).contains(QStringLiteral(": left_pivot</b>")));

  // The search, which the Browser's Ctrl+F opens: by the words, a part of
  // them, and the stored name.
  const auto found = [&timeline](const char* text) {
    timeline.setSearchText(QString::fromLatin1(text));
    return timeline.searchMatches();
  };
  CHECK(found("\"end a\"") == QStringList{QStringLiteral("F1")});
  CHECK(found("mount:end_a") == QStringList({QStringLiteral("F1"), QStringLiteral("F4")}));
  CHECK(found("leftedge") == QStringList{QStringLiteral("F2")});
  CHECK(found("mount:leftedge") == QStringList{QStringLiteral("F2")});
  CHECK(found("left_pivot") == QStringList{QStringLiteral("F3")});
  CHECK(found("\"left pivot\"").isEmpty()); // no frame: its name as it is
  CHECK(timeline.searchResultToolTip(QStringLiteral("F1")) == QStringLiteral("End A"));
  CHECK(timeline.searchResultToolTip(QStringLiteral("F3")) == QStringLiteral("left_pivot"));
  timeline.setSearchText(QString());

  // Rename over the strip starts with the stored name.
  timeline.startRename(QStringLiteral("F1"));
  const auto* over = timeline.findChild<QLineEdit*>(QStringLiteral("timelineRenameEditor"));
  CHECK(over != nullptr && over->text() == QStringLiteral("mount:end_a"));
  CHECK(timeline.cancelEditing());

  // The History list's rows, and Rename in one.
  timeline.setPresentation(TimelineWidget::Presentation::List);
  auto* list = timeline.findChild<QTreeWidget*>(QStringLiteral("timelineHistoryList"));
  CHECK(list != nullptr);
  if (list == nullptr) {
    return;
  }
  QStringList rows;
  for (int i = 0; i < list->topLevelItemCount(); ++i) {
    rows << list->topLevelItem(i)->text(0);
  }
  CHECK(rows == QStringList({QStringLiteral("End A"), QStringLiteral("LeftEdge"), QStringLiteral("left_pivot"),
                             QStringLiteral("mount:end_a")}));
  timeline.startRename(QStringLiteral("F1"));
  QLineEdit* editor = editorOf(list);
  CHECK(editor != nullptr && editor->text() == QStringLiteral("mount:end_a"));
  if (editor != nullptr) {
    accept(list, editor, QStringLiteral("mount:end_a"));
  }
  QCoreApplication::processEvents();
  CHECK(renames.isEmpty());
  CHECK(list->topLevelItem(0)->text(0) == QStringLiteral("End A"));
  timeline.startRename(QStringLiteral("F1"));
  editor = editorOf(list);
  CHECK(editor != nullptr);
  if (editor != nullptr) {
    accept(list, editor, QStringLiteral("mount:end_b"));
  }
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::processEvents();
  }
  CHECK(renames == QStringList{QStringLiteral("F1 mount:end_b")});
}

// The other texts that name a feature, one of each kind: they show the
// frame in words, and what a log takes from them keeps the stored name.
void otherTextsTests() {
  DocumentSnapshot snapshot = design();
  const QString words = QStringLiteral("End A");
  const QString stored = QStringLiteral("mount:end_a");
  // The pick list and the selection card: the origin's plane, axis or point.
  for (const SelectKind kind : {SelectKind::Plane, SelectKind::Axis, SelectKind::Point, SelectKind::Feature}) {
    CHECK(pickListText(SelectionItem{kind, QStringLiteral("F1"), QString(), QString()}, snapshot) == words);
    CHECK(pickListText(SelectionItem{kind, QStringLiteral("F3"), QString(), QString()}, snapshot) ==
          QStringLiteral("left_pivot"));
  }
  // The badges' tooltips and menus, and the message of a failure.
  snapshot.features[0].error = QStringLiteral("The face is gone.");
  CHECK(snapshot.features.at(0).noticeLine() == QStringLiteral("End A: The face is gone."));
  // Dependencies.
  const QJsonObject node{{QStringLiteral("kind"), QStringLiteral("feature")},
                         {QStringLiteral("name"), stored},
                         {QStringLiteral("type"), QStringLiteral("joint_origin")},
                         {QStringLiteral("component_name"), QStringLiteral("Bolt")}};
  CHECK(dependencyNodeText(node) == QStringLiteral("End A in Bolt"));
  CHECK(dependencyNodeLog(node) == QStringLiteral("mount:end_a in Bolt"));
  // The parameters while the origin is edited.
  ParameterEditScope scope;
  scope.command = QStringLiteral("Joint Origin");
  scope.editedFeature = QStringLiteral("F1");
  scope.editedName = stored;
  scope.editedShownName = words;
  CHECK(scope.note().contains(words) && !scope.note().contains(stored));
  CHECK(scope.holdReason(QStringLiteral("d3")).contains(words) &&
        !scope.holdReason(QStringLiteral("d3")).contains(stored));
  CHECK(scope.describe().contains(stored));
  // What a suppression follows (the card and the Bindings tab).
  BindingEntry entry;
  entry.featureType = QStringLiteral("joint_origin");
  entry.item = stored;
  CHECK(entry.shownItem() == words && entry.item == stored);
  // The mark of a feature that uses the frame in another component.
  snapshot.features[2].geometryLinks.append({QStringLiteral("F1"), QString(), QString(), QString()});
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  const QString uses = rowAt(panel, QStringLiteral("Root/Joints/left_pivot")).linkTip;
  CHECK(uses.contains(words) && !uses.contains(stored));
}

} // namespace

int mountOriginNamesTests() {
  failures = 0;
  nameTests();
  browserTests();
  timelineTests();
  otherTextsTests();
  return failures;
}
MITCAD_UNIT_TEST(mountOriginNamesTests);
