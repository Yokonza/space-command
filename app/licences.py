"""Writes THIRD-PARTY-LICENSES.txt: the licence texts and copyright lines of what the setup and the zip contain.
Run by hand after a change of Cargo.lock or ui/package-lock.json:  python app/licences.py
Reads the versions from THIRD-PARTY.md, the texts from the cargo registry and ui/node_modules, the rest from its makers' pages."""
import re, sys, urllib.request
from pathlib import Path

root = Path(__file__).parent.parent
said = (root / "THIRD-PARTY.md").read_text(encoding="utf-8")
part = lambda a, b: said[said.index("## " + a):said.index("## " + b)]
IS = re.compile(r"(?i)(licen[cs]e|copying|notice|unlicense|copyright)[^/]*$")
gh = "https://raw.githubusercontent.com/"
WEB = {
    "sherpa-onnx 2.0.4": gh + "k2-fsa/sherpa-onnx/v2.0.4/LICENSE",
    "In sherpa-onnx: kaldi-native-fbank": gh + "csukuangfj/kaldi-native-fbank/master/LICENSE",
    "In sherpa-onnx: kissfft": gh + "mborgerding/kissfft/master/LICENSES/BSD-3-Clause",
    "In sherpa-onnx: kissfft, copyright": gh + "mborgerding/kissfft/master/COPYING",
    "In sherpa-onnx: OpenFst": gh + "kkm000/openfst/winport/COPYING",
    "In sherpa-onnx: utf8proc": gh + "JuliaStrings/utf8proc/master/LICENSE.md",
    "In sherpa-onnx: kaldifst": gh + "k2-fsa/kaldifst/master/LICENSE",
    "In sherpa-onnx: kaldi-decoder": gh + "k2-fsa/kaldi-decoder/master/LICENSE",
    "In sherpa-onnx: simple-sentencepiece": gh + "pkufool/simple-sentencepiece/master/LICENSE",
    "In sherpa-onnx: JSON for Modern C++": gh + "nlohmann/json/v3.12.0/LICENSE.MIT",
    "In sherpa-onnx: hclust-cpp": gh + "csukuangfj/hclust-cpp/master/LICENSE",
    "ONNX Runtime 1.28.2": gh + "microsoft/onnxruntime/v1.28.2/LICENSE",
    "In ONNX Runtime": gh + "microsoft/onnxruntime/v1.28.2/ThirdPartyNotices.txt",
    "Microsoft WebView2 loader (WebView2Loader.dll)": "https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.2903.40/License",
    "Rust standard library": gh + "rust-lang/rust/master/LICENSE-MIT",
    "MinGW-w64 runtime": gh + "mingw-w64/mingw-w64/master/COPYING.MinGW-w64-runtime/COPYING.MinGW-w64-runtime.txt",
    "dasp_sample": gh + "RustAudio/dasp/master/LICENSE-MIT",
    "selectors": "https://www.mozilla.org/media/MPL/2.0/index.txt",
    "webview2-com, webview2-com-macros, webview2-com-sys": gh + "wravery/webview2-rs/main/LICENSE",
}
SAME = {"alloc-stdlib": "alloc-no-stdlib"}  # its own crate has no text; same makers, same licence

texts: dict[str, list[str]] = {}
def add(name: str, text: str):
    text = "\n".join(l.rstrip() for l in text.replace("\r", "").strip().split("\n"))
    texts.setdefault(text, []).append(name)

def folder(name: str, d: Path):
    """The licence files at the top of a package. None is an error: a package without its text must be named in WEB."""
    files = sorted(f for f in d.iterdir() if f.is_file() and IS.match(f.name)) if d.is_dir() else []
    if not files: sys.exit(f"no licence text for {name} in {d}")
    for f in files: add(name, f.read_text(encoding="utf-8", errors="replace"))

for name, url in WEB.items():
    page = urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "licences"}), timeout=60).read().decode("utf-8", "replace")
    if "<html" in page: page = re.search(r"(?s)<pre[^>]*>(.*?)</pre>", page)[1]
    add(name, page)
crates = next(Path.home().glob(".cargo/registry/src/*/"))
row = lambda t: re.findall(r"(?m)^\| \[([^\]]+)\]\([^)]*\) \| ([^ |]+) \|", t)
rust = row(part("Rust libraries", "npm production"))
of = dict(rust)
web = {n for k in WEB for n in k.split(", ")}
for name, v in rust:
    if name in web: continue
    src = SAME.get(name, name)
    folder(f"{name} {v}", crates / f"{src}-{of[src]}")
for name, v in row(part("npm production", "Fonts")):
    folder(f"{name} {v}", root / "ui/node_modules" / name)
out = ["Licence texts of the software inside the Space Command setup and zip. The list with sources is in THIRD-PARTY.md.",
       "The source of the MPL-2.0 libraries is on https://crates.io under their names, unchanged by us."]
for text, names in texts.items(): out.append("=" * 100 + "\n" + "\n".join(names) + "\n" + "=" * 100 + "\n\n" + text)
(root / "THIRD-PARTY-LICENSES.txt").write_text("\n\n".join(out) + "\n", encoding="utf-8", newline="\n")
print(len(texts), "texts for", sum(map(len, texts.values())), "names")
