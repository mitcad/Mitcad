#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""model-layers.py on fixture crates and on this repository's own (mitcad#6409)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "model-layers.py"
TREE = {
    "core/Cargo.toml": '[workspace]\nmembers = ["model", "model-cam", "base", "kit"]\n\n'
                       '[workspace.dependencies]\nx-model = { path = "model" }\nx-base = { path = "base" }\n',
    "core/model/Cargo.toml": '[package]\nname = "x-model"\n\n[dependencies]\nx-base.workspace = true\n\n'
                             '[dev-dependencies]\nx-kit = { path = "../kit" }\n',
    "core/model-cam/Cargo.toml": '[package]\nname = "x-cam"\n\n[dependencies]\nx-model.workspace = true\n\n'
                                 '[dev-dependencies]\nx-kit = { path = "../kit" }\n',
    "core/base/Cargo.toml": '[package]\nname = "x-base"\n',
    "core/kit/Cargo.toml": '[package]\nname = "x-kit"\n',
    "core/model/src/cam/mod.rs": "pub struct CamState;\nimpl CamState {}\n",
    "core/model-cam/src/document/cam.rs": "impl<K: Kernel> CamCommands<K> for Document<K> {}\n",
}


class ModelLayers(lctest.Case):
    def one(self, name, line, *args):
        status, lines = self.check(CHECK, *(args or ("--all",)))
        found = self.findings(lines)
        self.assertEqual((status, len(found)), (1, 1), lines)
        self.assertTrue(found[0].startswith(f"{name}:{line}: "), lines)

    def test_the_layers_as_they_are_meant(self):
        self.write(TREE)
        self.assertEqual(self.check(CHECK, "--all")[0], 0)

    def test_a_command_in_the_model(self):
        self.write(TREE)
        for name in ("core/model/src/document/cam.rs", "core/model/src/document/cam/probe.rs"):
            self.write({name: "\n"})
            self.one(name, 1, "--files", name)

    def test_a_method_of_the_document_beside_the_stored_data(self):
        self.write(TREE)
        self.write({"core/model/src/cam/mod.rs": "pub struct CamState;\n\nimpl<K: Kernel> Document<K> {\n}\n"})
        self.one("core/model/src/cam/mod.rs", 3)

    def test_the_model_over_another_crate_to_the_commands(self):
        self.write(TREE)
        self.write({"core/base/Cargo.toml": '[package]\nname = "x-base"\n\n[dependencies]\n'
                                            'x-cam = { path = "../model-cam" }\n'})
        self.one("core/base/Cargo.toml", 5)

    def test_the_models_own_tests_to_the_commands(self):
        self.write(TREE)
        self.write({"core/kit/Cargo.toml": '[package]\nname = "x-kit"\n\n[dependencies]\n'
                                           'x-cam = { path = "../model-cam" }\n'})
        self.one("core/kit/Cargo.toml", 5)

    def test_only_the_branchs_changes(self):
        self.base({**TREE, "core/model/src/document/cam/old.rs": "\n"})
        self.assertEqual(self.check(CHECK, "--base", "base")[0], 0)
        self.commit({"core/model/src/document/cam/new.rs": "\n"})
        self.one("core/model/src/document/cam/new.rs", 1, "--base", "base")

    def test_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, lines)


if __name__ == "__main__":
    lctest.main()
