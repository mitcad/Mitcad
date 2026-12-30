// SPDX-License-Identifier: MIT
// mitcad-cli library (mitcad#64, mitcad#63): component libraries in git
// repositories, fetched into the cache
// (MITCAD_LIBRARIES_DIR, or --libraries), shown, searched and compared;
// a library of one's own made, filled and checked. mitcad-cli parts: the
// parts list of a design with the designations of its library parts.
#include "library.hpp"

#include <cstdio>
#include <fstream>
#include <iostream>
#include <sstream>

namespace mitcad::cli {

const char* const kLibraryUsage = R"(  mitcad-cli library fetch <url> [--git] [--libraries DIR] [--json]
      Fetches a component library (a git repository with
      mitcad-library.json at its root) into the cache of libraries
      (--libraries, else MITCAD_LIBRARIES_DIR, else the user's data
      folder): a bare clone, updated by later fetches
      without removing versions. Lists its versions (tags, then the
      unreleased tip). https:// and http:// addresses need no git program;
      folders do, and --git fetches every address (SSH too) with the
      installed git program.
  mitcad-cli library list [--libraries DIR] [--json]
  mitcad-cli library show <url|id> [--rev R] [--libraries DIR] [--json]
      A fetched library at a version (default the newest): its components
      with their sizes, licence and versions.
  mitcad-cli library search [<words>] [--license SPDX]... [--unlicensed] [--role R] [--system T/S/G]
                            [--kind K] [--size S] [--mount M] [--supplier S] [--part-number N] [--language CODE]
                            [--libraries DIR] [--json]
      Components of the fetched libraries, by words (also sizes, standards,
      suppliers and part numbers), the best match first, with the given licences; items without a licence only with --unlicensed.
      The words are English; with --language (fi, pt_BR) they may be that
      language's too. Names stay in English.
      BUILD parts by their role (profile, connector, fastener, panel,
      linear, cap), slot system (B/8/30: type, slot width, series; B/8 any
      series), a linear part's kind (carriage, nut, ...) or a timber kind
      (timber, wood, outer, angle, hanger, post_base) and size (what it
      goes with: a rail's size, a shaft's diameter), a panel's mount (face:
      sheets), supplier and part number (also a size's own). Timber parts
      are listed only when their kind or mount face is asked for.
  mitcad-cli library candidates [<words>] (--junction <junction.json> | --role R [--system T/S/G] [--kind K] [--size S]
                                [--mount M]) [--libraries DIR] [--json]
      The BUILD parts that fit a junction of two profiles (an entry of the
      build_junctions query, as JSON in a file; one of timber members, with
      its wood, takes wood fasteners and outer connectors), or a role with a slot
      system, kind or size, best first; then those that nearly fit, with
      the reason.
  mitcad-cli library diff <id> <from> <to> [--url URL] [--part <component>[:<size>]]... [--json]
      What changes for library parts from one version to another.
  mitcad-cli library init <folder> --id ID --name NAME [--license SPDX] [--author NAME]...
                          [--description TEXT] [--homepage URL]
      Makes a folder a library of one's own (a manifest, a licence note, a
      Mitcad project with a git repository). --homepage: its https web
      page, which Insert from Library's attribution names.
  mitcad-cli library add <folder> <design.mitcad> --id ID [--name N] [--category C] [--standard S]
                         [--keyword K]... [--license SPDX] [--designation PATTERN] [--preview <png>]
                         [--part <id>[:<name>]=<body>[,<body>...]]...
      Adds a design to it as a component (its manifest entry, the design as
      a single file, the preview image); record and push the folder as a
      project (version save, remote add). --part makes a design of several
      parts: each part a group of its bodies by name, inserted as a
      component of its own with the same options.
  mitcad-cli library index <folder> [--json]
      Writes the library's index (mitcad-library-index.json, beside the
      manifest): the sizes, options, form fields, part numbers and mount
      frames of its designs, known from it without reading the designs.
      Write it again when a design has changed (library add does).
  mitcad-cli library check <folder> [--json]
      What is wrong with a library folder, also an index that does not
      match its designs; exit status 1 on errors.
  mitcad-cli library numbers [list | export | check <list.csv> | import <list.csv> | remove <supplier>]
                             [--libraries DIR] [--json]
      My Part Numbers: the user's own list of suppliers' part numbers for
      the sizes of library components, a file in the user's library folder
      (MITCAD_PRINT_LIBRARY_DIR, else the user's data folder). list: its
      suppliers and how many numbers each has; export: the list as CSV on
      the standard output; check: what an import would change; import:
      reads a CSV file whose first line names its columns (Designation,
      Supplier, Part Number, Material, Pieces in Pack, Product Page; the
      last three optional), each row for the size of a fetched library
      with exactly that designation; remove: a supplier's numbers.
  mitcad-cli parts <file.mitcad> [--json]
      The parts list: each component with how many times the design places
      it, library parts with their designation, version and licence.
      Library parts are inserted and updated with the commands
      insert_component (with "library") and update_library_parts of a
      script (run --open ... --save ...).
)";

namespace {

std::string json_text(const std::string& text) {
  std::string out = "\"";
  for (const char c : text) {
    switch (c) {
    case '"':
      out += "\\\"";
      break;
    case '\\':
      out += "\\\\";
      break;
    case '\n':
      out += "\\n";
      break;
    case '\r':
      out += "\\r";
      break;
    case '\t':
      out += "\\t";
      break;
    default:
      if (static_cast<unsigned char>(c) < 0x20) {
        char escaped[8];
        std::snprintf(escaped, sizeof escaped, "\\u%04x", static_cast<unsigned>(c));
        out += escaped;
      } else {
        out += c;
      }
    }
  }
  return out + "\"";
}

std::string json_list(const std::vector<std::string>& items) {
  std::string out = "[";
  for (const std::string& item : items) {
    out += (out.size() > 1 ? ", " : "") + json_text(item);
  }
  return out + "]";
}

int problem(const std::string& text) {
  std::cerr << "mitcad-cli: " << text << "\nusage:\n" << kLibraryUsage;
  return 2;
}

// The parts of a design of several parts (mitcad#2909) as `library add`'s
// `parts`: each --part is `<id>[:<name>]=<body>[,<body>...]`, the name the
// id when left out. Empty with `bad` set when one cannot be read.
std::string parts_json(const std::vector<std::string>& parts, std::string& bad) {
  std::string out = "[";
  for (const std::string& part : parts) {
    const std::size_t equals = part.find('=');
    if (equals == std::string::npos || equals == 0) {
      bad = part;
      return {};
    }
    const std::string head = part.substr(0, equals);
    const std::size_t colon = head.find(':');
    const std::string id = head.substr(0, colon);
    const std::string name = colon == std::string::npos ? id : head.substr(colon + 1);
    std::vector<std::string> bodies;
    std::size_t start = equals + 1;
    for (;;) {
      const std::size_t comma = part.find(',', start);
      const std::size_t end = comma == std::string::npos ? part.size() : comma;
      if (end > start) {
        bodies.push_back(part.substr(start, end - start));
      }
      if (comma == std::string::npos) {
        break;
      }
      start = comma + 1;
    }
    if (id.empty() || bodies.empty()) {
      bad = part;
      return {};
    }
    out += std::string(out.size() > 1 ? ", " : "") + R"({"id": )" + json_text(id) + R"(, "name": )" +
           json_text(name) + R"(, "bodies": )" + json_list(bodies) + "}";
  }
  return out + "]";
}

// Positional arguments and options (repeatable ones collect).
struct Parsed {
  std::vector<std::string> positional;
  std::vector<std::pair<std::string, std::string>> options;

  const std::string* one(const std::string& name) const {
    for (const auto& [key, value] : options) {
      if (key == name) {
        return &value;
      }
    }
    return nullptr;
  }
  std::vector<std::string> all(const std::string& name) const {
    std::vector<std::string> out;
    for (const auto& [key, value] : options) {
      if (key == name) {
        out.push_back(value);
      }
    }
    return out;
  }
  bool flag(const std::string& name) const { return one(name) != nullptr; }
};

bool parse(const std::vector<std::string>& args, std::size_t from, const std::vector<std::string>& with_value,
           const std::vector<std::string>& flags, Parsed& out, std::string& error) {
  const auto listed = [](const std::vector<std::string>& list, const std::string& name) {
    for (const std::string& item : list) {
      if (item == name) {
        return true;
      }
    }
    return false;
  };
  for (std::size_t i = from; i < args.size(); ++i) {
    const std::string& arg = args[i];
    if (arg.size() > 1 && arg[0] == '-') {
      if (listed(flags, arg)) {
        out.options.emplace_back(arg, "");
      } else if (listed(with_value, arg) && i + 1 < args.size()) {
        out.options.emplace_back(arg, args[++i]);
      } else {
        error = "unexpected argument '" + arg + "'";
        return false;
      }
    } else {
      out.positional.push_back(arg);
    }
  }
  return true;
}

bool read_text(const std::string& path, std::string& text) {
  std::ifstream in(path, std::ios::binary);
  if (!in) {
    return false;
  }
  std::ostringstream content;
  content << in.rdbuf();
  text = content.str();
  return true;
}

std::string base64(const std::string& data) {
  static const char* const kAlphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  std::string out;
  std::size_t i = 0;
  for (; i + 2 < data.size(); i += 3) {
    const unsigned n = (static_cast<unsigned char>(data[i]) << 16) | (static_cast<unsigned char>(data[i + 1]) << 8) |
                       static_cast<unsigned char>(data[i + 2]);
    out += kAlphabet[(n >> 18) & 63];
    out += kAlphabet[(n >> 12) & 63];
    out += kAlphabet[(n >> 6) & 63];
    out += kAlphabet[n & 63];
  }
  if (i < data.size()) {
    unsigned n = static_cast<unsigned char>(data[i]) << 16;
    if (i + 1 < data.size()) {
      n |= static_cast<unsigned char>(data[i + 1]) << 8;
    }
    out += kAlphabet[(n >> 18) & 63];
    out += kAlphabet[(n >> 12) & 63];
    out += i + 1 < data.size() ? kAlphabet[(n >> 6) & 63] : '=';
    out += '=';
  }
  return out;
}

// Runs a library command; prints JSON (--json) or text. Failures of a
// fetch and checks with errors are exit status 1.
int run(const std::string& command, bool json) {
  const rust::Box<mitcad::SyncControl> control = mitcad::new_sync_control();
  const std::string answer(mitcad::library_command(command, *control));
  if (json) {
    std::cout << answer << "\n";
    const bool failed = answer.find("\"error\":{") != std::string::npos ||
                        answer.find("\"ok\":false") != std::string::npos;
    return failed ? 1 : 0;
  }
  try {
    std::cout << std::string(mitcad::describe_library(command, answer));
  } catch (const rust::Error& error) {
    std::cerr << "mitcad-cli: " << error.what() << "\n";
    return 1;
  }
  return 0;
}

} // namespace

int library(const std::vector<std::string>& args) {
  Parsed a;
  std::string error;
  if (!parse(args, 1,
             {"--libraries", "--rev", "--url", "--part", "--license", "--id", "--name", "--author", "--description",
              "--category", "--standard", "--keyword", "--designation", "--preview", "--role", "--system", "--supplier",
              "--part-number", "--language", "--junction", "--kind", "--size", "--mount", "--homepage"},
             {"--json", "--unlicensed", "--git"}, a, error)) {
    return problem(error);
  }
  if (a.positional.empty()) {
    return problem(
        "library needs fetch, list, show, search, candidates, diff, init, add, index, check or numbers");
  }
  std::string root;
  if (const std::string* libraries = a.one("--libraries")) {
    root = *libraries;
  }
  mitcad::configure_libraries(R"({"root": )" + json_text(root) + "}");
  const std::string what = a.positional[0];
  const bool json = a.flag("--json");
  const std::size_t count = a.positional.size();
  const auto optional = [&a](const char* option, const char* field) {
    const std::string* value = a.one(option);
    return value == nullptr ? std::string() : std::string(", \"") + field + "\": " + json_text(*value);
  };
  if (what == "fetch" && count == 2) {
    const std::string useGit = a.flag("--git") ? R"(, "use_git": true)" : "";
    return run(R"({"cmd": "library_fetch", "url": )" + json_text(a.positional[1]) + useGit + "}", json);
  }
  if (what == "list" && count == 1) {
    return run(R"({"cmd": "library_list"})", json);
  }
  if (what == "show" && count == 2) {
    // Every component with its sizes is listed: the whole library is asked,
    // not one component (mitcad#7269).
    const std::string& which = a.positional[1];
    const bool url = which.find('/') != std::string::npos || which.find('\\') != std::string::npos ||
                     which.find(':') != std::string::npos;
    return run(R"({"cmd": "library_show", ")" + std::string(url ? "url" : "id") + "\": " + json_text(which) +
                   optional("--rev", "rev") + "}",
               json);
  }
  if (what == "search" && count <= 2) {
    std::string command = R"({"cmd": "library_search", "text": )" + json_text(count == 2 ? a.positional[1] : "");
    const std::vector<std::string> licenses = a.all("--license");
    if (!licenses.empty()) {
      command += R"(, "licenses": )" + json_list(licenses);
    }
    if (a.flag("--unlicensed")) {
      command += R"(, "unlicensed": true)";
    }
    command += optional("--role", "role") + optional("--system", "system") + optional("--kind", "kind") +
               optional("--size", "size") + optional("--mount", "mount") + optional("--supplier", "supplier") +
               optional("--part-number", "part_number") + optional("--language", "language");
    return run(command + "}", json);
  }
  if (what == "candidates" && count <= 2) {
    std::string command =
        R"({"cmd": "library_build_candidates", "text": )" + json_text(count == 2 ? a.positional[1] : "");
    if (const std::string* junction = a.one("--junction")) {
      std::string text;
      if (!read_text(*junction, text)) {
        std::cerr << "mitcad-cli: cannot read " << *junction << "\n";
        return 1;
      }
      // The file's JSON goes into the command as it is; the command
      // reads and checks it.
      command += R"(, "junction": )" + text;
    } else if (a.one("--role") == nullptr) {
      return problem("library candidates needs --junction or --role");
    }
    command += optional("--role", "role") + optional("--system", "system") + optional("--kind", "kind") +
               optional("--size", "size") + optional("--mount", "mount");
    return run(command + "}", json);
  }
  if (what == "diff" && count == 4) {
    std::string parts;
    for (const std::string& part : a.all("--part")) {
      const std::size_t colon = part.find(':');
      parts += std::string(parts.empty() ? "" : ", ") + R"({"component": )" + json_text(part.substr(0, colon)) +
               R"(, "config": )" +
               (colon == std::string::npos ? std::string("null") : json_text(part.substr(colon + 1))) + "}";
    }
    return run(R"({"cmd": "library_diff", "id": )" + json_text(a.positional[1]) + R"(, "from": )" +
                   json_text(a.positional[2]) + R"(, "to": )" + json_text(a.positional[3]) + optional("--url", "url") +
                   R"(, "parts": [)" + parts + "]}",
               json);
  }
  // What the lists read from the designs, kept in a file (mitcad#6102).
  if (what == "index" && count == 2) {
    return run(R"({"cmd": "library_index", "dir": )" + json_text(a.positional[1]) + "}", json);
  }
  if (what == "check" && count == 2) {
    return run(R"({"cmd": "library_check", "dir": )" + json_text(a.positional[1]) + "}", json);
  }
  if (what == "init" && count == 2) {
    if (a.one("--id") == nullptr || a.one("--name") == nullptr) {
      return problem("library init needs --id and --name");
    }
    const std::string command = R"({"cmd": "library_init", "dir": )" + json_text(a.positional[1]) +
                                optional("--id", "id") + optional("--name", "name") +
                                optional("--license", "license") + optional("--description", "description") +
                                optional("--homepage", "homepage") +
                                R"(, "authors": )" + json_list(a.all("--author")) + "}";
    const rust::Box<mitcad::SyncControl> control = mitcad::new_sync_control();
    const std::string answer(mitcad::library_command(command, *control));
    std::cout << answer << "\n";
    return 0;
  }
  if (what == "add" && count == 3) {
    if (a.one("--id") == nullptr) {
      return problem("library add needs --id");
    }
    // The design as one file: B-rep data of a project's store inside it.
    const rust::Box<mitcad::Document> document = mitcad::load_design(a.positional[2]);
    std::string command = R"({"cmd": "library_add", "dir": )" + json_text(a.positional[1]) +
                          R"(, "text": )" + json_text(std::string(document->to_json())) + optional("--id", "id") +
                          optional("--name", "name") + optional("--category", "category") +
                          optional("--standard", "standard") + optional("--license", "license") +
                          optional("--designation", "designation") + R"(, "keywords": )" +
                          json_list(a.all("--keyword"));
    // A design of several parts (mitcad#2909): its parts by their bodies.
    if (const std::vector<std::string> parts = a.all("--part"); !parts.empty()) {
      std::string bad;
      const std::string list = parts_json(parts, bad);
      if (!bad.empty()) {
        return problem("library add --part is <id>[:<name>]=<body>[,<body>...], not " + bad);
      }
      command += R"(, "parts": )" + list;
    }
    if (const std::string* preview = a.one("--preview")) {
      std::string png;
      if (!read_text(*preview, png)) {
        std::cerr << "mitcad-cli: cannot read " << *preview << "\n";
        return 1;
      }
      command += R"(, "preview": )" + json_text(base64(png));
    }
    const rust::Box<mitcad::SyncControl> control = mitcad::new_sync_control();
    const std::string answer(mitcad::library_command(command + "}", *control));
    std::cout << answer << "\n";
    return 0;
  }
  // My Part Numbers (mitcad#6168).
  if (what == "numbers") {
    const std::string action = count > 1 ? a.positional[1] : "list";
    if (action == "list" && count <= 2) {
      return run(R"({"cmd": "my_part_numbers"})", json);
    }
    if (action == "export" && count == 2) {
      return run(R"({"cmd": "my_part_numbers", "csv": true})", json);
    }
    if ((action == "check" || action == "import") && count == 3) {
      std::string text;
      if (!read_text(a.positional[2], text)) {
        std::cerr << "mitcad-cli: cannot read " << a.positional[2] << "\n";
        return 1;
      }
      const std::string check = action == "check" ? R"(, "check": true)" : "";
      return run(R"({"cmd": "import_my_part_numbers", "text": )" + json_text(text) + check + "}", json);
    }
    if (action == "remove" && count == 3) {
      return run(R"({"cmd": "remove_my_part_numbers", "supplier": )" + json_text(a.positional[2]) + "}", json);
    }
  }
  return problem("library " + what + ": wrong arguments");
}

int parts(const std::vector<std::string>& args, const OpenDocument& open) {
  Parsed a;
  std::string error;
  if (!parse(args, 1, {}, {"--json"}, a, error)) {
    return problem(error);
  }
  if (a.positional.size() != 1) {
    return problem("parts needs a design");
  }
  const rust::Box<mitcad::Document> document = open(a.positional[0]);
  if (a.flag("--json")) {
    std::cout << std::string(document->query(R"({"query": "parts_list"})")) << "\n";
    return 0;
  }
  // The text: one line per part, from the query's JSON.
  const std::string answer(document->query(R"({"query": "parts_list"})"));
  std::cout << std::string(mitcad::describe_parts(answer));
  return 0;
}

} // namespace mitcad::cli
