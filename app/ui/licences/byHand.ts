// What the apps hold that neither npm, nor Cargo, nor Swift lists: the libraries of Android, those inside the speech library, and
// the models that a phone downloads. Whoever adds one adds it here: `src/mobile/__tests__/licences.test.ts` compares with Gradle.
import type { System } from '../src/mobile/licences.ts';
import type { Found } from './collect.ts';
import { apache, bsd3, khairan, mit, mpl, text } from './texts.ts';

/** `gradle`: how the names of its Gradle modules start. */
export type ByHand = Found & { gradle?: string[] };

const PHONES: System[] = ['android', 'ios'];
const COMPUTERS: System[] = ['linux', 'macos', 'windows'];
/** Where sherpa-onnx writes the text of what is said, or tells the voices apart. */
const SPEECH: System[] = [...PHONES, 'linux', 'windows'];

/** What some packages do not say: the name of their licence, although they come with its text, or who holds it. */
export const said: Record<string, { licence?: string; holder?: string }> = {
  FluidAudio: { licence: 'Apache-2.0' },
  'webrtc-audio-processing': { licence: 'BSD-3-Clause' },
  'webrtc-audio-processing-config': { licence: 'BSD-3-Clause' },
  'webrtc-audio-processing-sys': { licence: 'BSD-3-Clause' },
  'webview2-com': { holder: '2021 Bill Avery' },
  'webview2-com-sys': { holder: '2021 Bill Avery' },
};

/** What comes with a package and is in none of our programs. */
export const notHeld = [
  // The sources of D-Bus: the library of the system is used.
  'libdbus-sys/vendor',
  // For two files of data that make it speak English: neither is copied with the sidecar.
  'FluidAudio/ThirdPartyLicenses/LuxTtsEnglishG2P-LICENSE.md',
];

export const byHand = (): ByHand[] => [
  { name: 'Khairan', licence: 'MIT', url: 'https://github.com/khairan-app/khairan', texts: [khairan()] },
  { name: 'Rust', licence: 'MIT OR Apache-2.0', url: 'https://github.com/rust-lang/rust', texts: [mit('The Rust Project Contributors')] },
  { name: 'SQLite', licence: 'Public domain', url: 'https://www.sqlite.org/copyright.html', texts: [] },

  // The models of the release `models-1`: `speech-models-licenses.txt` says where each comes from.
  { name: 'NVIDIA Parakeet TDT 0.6B v3', licence: 'CC-BY-4.0', url: 'https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3', on: ['android'], downloaded: true, texts: [text('parakeet.txt')] },
  { name: 'Silero VAD', licence: 'MIT', url: 'https://github.com/snakers4/silero-vad', on: ['android'], downloaded: true, texts: [mit('2020-present Silero Team')] },
  { name: '3D-Speaker ERes2Net', licence: 'Apache-2.0', url: 'https://github.com/modelscope/3D-Speaker', on: PHONES, downloaded: true, texts: [apache()] },

  // Inside the library of sherpa-onnx (the `cmake/` folder of its sources), which the crate `sherpa-onnx-sys` downloads.
  { name: 'ONNX Runtime', licence: 'MIT', url: 'https://github.com/microsoft/onnxruntime', on: SPEECH, texts: [mit('Microsoft Corporation'), text('onnxruntime-notices.txt')] },
  { name: 'Eigen', licence: 'MPL-2.0', url: 'https://gitlab.com/libeigen/eigen', on: SPEECH, texts: [mpl()] },
  { name: 'OpenFst', licence: 'Apache-2.0', url: 'https://github.com/csukuangfj/openfst', on: SPEECH, texts: [apache()] },
  { name: 'kaldifst', licence: 'Apache-2.0', url: 'https://github.com/k2-fsa/kaldifst', on: SPEECH, texts: [apache()] },
  { name: 'kaldi-decoder', licence: 'Apache-2.0', url: 'https://github.com/k2-fsa/kaldi-decoder', on: SPEECH, texts: [apache()] },
  { name: 'kaldi-hmm-gmm', licence: 'Apache-2.0', url: 'https://github.com/csukuangfj/kaldi-hmm-gmm', on: SPEECH, texts: [apache()] },
  { name: 'kaldi-native-fbank', licence: 'Apache-2.0', url: 'https://github.com/csukuangfj/kaldi-native-fbank', on: SPEECH, texts: [apache()] },
  { name: 'kaldi_native_io', licence: 'Apache-2.0', url: 'https://github.com/csukuangfj/kaldi_native_io', on: SPEECH, texts: [apache()] },
  { name: 'simple-sentencepiece', licence: 'Apache-2.0', url: 'https://github.com/pkufool/simple-sentencepiece', on: SPEECH, texts: [apache()] },
  { name: 'Darts-clone', licence: 'BSD-2-Clause', url: 'https://github.com/s-yata/darts-clone', on: SPEECH, texts: [text('darts-clone.txt')] },
  { name: 'hclust-cpp', licence: 'BSD-2-Clause', url: 'https://github.com/csukuangfj/hclust-cpp', on: SPEECH, texts: [text('hclust-cpp.txt')] },
  { name: 'KISS FFT', licence: 'BSD-3-Clause', url: 'https://github.com/mborgerding/kissfft', on: SPEECH, texts: [bsd3('2003-2010 Mark Borgerding')] },
  { name: 'utf8proc', licence: 'MIT AND Unicode-DFS-2015', url: 'https://github.com/JuliaStrings/utf8proc', on: SPEECH, texts: [text('utf8proc.txt')] },

  // Both in that library and in llama.cpp.
  { name: 'JSON for Modern C++', licence: 'MIT', url: 'https://github.com/nlohmann/json', texts: [mit('2013-2026 Niels Lohmann')] },

  // Computers: a part of llama.cpp, what the crate `webrtc-audio-processing-sys` downloads when the system has none, what the crate
  // `webview2-com-sys` holds, and the logos of the agents (`src/assets/agents`).
  { name: 'llamafile', licence: 'MIT', url: 'https://github.com/mozilla-ai/llamafile', on: COMPUTERS, texts: [mit('2024 Mozilla Foundation')] },
  { name: 'Abseil', licence: 'Apache-2.0', url: 'https://github.com/abseil/abseil-cpp', on: ['linux'], texts: [apache()] },
  { name: 'Microsoft Edge WebView2', licence: 'BSD-3-Clause', url: 'https://www.nuget.org/packages/Microsoft.Web.WebView2', on: ['windows'], texts: [text('webview2.txt')] },
  { name: 'lobe-icons', licence: 'MIT', url: 'https://github.com/lobehub/lobe-icons', on: COMPUTERS, texts: [mit('2023 LobeHub')] },

  // Android, on the phone and on the watch.
  { name: 'Android Jetpack', licence: 'Apache-2.0', url: 'https://github.com/androidx/androidx', on: ['android'], gradle: ['androidx.'], texts: [apache()] },
  { name: 'Material Components for Android', licence: 'Apache-2.0', url: 'https://github.com/material-components/material-components-android', on: ['android'], gradle: ['com.google.android.material:'], texts: [apache()] },
  { name: 'Google Play services', licence: 'Android Software Development Kit License', url: 'https://developer.android.com/studio/terms.html', on: ['android'], gradle: ['com.google.android.gms:'], texts: [text('play-services.txt'), apache()] },
  { name: 'Kotlin', licence: 'Apache-2.0', url: 'https://github.com/JetBrains/kotlin', on: ['android'], gradle: ['org.jetbrains.kotlin:'], texts: [apache()] },
  { name: 'Kotlin coroutines', licence: 'Apache-2.0', url: 'https://github.com/Kotlin/kotlinx.coroutines', on: ['android'], gradle: ['org.jetbrains.kotlinx:kotlinx-coroutines'], texts: [apache()] },
  { name: 'JetBrains Java annotations', licence: 'Apache-2.0', url: 'https://github.com/JetBrains/java-annotations', on: ['android'], gradle: ['org.jetbrains:annotations'], texts: [apache()] },
  { name: 'Jackson', licence: 'Apache-2.0', url: 'https://github.com/FasterXML/jackson', on: ['android'], gradle: ['com.fasterxml.jackson.'], texts: [text('jackson.txt'), apache()] },
  { name: 'Error Prone annotations', licence: 'Apache-2.0', url: 'https://github.com/google/error-prone', on: ['android'], gradle: ['com.google.errorprone:'], texts: [apache()] },
  { name: 'Guava ListenableFuture', licence: 'Apache-2.0', url: 'https://github.com/google/guava', on: ['android'], gradle: ['com.google.guava:'], texts: [apache()] },
  { name: 'JSpecify', licence: 'Apache-2.0', url: 'https://github.com/jspecify/jspecify', on: ['android'], gradle: ['org.jspecify:'], texts: [apache()] },
  { name: 'Protocol Buffers', licence: 'BSD-3-Clause', url: 'https://github.com/protocolbuffers/protobuf', on: ['android'], texts: [bsd3('2008 Google Inc.')] },
];
