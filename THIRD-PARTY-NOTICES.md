# What Rustudio is made of

Rustudio is published under the [MIT licence](LICENSE). It is built with the work of others.

Each installation contains `Licences.txt`: the complete list of the libraries inside the programs, with the full text of
their licences. `scripts/licences.py` makes it from the real dependencies, and refuses a licence that is not among the
permissive ones it knows. This page is about what does not come as a library.

| What | Where | Licence |
| --- | --- | --- |
| [DeepFilterNet 3](https://github.com/Rikorose/DeepFilterNet), Hendrik Schröter and others: the network of the precise noise reduction, and its weights | `crates/deepfilter` | MIT or Apache-2.0 |
| [dfn3_rs](https://crates.io/crates/dfn3_rs) 0.1.2: the implementation ours comes from, reduced and corrected | `crates/deepfilter` | MIT or Apache-2.0 |
| [RNNoise](https://github.com/xiph/rnnoise), Jean-Marc Valin and others, through [nnnoiseless](https://github.com/jneem/nnnoiseless): the quick noise reduction | library | BSD-3-Clause |
| [AutoEq](https://github.com/jaakkopasanen/AutoEq), Jaakko Pasanen: corrections of more than 6,000 headphones, from the measurements of oratory1990, crinacle, Rtings and others | `crates/core/data/headphones.bin` | MIT |
| [Sofia Sans](https://github.com/lettersoup/Sofia-Sans), Lettersoup | `assets/fonts` | OFL-1.1 |
| [Phosphor Icons](https://phosphoricons.com) | `assets/icons` | MIT |
| Text field, from the examples of [GPUI](https://github.com/zed-industries/zed), Zed Industries | `crates/app/src/ui/input.rs` | Apache-2.0 |

The state variable filters follow the equations Andrew Simper published at [Cytomic](https://cytomic.com/technical-papers/).

Discord, Spotify, Windows and the other names in this project belong to their owners. Rustudio is independent from all of
them.
