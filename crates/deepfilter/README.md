# DeepFilterNet3, in real time

The precise noise reduction of Rustudio: 10 ms of voice at a time, at 48 kHz, on one thread, without
allocating. It adds 30 ms of delay and takes about 0.11 ms of work per 10 ms on a Ryzen 7 7800X3D.

## Where it comes from

| Part | Source | Licence |
| --- | --- | --- |
| Network and training | [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet) by Hendrik Schröter and contributors, `models/DeepFilterNet3_onnx.tar.gz`, revision `7b14b895` | MIT or Apache 2.0 |
| Weights, packed for AVX2 | [dfn3_rs](https://github.com/TanixLu/dfn3_rs) 0.1.2, `weights/dfn3.bin` | MIT or Apache 2.0 |
| Code | derived from dfn3_rs 0.1.2, reduced to what Rustudio uses | MIT |

`weights/deepfilternet3.bin` is that same file, byte for byte. SHA-256:
`6f6148765e2ded639370d7ee6b4e6a39989c7900986461ac0cd826459904cd4e`.

The results match those of the original model run by ONNX Runtime within 2 parts in 10,000;
a test holds some of its values. Version 0.1.2 of dfn3_rs reads one line too far in the last band of two
layers, which adds a faint noise to the highest frequencies: this code does not.

Both come with the same notice, kept in [LICENSE-DeepFilterNet](LICENSE-DeepFilterNet).
This is an independent implementation, not an official release of DeepFilterNet.

## Processors

The code needs AVX2, FMA and F16C: every Intel Core since 2013, every AMD Ryzen. Without them, a frame
would take half of a core: `DeepFilter::new` then returns nothing and Rustudio uses RNNoise instead.
