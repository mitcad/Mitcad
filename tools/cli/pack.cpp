// SPDX-License-Identifier: MIT
#include "pack.hpp"

#include <iostream>
#include <map>
#include <optional>

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

#include "files/DrawingPack.hpp"
#include "framework/UserText.hpp"
#include "import.hpp"

namespace mitcad::cli {

const char* const kPackUsage = R"(  mitcad-cli pack <plan.json> [--json]
      Export Drawing Pack without a window (File › Project › Export Drawing
      Pack…): the designs of a project read as their saved files (or saved
      versions) and computed, and the STEP, 3MF, drawing PDF, face DXF and
      Flat Pattern DXF files the plan chooses written into one folder by the
      commands their single exports run, each named <prefix>_<stamp>_<item>.
      The plan: {"project", "folder", "prefix", "stamp", "schema",
      "refinement", "taken", "designs": [{"path", "version", "picks":
      [{"row": "design" | <component uid> | <body uid>, "items": ["step",
      "3mf", "drawings", "faces", "flat_patterns"]}], "faces": [{"body",
      "face", "occurrence"}]}]}; "taken" (number, skip or replace) is what
      happens to a name the pack has twice or the folder has already; left
      out, such names are listed and nothing is written. Prints a line per
      file (Written, Failed with the reason, Skipped) and per kind a pick
      asks of a row that does not offer it (Unavailable, with why); exits
      with 1 when a design cannot be read or a file fails.
)";

namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

std::string out(const QString& text) { return text.toStdString(); }

} // namespace

int pack(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {}, {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 1) {
    return usage("pack needs a plan");
  }
  QFile file(QString::fromStdString(a.positional[0]));
  if (!file.open(QIODevice::ReadOnly)) {
    std::cerr << "mitcad-cli: cannot read " << a.positional[0] << "\n";
    return 1;
  }
  const QJsonObject plan = QJsonDocument::fromJson(file.readAll()).object();
  const QString root = QDir::cleanPath(text(plan, "project"));
  const QString folder = QDir::cleanPath(text(plan, "folder"));
  if (root.isEmpty() || folder.isEmpty()) {
    return usage("the plan needs a project and a folder");
  }
  pack::Options options;
  if (!text(plan, "schema").isEmpty()) {
    options.schema = text(plan, "schema");
  }
  if (!text(plan, "refinement").isEmpty()) {
    options.refinement = text(plan, "refinement");
  }
  const QString taken = text(plan, "taken");

  // Each design read once, its outputs chosen from what it offers.
  std::map<QString, rust::Box<Document>> read;
  QVector<pack::Output> outputs;
  QJsonArray unreadable;
  QJsonArray unavailable;
  for (const QJsonValue& value : plan.value(QStringLiteral("designs")).toArray()) {
    const QJsonObject design = value.toObject();
    const QString path = text(design, "path");
    const QString version = text(design, "version");
    QVector<pack::PickedFace> faces;
    for (const QJsonValue& faceValue : design.value(QStringLiteral("faces")).toArray()) {
      const QJsonObject face = faceValue.toObject();
      faces.append({path, text(face, "body"), text(face, "face"), text(face, "occurrence")});
    }
    try {
      rust::Box<Document> document = pack::readDesign(root, path, version, nullptr);
      const QJsonObject survey = pack::survey(*document, path);
      const QJsonArray picks = design.value(QStringLiteral("picks")).toArray();
      outputs += pack::outputsOf(path, version, survey, picks, faces);
      // What a pick asks for that the row does not offer, and why.
      const QJsonArray rows = survey.value(QStringLiteral("rows")).toArray();
      for (const QJsonValue& pickValue : picks) {
        const QJsonObject pick = pickValue.toObject();
        for (const QJsonValue& rowValue : rows) {
          const QJsonObject row = rowValue.toObject();
          const QString which = text(row, "row");
          const QString key = which == QLatin1String("design")      ? QStringLiteral("design")
                              : which == QLatin1String("component") ? text(row, "component")
                                                                    : text(row, "body");
          if (key != text(pick, "row")) {
            continue;
          }
          for (const QJsonValue& kindValue : pick.value(QStringLiteral("items")).toArray()) {
            pack::Kind kind = pack::Kind::Step;
            if (!pack::kindOfKey(kindValue.toString(), &kind) || !pack::itemsOf(row, kind, rows, faces).isEmpty()) {
              continue;
            }
            const QString note = kind == pack::Kind::Faces ? QStringLiteral("no face given") : pack::noteOf(row, kind);
            unavailable.append(QJsonObject{{QStringLiteral("design"), path},
                                           {QStringLiteral("row"), text(row, "name")},
                                           {QStringLiteral("kind"), kindValue.toString()},
                                           {QStringLiteral("note"), note}});
            std::cout << "Unavailable: " << out(path) << ": " << out(text(row, "name")) << " ("
                      << out(kindValue.toString()) << "): " << out(note) << "\n";
          }
        }
      }
      read.emplace(path + QLatin1Char('\n') + version, std::move(document));
    } catch (const std::exception& e) {
      unreadable.append(QJsonObject{{QStringLiteral("design"), path}, {QStringLiteral("error"), e.what()}});
      std::cout << "Unreadable: " << out(path) << ": " << e.what() << "\n";
    }
  }
  for (pack::Output& output : outputs) {
    output.resolution = taken;
  }
  const QString stamp = text(plan, "stamp");
  const int unresolved = pack::nameOutputs(outputs, text(plan, "prefix"), stamp, folder);
  if (unresolved > 0) {
    for (const pack::Output& output : std::as_const(outputs)) {
      if (!output.conflict.isEmpty()) {
        std::cout << "Taken: " << out(output.name) << " (" << out(output.from) << "): " << out(output.conflict)
                  << "\n";
      }
    }
    std::cerr << "mitcad-cli: " << unresolved
              << " name(s) taken; give \"taken\" (number, skip or replace) in the plan\n";
    return 1;
  }
  if (!QDir().mkpath(folder)) {
    std::cerr << "mitcad-cli: cannot make the folder " << out(folder) << "\n";
    return 1;
  }
  for (auto& [key, document] : read) {
    QVector<pack::Output*> mine;
    for (pack::Output& output : outputs) {
      if (output.design + QLatin1Char('\n') + output.version == key) {
        mine.append(&output);
      }
    }
    pack::writeOutputs(*document, mine, folder, options);
  }

  int written = 0;
  int failed = 0;
  QJsonArray files;
  for (const pack::Output& output : std::as_const(outputs)) {
    QString state;
    switch (output.state) {
    case pack::Output::State::Written:
      state = QStringLiteral("written");
      ++written;
      break;
    case pack::Output::State::Failed:
      state = QStringLiteral("failed");
      ++failed;
      break;
    case pack::Output::State::Skipped:
    case pack::Output::State::Waiting:
      state = QStringLiteral("skipped");
      break;
    }
    QJsonObject entry{{QStringLiteral("name"), output.name},
                      {QStringLiteral("design"), output.design},
                      {QStringLiteral("from"), output.from},
                      {QStringLiteral("kind"), text(output.item, "kind")},
                      {QStringLiteral("conflict"), output.conflict},
                      {QStringLiteral("state"), state}};
    if (!output.error.isEmpty()) {
      entry.insert(QStringLiteral("error"), output.error);
    }
    if (!output.note.isEmpty()) {
      entry.insert(QStringLiteral("note"), output.note);
    }
    files.append(entry);
    if (!a.flag("--json")) {
      if (output.state == pack::Output::State::Written) {
        std::cout << "Written: " << out(output.name) << " (" << out(output.from) << ")"
                  << (output.note.isEmpty() ? std::string() : ". " + out(output.note)) << "\n";
      } else if (output.state == pack::Output::State::Failed) {
        // The agents' text of the refusal: its detail with the names.
        std::cout << "Failed: " << out(output.name) << " (" << out(output.from) << "): "
                  << out(agentText(output.error)) << "\n";
      } else {
        std::cout << "Skipped: " << out(output.name) << " (" << out(output.from) << ")\n";
      }
    }
  }
  if (a.flag("--json")) {
    const QJsonObject answer{{QStringLiteral("folder"), folder},       {QStringLiteral("files"), files},
                             {QStringLiteral("written"), written},     {QStringLiteral("failed"), failed},
                             {QStringLiteral("unreadable"), unreadable},
                             {QStringLiteral("unavailable"), unavailable}};
    std::cout << QJsonDocument(answer).toJson(QJsonDocument::Compact).toStdString() << "\n";
  } else {
    std::cout << "Pack: " << written << " written, " << failed << " failed, " << unreadable.size()
              << " design(s) unreadable\n";
  }
  return failed > 0 || !unreadable.isEmpty() ? 1 : 0;
}

} // namespace mitcad::cli
