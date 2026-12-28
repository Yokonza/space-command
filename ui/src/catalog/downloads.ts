import type { Downloadable } from "./types";

/** The commit each file comes from. A branch's file can change, and its sum then refuses the download for everybody. */
const COMMIT = {
  "ggerganov/whisper.cpp": "5359861c739e955e79d9a303bcbc70fb988958b1",
  "csukuangfj/sherpa-onnx-moonshine-tiny-en-int8": "bf2b762c076d8ea61e2af0b3851c9564fb77552e",
  "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8": "47ae16ffe8296c615b38407145d645adf5f9e8c0",
  "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17": "2365baeacb507f821a0c8120fcee3d484dba7a07",
  "csukuangfj/kokoro-multi-lang-v1_1": "423bfb9ccd6a66115a76602a9630ffea265ae176",
  "unsloth/Qwen3.5-9B-GGUF": "3885219b6810b007914f3a7950a8d1b469d598a5",
  "unsloth/Qwen3.5-4B-GGUF": "e87f176479d0855a907a41277aca2f8ee7a09523",
  "unsloth/Qwen3.5-2B-GGUF": "f6d5376be1edb4d416d56da11e5397a961aca8ae",
};
const hf = (repo: keyof typeof COMMIT, path: string) => `https://huggingface.co/${repo}/resolve/${COMMIT[repo]}/${path}`;
const hfPage = (repo: string, path = "") => `https://huggingface.co/${repo}${path ? `/tree/main/${path}` : ""}`;
const release = (tag: string, name: string) => `https://github.com/k2-fsa/sherpa-onnx/releases/download/${tag}/${name}`;
const mb = (bytes: number) => Math.round(bytes / 1_000_000);

const sileroVad = {
  url: release("asr-models", "silero_vad.onnx"),
  sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
  size: 643_854,
};
const whisperBin = {
  url: "https://github.com/ggml-org/whisper.cpp/releases/download/v1.8.2/whisper-bin-x64.zip",
  sha256: "b1514ebc099765e39fa37eb780b92a140a94c86bb0b3b3d98226b38825979732",
  size: 3_832_432,
};

const whisper = (id: string, name: string, bytes: number, sha256: string, ram_mb: number, languages: string[], details: string[]): Downloadable => {
  const url = hf("ggerganov/whisper.cpp", `ggml-${id}.bin`);
  return {
    id: `whisper-${id}`, name, role: "hear", logo: new URL("./logos/openai.svg", import.meta.url).href,
    size_mb: mb(bytes + whisperBin.size + sileroVad.size), ram_mb, gpu: "CPU is enough", languages, licence: "MIT",
    summary: `${name}: hears you, on this PC. ${languages.join(", ")}. MIT licence.`,
    details: [...details, "Comes with everything it needs to run."],
    url, sha256, files: [{ url, sha256, size: bytes }, whisperBin, sileroVad],
  };
};

/** A Qwen 3.5 GGUF model and its vision part, run by Space Command itself (llama.cpp): no other app needed. */
const qwenGguf = (b: "2B" | "4B" | "9B", model: [number, string], mmproj: [number, string], ram_mb: number, summary: string): Downloadable => {
  const url = (f: string) => hf(`unsloth/Qwen3.5-${b}-GGUF`, f);
  return {
    id: `qwen3.5-${b.toLowerCase()}`, name: `Qwen 3.5 ${b}`, role: "brain", logo: new URL("./logos/qwen.svg", import.meta.url).href,
    size_mb: mb(model[0] + mmproj[0]), ram_mb, gpu: "Optional: faster with any graphics card", languages: ["201 languages and dialects"], licence: "Apache 2.0",
    summary, details: ["Sees images and uses tools", "Runs inside Space Command, nothing else to install"],
    url: hfPage(`unsloth/Qwen3.5-${b}-GGUF`), sha256: model[1],
    files: [{ url: url(`Qwen3.5-${b}-Q4_K_M.gguf`), sha256: model[1], size: model[0] }, { url: url("mmproj-F16.gguf"), sha256: mmproj[1], size: mmproj[0] }],
  };
};

/** The wake word comes back with `true` here and `node app/catalog.mjs`: its model has no licence, so 0.0.5 is without it. */
export const WAKE_WORD: boolean = false;

export const downloads: Downloadable[] = [
  whisper("base.en", "Whisper base.en", 147_964_211, "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002", 1536, ["English"], [
    "Uses about 760 MB of memory while it hears.",
    "Your words appear about 1.4 s after you stop talking, slower than Moonshine or Parakeet.",
    "Gets about 1 word in 10 wrong, 1 in 5 with noise around you.",
  ]),
  whisper("large-v3-turbo-q5_0", "Whisper large-v3-turbo Q5", 574_041_195, "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2", 6144, ["Multilingual"], [
    "Uses about 1.25 GB of memory while it hears.",
    "Your words appear about 19 s after you stop talking: too slow for talking on most PCs.",
    "Gets about 1 word in 9 wrong, and does best with noise around you.",
  ]),
  {
    id: "parakeet-tdt-0.6b-v3-int8", name: "Parakeet TDT 0.6B v3 INT8", role: "hear", logo: new URL("./logos/nvidia.svg", import.meta.url).href,
    size_mb: mb(671_607_391 + sileroVad.size), ram_mb: 4096, gpu: "CPU is enough",
    languages: ["English", "Bulgarian", "Croatian", "Czech", "Danish", "Dutch", "Estonian", "Finnish", "French", "German", "Greek", "Hungarian", "Italian", "Latvian", "Lithuanian", "Maltese", "Polish", "Portuguese", "Romanian", "Slovak", "Slovenian", "Spanish", "Swedish", "Russian", "Ukrainian"],
    licence: "CC BY 4.0", summary: "Hears you in 25 languages, the most accurately. The default on most PCs with more than 8 GB of memory.",
    details: [
      "Uses about 960 MB of memory while it hears.",
      "Your words appear about 0.5 s after you stop talking.",
      "Gets about 1 word in 16 wrong, 1 in 9 with noise around you: the fewest.",
    ],
    badge: "Most accurate, needs more memory",
    url: hfPage("csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"), sha256: "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8",
    files: [
      { url: hf("csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8", "encoder.int8.onnx"), sha256: "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8", size: 653_312_901 },
      { url: hf("csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8", "decoder.int8.onnx"), sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5", size: 11_845_274 },
      { url: hf("csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8", "joiner.int8.onnx"), sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98", size: 6_355_277 },
      { url: hf("csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8", "tokens.txt"), sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d", size: 93_939 },
      sileroVad,
    ],
  },
  {
    id: "moonshine-base-v2", name: "Moonshine base v2", role: "hear", logo: new URL("./logos/moonshine.svg", import.meta.url).href,
    size_mb: mb(111_266_225 + sileroVad.size), ram_mb: 1024, gpu: "CPU is enough", languages: ["English"], licence: "MIT",
    summary: "Hears you in English. The default on a PC with little memory: free and private.",
    details: [
      "Uses about 340 MB of memory while it hears.",
      "Your words appear about 0.2 s after you stop talking.",
      "Got a fifth fewer words wrong than Moonshine tiny in our test of 60 orders.",
    ],
    badge: "Default for little memory",
    url: release("asr-models", "sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2"), sha256: "43232c1d13013d37317163baec3135bd771a186a4356f28c889bab453bb0e891",
    files: [
      { url: release("asr-models", "sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2"), sha256: "43232c1d13013d37317163baec3135bd771a186a4356f28c889bab453bb0e891", size: 111_266_225 },
      sileroVad,
    ],
  },
  {
    id: "moonshine-tiny-int8", name: "Moonshine tiny INT8", role: "hear", logo: new URL("./logos/moonshine.svg", import.meta.url).href,
    size_mb: mb(123_967_539 + sileroVad.size), ram_mb: 1024, gpu: "CPU is enough", languages: ["English"], licence: "MIT",
    summary: "Hears you in English. The smallest and fastest: free and private.",
    details: [
      "Uses about 210 MB of memory while it hears, a fifth of Parakeet's.",
      "Your words appear about 0.2 s after you stop talking.",
      "Gets about 1 word in 6 wrong, 1 in 4 with noise around you. Most misses are names: add them under Spelled your way in Settings.",
    ],
    badge: "Small and fast",
    url: hfPage("csukuangfj/sherpa-onnx-moonshine-tiny-en-int8"), sha256: "8774dfba578de027ec6595c2c654a0836434489bc963a0db124a7f181f571acb",
    files: [
      { url: hf("csukuangfj/sherpa-onnx-moonshine-tiny-en-int8", "encode.int8.onnx"), sha256: "8774dfba578de027ec6595c2c654a0836434489bc963a0db124a7f181f571acb", size: 18_249_187 },
      { url: hf("csukuangfj/sherpa-onnx-moonshine-tiny-en-int8", "preprocess.onnx"), sha256: "f33addce61a143460fe753b5ee5b7db255e5140b5b779c065b94f6c83ff0bf4e", size: 6_800_738 },
      { url: hf("csukuangfj/sherpa-onnx-moonshine-tiny-en-int8", "cached_decode.int8.onnx"), sha256: "2aff28bba6a03d8dcf5c9feac45462629bae37317442299f28115ad09da773f6", size: 45_264_830 },
      { url: hf("csukuangfj/sherpa-onnx-moonshine-tiny-en-int8", "uncached_decode.int8.onnx"), sha256: "216737000dd5881a17aa043f6bbd286add33e4c3b0ae257153e2ec15438bdc41", size: 53_216_096 },
      { url: hf("csukuangfj/sherpa-onnx-moonshine-tiny-en-int8", "tokens.txt"), sha256: "1165c2aeb9f72f457a83be2d459a09054f27490acd9b41bd43794dfd25e296ea", size: 436_688 },
      sileroVad,
    ],
  },
  {
    id: "sensevoice-small-int8", name: "SenseVoice Small INT8", role: "hear", logo: new URL("./logos/sensevoice.svg", import.meta.url).href,
    size_mb: mb(239_549_735 + sileroVad.size), ram_mb: 2048, gpu: "CPU is enough", languages: ["Chinese", "English", "Japanese", "Korean", "Cantonese"], licence: "FunASR Model License v1.1",
    summary: "Hears you in Chinese, English, Japanese, Korean and Cantonese. Its maker's own licence applies.",
    details: [
      "Uses about 330 MB of memory while it hears.",
      "Your words appear about 0.1 s after you stop talking.",
      "Gets about 1 English word in 5 wrong, 1 in 4 with noise around you.",
    ],
    url: hfPage("csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"), sha256: "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51",
    files: [
      { url: hf("csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17", "model.int8.onnx"), sha256: "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51", size: 239_233_841 },
      { url: hf("csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17", "tokens.txt"), sha256: "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc", size: 315_894 },
      sileroVad,
    ],
  },
  {
    id: "kokoro-multi-lang-v1_1", name: "Kokoro 82M", role: "speak", logo: new URL("./logos/kokoro.svg", import.meta.url).href,
    size_mb: mb(391_676_827), ram_mb: 1024, gpu: "CPU is enough",
    languages: ["English"],
    licence: "Apache 2.0", summary: "Reads replies aloud in English, the most natural voice.",
    details: [
      "Comes with all its voices and word lists.",
      "Uses about 680 MB of memory while it speaks, so it is not the default.",
      "Starts speaking about 0.7 s after you stop talking, on a mid-range desktop PC.",
    ],
    badge: "Most natural, speaks in 0.7 s",
    url: hfPage("csukuangfj/kokoro-multi-lang-v1_1"), sha256: "99db0bc8fd0c5033d249fe922db16768b71b4a6b26cfd93d206fbf66c76efb5f",
    files: [
      { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "model.onnx"), sha256: "99db0bc8fd0c5033d249fe922db16768b71b4a6b26cfd93d206fbf66c76efb5f", size: 325_561_476 },
      { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "voices.bin"), sha256: "e64a5a581d8c2a350d848f51c3121657cd83aa07ed6109172177345874a7244c", size: 53_790_720 },
      { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "tokens.txt"), sha256: "931ab2df2400cd65d580a22402024c2347ced8ae9ea300e545144b1aacc48e14", size: 1_111 },
      { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "lexicon-us-en.txt"), sha256: "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14", size: 5_956_885 },
      { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "lexicon-gb-en.txt"), sha256: "c4cbb37316f62210dff52718a7afcaae24f50c032cc75ab47ae67b831d1049e7", size: 6_366_635 },
    ],
  },
  ...(WAKE_WORD ? [{
    id: "kws-gigaspeech-3.3m", name: "Wake word (KWS zipformer 3.3M)", role: "wake" as const, logo: new URL("./logos/kokoro.svg", import.meta.url).href,
    size_mb: mb(17_626_723), ram_mb: 64, gpu: "CPU is enough", languages: ["English"], licence: "Not named by its makers, so unclear",
    summary: "Listens on this PC for \"Hey Space Command\" when the wake word is on. Nothing is sent anywhere while it waits.",
    details: ["Barely uses the processor while it waits."],
    url: release("kws-models", "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2"), sha256: "f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a",
    files: [{ url: release("kws-models", "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2"), sha256: "f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a", size: 17_626_723 }],
  }] : []),
  {
    id: "piper-kristin-medium", name: "Piper Kristin medium", role: "speak", logo: new URL("./logos/piper.svg", import.meta.url).href,
    size_mb: mb(67_259_230 + 5_956_885), ram_mb: 512, gpu: "CPU is enough", languages: ["English (US)"], licence: "MIT, made from public domain recordings",
    summary: "Reads replies aloud in US English. The default: quick and light.",
    details: [
      "Starts speaking about 0.3 s after you stop talking, on a mid-range desktop PC.",
      "Less natural than Kokoro.",
    ],
    badge: "Default: quick and light",
    url: release("tts-models", "vits-piper-en_US-kristin-medium.tar.bz2"), sha256: "c2206f572df2956c50b1ae3367eebce3853c663e890cba8048cd62b1e4dbe6c7",
    files: [{ url: release("tts-models", "vits-piper-en_US-kristin-medium.tar.bz2"), sha256: "c2206f572df2956c50b1ae3367eebce3853c663e890cba8048cd62b1e4dbe6c7", size: 67_259_230 }, { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "lexicon-us-en.txt"), sha256: "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14", size: 5_956_885 }],
  },
  {
    id: "piper-lessac-high", name: "Piper Lessac high", role: "speak", logo: new URL("./logos/piper.svg", import.meta.url).href,
    size_mb: mb(115_545_841 + 5_956_885), ram_mb: 1024, gpu: "CPU is enough", languages: ["English (US)"], licence: "Research use, Blizzard 2013 licence",
    summary: "US English voice for research use. Optional.",
    details: [
      "Starts speaking about 0.5 s after you stop talking, on a mid-range desktop PC.",
      "Also gets a 6 MB word list.",
    ],
    url: release("tts-models", "vits-piper-en_US-lessac-high.tar.bz2"), sha256: "8619d204c7005866fe4f420181dfa79622af6a6222389f0b0818d2af31e0db0e",
    files: [{ url: release("tts-models", "vits-piper-en_US-lessac-high.tar.bz2"), sha256: "8619d204c7005866fe4f420181dfa79622af6a6222389f0b0818d2af31e0db0e", size: 115_545_841 }, { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "lexicon-us-en.txt"), sha256: "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14", size: 5_956_885 }],
  },
  {
    id: "piper-lessac-medium", name: "Piper Lessac medium", role: "speak", logo: new URL("./logos/piper.svg", import.meta.url).href,
    size_mb: mb(67_230_653 + 5_956_885), ram_mb: 512, gpu: "CPU is enough", languages: ["English (US)"], licence: "Research use, Blizzard 2013 licence",
    summary: "US English voice for research use. Optional.",
    details: [
      "Starts speaking about 0.3 s after you stop talking, on a mid-range desktop PC.",
      "Less natural than Kokoro.",
    ],
    url: release("tts-models", "vits-piper-en_US-lessac-medium.tar.bz2"), sha256: "9e3febfacf0abf4270172d2958bcec246032b7e88efc2720840cc80c93de334e",
    files: [{ url: release("tts-models", "vits-piper-en_US-lessac-medium.tar.bz2"), sha256: "9e3febfacf0abf4270172d2958bcec246032b7e88efc2720840cc80c93de334e", size: 67_230_653 }, { url: hf("csukuangfj/kokoro-multi-lang-v1_1", "lexicon-us-en.txt"), sha256: "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14", size: 5_956_885 }],
  },
  qwenGguf("9B", [5_680_522_464, "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8"], [918_166_080, "f70dc3509053962b0d0d3ee8a7eacebf5d60aa560cad78254ae8698516ae029f"], 8192, "Larger and slower than Qwen 3.5 4B. Needs more memory."),
  qwenGguf("4B", [2_740_937_888, "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4"], [672_423_616, "cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864"], 5120, "Small AI that reads your screen and acts. Good for most PCs."),
  qwenGguf("2B", [1_280_835_840, "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223"], [668_227_264, "7035e9cb8d7c6a9681d07eef9a364783e86ea4cd73faab2eabb4f43a101830c7"], 3072, "Tiny and quick, for PCs with little memory."),
  {
    id: "ollama-holo4-35b-a3b", name: "Holo4 35B-A3B", role: "vision", logo: new URL("./logos/holo.svg", import.meta.url).href,
    size_mb: mb(21_297_870_912 + 899_282_976), ram_mb: 29_798, gpu: "Best with a 12 GB graphics card and 32 GB RAM", languages: ["Multilingual"], licence: "Apache 2.0",
    summary: "The strongest AI on this PC for using apps and web pages. Best with a 12 GB graphics card and 32 GB of memory.",
    details: [
      "The maker's own copy, downloaded through Ollama",
      "Sees images and uses tools. Built so much of it runs well without a graphics card",
      "On our test PC it used 9.2 GB of graphics memory and 19.9 GB of memory",
    ],
    url: "https://huggingface.co/Hcompany/Holo4-35B-A3B-GGUF", sha256: "", files: [], ollama: "hf.co/Hcompany/Holo4-35B-A3B-GGUF:Q4_K_M",
  },
  {
    id: "ollama-qwen3.5-4b", name: "Qwen 3.5 4B", role: "vision", logo: new URL("./logos/qwen.svg", import.meta.url).href,
    size_mb: mb(3_324_173_757), ram_mb: 6144, gpu: "Optional, fits 12 GB VRAM", languages: ["201 languages and dialects"], licence: "Apache 2.0",
    summary: "Small AI that reads your screen and chats.", details: ["Sees images, uses tools, thinks it through"],
    url: "https://ollama.com/library/qwen3.5:4b", sha256: "", files: [], ollama: "qwen3.5:4b",
  },
  {
    id: "ollama-qwen3.5-9b", name: "Qwen 3.5 9B", role: "vision", logo: new URL("./logos/qwen.svg", import.meta.url).href,
    size_mb: mb(6_550_825_373), ram_mb: 10240, gpu: "Optional, fits 12 GB VRAM", languages: ["201 languages and dialects"], licence: "Apache 2.0",
    summary: "Larger and slower than Qwen 3.5 4B. Needs more memory.", details: ["Sees images, uses tools, thinks it through"],
    url: "https://ollama.com/library/qwen3.5:9b", sha256: "", files: [], ollama: "qwen3.5:9b",
  },
  {
    id: "ollama-gemma4-e4b", name: "Gemma 4 E4B", role: "vision", logo: new URL("./logos/gemini.svg", import.meta.url).href,
    size_mb: mb(6_583_656_264), ram_mb: 10240, gpu: "Optional, fits 12 GB VRAM", languages: ["Multilingual"], licence: "Apache 2.0",
    summary: "Google's small AI for pictures, sound and text.", details: ["Reads long documents, sees images, uses tools"],
    url: "https://ollama.com/library/gemma4:e4b", sha256: "", files: [], ollama: "gemma4:e4b",
  },
  {
    id: "ollama-ministral3-8b", name: "Ministral 3 8B", role: "vision", logo: new URL("./logos/mistral.svg", import.meta.url).href,
    size_mb: mb(6_022_236_102), ram_mb: 10240, gpu: "Optional, fits 12 GB VRAM", languages: ["Multilingual"], licence: "Apache 2.0",
    summary: "Mistral's small AI. Sees images and uses tools.", details: ["Sees images and uses tools"],
    url: "https://ollama.com/library/ministral-3:8b", sha256: "", files: [], ollama: "ministral-3:8b",
  },
  {
    id: "ollama-deepseek-r1-8b", name: "DeepSeek R1 8B", role: "brain", logo: new URL("./logos/deepseek.svg", import.meta.url).href,
    size_mb: mb(5_225_375_560), ram_mb: 8192, gpu: "Optional, fits 12 GB VRAM", languages: ["English", "Chinese", "Multilingual"], licence: "MIT",
    summary: "Thinks step by step before it answers.", details: ["Shows its thinking before the answer"],
    url: "https://ollama.com/library/deepseek-r1:8b", sha256: "", files: [], ollama: "deepseek-r1:8b",
  },
  {
    id: "ollama-phi4-mini", name: "Phi 4 mini", role: "brain", logo: new URL("./logos/phi.svg", import.meta.url).href,
    size_mb: mb(2_491_876_363), ram_mb: 6144, gpu: "Optional, fits 12 GB VRAM", languages: ["Multilingual"], licence: "MIT",
    summary: "Microsoft's small AI for chat, thinking and tools.", details: ["Uses tools"],
    url: "https://ollama.com/library/phi4-mini:latest", sha256: "", files: [], ollama: "phi4-mini:latest",
  },
  {
    id: "ollama-qwen2.5-coder-7b", name: "Qwen 2.5 Coder 7B", role: "brain", logo: new URL("./logos/qwen.svg", import.meta.url).href,
    size_mb: mb(4_683_087_074), ram_mb: 8192, gpu: "Optional, fits 12 GB VRAM", languages: ["Multilingual"], licence: "Apache 2.0",
    summary: "Writes and fixes code on this PC.", details: ["Made for code"],
    url: "https://ollama.com/library/qwen2.5-coder:7b", sha256: "", files: [], ollama: "qwen2.5-coder:7b",
  },
  {
    id: "ollama-lfm2.5-thinking", name: "LFM 2.5 Thinking", role: "brain", logo: new URL("./logos/lfm.svg", import.meta.url).href,
    size_mb: mb(731_163_420), ram_mb: 3072, gpu: "Optional, fits 12 GB VRAM", languages: ["English", "Japanese", "Chinese", "French", "Spanish", "German", "Italian", "Portuguese", "Korean", "Arabic"], licence: "LFM Open License v1.0",
    summary: "Tiny and quick. Fine for simple tasks.", details: ["Made to run on small PCs"],
    url: "https://ollama.com/library/lfm2.5-thinking:latest", sha256: "", files: [], ollama: "lfm2.5-thinking:latest",
  },
];
