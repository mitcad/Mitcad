// SPDX-License-Identifier: MIT
// What the window makes again after a change of an assembly (mitcad#7018):
// the snapshot's lookups are made once for all rows; its Timeline key stays
// with a light bulb or a moved component and changes with everything the
// Timeline shows; and the Browser's rows stay for the same items, each
// taking only what is new about it, exactly as a Browser made anew has them.
// The work is counted, never timed.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/DocumentSnapshot.hpp"

#include <cstdio>
#include <memory>
#include <utility>

#include <QAbstractItemModel>
#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QModelIndex>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVector>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "assembly_refresh_7018.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model that answers each query with the text given for it, "{}" without
// one.
class TextModel : public CommandContext {
public:
  explicit TextModel(QHash<QString, QByteArray> texts) : m_texts(std::move(texts)) {}

  QJsonValue query(const QJsonObject& request) const override { return queryAnswer(request).value; }
  QueryAnswer queryAnswer(const QJsonObject& request) const override {
    const QByteArray text =
        m_texts.value(request.value(QStringLiteral("query")).toString(), QByteArrayLiteral("{}"));
    const QJsonDocument answer = QJsonDocument::fromJson(text);
    return {answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object()), text};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QHash<QString, QByteArray> m_texts;
};

// An assembly of `count` placed components (C1.., O1.., a body each), a
// revolute joint between each two neighbours, a constraint set and a rigid
// group. `hidden`: an occurrence whose light bulb is off; `moved`: one that
// stands elsewhere; `turned`: the first joint's value.
struct Assembly {
  int count = 4;
  int hidden = 0;
  int moved = 0;
  double turned = 0.0;
  bool bodyShown = true;
  bool sketchShown = true;
  QString firstName = QStringLiteral("Part1");
  int firstSide = 2; // the occurrence the first joint joins O1 to
  int marker = -1;

  QHash<QString, QByteArray> texts() const {
    QJsonArray features{QJsonObject{{QStringLiteral("uid"), QStringLiteral("F0")},
                                    {QStringLiteral("name"), QStringLiteral("Sketch1")},
                                    {QStringLiteral("type"), QStringLiteral("sketch")},
                                    {QStringLiteral("status"), QStringLiteral("ok")},
                                    {QStringLiteral("component"), QStringLiteral("C0")},
                                    {QStringLiteral("visible"), sketchShown}}};
    QJsonArray components{QJsonObject{{QStringLiteral("uid"), QStringLiteral("C0")},
                                      {QStringLiteral("name"), QStringLiteral("Root")},
                                      {QStringLiteral("bodies"), QJsonArray()}}};
    QJsonArray occurrences;
    QJsonArray bodies;
    QJsonArray joints;
    QJsonArray units;
    const auto n = [](const char* letter, int i) { return QString::fromLatin1(letter) + QString::number(i); };
    for (int i = 1; i <= count; ++i) {
      const QString body = n("F", i) + QStringLiteral(".b0");
      const QString name = i == 1 ? firstName : n("Part", i);
      features.append(QJsonObject{{QStringLiteral("uid"), n("F", i)},
                                  {QStringLiteral("name"), n("Extrude", i)},
                                  {QStringLiteral("type"), QStringLiteral("extrude")},
                                  {QStringLiteral("status"), QStringLiteral("ok")},
                                  {QStringLiteral("component"), n("C", i)}});
      components.append(QJsonObject{{QStringLiteral("uid"), n("C", i)},
                                    {QStringLiteral("name"), name},
                                    {QStringLiteral("bodies"), QJsonArray{body}}});
      occurrences.append(QJsonObject{{QStringLiteral("uid"), n("O", i)},
                                     {QStringLiteral("component"), n("C", i)},
                                     {QStringLiteral("name"), name + QStringLiteral(":1")},
                                     {QStringLiteral("visible"), i != hidden},
                                     {QStringLiteral("world"), QJsonArray{i == moved ? 25.0 : 1.0 * i}},
                                     {QStringLiteral("children"), QJsonArray()}});
      bodies.append(QJsonObject{{QStringLiteral("uid"), body},
                                {QStringLiteral("name"), n("Body", i)},
                                {QStringLiteral("component"), n("C", i)},
                                {QStringLiteral("visible"), i > 1 || bodyShown}});
      units.append(QJsonObject{{QStringLiteral("dof"), i - 1},
                               {QStringLiteral("occurrences"), QJsonArray{n("O", i)}}});
    }
    for (int i = 1; i < count; ++i) {
      const auto side = [&n](int at) {
        return QJsonObject{{QStringLiteral("occurrence"), n("O", at)}, {QStringLiteral("path"), QJsonArray{n("O", at)}}};
      };
      features.append(QJsonObject{{QStringLiteral("uid"), n("J", i)},
                                  {QStringLiteral("name"), n("Joint", i)},
                                  {QStringLiteral("type"), QStringLiteral("joint")},
                                  {QStringLiteral("status"), QStringLiteral("ok")},
                                  {QStringLiteral("component"), QStringLiteral("C0")}});
      joints.append(QJsonObject{{QStringLiteral("uid"), n("J", i)},
                                {QStringLiteral("name"), n("Joint", i)},
                                {QStringLiteral("kind"), QStringLiteral("revolute")},
                                {QStringLiteral("a"), side(i)},
                                {QStringLiteral("b"), side(i == 1 ? firstSide : i + 1)},
                                {QStringLiteral("values"),
                                 QJsonObject{{QStringLiteral("rz"), i == 1 ? turned : 0.0}}}});
    }
    const QJsonObject row{{QStringLiteral("type"), QStringLiteral("mate")},
                          {QStringLiteral("a"), QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O1")}}},
                          {QStringLiteral("b"), QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O2")}}}};
    const QJsonObject jointsAnswer{
        {QStringLiteral("joints"), joints},
        {QStringLiteral("constraints"),
         QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("S1")},
                                {QStringLiteral("rows"), QJsonArray{row}}}}},
        {QStringLiteral("rigid_groups"),
         QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("G1")},
                                {QStringLiteral("occurrences"), QJsonArray{QStringLiteral("O3")}}}}},
        {QStringLiteral("dof"),
         QJsonArray{QJsonObject{{QStringLiteral("component"), QStringLiteral("C0")},
                                {QStringLiteral("total"), count},
                                {QStringLiteral("units"), units}}}}};
    const QJsonObject timeline{{QStringLiteral("marker"), marker < 0 ? static_cast<int>(features.size()) : marker},
                               {QStringLiteral("features"), features}};
    const auto text = [](const auto& value) { return QJsonDocument(value).toJson(QJsonDocument::Compact); };
    return {{QStringLiteral("timeline"), text(timeline)},
            {QStringLiteral("components"),
             text(QJsonObject{{QStringLiteral("active"), QStringLiteral("C0")},
                              {QStringLiteral("components"), components},
                              {QStringLiteral("occurrences"), occurrences}})},
            {QStringLiteral("bodies"), text(bodies)},
            {QStringLiteral("joints"), text(jointsAnswer)}};
  }
  DocumentSnapshot read() const { return DocumentSnapshot::read(TextModel(texts())); }
};

void lookupTests() {
  Assembly assembly;
  assembly.count = 12;
  const int before = DocumentSnapshot::lookupsMade();
  const DocumentSnapshot snapshot = assembly.read();
  const DocumentSnapshot copy = snapshot;
  BrowserPanel panel;
  panel.rebuild(copy, false);
  CHECK(copy.componentName(QStringLiteral("C7")) == QStringLiteral("Part7"));
  CHECK(copy.component(QStringLiteral("C99")) == nullptr);
  CHECK(copy.occurrenceDof(QStringLiteral("O5")) == 4 && copy.occurrenceDof(QStringLiteral("O99")) == -1);
  CHECK(copy.occurrencePath(QStringLiteral("O5")) == QStringLiteral("O5"));
  CHECK(copy.jointDof(QStringLiteral("C0")).value(QStringLiteral("total")).toInt() == 12);
  CHECK(copy.jointDof(QStringLiteral("C1")).isEmpty());
  CHECK(copy.joint(QStringLiteral("J3")).value(QStringLiteral("name")).toString() == QStringLiteral("Joint3"));
  CHECK(copy.joint(QStringLiteral("S1")).value(QStringLiteral("kind")).toString() == QStringLiteral("constraint"));
  CHECK(copy.joint(QStringLiteral("S1"))
            .value(QStringLiteral("b"))
            .toObject()
            .value(QStringLiteral("occurrence"))
            .toString() == QStringLiteral("O2"));
  CHECK(copy.joint(QStringLiteral("J99")).isEmpty());
  CHECK(copy.featuresOf(QStringLiteral("C0")).size() == 12); // the sketch and 11 joints
  CHECK(copy.featuresOf(QStringLiteral("C4")).size() == 1 &&
        copy.featuresOf(QStringLiteral("C4")).first()->uid == QStringLiteral("F4"));
  // The rows and all of these from one set of tables.
  CHECK(DocumentSnapshot::lookupsMade() == before + 1);

  // A list changed since is looked up as it is now.
  DocumentSnapshot changed = snapshot;
  changed.components.removeLast();
  changed.features[1].component = QStringLiteral("C4");
  changed.joints.remove(QStringLiteral("dof"));
  CHECK(changed.component(QStringLiteral("C12")) == nullptr);
  CHECK(changed.featuresOf(QStringLiteral("C4")).size() == 2);
  CHECK(changed.occurrenceDof(QStringLiteral("O5")) == -1);
  CHECK(snapshot.component(QStringLiteral("C12")) != nullptr);
}

void timelineKeyTests() {
  const Assembly plain;
  const DocumentSnapshot shown = plain.read();
  CHECK(!shown.timelineKey.isEmpty());
  const auto same = [&shown](const Assembly& other) {
    const DocumentSnapshot now = other.read();
    CHECK(now.key != shown.key); // a new snapshot for the Browser
    return now.timelineKey == shown.timelineKey;
  };
  // The light bulbs, a moved component and a turned joint.
  Assembly changed;
  changed.hidden = 2;
  CHECK(same(changed));
  changed = plain;
  changed.bodyShown = false;
  CHECK(same(changed));
  changed = plain;
  changed.sketchShown = false;
  CHECK(same(changed));
  changed = plain;
  changed.moved = 3;
  CHECK(same(changed));
  changed = plain;
  changed.turned = 0.5;
  CHECK(same(changed));
  // What the Timeline shows, colours or filters by.
  changed = plain;
  changed.firstName = QStringLiteral("Bracket");
  CHECK(!same(changed));
  changed = plain;
  changed.count = 5;
  CHECK(!same(changed));
  changed = plain;
  changed.marker = 3;
  CHECK(!same(changed));
  changed = plain;
  changed.firstSide = 3;
  CHECK(!same(changed));
}

QHash<QString, QTreeWidgetItem*> itemsByPath(QTreeWidget* tree) {
  QHash<QString, QTreeWidgetItem*> items;
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    QString path = (*it)->text(0);
    for (const QTreeWidgetItem* parent = (*it)->parent(); parent != nullptr; parent = parent->parent()) {
      path = parent->text(0) + QLatin1Char('/') + path;
    }
    items.insert(path, *it);
  }
  return items;
}

// Every row of `panel` is what a panel made anew for the same design has.
bool asMadeAnew(const BrowserPanel& panel, const DocumentSnapshot& snapshot) {
  BrowserPanel fresh;
  fresh.rebuild(snapshot, false);
  const QVector<BrowserPanel::PresentationRow> kept = panel.presentationRows();
  const QVector<BrowserPanel::PresentationRow> made = fresh.presentationRows();
  if (kept.size() != made.size()) {
    return false;
  }
  for (qsizetype i = 0; i < kept.size(); ++i) {
    const BrowserPanel::PresentationRow& a = kept[i];
    const BrowserPanel::PresentationRow& b = made[i];
    if (a.key != b.key || a.parent != b.parent || a.node.name != b.node.name || a.node.visible != b.node.visible ||
        a.node.hiddenWith != b.node.hiddenWith || a.node.path != b.node.path || a.tooltip != b.tooltip ||
        a.tone != b.tone || a.eyeTip != b.eyeTip || a.active != b.active || a.bindings != b.bindings ||
        a.icon.cacheKey() != b.icon.cacheKey()) {
      std::fprintf(stderr, "assembly_refresh_7018.cpp: the row %s differs\n", qUtf8Printable(a.node.path));
      return false;
    }
  }
  return true;
}

void rowTests() {
  Assembly assembly;
  assembly.count = 6;
  BrowserPanel panel;
  panel.rebuild(assembly.read(), false);
  CHECK(panel.rowsTaken() == -1); // the first time every row is made
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  const QHash<QString, QTreeWidgetItem*> items = itemsByPath(tree);
  const QString part2 = QStringLiteral("Root/Part2:1");
  const QString part5 = QStringLiteral("Root/Part5:1");
  CHECK(items.contains(part2) && items.contains(part5));
  if (!items.contains(part2) || !items.contains(part5)) {
    return;
  }
  items.value(part5)->setExpanded(false);
  items.value(part5)->setSelected(true);
  QSet<const void*> touched; // the rows the view draws again
  QObject::connect(tree->model(), &QAbstractItemModel::dataChanged, tree,
                   [&touched](const QModelIndex& row) { touched.insert(row.internalPointer()); });

  // A light bulb: its row, the rows in it and no other.
  assembly.hidden = 2;
  panel.rebuild(assembly.read(), false);
  CHECK(panel.rowsTaken() > 0);
  CHECK(itemsByPath(tree) == items);
  CHECK(asMadeAnew(panel, assembly.read()));
  CHECK(!touched.isEmpty() && touched.size() <= 12);
  CHECK(!touched.contains(items.value(part5)) && touched.contains(items.value(part2)));
  // The folded row stays folded and the selected one selected.
  CHECK(!items.value(part5)->isExpanded() && items.value(part5)->isSelected());

  // And on again.
  assembly.hidden = 0;
  panel.rebuild(assembly.read(), false);
  CHECK(itemsByPath(tree) == items && asMadeAnew(panel, assembly.read()));

  // A moved component: nothing the rows show.
  touched.clear();
  assembly.moved = 3;
  panel.rebuild(assembly.read(), false);
  CHECK(panel.rowsTaken() == 0 && touched.isEmpty());

  // A new name: the rows that show it.
  assembly.firstName = QStringLiteral("Bracket");
  panel.rebuild(assembly.read(), false);
  CHECK(panel.rowsTaken() > 0 && itemsByPath(tree).contains(QStringLiteral("Root/Bracket:1")));
  CHECK(asMadeAnew(panel, assembly.read()));

  // Another component: other items, every row made again.
  assembly.count = 7;
  panel.rebuild(assembly.read(), false);
  CHECK(panel.rowsTaken() == -1);
  CHECK(asMadeAnew(panel, assembly.read()));

  // Another design with the same items: made again too.
  panel.designOpened({});
  panel.rebuild(assembly.read(), false);
  CHECK(panel.rowsTaken() == -1);
}

} // namespace

int assemblyRefresh7018Tests() {
  failures = 0;
  lookupTests();
  timelineKeyTests();
  rowTests();
  return failures;
}
MITCAD_UNIT_TEST(assemblyRefresh7018Tests);
