# SPDX-License-Identifier: MIT
"""The names of the model API an external client may use (mitcad#5410), as
`core/model-api/src/classes.rs` gives them (`external_commands`,
`external_queries`), and the feature types (`pub const TYPE` of
`core/model/src/features`): read from the sources of a given tree, as
tools/reference-move/names.py reads them from its own checkout."""

import os
import re

CLASSES = "core/model-api/src/classes.rs"
FEATURES = "core/model/src/features"
ROW = re.compile(r'^\s*\("([a-z0-9_.]+)",\s*([A-Za-z]+)\),')
TYPE = re.compile(r'pub const TYPE: &\'static str = "([a-z0-9_]+)";')


def _rows(lines, start):
    out = []
    for number in range(start + 1, len(lines)):
        line = lines[number]
        if line.startswith("];"):
            break
        match = ROW.match(line)
        if match:
            out.append((match.group(1), match.group(2), number + 1))
    return out


def classes(root, text=None):
    """(commands, queries, model_forms, query_model_forms): the first two as
    lists of (name, class, line). `text`: classes.rs as given (another
    revision's), else the file under `root`."""
    if text is None:
        with open(os.path.join(root, CLASSES), encoding="utf-8") as handle:
            text = handle.read()
    lines = text.split("\n")
    commands, queries, forms, query_forms = [], [], [], []
    for i, line in enumerate(lines):
        if line.startswith("const COMMANDS: "):
            commands = _rows(lines, i)
        elif line.startswith("const QUERIES: "):
            queries = _rows(lines, i)
        elif line.startswith("const MODEL_FORMS: "):
            for item in lines[i + 1:]:
                if item.startswith("];"):
                    break
                forms += re.findall(r'"([a-z0-9_.]+)"', item.split("//")[0])
        elif line.startswith("const QUERY_MODEL_FORMS: "):
            query_forms = re.findall(r'"([a-z0-9_.]+)"', line.split("//")[0])
    return commands, queries, forms, query_forms


def external(root, text=None):
    """(commands, queries): each a list of (name, line in classes.rs) an
    external client may run (`text` as for `classes`)."""
    commands, queries, forms, query_forms = classes(root, text)
    return ([(name, line) for name, kind, line in commands if kind == "Model" or name in forms],
            [(name, line) for name, kind, line in queries if kind == "Model" or name in query_forms])


def feature_types(root):
    found = set()
    for folder, _, files in os.walk(os.path.join(root, FEATURES)):
        for name in files:
            if name.endswith(".rs"):
                with open(os.path.join(folder, name), encoding="utf-8") as handle:
                    found.update(TYPE.findall(handle.read()))
    return sorted(found)
