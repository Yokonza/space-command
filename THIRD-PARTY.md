# Third-party notices

This inventory covers the locked normal Rust dependency graph for the `sc-app` executable on `x86_64-pc-windows-gnullvm`, npm production dependencies, bundled fonts and logos, and the models offered by the download catalog. Rust development and build-only dependencies are excluded. Models are downloaded separately and keep their own licences.

Sources: every `Cargo.toml`, `Cargo.lock`, `ui/package.json` and `ui/package-lock.json`, resolved with `cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-gnullvm --locked --offline`. Licence expressions come from each Rust or npm package manifest. Model and logo sources are listed below.

## Licence warnings

- **Credit:** SenseVoiceSmall by FunAudioLLM / FunASR, Alibaba Group. [Original model](https://huggingface.co/FunAudioLLM/SenseVoiceSmall) · [FunASR Model License v1.1 and SenseVoiceSmall clarification](https://github.com/QwenAudio/SenseVoice/blob/main/MODEL_LICENSE.md). Its makers allow commercial use, also of converted files.
- **Limit for large companies:** LFM 2.5 may be used in business only below 10 million US dollars of yearly revenue.
- **Attribution:** Parakeet TDT 0.6B v3 is licensed under **CC BY 4.0**. Credit NVIDIA and link to the licence.
- **Research use:** Piper Lessac high and medium were made from recordings under the [Blizzard 2013 licence](https://www.cstr.ed.ac.uk/projects/blizzard/2013/lessac_blizzard2013/license.html): research only, no commercial use. They are optional downloads, never shipped and never the default.
- **GPL and AGPL:** None appears in the shipped Rust or npm production package metadata. No licence is unknown in those package manifests.

## Licence texts

The licence texts and copyright lines of the libraries inside the setup and the zip are in `THIRD-PARTY-LICENSES.txt` (made by `app/licences.py`).

## Voice runtime

| Library or helper | Licence | Source |
|---|---|---|
| sherpa-onnx | Apache 2.0 | [sherpa-onnx repository](https://github.com/k2-fsa/sherpa-onnx) |
| onnxruntime | MIT | [onnxruntime repository](https://github.com/microsoft/onnxruntime) |
| cpal | Apache 2.0 | [cpal repository](https://github.com/RustAudio/cpal) |
| hound | Apache-2.0 | [hound repository](https://github.com/ruud-v-a/hound) |
| whisper.cpp | MIT | [whisper.cpp v1.8.2 official Windows x64 program](https://github.com/ggml-org/whisper.cpp/releases/download/v1.8.2/whisper-bin-x64.zip) |
| WebView2 loader (`WebView2Loader.dll`) | BSD-3-Clause | [Microsoft.Web.WebView2](https://www.nuget.org/packages/Microsoft.Web.WebView2) |
| Silero VAD | MIT | [Silero VAD repository](https://github.com/snakers4/silero-vad) |

## Model runtime

| Program | Licence | Source |
|---|---|---|
| llama.cpp `llama-server` b13595 (Vulkan and CPU builds for Windows x64), fetched once and checked by its SHA-256 | MIT, Copyright (c) 2023-2026 The ggml authors | [release b13595](https://github.com/ggml-org/llama.cpp/releases/tag/b13595) · [LICENSE](https://github.com/ggml-org/llama.cpp/blob/b13595/LICENSE) |
| Microsoft Visual C++ runtime 14 (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`), fetched once from Microsoft only on a PC that lacks it, and checked by its SHA-256. Space Command does not ship it | Microsoft Software License Terms | [Microsoft's package](https://download.microsoft.com/download/4/7/c/47c6134b-d61f-4024-83bd-b9c9ea951c25/Microsoft.VCLibs.x64.14.00.Desktop.appx) · [C++ runtime packages](https://learn.microsoft.com/troubleshoot/developer/visualstudio/cpp/libraries/c-runtime-packages-desktop-bridge) |


## Rust libraries

Versions and licence expressions come from Cargo package metadata. Each name links to its exact crate version.

| Library | Version | Licence |
|---|---:|---|
| [adler2](https://crates.io/crates/adler2/2.0.1) | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| [aho-corasick](https://crates.io/crates/aho-corasick/1.1.5) | 1.1.5 | Unlicense OR MIT |
| [alloc-no-stdlib](https://crates.io/crates/alloc-no-stdlib/3.0.0) | 3.0.0 | BSD-3-Clause |
| [alloc-stdlib](https://crates.io/crates/alloc-stdlib/0.3.0) | 0.3.0 | BSD-3-Clause |
| [anyhow](https://crates.io/crates/anyhow/1.0.105) | 1.0.105 | MIT OR Apache-2.0 |
| [async-trait](https://crates.io/crates/async-trait/0.1.92) | 0.1.92 | MIT OR Apache-2.0 |
| [atomic-waker](https://crates.io/crates/atomic-waker/1.1.2) | 1.1.2 | Apache-2.0 OR MIT |
| [base64](https://crates.io/crates/base64/0.23.1) | 0.23.1 | MIT OR Apache-2.0 |
| [bit-set](https://crates.io/crates/bit-set/0.11.1) | 0.11.1 | Apache-2.0 OR MIT |
| [bit-vec](https://crates.io/crates/bit-vec/0.10.2) | 0.10.2 | Apache-2.0 OR MIT |
| [bitflags](https://crates.io/crates/bitflags/2.13.2) | 2.13.2 | MIT OR Apache-2.0 |
| [block-buffer](https://crates.io/crates/block-buffer/0.10.4) | 0.10.4 | MIT OR Apache-2.0 |
| [block-buffer](https://crates.io/crates/block-buffer/0.12.2) | 0.12.2 | MIT OR Apache-2.0 |
| [brotli](https://crates.io/crates/brotli/9.1.6) | 9.1.6 | BSD-3-Clause AND MIT |
| [brotli-decompressor](https://crates.io/crates/brotli-decompressor/6.4.2) | 6.4.2 | BSD-3-Clause/MIT |
| [byteorder](https://crates.io/crates/byteorder/1.5.1) | 1.5.1 | Unlicense OR MIT |
| [bytes](https://crates.io/crates/bytes/1.12.2) | 1.12.2 | MIT |
| [camino](https://crates.io/crates/camino/1.2.6) | 1.2.6 | MIT OR Apache-2.0 |
| [cargo-platform](https://crates.io/crates/cargo-platform/0.3.3) | 0.3.3 | MIT OR Apache-2.0 |
| [cargo_metadata](https://crates.io/crates/cargo_metadata/0.23.1) | 0.23.1 | MIT |
| [cfb](https://crates.io/crates/cfb/0.14.0) | 0.14.0 | MIT |
| [cfg-if](https://crates.io/crates/cfg-if/1.0.5) | 1.0.5 | MIT OR Apache-2.0 |
| [cmov](https://crates.io/crates/cmov/0.5.4) | 0.5.4 | Apache-2.0 OR MIT |
| [const-oid](https://crates.io/crates/const-oid/0.10.3) | 0.10.3 | Apache-2.0 OR MIT |
| [cookie](https://crates.io/crates/cookie/0.18.4) | 0.18.4 | MIT OR Apache-2.0 |
| [cpal](https://crates.io/crates/cpal/0.18.2) | 0.18.2 | Apache-2.0 |
| [cpufeatures](https://crates.io/crates/cpufeatures/0.2.17) | 0.2.17 | MIT OR Apache-2.0 |
| [cpufeatures](https://crates.io/crates/cpufeatures/0.3.2) | 0.3.2 | MIT OR Apache-2.0 |
| [crc32fast](https://crates.io/crates/crc32fast/1.5.6) | 1.5.6 | MIT OR Apache-2.0 |
| [crossbeam-channel](https://crates.io/crates/crossbeam-channel/0.5.17) | 0.5.17 | MIT OR Apache-2.0 |
| [crossbeam-utils](https://crates.io/crates/crossbeam-utils/0.8.23) | 0.8.23 | MIT OR Apache-2.0 |
| [crypto-common](https://crates.io/crates/crypto-common/0.1.7) | 0.1.7 | MIT OR Apache-2.0 |
| [crypto-common](https://crates.io/crates/crypto-common/0.2.2) | 0.2.2 | MIT OR Apache-2.0 |
| [cssparser](https://crates.io/crates/cssparser/0.38.0) | 0.38.0 | MPL-2.0 |
| [cssparser-macros](https://crates.io/crates/cssparser-macros/0.7.1) | 0.7.1 | MPL-2.0 |
| [ctor](https://crates.io/crates/ctor/1.0.15) | 1.0.15 | Apache-2.0 OR MIT |
| [ctutils](https://crates.io/crates/ctutils/0.4.9) | 0.4.9 | Apache-2.0 OR MIT |
| [darling](https://crates.io/crates/darling/0.24.1) | 0.24.1 | MIT |
| [darling_core](https://crates.io/crates/darling_core/0.24.1) | 0.24.1 | MIT |
| [darling_macro](https://crates.io/crates/darling_macro/0.24.1) | 0.24.1 | MIT |
| [dasp_sample](https://crates.io/crates/dasp_sample/0.11.0) | 0.11.0 | MIT OR Apache-2.0 |
| [deranged](https://crates.io/crates/deranged/0.5.9) | 0.5.9 | MIT OR Apache-2.0 |
| [derive_more](https://crates.io/crates/derive_more/2.1.1) | 2.1.1 | MIT |
| [derive_more-impl](https://crates.io/crates/derive_more-impl/2.1.1) | 2.1.1 | MIT |
| [digest](https://crates.io/crates/digest/0.10.7) | 0.10.7 | MIT OR Apache-2.0 |
| [digest](https://crates.io/crates/digest/0.11.3) | 0.11.3 | MIT OR Apache-2.0 |
| [dirs](https://crates.io/crates/dirs/7.0.0) | 7.0.0 | MIT OR Apache-2.0 |
| [dirs-sys](https://crates.io/crates/dirs-sys/0.5.0) | 0.5.0 | MIT OR Apache-2.0 |
| [displaydoc](https://crates.io/crates/displaydoc/0.2.7) | 0.2.7 | MIT OR Apache-2.0 |
| [dom_query](https://crates.io/crates/dom_query/0.30.0) | 0.30.0 | MIT |
| [dpi](https://crates.io/crates/dpi/0.1.2) | 0.1.2 | Apache-2.0 AND MIT |
| [dtoa](https://crates.io/crates/dtoa/1.0.11) | 1.0.11 | MIT OR Apache-2.0 |
| [dtoa-short](https://crates.io/crates/dtoa-short/0.3.5) | 0.3.5 | MPL-2.0 |
| [dunce](https://crates.io/crates/dunce/1.0.5) | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| [dyn-clone](https://crates.io/crates/dyn-clone/1.0.20) | 1.0.20 | MIT OR Apache-2.0 |
| [equivalent](https://crates.io/crates/equivalent/1.0.3) | 1.0.3 | Apache-2.0 OR MIT |
| [erased-serde](https://crates.io/crates/erased-serde/0.4.12) | 0.4.12 | MIT OR Apache-2.0 |
| [fallible-iterator](https://crates.io/crates/fallible-iterator/0.3.0) | 0.3.0 | MIT/Apache-2.0 |
| [fallible-streaming-iterator](https://crates.io/crates/fallible-streaming-iterator/0.1.9) | 0.1.9 | MIT/Apache-2.0 |
| [fastrand](https://crates.io/crates/fastrand/2.5.0) | 2.5.0 | Apache-2.0 OR MIT |
| [fdeflate](https://crates.io/crates/fdeflate/0.3.7) | 0.3.7 | MIT OR Apache-2.0 |
| [flate2](https://crates.io/crates/flate2/1.1.11) | 1.1.11 | MIT OR Apache-2.0 |
| [fnv](https://crates.io/crates/fnv/1.0.7) | 1.0.7 | Apache-2.0 / MIT |
| [foldhash](https://crates.io/crates/foldhash/0.2.0) | 0.2.0 | Zlib |
| [form_urlencoded](https://crates.io/crates/form_urlencoded/1.2.3) | 1.2.3 | MIT OR Apache-2.0 |
| [futures-channel](https://crates.io/crates/futures-channel/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-core](https://crates.io/crates/futures-core/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-io](https://crates.io/crates/futures-io/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-macro](https://crates.io/crates/futures-macro/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-sink](https://crates.io/crates/futures-sink/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-task](https://crates.io/crates/futures-task/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-util](https://crates.io/crates/futures-util/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [generic-array](https://crates.io/crates/generic-array/0.14.7) | 0.14.7 | MIT |
| [getrandom](https://crates.io/crates/getrandom/0.2.17) | 0.2.17 | MIT OR Apache-2.0 |
| [getrandom](https://crates.io/crates/getrandom/0.3.4) | 0.3.4 | MIT OR Apache-2.0 |
| [getrandom](https://crates.io/crates/getrandom/0.4.4) | 0.4.4 | MIT OR Apache-2.0 |
| [glob](https://crates.io/crates/glob/0.3.4) | 0.3.4 | MIT OR Apache-2.0 |
| [h2](https://crates.io/crates/h2/0.4.21) | 0.4.21 | MIT |
| [hashbrown](https://crates.io/crates/hashbrown/0.17.2) | 0.17.2 | MIT OR Apache-2.0 |
| [hashlink](https://crates.io/crates/hashlink/0.12.3) | 0.12.3 | MIT OR Apache-2.0 |
| [heck](https://crates.io/crates/heck/0.5.0) | 0.5.0 | MIT OR Apache-2.0 |
| [hound](https://crates.io/crates/hound/3.5.1) | 3.5.1 | Apache-2.0 |
| [html5ever](https://crates.io/crates/html5ever/0.40.1) | 0.40.1 | MIT OR Apache-2.0 |
| [http](https://crates.io/crates/http/1.6.0) | 1.6.0 | MIT OR Apache-2.0 |
| [http-body](https://crates.io/crates/http-body/1.1.0) | 1.1.0 | MIT |
| [http-body-util](https://crates.io/crates/http-body-util/0.1.5) | 0.1.5 | MIT |
| [httparse](https://crates.io/crates/httparse/1.10.1) | 1.10.1 | MIT OR Apache-2.0 |
| [hybrid-array](https://crates.io/crates/hybrid-array/0.4.16) | 0.4.16 | MIT OR Apache-2.0 |
| [hyper](https://crates.io/crates/hyper/1.13.1) | 1.13.1 | MIT |
| [hyper-rustls](https://crates.io/crates/hyper-rustls/0.27.11) | 0.27.11 | Apache-2.0 OR ISC OR MIT |
| [hyper-util](https://crates.io/crates/hyper-util/0.1.22) | 0.1.22 | MIT |
| [ico](https://crates.io/crates/ico/0.6.0) | 0.6.0 | MIT |
| [icu_collections](https://crates.io/crates/icu_collections/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_locale_core](https://crates.io/crates/icu_locale_core/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_normalizer](https://crates.io/crates/icu_normalizer/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_normalizer_data](https://crates.io/crates/icu_normalizer_data/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_properties](https://crates.io/crates/icu_properties/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_properties_data](https://crates.io/crates/icu_properties_data/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_provider](https://crates.io/crates/icu_provider/2.4.0) | 2.4.0 | Unicode-3.0 |
| [ident_case](https://crates.io/crates/ident_case/1.0.1) | 1.0.1 | MIT/Apache-2.0 |
| [idna](https://crates.io/crates/idna/1.1.0) | 1.1.0 | MIT OR Apache-2.0 |
| [idna_adapter](https://crates.io/crates/idna_adapter/1.2.2) | 1.2.2 | Apache-2.0 OR MIT |
| [indexmap](https://crates.io/crates/indexmap/2.15.0) | 2.15.0 | Apache-2.0 OR MIT |
| [infer](https://crates.io/crates/infer/0.22.0) | 0.22.0 | MIT |
| [ipnet](https://crates.io/crates/ipnet/2.12.3) | 2.12.3 | MIT OR Apache-2.0 |
| [itoa](https://crates.io/crates/itoa/1.0.19) | 1.0.19 | MIT OR Apache-2.0 |
| [json-patch](https://crates.io/crates/json-patch/5.0.0) | 5.0.0 | MIT/Apache-2.0 |
| [jsonptr](https://crates.io/crates/jsonptr/0.8.2) | 0.8.2 | MIT OR Apache-2.0 |
| [keyboard-types](https://crates.io/crates/keyboard-types/0.8.3) | 0.8.3 | MIT OR Apache-2.0 |
| [libc](https://crates.io/crates/libc/0.2.191) | 0.2.191 | MIT OR Apache-2.0 |
| [libsqlite3-sys](https://crates.io/crates/libsqlite3-sys/0.41.0) | 0.41.0 | MIT |
| [litemap](https://crates.io/crates/litemap/0.8.3) | 0.8.3 | Unicode-3.0 |
| [lock_api](https://crates.io/crates/lock_api/0.4.14) | 0.4.14 | MIT OR Apache-2.0 |
| [log](https://crates.io/crates/log/0.4.35) | 0.4.35 | MIT OR Apache-2.0 |
| [markup5ever](https://crates.io/crates/markup5ever/0.40.0) | 0.40.0 | MIT OR Apache-2.0 |
| [memchr](https://crates.io/crates/memchr/2.8.4) | 2.8.4 | Unlicense OR MIT |
| [mime](https://crates.io/crates/mime/0.3.18) | 0.3.18 | MIT OR Apache-2.0 |
| [mime_guess](https://crates.io/crates/mime_guess/2.0.5) | 2.0.5 | MIT |
| [miniz_oxide](https://crates.io/crates/miniz_oxide/0.8.9) | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| [miniz_oxide](https://crates.io/crates/miniz_oxide/0.9.1) | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| [mio](https://crates.io/crates/mio/1.2.6) | 1.2.6 | MIT |
| [muda](https://crates.io/crates/muda/0.22.2) | 0.22.2 | Apache-2.0 OR MIT |
| [new_debug_unreachable](https://crates.io/crates/new_debug_unreachable/1.0.6) | 1.0.6 | MIT |
| [num-conv](https://crates.io/crates/num-conv/0.2.2) | 0.2.2 | MIT OR Apache-2.0 |
| [once_cell](https://crates.io/crates/once_cell/1.21.4) | 1.21.4 | MIT OR Apache-2.0 |
| [option-ext](https://crates.io/crates/option-ext/0.2.0) | 0.2.0 | MPL-2.0 |
| [parking_lot](https://crates.io/crates/parking_lot/0.12.5) | 0.12.5 | MIT OR Apache-2.0 |
| [parking_lot_core](https://crates.io/crates/parking_lot_core/0.9.12) | 0.9.12 | MIT OR Apache-2.0 |
| [percent-encoding](https://crates.io/crates/percent-encoding/2.3.2) | 2.3.2 | MIT OR Apache-2.0 |
| [phf](https://crates.io/crates/phf/0.14.0) | 0.14.0 | MIT |
| [phf_generator](https://crates.io/crates/phf_generator/0.14.0) | 0.14.0 | MIT |
| [phf_macros](https://crates.io/crates/phf_macros/0.14.0) | 0.14.0 | MIT |
| [phf_shared](https://crates.io/crates/phf_shared/0.14.0) | 0.14.0 | MIT |
| [pin-project-lite](https://crates.io/crates/pin-project-lite/0.2.19) | 0.2.19 | Apache-2.0 OR MIT |
| [plist](https://crates.io/crates/plist/1.10.5) | 1.10.5 | MIT |
| [png](https://crates.io/crates/png/0.18.1) | 0.18.1 | MIT OR Apache-2.0 |
| [potential_utf](https://crates.io/crates/potential_utf/0.1.6) | 0.1.6 | Unicode-3.0 |
| [powerfmt](https://crates.io/crates/powerfmt/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [precomputed-hash](https://crates.io/crates/precomputed-hash/0.1.1) | 0.1.1 | MIT |
| [proc-macro2](https://crates.io/crates/proc-macro2/1.0.107) | 1.0.107 | MIT OR Apache-2.0 |
| [quick-xml](https://crates.io/crates/quick-xml/0.42.0) | 0.42.0 | MIT |
| [quote](https://crates.io/crates/quote/1.0.47) | 1.0.47 | MIT OR Apache-2.0 |
| [raw-window-handle](https://crates.io/crates/raw-window-handle/0.6.2) | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| [regex](https://crates.io/crates/regex/1.13.2) | 1.13.2 | MIT OR Apache-2.0 |
| [regex-automata](https://crates.io/crates/regex-automata/0.4.19) | 0.4.19 | MIT OR Apache-2.0 |
| [regex-syntax](https://crates.io/crates/regex-syntax/0.8.12) | 0.8.12 | MIT OR Apache-2.0 |
| [reqwest](https://crates.io/crates/reqwest/0.13.5) | 0.13.5 | MIT OR Apache-2.0 |
| [ring](https://crates.io/crates/ring/0.17.14) | 0.17.14 | Apache-2.0 AND ISC |
| [rusqlite](https://crates.io/crates/rusqlite/0.44.0) | 0.44.0 | MIT |
| [rustc-hash](https://crates.io/crates/rustc-hash/2.1.5) | 2.1.5 | Apache-2.0 OR MIT |
| [rustls](https://crates.io/crates/rustls/0.23.49) | 0.23.49 | Apache-2.0 OR ISC OR MIT |
| [rustls-pki-types](https://crates.io/crates/rustls-pki-types/1.16.0) | 1.16.0 | MIT OR Apache-2.0 |
| [rustls-platform-verifier](https://crates.io/crates/rustls-platform-verifier/0.7.1) | 0.7.1 | MIT OR Apache-2.0 |
| [rustls-webpki](https://crates.io/crates/rustls-webpki/0.103.17) | 0.103.17 | ISC |
| [ryu](https://crates.io/crates/ryu/1.0.23) | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| [same-file](https://crates.io/crates/same-file/1.0.6) | 1.0.6 | Unlicense/MIT |
| [schemars](https://crates.io/crates/schemars/0.8.22) | 0.8.22 | MIT |
| [schemars_derive](https://crates.io/crates/schemars_derive/0.8.22) | 0.8.22 | MIT |
| [scopeguard](https://crates.io/crates/scopeguard/1.2.0) | 1.2.0 | MIT OR Apache-2.0 |
| [selectors](https://crates.io/crates/selectors/0.41.0) | 0.41.0 | MPL-2.0 |
| [semver](https://crates.io/crates/semver/1.0.28) | 1.0.28 | MIT OR Apache-2.0 |
| [serde](https://crates.io/crates/serde/1.0.230) | 1.0.230 | MIT OR Apache-2.0 |
| [serde-untagged](https://crates.io/crates/serde-untagged/0.1.9) | 0.1.9 | MIT OR Apache-2.0 |
| [serde_core](https://crates.io/crates/serde_core/1.0.230) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive](https://crates.io/crates/serde_derive/1.0.230) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive_internals](https://crates.io/crates/serde_derive_internals/0.29.1) | 0.29.1 | MIT OR Apache-2.0 |
| [serde_json](https://crates.io/crates/serde_json/1.0.157) | 1.0.157 | MIT OR Apache-2.0 |
| [serde_repr](https://crates.io/crates/serde_repr/0.1.21) | 0.1.21 | MIT OR Apache-2.0 |
| [serde_spanned](https://crates.io/crates/serde_spanned/1.1.3) | 1.1.3 | MIT OR Apache-2.0 |
| [serde_urlencoded](https://crates.io/crates/serde_urlencoded/0.7.1) | 0.7.1 | MIT/Apache-2.0 |
| [serde_with](https://crates.io/crates/serde_with/3.25.0) | 3.25.0 | MIT OR Apache-2.0 |
| [serde_with_macros](https://crates.io/crates/serde_with_macros/3.25.0) | 3.25.0 | MIT OR Apache-2.0 |
| [serialize-to-javascript](https://crates.io/crates/serialize-to-javascript/0.1.2) | 0.1.2 | MIT OR Apache-2.0 |
| [serialize-to-javascript-impl](https://crates.io/crates/serialize-to-javascript-impl/0.1.2) | 0.1.2 | MIT OR Apache-2.0 |
| [servo_arc](https://crates.io/crates/servo_arc/0.5.0) | 0.5.0 | MIT OR Apache-2.0 |
| [sha2](https://crates.io/crates/sha2/0.10.9) | 0.10.9 | MIT OR Apache-2.0 |
| [sha2](https://crates.io/crates/sha2/0.11.3) | 0.11.3 | MIT OR Apache-2.0 |
| [sherpa-onnx](https://crates.io/crates/sherpa-onnx/2.0.4) | 2.0.4 | Apache-2.0 |
| [sherpa-onnx-sys](https://crates.io/crates/sherpa-onnx-sys/2.0.4) | 2.0.4 | Apache-2.0 |
| [simd-adler32](https://crates.io/crates/simd-adler32/0.3.10) | 0.3.10 | MIT |
| [siphasher](https://crates.io/crates/siphasher/1.0.5) | 1.0.5 | MIT OR Apache-2.0 |
| [slab](https://crates.io/crates/slab/0.4.12) | 0.4.12 | MIT |
| [smallvec](https://crates.io/crates/smallvec/1.16.6) | 1.16.6 | MIT OR Apache-2.0 |
| [socket2](https://crates.io/crates/socket2/0.6.7) | 0.6.7 | MIT OR Apache-2.0 |
| [stable_deref_trait](https://crates.io/crates/stable_deref_trait/1.2.1) | 1.2.1 | MIT OR Apache-2.0 |
| [string_cache](https://crates.io/crates/string_cache/0.11.0) | 0.11.0 | MIT OR Apache-2.0 |
| [strsim](https://crates.io/crates/strsim/0.11.1) | 0.11.1 | MIT |
| [subtle](https://crates.io/crates/subtle/2.6.1) | 2.6.1 | BSD-3-Clause |
| [syn](https://crates.io/crates/syn/2.0.119) | 2.0.119 | MIT OR Apache-2.0 |
| [syn](https://crates.io/crates/syn/3.0.10) | 3.0.10 | MIT OR Apache-2.0 |
| [sync_wrapper](https://crates.io/crates/sync_wrapper/1.0.3) | 1.0.3 | Apache-2.0 |
| [synstructure](https://crates.io/crates/synstructure/0.14.0) | 0.14.0 | MIT |
| [tao](https://crates.io/crates/tao/0.38.0) | 0.38.0 | Apache-2.0 |
| [tauri](https://crates.io/crates/tauri/2.13.1) | 2.13.1 | Apache-2.0 OR MIT |
| [tauri-codegen](https://crates.io/crates/tauri-codegen/2.8.1) | 2.8.1 | Apache-2.0 OR MIT |
| [tauri-macros](https://crates.io/crates/tauri-macros/2.8.1) | 2.8.1 | Apache-2.0 OR MIT |
| [tauri-plugin-single-instance](https://crates.io/crates/tauri-plugin-single-instance/2.5.5) | 2.5.5 | Apache-2.0 OR MIT |
| [tauri-runtime](https://crates.io/crates/tauri-runtime/2.13.1) | 2.13.1 | Apache-2.0 OR MIT |
| [tauri-runtime-wry](https://crates.io/crates/tauri-runtime-wry/2.14.0) | 2.14.0 | Apache-2.0 OR MIT |
| [tauri-utils](https://crates.io/crates/tauri-utils/2.11.1) | 2.11.1 | Apache-2.0 OR MIT |
| [tendril](https://crates.io/crates/tendril/0.5.1) | 0.5.1 | MIT OR Apache-2.0 |
| [thiserror](https://crates.io/crates/thiserror/2.0.21) | 2.0.21 | MIT OR Apache-2.0 |
| [thiserror-impl](https://crates.io/crates/thiserror-impl/2.0.21) | 2.0.21 | MIT OR Apache-2.0 |
| [time](https://crates.io/crates/time/0.3.55) | 0.3.55 | MIT OR Apache-2.0 |
| [time-core](https://crates.io/crates/time-core/0.1.9) | 0.1.9 | MIT OR Apache-2.0 |
| [time-macros](https://crates.io/crates/time-macros/0.2.32) | 0.2.32 | MIT OR Apache-2.0 |
| [tinystr](https://crates.io/crates/tinystr/0.8.5) | 0.8.5 | Unicode-3.0 |
| [tokio](https://crates.io/crates/tokio/1.54.2) | 1.54.2 | MIT |
| [tokio-macros](https://crates.io/crates/tokio-macros/2.7.2) | 2.7.2 | MIT |
| [tokio-rustls](https://crates.io/crates/tokio-rustls/0.26.6) | 0.26.6 | MIT OR Apache-2.0 |
| [tokio-util](https://crates.io/crates/tokio-util/0.7.20) | 0.7.20 | MIT |
| [toml](https://crates.io/crates/toml/1.2.3+spec-1.1.0) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_datetime](https://crates.io/crates/toml_datetime/1.1.3+spec-1.1.0) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_parser](https://crates.io/crates/toml_parser/1.1.7+spec-1.1.0) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_writer](https://crates.io/crates/toml_writer/1.2.0+spec-1.1.0) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| [tower](https://crates.io/crates/tower/0.5.3) | 0.5.3 | MIT |
| [tower-http](https://crates.io/crates/tower-http/0.6.11) | 0.6.11 | MIT |
| [tower-layer](https://crates.io/crates/tower-layer/0.3.3) | 0.3.3 | MIT |
| [tower-service](https://crates.io/crates/tower-service/0.3.3) | 0.3.3 | MIT |
| [tracing](https://crates.io/crates/tracing/0.1.45) | 0.1.45 | MIT |
| [tracing-attributes](https://crates.io/crates/tracing-attributes/0.1.32) | 0.1.32 | MIT |
| [tracing-core](https://crates.io/crates/tracing-core/0.1.37) | 0.1.37 | MIT |
| [tray-icon](https://crates.io/crates/tray-icon/0.27.0) | 0.27.0 | MIT OR Apache-2.0 |
| [try-lock](https://crates.io/crates/try-lock/0.2.5) | 0.2.5 | MIT |
| [typeid](https://crates.io/crates/typeid/1.0.3) | 1.0.3 | MIT OR Apache-2.0 |
| [typenum](https://crates.io/crates/typenum/1.20.1) | 1.20.1 | MIT OR Apache-2.0 |
| [unicase](https://crates.io/crates/unicase/2.10.0) | 2.10.0 | MIT OR Apache-2.0 |
| [unicode-ident](https://crates.io/crates/unicode-ident/1.0.27) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-segmentation](https://crates.io/crates/unicode-segmentation/1.14.0) | 1.14.0 | MIT OR Apache-2.0 |
| [untrusted](https://crates.io/crates/untrusted/0.9.0) | 0.9.0 | ISC |
| [url](https://crates.io/crates/url/2.5.9) | 2.5.9 | MIT OR Apache-2.0 |
| [urlpattern](https://crates.io/crates/urlpattern/0.6.0) | 0.6.0 | MIT |
| [utf8_iter](https://crates.io/crates/utf8_iter/1.1.0) | 1.1.0 | Apache-2.0 OR MIT |
| [utf_types](https://crates.io/crates/utf_types/1.0.0) | 1.0.0 | Apache-2.0 OR MIT |
| [uuid](https://crates.io/crates/uuid/1.29.3) | 1.29.3 | Apache-2.0 OR MIT |
| [walkdir](https://crates.io/crates/walkdir/2.5.1) | 2.5.1 | Unlicense/MIT |
| [want](https://crates.io/crates/want/0.3.2) | 0.3.2 | MIT |
| [web-time](https://crates.io/crates/web-time/1.1.0) | 1.1.0 | MIT OR Apache-2.0 |
| [web_atoms](https://crates.io/crates/web_atoms/0.3.0) | 0.3.0 | MIT OR Apache-2.0 |
| [webview2-com](https://crates.io/crates/webview2-com/0.39.1) | 0.39.1 | MIT |
| [webview2-com-macros](https://crates.io/crates/webview2-com-macros/0.8.1) | 0.8.1 | MIT |
| [webview2-com-sys](https://crates.io/crates/webview2-com-sys/0.39.1) | 0.39.1 | MIT |
| [winapi-util](https://crates.io/crates/winapi-util/0.1.11) | 0.1.11 | Unlicense OR MIT |
| [window-vibrancy](https://crates.io/crates/window-vibrancy/0.8.1) | 0.8.1 | Apache-2.0 OR MIT |
| [windows](https://crates.io/crates/windows/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows](https://crates.io/crates/windows/0.62.2) | 0.62.2 | MIT OR Apache-2.0 |
| [windows-collections](https://crates.io/crates/windows-collections/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-collections](https://crates.io/crates/windows-collections/0.3.2) | 0.3.2 | MIT OR Apache-2.0 |
| [windows-core](https://crates.io/crates/windows-core/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-core](https://crates.io/crates/windows-core/0.62.2) | 0.62.2 | MIT OR Apache-2.0 |
| [windows-future](https://crates.io/crates/windows-future/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-future](https://crates.io/crates/windows-future/0.3.2) | 0.3.2 | MIT OR Apache-2.0 |
| [windows-implement](https://crates.io/crates/windows-implement/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-implement](https://crates.io/crates/windows-implement/0.60.2) | 0.60.2 | MIT OR Apache-2.0 |
| [windows-interface](https://crates.io/crates/windows-interface/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-interface](https://crates.io/crates/windows-interface/0.59.3) | 0.59.3 | MIT OR Apache-2.0 |
| [windows-link](https://crates.io/crates/windows-link/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-link](https://crates.io/crates/windows-link/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [windows-numerics](https://crates.io/crates/windows-numerics/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-numerics](https://crates.io/crates/windows-numerics/0.3.1) | 0.3.1 | MIT OR Apache-2.0 |
| [windows-reference](https://crates.io/crates/windows-reference/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-result](https://crates.io/crates/windows-result/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-result](https://crates.io/crates/windows-result/0.4.1) | 0.4.1 | MIT OR Apache-2.0 |
| [windows-strings](https://crates.io/crates/windows-strings/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-strings](https://crates.io/crates/windows-strings/0.5.1) | 0.5.1 | MIT OR Apache-2.0 |
| [windows-sys](https://crates.io/crates/windows-sys/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-sys](https://crates.io/crates/windows-sys/0.61.2) | 0.61.2 | MIT OR Apache-2.0 |
| [windows-threading](https://crates.io/crates/windows-threading/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-threading](https://crates.io/crates/windows-threading/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [windows-time](https://crates.io/crates/windows-time/0.101.0) | 0.101.0 | MIT OR Apache-2.0 |
| [windows-version](https://crates.io/crates/windows-version/0.1.7) | 0.1.7 | MIT OR Apache-2.0 |
| [winnow](https://crates.io/crates/winnow/1.0.5) | 1.0.5 | MIT |
| [writeable](https://crates.io/crates/writeable/0.6.4) | 0.6.4 | Unicode-3.0 |
| [wry](https://crates.io/crates/wry/0.58.2) | 0.58.2 | Apache-2.0 OR MIT |
| [yoke](https://crates.io/crates/yoke/0.8.4) | 0.8.4 | Unicode-3.0 |
| [yoke-derive](https://crates.io/crates/yoke-derive/0.8.4) | 0.8.4 | Unicode-3.0 |
| [zerofrom](https://crates.io/crates/zerofrom/0.1.8) | 0.1.8 | Unicode-3.0 |
| [zerofrom-derive](https://crates.io/crates/zerofrom-derive/0.1.8) | 0.1.8 | Unicode-3.0 |
| [zeroize](https://crates.io/crates/zeroize/1.9.2) | 1.9.2 | Apache-2.0 OR MIT |
| [zeroize_derive](https://crates.io/crates/zeroize_derive/1.5.0) | 1.5.0 | Apache-2.0 OR MIT |
| [zerotrie](https://crates.io/crates/zerotrie/0.2.5) | 0.2.5 | Unicode-3.0 |
| [zerovec](https://crates.io/crates/zerovec/0.11.9) | 0.11.9 | Unicode-3.0 |
| [zerovec-derive](https://crates.io/crates/zerovec-derive/0.11.7) | 0.11.7 | Unicode-3.0 |
| [zlib-rs](https://crates.io/crates/zlib-rs/0.6.10) | 0.6.10 | Zlib |
| [zmij](https://crates.io/crates/zmij/1.0.23) | 1.0.23 | MIT |

## npm production libraries

Only the production dependency closure from `ui/package-lock.json` is included. Development dependencies are excluded. Licence expressions come from each installed package manifest.

| Library | Version | Licence |
|---|---:|---|
| [@fontsource/geist](https://www.npmjs.com/package/@fontsource/geist/v/5.3.1) | 5.3.1 | OFL-1.1 |
| [@fontsource/instrument-serif](https://www.npmjs.com/package/@fontsource/instrument-serif/v/5.3.1) | 5.3.1 | OFL-1.1 |
| [@fontsource/outfit](https://www.npmjs.com/package/@fontsource/outfit/v/5.3.1) | 5.3.1 | OFL-1.1 |
| [@fontsource-variable/geologica](https://www.npmjs.com/package/@fontsource-variable/geologica/v/6.0.0) | 6.0.0 | OFL-1.1 |
| [@fontsource-variable/hanken-grotesk](https://www.npmjs.com/package/@fontsource-variable/hanken-grotesk/v/6.0.0) | 6.0.0 | OFL-1.1 |
| [@tauri-apps/api](https://www.npmjs.com/package/@tauri-apps/api/v/2.13.0) | 2.13.0 | Apache-2.0 OR MIT |
| [framer-motion](https://www.npmjs.com/package/framer-motion/v/15.0.3) | 15.0.3 | MIT |
| [motion](https://www.npmjs.com/package/motion/v/15.0.3) | 15.0.3 | MIT |
| [motion-dom](https://www.npmjs.com/package/motion-dom/v/15.0.3) | 15.0.3 | MIT |
| [motion-utils](https://www.npmjs.com/package/motion-utils/v/15.0.0) | 15.0.0 | MIT |
| [react](https://www.npmjs.com/package/react/v/19.3.1) | 19.3.1 | MIT |
| [react-dom](https://www.npmjs.com/package/react-dom/v/19.3.1) | 19.3.1 | MIT |
| [scheduler](https://www.npmjs.com/package/scheduler/v/0.28.0) | 0.28.0 | MIT |

## Fonts

The npm packages bundle the font files locally. No font is loaded from a third-party font service.

| Font | Packaged version | Licence | Source |
|---|---:|---|---|
| Geist | @fontsource/geist 5.3.1 | OFL-1.1 | [Geist repository](https://github.com/vercel/geist-font) |
| Geologica | @fontsource-variable/geologica 6.0.0 | OFL-1.1 | [Geologica repository](https://github.com/monokromskriftforlag/geologisk) |
| Hanken Grotesk | @fontsource-variable/hanken-grotesk 6.0.0 | OFL-1.1 | [Hanken Grotesk repository](https://github.com/marcologous/hanken-grotesk) |
| Instrument Serif | @fontsource/instrument-serif 5.3.1 | OFL-1.1 | [Instrument Serif repository](https://github.com/Instrument/instrument-serif) |
| Outfit | @fontsource/outfit 5.3.1 | OFL-1.1 | [Outfit repository](https://github.com/Outfitio/Outfit-Fonts) |

## Logos

See [the catalog source list](ui/src/catalog/logos/SOURCES.md) for filenames and the LobeHub MIT notice.

| Asset set | Version | Licence | Source |
|---|---:|---|---|
| simple-icons package SVGs | 16.41.0 | CC0-1.0 | [simple-icons package](https://www.npmjs.com/package/simple-icons/v/16.41.0) |
| LobeHub static SVGs | 1.107.0 | MIT | [@lobehub/icons-static-svg package](https://www.npmjs.com/package/@lobehub/icons-static-svg/v/1.107.0) |
| Plain letter tiles | Project version | Apache-2.0 | Created for Space Command; see SOURCES.md |

## Downloadable models and voices

Versions below are the model or Ollama tags named in the catalog. Links lead to the model page or the exact distribution used by the catalog.

| Model or voice | Version or format | Licence | Source |
|---|---|---|---|
| Whisper base.en | GGML FP16 English | MIT | [whisper.cpp model file](https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin) |
| Whisper large-v3-turbo | GGML Q5_0 turbo | MIT | [whisper.cpp model file](https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin) |
| Parakeet TDT | 0.6B v3 INT8 | CC BY 4.0; attribution required | [NVIDIA model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) · [sherpa-onnx distribution](https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8) |
| Moonshine tiny | INT8 ONNX | MIT | [Converted model](https://huggingface.co/csukuangfj/sherpa-onnx-moonshine-tiny-en-int8) |
| Moonshine base | v2, quantized English | MIT | [sherpa-onnx distribution](https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2) |
| Piper Kristin | medium, sherpa-onnx archive | MIT; trained on public domain recordings (LibriVox) | [Model card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/kristin/medium/MODEL_CARD) · [sherpa-onnx distribution](https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_US-kristin-medium.tar.bz2) |
| SenseVoice Small | INT8 ONNX | FunASR Model License v1.1; commercial use allowed, credit required | [Converted model](https://huggingface.co/csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17) |
| Kokoro | 82M full-size multi-lang v1.1 | Apache 2.0 | [sherpa-onnx distribution](https://huggingface.co/csukuangfj/kokoro-multi-lang-v1_1) |
| Piper Lessac | high, sherpa-onnx archive | Blizzard 2013 licence; research use | [sherpa-onnx distribution](https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_US-lessac-high.tar.bz2) |
| Piper Lessac | medium, sherpa-onnx archive | Blizzard 2013 licence; research use | [sherpa-onnx distribution](https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_US-lessac-medium.tar.bz2) |
| Qwen 3.5 | 4b | Apache 2.0 | [Ollama model](https://ollama.com/library/qwen3.5:4b) |
| Qwen 3.5 | 9b | Apache 2.0 | [Ollama model](https://ollama.com/library/qwen3.5:9b) |
| Qwen 3.5 | 2B, 4B and 9B GGUF Q4_K_M with F16 vision part | Apache 2.0 | [unsloth GGUF](https://huggingface.co/unsloth/Qwen3.5-4B-GGUF) (also 2B and 9B) |
| Gemma 4 | e4b | Apache 2.0 | [Ollama model](https://ollama.com/library/gemma4:e4b) |
| Ministral 3 | 8b | Apache 2.0 | [Ollama model](https://ollama.com/library/ministral-3:8b) |
| DeepSeek R1 | 8b, DeepSeek-R1-0528-Qwen3-8B | MIT | [Ollama model](https://ollama.com/library/deepseek-r1:8b) |
| Phi 4 mini | latest | MIT | [Ollama model](https://ollama.com/library/phi4-mini:latest) |
| Qwen 2.5 Coder | 7b | Apache 2.0 | [Ollama model](https://ollama.com/library/qwen2.5-coder:7b) |
| LFM 2.5 Thinking | latest | LFM Open License v1.0 | [Ollama model](https://ollama.com/library/lfm2.5-thinking:latest) |
