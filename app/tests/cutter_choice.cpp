// SPDX-License-Identifier: MIT
// The Tool choice of the commands that ask for a cutter (mitcad#7226),
// with a model that answers `cam_cutters`: Sizes Typed Here first, then
// the design's machines and the libraries under their places; a chosen
// tool fills the size and stays with the definition; a size typed after it
// is one's own again; a tool that got other sizes changes nothing by
// itself, is told and taken when asked; one shorter than the cut is listed
// with that remark; a feature whose tool is not there keeps its name.
#include "UnitTests.hpp"
#include "commands/CutterChoice.hpp"

#include <cstdio>
#include <functional>
#include <stdexcept>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cutter_choice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kDiameter = QStringLiteral("diameter");
const QString kDesignKey = QStringLiteral("design/router/1");
const QString kLibraryKey = QStringLiteral("user/library/shop/t-1");

QJsonObject toolOf(const QString& key, const QString& name, int number, double diameter, double flutes) {
  QJsonObject tool{{QStringLiteral("cutter"),
                    QJsonObject{{QStringLiteral("name"), name},
                                {QStringLiteral("key"), key},
                                {QStringLiteral("kind"), QStringLiteral("flat")},
                                {QStringLiteral("sizes"), QJsonObject{{QStringLiteral("diameter"), diameter},
                                                                      {QStringLiteral("flute_length"), flutes}}}}},
                   {QStringLiteral("diameter"), diameter},
                   {QStringLiteral("flute_length"), flutes}};
  if (number > 0) {
    tool.insert(QStringLiteral("number"), number);
  }
  return tool;
}

QJsonObject groupOf(const char* place, const char* name, const QJsonObject& tool) {
  return {{QStringLiteral("place"), QString::fromLatin1(place)},
          {QStringLiteral("name"), QString::fromLatin1(name)},
          {QStringLiteral("tools"), QJsonArray{tool}}};
}

class ToolModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& request) const override {
    if (request.value(QStringLiteral("query")).toString() != QStringLiteral("cam_cutters")) {
      throw std::runtime_error("not answered by the test's model");
    }
    const bool design = !request.contains(QStringLiteral("design"));
    return QJsonObject{{QStringLiteral("groups"),
                        design ? QJsonArray{groupOf("design", "Router", toolOf(kDesignKey, QStringLiteral("6 mm flat"),
                                                                             1, 6.0, 22.0))}
                               : QJsonArray{groupOf("user", "Shop", toolOf(kLibraryKey, QStringLiteral("8 mm flat"), 0,
                                                                         libraryDiameter, 30.0))}}};
  }
  // Answered when the test says so, as the window does later.
  void readAside(const QJsonObject& request, std::function<void(const QJsonValue& answer)> done) const override {
    waiting = [this, request, done = std::move(done)] { done(query(request)); };
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return {}; }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return {}; }
  QString lengthUnit() const override { return QStringLiteral("mm"); }

  double libraryDiameter = 8.0;
  mutable std::function<void()> waiting;
};

CommandDef command(const ToolModel& model) {
  CommandDef def;
  def.inputs = {valueInput(kDiameter, QStringLiteral("Diameter"), ValueKind::Length, QStringLiteral("3 mm"))};
  def.build = [](const CommandState& state, const CommandContext&) {
    Built built;
    built.def = {{kDiameter, state.text(kDiameter)}};
    return built;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext&) {
    state.setText(kDiameter, feature.value(kDiameter).toString());
  };
  cmd::addCutterChoice(def, model, kDiameter,
                       {QStringLiteral("dogbone"),
                        [](const QJsonObject& tool, CommandState& state, const CommandContext& context) {
                          cmd::setCutterLength(state, kDiameter, tool.value(kDiameter).toDouble(), context);
                        },
                        {kDiameter},
                        {}});
  return def;
}

void choose(const CommandDef& def, CommandState& state, const ToolModel& model, const QString& key) {
  state.setChoice(cmd::kCutterInput, key);
  def.inputs.at(0).onChange(state, model);
}

void chosenToolTests() {
  ToolModel model;
  const CommandDef def = command(model);
  CHECK(def.inputs.size() == 3);
  CHECK(def.inputs.at(0).id == cmd::kCutterInput);
  CHECK(def.inputs.at(2).id == kDiameter);
  CommandState state;
  state.setChoice(cmd::kCutterInput, cmd::kCutterTyped);
  state.setText(kDiameter, QStringLiteral("3 mm"));
  def.init(state, model);
  const auto choices = [&] { return def.inputs.at(0).choicesFor(state); };
  // The design's at once, the libraries' once they were read.
  CHECK(choices().size() == 2);
  CHECK(choices().at(0).first == cmd::kCutterTyped);
  CHECK(choices().at(1).first == kDesignKey);
  model.waiting();
  CHECK(choices().size() == 3);
  const QVector<ChoicePickerRow> rows = def.inputs.at(0).choicePicker(state);
  CHECK(rows.size() == 2);
  CHECK(rows.at(0).heading != rows.at(1).heading);
  CHECK(rows.at(0).shortLabel == QStringLiteral("T1 6 mm flat"));
  CHECK(rows.at(1).shortLabel == QStringLiteral("8 mm flat"));
  // Sizes typed here: nothing of a tool in the definition.
  CHECK(!def.build(state, model).def.contains(QStringLiteral("cutter")));
  choose(def, state, model, kLibraryKey);
  CHECK(state.text(kDiameter) == QStringLiteral("8 mm"));
  const QJsonObject cutter = def.build(state, model).def.value(QStringLiteral("cutter")).toObject();
  CHECK(cutter.value(QStringLiteral("key")).toString() == kLibraryKey);
  CHECK(def.inputs.at(1).noteFor(state).isEmpty());
  // A preview 25 mm deep: the 22 mm one is short, the 30 mm one is not.
  QJsonObject report{{QStringLiteral("cut_depth"), 25.0}};
  CHECK(def.previewReported(report, state));
  CHECK(!def.previewReported(report, state));
  CHECK(!def.inputs.at(0).choicePicker(state).at(0).tag.isEmpty());
  CHECK(def.inputs.at(0).choicePicker(state).at(1).tag.isEmpty());
  CHECK(def.inputs.at(1).noteFor(state).isEmpty());
  choose(def, state, model, kDesignKey);
  CHECK(def.inputs.at(1).noteFor(state).noticeLevel == NoticeLevel::Warning);
  CHECK(!def.inputs.at(1).noteFor(state).notice.isEmpty());
  // A size typed after it is one's own.
  state.setText(kDiameter, QStringLiteral("7 mm"));
  def.inputs.at(2).onChange(state, model);
  CHECK(state.choice(cmd::kCutterInput) == cmd::kCutterTyped);
  CHECK(!def.build(state, model).def.contains(QStringLiteral("cutter")));
}

void changedToolTests() {
  ToolModel model;
  const CommandDef def = command(model);
  const QJsonObject feature{
      {kDiameter, QStringLiteral("8 mm")},
      {QStringLiteral("cutter"),
       toolOf(kLibraryKey, QStringLiteral("8 mm flat"), 0, 8.0, 30.0).value(QStringLiteral("cutter")).toObject()}};
  // The library's tool is 9 mm now.
  model.libraryDiameter = 9.0;
  CommandState state;
  def.load(feature, state, model);
  // While the libraries are read the tool is listed by its name.
  CHECK(def.inputs.at(0).choicesFor(state).at(1).second == QStringLiteral("8 mm flat"));
  CHECK(def.inputs.at(1).noteFor(state).isEmpty());
  model.waiting();
  CHECK(def.build(state, model).def == feature);
  const InputNote note = def.inputs.at(1).noteFor(state);
  CHECK(note.actions.size() == 1);
  CHECK(!note.notice.isEmpty());
  def.inputs.at(1).onNoteEdit(0, state, model);
  CHECK(state.text(kDiameter) == QStringLiteral("9 mm"));
  CHECK(def.inputs.at(1).noteFor(state).isEmpty());
}

void missingToolTests() {
  ToolModel model;
  const CommandDef def = command(model);
  const QJsonObject feature{
      {kDiameter, QStringLiteral("5 mm")},
      {QStringLiteral("cutter"), toolOf(QStringLiteral("user/library/other/t-9"), QStringLiteral("5 mm flat"), 0, 5.0, 20.0)
                                     .value(QStringLiteral("cutter"))
                                     .toObject()}};
  CommandState state;
  def.load(feature, state, model);
  model.waiting();
  CHECK(def.inputs.at(0).choicesFor(state).size() == 4);
  CHECK(!def.inputs.at(1).noteFor(state).notice.isEmpty());
  CHECK(def.inputs.at(1).noteFor(state).actions.isEmpty());
  CHECK(def.build(state, model).def == feature);
  // An answer that comes after the panel closed is left.
  def.load(feature, state, model);
  def.ended(true);
  model.waiting();
  CHECK(def.inputs.at(0).choicesFor(state).size() == 2);
  // A feature saved before mitcad#7226: its sizes typed here.
  CommandState old;
  def.load({{kDiameter, QStringLiteral("5 mm")}}, old, model);
  CHECK(old.choice(cmd::kCutterInput) == cmd::kCutterTyped);
  CHECK(def.build(old, model).def == QJsonObject({{kDiameter, QStringLiteral("5 mm")}}));
}

} // namespace

int cutterChoiceTests() {
  failures = 0;
  chosenToolTests();
  changedToolTests();
  missingToolTests();
  if (failures == 0) {
    std::printf("cutter choice tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(cutterChoiceTests);
