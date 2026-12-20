// SPDX-License-Identifier: MIT
#include "drafting.hpp"

#include <algorithm>
#include <cctype>
#include <exception>
#include <filesystem>
#include <system_error>
#include <iostream>
#include <string>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

#include "import.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"

namespace mitcad::cli {
namespace {

// A path's extension in lower case, with its dot ("" without one).
std::string extension(const std::string& path) {
  std::string text = std::filesystem::path(path).extension().string();
  std::transform(text.begin(), text.end(), text.begin(),
                 [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
  return text;
}

// A JSON answer as an object.
QJsonObject object_of(const std::string& json) {
  return QJsonDocument::fromJson(QByteArray::fromStdString(json)).object();
}

// Each warning of an answer on standard error.
void print_warnings(const QJsonObject& answer) {
  for (const QJsonValue warning : answer.value(QStringLiteral("warnings")).toArray()) {
    std::cerr << "warning: " << warning.toString().toStdString() << "\n";
  }
}

// Whether a path names a plot's file: .pdf or .svg.
bool is_plot_file(const std::string& path) {
  const std::string kind = extension(path);
  return kind == ".pdf" || kind == ".svg";
}

// The drawing's sheets written as a plot (export_drawing of a kept drawing:
// every sheet, or the one of index `sheet` from 0); the answer.
std::string export_plot(mitcad::Document& document, const std::string& drawing, const std::string& path,
                        const std::string& title, int sheet) {
  std::string command = R"({"cmd": "export_drawing", "path": )" + json_string(path) + R"(, "drawing": )" +
                        json_string(drawing) + R"(, "title": )" + json_string(title);
  if (sheet >= 0) {
    command += R"(, "sheet": )" + std::to_string(sheet);
  }
  command += "}";
  return std::string(document.command(command));
}

// "Plotted out.pdf: drawing D1, 2 sheets".
void print_plotted(const std::string& path, const std::string& drawing, const QJsonObject& answer) {
  std::cout << "Plotted " << path << ": drawing " << drawing << ", "
            << answer.value(QStringLiteral("sheets")).toInt() << " sheets\n";
  print_warnings(answer);
}

// A whole number from 1, or 0.
int positive(const std::string& text) {
  try {
    std::size_t used = 0;
    const int number = std::stoi(text, &used);
    return used == text.size() && number > 0 ? number : 0;
  } catch (const std::exception&) {
    return 0;
  }
}

// "LINE 34, CIRCLE 7" from the import's counts by type.
std::string counts(const QJsonObject& by_type) {
  std::string out;
  for (auto it = by_type.begin(); it != by_type.end(); ++it) {
    if (!out.empty()) {
      out += ", ";
    }
    out += it.key().toStdString() + " " + std::to_string(it.value().toInt());
  }
  return out;
}

} // namespace

bool is_dxf(const std::string& path) { return extension(path) == ".dxf"; }

bool is_dwg(const std::string& path) { return extension(path) == ".dwg"; }

namespace {

// The import of a .dxf or .dwg file as a new design's drawing: its model
// command (drafting_import_dxf, drafting_import_dwg), with the name given,
// the model space fitted (`fit`) and Recover (--recover, mitcad#5229).
std::string import_command(const Arguments& a, const std::string& input, bool fit) {
  std::string command = std::string(R"({"cmd": ")") +
                        (is_dwg(input) ? "drafting_import_dwg" : "drafting_import_dxf") + R"(", "path": )" +
                        json_string(input);
  if (fit) {
    command += R"(, "fit_model": true)";
  }
  if (const std::string* name = a.option("--name")) {
    command += R"(, "name": )" + json_string(*name);
  }
  if (a.flag("--recover")) {
    command += R"(, "recover": true)";
  }
  return command + "}";
}

// What Recover mended (mitcad#5229): its summary on standard output, where
// each fault was on standard error.
void print_recovered(const QJsonObject& answer) {
  const QJsonObject recovered = answer.value(QStringLiteral("recovered")).toObject();
  if (recovered.isEmpty()) {
    return;
  }
  std::cout << recovered.value(QStringLiteral("summary")).toString().toStdString() << "\n";
  for (const QJsonValue detail : recovered.value(QStringLiteral("details")).toArray()) {
    std::cerr << "recovered: " << detail.toString().toStdString() << "\n";
  }
}

} // namespace

int convert_dxf(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--name", "--format"}, {"--json", "--recover"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2 || !(is_dxf(a.positional[0]) || is_dwg(a.positional[0]))) {
    return usage("convert needs a .dxf or .dwg file and an output file");
  }
  const std::string& input = a.positional[0];
  const std::string& output = a.positional[1];
  const std::string kind = extension(output);
  // The file's drawing plotted (mitcad#4749): a sheet without a viewport
  // shows the whole model space.
  if (is_plot_file(output)) {
    if (a.option("--format") != nullptr) {
      return usage("--format is for a design (.mitcad)");
    }
    rust::Box<mitcad::Document> document = mitcad::new_document();
    const std::string imported(document->command(import_command(a, input, true)));
    const QJsonObject r = object_of(imported);
    const std::string drawing = r.value(QStringLiteral("drawing")).toString().toStdString();
    const std::string plotted =
        export_plot(*document, drawing, output, std::filesystem::path(input).stem().string(), -1);
    if (a.flag("--json")) {
      std::cout << R"({"import": )" << imported << R"(, "plot": )" << plotted << "}\n";
      return 0;
    }
    std::cout << "Read " << input << ": " << r.value(QStringLiteral("entities")).toInt() << " entities, "
              << r.value(QStringLiteral("refused")).toInt() << " not read, "
              << r.value(QStringLiteral("defects")).toArray().size() << " defects\n";
    print_recovered(r);
    print_warnings(r);
    print_plotted(output, r.value(QStringLiteral("name")).toString().toStdString(), object_of(plotted));
    return 0;
  }
  if (kind != ".mitcad") {
    return usage("convert writes a .dxf or .dwg file's drawing as a design (.mitcad) or plots it (.pdf, .svg)");
  }
  std::string format = "auto";
  if (const std::string* given = a.option("--format")) {
    if (*given == "v3") {
      format = "project";
    } else if (*given == "v2") {
      format = "single";
    } else if (*given != "auto") {
      return usage("--format is v2, v3 or auto");
    }
  }
  // A new design with the file's drawing, as File > Open of a .dxf file
  // makes it: the model space holds the file's entities, with a sheet for
  // each of its layouts (one when it has none). A damaged file with
  // --recover is read as far as it can be, then audited (mitcad#5229); the
  // file itself is never written.
  rust::Box<mitcad::Document> document = mitcad::new_document();
  const std::string result(document->command(import_command(a, input, false)));
  const std::string text(document->save_design(output, format));
  if (a.flag("--json")) {
    std::cout << result << "\n";
    return 0;
  }
  const QJsonObject r = QJsonDocument::fromJson(QByteArray::fromStdString(result)).object();
  const QJsonObject units = r.value(QStringLiteral("units")).toObject();
  std::cout << "Converted " << input << ": drawing " << r.value(QStringLiteral("name")).toString().toStdString()
            << ", unit " << units.value(QStringLiteral("unit")).toString().toStdString() << ", "
            << r.value(QStringLiteral("entities")).toInt() << " entities read";
  const std::string read = counts(r.value(QStringLiteral("read")).toObject());
  if (!read.empty()) {
    std::cout << " (" << read << ")";
  }
  std::cout << ", " << r.value(QStringLiteral("refused")).toInt() << " not read";
  const std::string not_read = counts(r.value(QStringLiteral("not_read")).toObject());
  if (!not_read.empty()) {
    std::cout << " (" << not_read << ")";
  }
  std::cout << ", " << r.value(QStringLiteral("defects")).toArray().size() << " defects\n";
  print_recovered(r);
  std::cout << "Wrote " << output << " (version " << json_count(text, "version") << ", " << text.size()
            << " bytes)\n";
  for (const QJsonValue warning : r.value(QStringLiteral("warnings")).toArray()) {
    std::cerr << "warning: " << warning.toString().toStdString() << "\n";
  }
  for (const QJsonValue defect : r.value(QStringLiteral("defects")).toArray()) {
    const QJsonObject d = defect.toObject();
    // A DXF file's defect by its line, a .dwg drawing's by its object's
    // handle.
    const std::string where = d.contains(QStringLiteral("handle"))
                                  ? "object " + d.value(QStringLiteral("handle")).toString().toStdString()
                                  : "line " + std::to_string(d.value(QStringLiteral("line")).toInt());
    std::cerr << "defect: " << where << ", " << d.value(QStringLiteral("type")).toString().toStdString() << ": "
              << d.value(QStringLiteral("reason")).toString().toStdString() << "\n";
  }
  return 0;
}

int convert_to_dxf(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--drawing", "--block", "--version"}, {"--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2 || !is_dxf(a.positional[1])) {
    return usage("convert needs a design and a .dxf file");
  }
  const std::string* given = a.option("--drawing");
  const std::string drawing = given != nullptr ? *given : std::string("D1");
  std::string command = R"({"cmd": "drafting_export_dxf", "drawing": )" + json_string(drawing) +
                        R"(, "path": )" + json_string(a.positional[1]);
  if (const std::string* block = a.option("--block")) {
    command += R"(, "block": )" + json_string(*block);
  }
  // The DXF version written (mitcad#5131): r2000 to r2018; the drawing's
  // own without it.
  if (const std::string* version = a.option("--version")) {
    command += R"(, "version": )" + json_string(*version);
  }
  command += "}";
  rust::Box<mitcad::Document> document = open_document(a.positional[0]);
  const std::string result(document->command(command));
  if (a.flag("--json")) {
    std::cout << result << "\n";
    return 0;
  }
  const QJsonObject r = object_of(result);
  std::cout << "Wrote " << a.positional[1] << ": drawing " << drawing << ", version "
            << r.value(QStringLiteral("version")).toString().toStdString() << ", "
            << r.value(QStringLiteral("layouts")).toInt() << " layouts, "
            << static_cast<long long>(r.value(QStringLiteral("bytes")).toDouble()) << " bytes\n";
  // What the version written has no form for, written in one it has or
  // left out (mitcad#5131), and what else the export says.
  for (const QJsonValue note : r.value(QStringLiteral("notes")).toArray()) {
    std::cerr << "note: " << note.toString().toStdString() << "\n";
  }
  return 0;
}

int plot(const std::vector<std::string>& args) {
  Arguments a;
  std::string problem;
  if (!parse_arguments(args, {"--drawing", "--sheet", "--style-table", "--paper"},
                       {"--portrait", "--fit", "--no-lineweights", "--json"}, a, problem)) {
    return usage(problem);
  }
  if (a.positional.size() != 2 || !is_plot_file(a.positional[1])) {
    return usage("plot needs a design or a .dxf file and a .pdf or .svg file");
  }
  const std::string& input = a.positional[0];
  const std::string& output = a.positional[1];
  int sheet = -1;
  if (const std::string* number = a.option("--sheet")) {
    sheet = positive(*number) - 1;
    if (sheet < 0) {
      return usage("--sheet N names one sheet of the drawing, from 1");
    }
  }
  if (a.flag("--portrait") && a.option("--paper") == nullptr) {
    return usage("--portrait turns the paper of --paper");
  }
  // A .dxf file is read as a new design's drawing, its model space shown
  // on a sheet without a viewport; a design's drawing by --drawing (D1).
  rust::Box<mitcad::Document> document = mitcad::new_document();
  std::string drawing;
  if (is_dxf(input)) {
    if (a.option("--drawing") != nullptr) {
      return usage("--drawing names a design's drawing; a .dxf file has one");
    }
    const std::string imported(document->command(
        R"({"cmd": "drafting_import_dxf", "fit_model": true, "path": )" + json_string(input) + "}"));
    const QJsonObject r = object_of(imported);
    print_warnings(r);
    drawing = r.value(QStringLiteral("drawing")).toString().toStdString();
  } else {
    document = open_document(input);
    const std::string* given = a.option("--drawing");
    drawing = given != nullptr ? *given : std::string("D1");
  }
  // A plot style table of a file: loaded into the drawing, then taken by
  // its file name.
  std::string table;
  if (const std::string* style = a.option("--style-table")) {
    table = *style;
    std::error_code error;
    if (std::filesystem::is_regular_file(*style, error)) {
      document->command(R"({"cmd": "drafting_plot_style_table", "drawing": )" + json_string(drawing) +
                        R"(, "path": )" + json_string(*style) + "}");
      table = std::filesystem::path(*style).filename().string();
    }
  }
  // The plot settings given, for the sheet plotted or every sheet.
  std::string settings;
  if (a.option("--style-table") != nullptr) {
    settings += R"(, "style_table": )" + json_string(table);
  }
  if (const std::string* paper = a.option("--paper")) {
    settings += R"(, "paper": )" + json_string(*paper) + R"(, "orientation": )" +
                (a.flag("--portrait") ? std::string(R"("portrait")") : std::string(R"("landscape")"));
  }
  if (a.flag("--fit")) {
    settings += R"(, "fit": true)";
  }
  if (a.flag("--no-lineweights")) {
    settings += R"(, "lineweights": false)";
  }
  if (!settings.empty()) {
    const QJsonObject setup = object_of(std::string(
        document->query(R"({"query": "drafting_plot_setup", "drawing": )" + json_string(drawing) + "}")));
    const int sheets = static_cast<int>(setup.value(QStringLiteral("sheets")).toArray().size());
    for (int i = 0; i < sheets; ++i) {
      if (sheet >= 0 && i != sheet) {
        continue;
      }
      const QJsonObject set = object_of(std::string(
          document->command(R"({"cmd": "drafting_page_setup", "drawing": )" + json_string(drawing) +
                            R"(, "sheet": )" + std::to_string(i) + settings + "}")));
      print_warnings(set);
    }
  }
  const std::string plotted =
      export_plot(*document, drawing, output, std::filesystem::path(input).stem().string(), sheet);
  if (a.flag("--json")) {
    std::cout << plotted << "\n";
    return 0;
  }
  print_plotted(output, drawing, object_of(plotted));
  return 0;
}

} // namespace mitcad::cli
