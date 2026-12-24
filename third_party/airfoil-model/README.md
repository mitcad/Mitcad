# The trained section model's numbers

What the aerodynamics studies (mitcad#6073, mitcad#6077) read a section's lift,
drag and moment with: the weights of a small neural network, as numbers.
`core/airfoil/src/trained.rs` compiles `weights.bin` in and evaluates it with
code of MitCad's own.

- Source: NeuralFoil, https://github.com/peterdsharpe/NeuralFoil, commit
  `987794104fd07fc279971451ce642e9b92b93b08`; its released model of six layers
  with 128 values each ("xlarge").
- Licence: MIT, Copyright (c) 2023-2023 Peter Sharpe (`LICENSE`, copied
  unchanged from the repository). The packages carry it and the third-party
  notices name it.
- Its author's paper: P. Sharpe, R. J. Hansman, "NeuralFoil: An Airfoil
  Aerodynamics Analysis Tool Using Physics-Informed Machine Learning" (2025).
- No code of the repository is here, was copied or was run. The file formats of
  the numbers and how inputs and outputs are scaled were read from its source.

| Here | From | SHA-256 |
|---|---|---|
| `weights.bin` | the two below | `356ff825e62a29dc0e47c5cbacb953b73b86d9d6d7657760d3da8293b6578696` |
| | `nn-xlarge.npz` | `b218e6cf4fd0c8fc8ec8b029e123461ff5e21d7846a3f69e82b6af0d4c622d40` |
| | `scaled_input_distribution.npz` | `63a33149c902ad01ecf537dd2d127d9e7ffbf86527893f4dc76f25f7087a3573` |

## What was changed

`weights.bin` (284,768 bytes, little-endian) holds, one after another:

1. for each of the six layers its weights, output by output, and then what it
   adds, as 32-bit numbers, unchanged. Of the last layer's 198 outputs only the
   first four are kept (confidence, lift, drag, moment); the others tell the
   boundary layer along the section, which MitCad does not use;
2. the mean of the scaled training inputs (25) and the inverse of their
   covariance (25 by 25), unchanged, as 64-bit numbers.

`core/airfoil/tests/airfoil/trained.rs` holds the evaluation to 20 stored
answers. They come from a separate evaluation of the same numbers, which gives
the check values the repository publishes for two other sizes of the model
within a relative 1e-12.
