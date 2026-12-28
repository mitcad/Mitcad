// SPDX-License-Identifier: MIT
#include "DrawingPack.hpp"

#include <QColor>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>

#include "../framework/Appearances.hpp"
#include "../framework/Json.hpp"
#include "../framework/OpeningDesign.hpp"
#include "LeftOutWings.hpp"

namespace mitcad::pack {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// A document reports to the job's control while this lives.
class Attached {
public:
  Attached(Document& document, const JobControl* control) : m_document(document), m_attached(control != nullptr) {
    if (m_attached) {
      m_document.attach_job(*control);
    }
  }
  ~Attached() {
    if (m_attached) {
      m_document.detach_job();
    }
  }
  Attached(const Attached&) = delete;
  Attached& operator=(const Attached&) = delete;

private:
  Document& m_document;
  bool m_attached;
};

QJsonObject run(Document& document, const QJsonObject& command) {
  return parseObject(document.command(rustStr(compactJson(command))));
}

QJsonArray queryArray(const Document& document, const char* query) {
  return parseJson(document.query(rustStr(compactJson({{QStringLiteral("query"), QLatin1String(query)}})))).array();
}

} // namespace

rust::Box<Document> readDesign(const QString& root, const QString& path, const QString& version,
                               const JobControl* control) {
  const QString file = QDir::cleanPath(QDir(root).filePath(path));
  const QByteArray fileBytes = file.toUtf8();
  const auto load = [&]() -> rust::Box<Document> {
    if (version.isEmpty()) {
      return load_design(rustStr(fileBytes));
    }
    const QByteArray rootBytes = root.toUtf8();
    const QByteArray versionBytes = version.toUtf8();
    const rust::Box<Project> project = open_project(rustStr(rootBytes));
    return load_version(*project, rustStr(versionBytes), rustStr(fileBytes));
  };
  const OpeningDesign opening; // the memory guard's words (mitcad#7468)
  rust::Box<Document> document = load();
  {
    const Attached attached(*document, control);
    if (version.isEmpty()) {
      // Linked components follow their files, relative to the design's,
      // as opening it does; a version keeps the bodies saved with it.
      run(*document, {{QStringLiteral("cmd"), QStringLiteral("update_links")},
                      {QStringLiteral("base"), QFileInfo(file).absolutePath()}});
    }
    run(*document, {{QStringLiteral("cmd"), QStringLiteral("recompute")}});
    // Connectors the first BUILD rule placed, placed by the current one as
    // opening the design does; a refusal leaves it as it was read.
    try {
      run(*document, {{QStringLiteral("cmd"), QStringLiteral("build_upgrade")}});
    } catch (const std::exception&) {
    }
  }
  return document;
}

QJsonObject survey(const Document& document, const QString& path) {
  const QJsonObject request{{QStringLiteral("name"), QFileInfo(path).completeBaseName()}};
  return parseObject(document.pack_items(rustStr(compactJson(request))));
}

QJsonObject viewColors(const Document& document) {
  QJsonObject colors;
  const QVector<Appearance> appearances = appearancesOf(queryArray(document, "appearances"));
  for (const QJsonValue& value : queryArray(document, "bodies")) {
    const QJsonObject body = value.toObject();
    const Appearance* appearance = findAppearance(appearances, text(body, "appearance"));
    const QColor color = appearance != nullptr ? appearance->displayColor : QColor();
    if (color.isValid()) {
      colors.insert(text(body, "uid"), QJsonArray{color.redF(), color.greenF(), color.blueF()});
    }
  }
  return colors;
}

int nameOutputs(QVector<Output>& outputs, const QString& prefix, const QString& stamp, const QString& folder) {
  QJsonArray files;
  for (const Output& output : std::as_const(outputs)) {
    QJsonObject file{{QStringLiteral("stem"), text(output.item, "stem")},
                     {QStringLiteral("extension"), extensionOf(output.item)},
                     // Written ones keep their names; they are not written again.
                     {QStringLiteral("include"), output.state != Output::State::Written}};
    if (!output.resolution.isEmpty()) {
      file.insert(QStringLiteral("resolution"), output.resolution);
    }
    files.append(file);
  }
  QJsonArray existing;
  if (!folder.isEmpty()) {
    for (const QString& name : QDir(folder).entryList(QDir::Files | QDir::Hidden)) {
      existing.append(name);
    }
  }
  const QJsonObject request{{QStringLiteral("prefix"), prefix},
                            {QStringLiteral("stamp"), stamp},
                            {QStringLiteral("existing"), existing},
                            {QStringLiteral("files"), files}};
  const QJsonObject answer = parseObject(pack_file_names(rustStr(compactJson(request))));
  const QJsonArray named = answer.value(QStringLiteral("files")).toArray();
  for (qsizetype i = 0; i < outputs.size() && i < named.size(); ++i) {
    Output& output = outputs[i];
    if (output.state == Output::State::Written) {
      continue;
    }
    const QJsonObject file = named.at(i).toObject();
    output.name = text(file, "name");
    output.conflict = file.value(QStringLiteral("conflict")).toString();
    output.write = file.value(QStringLiteral("write")).toBool();
  }
  return answer.value(QStringLiteral("unresolved")).toInt();
}

int writeOutputs(Document& document, QVector<Output*>& outputs, const QString& folder, const Options& options) {
  QJsonArray items;
  QVector<Output*> sent;
  for (Output* output : std::as_const(outputs)) {
    if (output->state == Output::State::Written) {
      continue;
    }
    if (!output->write) {
      output->state = Output::State::Skipped;
      output->error.clear();
      continue;
    }
    QJsonObject item = output->item;
    item.insert(QStringLiteral("path"), QDir(folder).filePath(output->name));
    if (output->resolution == QLatin1String("replace")) {
      item.insert(QStringLiteral("replace"), true);
    }
    items.append(item);
    sent.append(output);
  }
  if (sent.isEmpty()) {
    return 0;
  }
  const QString design = sent.first()->design;
  const QJsonObject request{{QStringLiteral("title"), QFileInfo(design).completeBaseName()},
                            {QStringLiteral("colors"), viewColors(document)},
                            {QStringLiteral("schema"), options.schema},
                            {QStringLiteral("unit"), options.unit},
                            {QStringLiteral("refinement"), options.refinement},
                            {QStringLiteral("items"), items}};
  const QJsonObject answer = parseObject(document.export_pack_items(rustStr(compactJson(request))));
  const QJsonArray results = answer.value(QStringLiteral("items")).toArray();
  int written = 0;
  for (qsizetype i = 0; i < sent.size(); ++i) {
    const QJsonObject result = results.at(i).toObject();
    Output* output = sent[i];
    if (result.value(QStringLiteral("written")).toBool()) {
      output->state = Output::State::Written;
      output->error.clear();
      const QJsonObject exported = result.value(QStringLiteral("result")).toObject();
      output->note = leftOutWings(exported.value(QStringLiteral("left_out")).toArray()).join(QLatin1Char(' '));
      ++written;
    } else {
      output->state = Output::State::Failed;
      output->error = text(result, "error");
    }
  }
  return written;
}

} // namespace mitcad::pack
