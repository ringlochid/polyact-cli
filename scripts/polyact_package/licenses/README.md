# Native notice sources

The package builder appends the adjacent text files to the distribution
notice. Recheck them when changing the native pins. Text files use UTF-8
and normalized whitespace at line endings.

* [ripgrep 16.0.0 MIT](https://github.com/BurntSushi/ripgrep/blob/16.0.0/LICENSE-MIT)
  follows the [rg manifest](../rg).
* [V8](https://github.com/denoland/v8/blob/c4ca1eccb90c5464d826b7713dc27178a53b0cfe/LICENSE),
  [Strongtalk assembler header](https://github.com/denoland/v8/blob/c4ca1eccb90c5464d826b7713dc27178a53b0cfe/src/codegen/assembler.h)
  and [Valgrind client header](https://github.com/denoland/v8/blob/c4ca1eccb90c5464d826b7713dc27178a53b0cfe/third_party/valgrind/valgrind.h)
  follow the V8 submodule of [rusty_v8 152.2.0](https://github.com/openai-oss-forks/rusty_v8/tree/90a65f887a0c0f048f3784afbcb320b373c8a2e0).
* [V8 dependencies](../../../third_party/v8/dependencies.bzl) pin
  [Highway](https://github.com/google/highway/blob/2607d3b5b0113992fe84d3848859eae13b3b52c1/LICENSE),
  [ICU](https://chromium.googlesource.com/chromium/deps/icu/+/d578f2e8b7bd5938e21cfb6bf15c079e0aa5b738/LICENSE),
  [fast_float](https://github.com/fastfloat/fast_float/blob/v8.2.10/LICENSE-MIT),
  [simdutf](https://github.com/simdutf/simdutf/blob/v7.7.0/LICENSE-MIT),
  [Dragonbox](https://github.com/jk-jeon/dragonbox/blob/beeeef91cf6fef89a4d4ba5e95d47ca64ccb3a44/LICENSE-Apache2-LLVM)
  and [FP16](https://github.com/Maratyszcza/FP16/blob/782eea126dc5c755827be751a099eb01826175cf/LICENSE).
  The build uses [Abseil](../../../third_party/v8/abseil_repository.bzl)
  under Apache-2.0, included as the root LICENSE.
* [Rust dependencies](Rust-crates.txt) supplies additional upstream notices
  for pinned crates. [Linux components](Rust-linux.txt) records five further
  Apache-2.0 selections. These supplement the generated dependency list.
