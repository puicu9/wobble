import { transcribevoiceaudio, type VoiceTranscribeResult } from "../shared/settings";

export interface VoiceRecorderCallbacks {
  onTick?: (elapsedSecs: number, maxSecs: number, level: number) => void;
  onStateChange?: (state: "idle" | "recording" | "transcribing") => void;
  onComplete?: (result: VoiceTranscribeResult) => void;
  onError?: (errMessage: string) => void;
}

const MAX_AUDIO_BYTES = 15 * 1024 * 1024;

/** Float32Array PCM을 16kHz Mono 16-bit PCM WAV 바이트 배열로 인코딩한다. */
function encodeWavPcm16(samples: Float32Array, sampleRate: number): Uint8Array {
  const numSamples = samples.length;
  const dataSize = numSamples * 2;
  const buffer = new ArrayBuffer(44 + dataSize);
  const view = new DataView(buffer);

  const writeAscii = (offset: number, str: string) => {
    for (let i = 0; i < str.length; i++) {
      view.setUint8(offset + i, str.charCodeAt(i));
    }
  };

  writeAscii(0, "RIFF");
  view.setUint32(4, 36 + dataSize, true);
  writeAscii(8, "WAVE");
  writeAscii(12, "fmt ");
  view.setUint32(16, 16, true); // PCM chunk size
  view.setUint16(20, 1, true); // PCM format
  view.setUint16(22, 1, true); // Mono
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true); // byte rate
  view.setUint16(32, 2, true); // block align
  view.setUint16(34, 16, true); // bits per sample
  writeAscii(36, "data");
  view.setUint32(40, dataSize, true);

  let offset = 44;
  for (let i = 0; i < numSamples; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]));
    view.setInt16(offset, s < 0 ? s * 0x8000 : s * 0x7fff, true);
    offset += 2;
  }

  return new Uint8Array(buffer);
}

/** Uint8Array를 Base64 문자열로 변환한다. */
function bytesToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary);
}

/** 녹음 Blob을 16kHz Mono WAV로 변환한다. 실패 시 원본 WebM으로 폴백한다. */
async function convertBlobToWavOrFallback(
  blob: Blob,
): Promise<{ base64: string; mimeType: string; byteLength: number }> {
  try {
    const arrayBuf = await blob.arrayBuffer();
    const audioCtx = new AudioContext();
    try {
      const decoded = await audioCtx.decodeAudioData(arrayBuf.slice(0));
      const targetRate = 16000;
      const frameCount = Math.max(1, Math.ceil(decoded.duration * targetRate));
      const offline = new OfflineAudioContext(1, frameCount, targetRate);
      const src = offline.createBufferSource();
      src.buffer = decoded;
      src.connect(offline.destination);
      src.start(0);
      const rendered = await offline.startRendering();
      const wavBytes = encodeWavPcm16(rendered.getChannelData(0), targetRate);
      return {
        base64: bytesToBase64(wavBytes),
        mimeType: "audio/wav",
        byteLength: wavBytes.byteLength,
      };
    } finally {
      void audioCtx.close();
    }
  } catch {
    const rawBytes = new Uint8Array(await blob.arrayBuffer());
    return {
      base64: bytesToBase64(rawBytes),
      mimeType: blob.type || "audio/webm",
      byteLength: rawBytes.byteLength,
    };
  }
}

/** 비침습 마이크 녹음기 컨트롤러 (명시적 시작/중지/취소만 허용) */
export class VoiceRecorderController {
  private recorder: MediaRecorder | null = null;
  private stream: MediaStream | null = null;
  private audioCtx: AudioContext | null = null;
  private analyser: AnalyserNode | null = null;
  private chunks: Blob[] = [];
  private tickTimer: number | undefined;
  private startedAt = 0;
  private maxSecs = 60;
  private cancelled = false;
  private state: "idle" | "recording" | "transcribing" = "idle";
  private callbacks: VoiceRecorderCallbacks;

  constructor(callbacks: VoiceRecorderCallbacks) {
    this.callbacks = callbacks;
  }

  getState(): "idle" | "recording" | "transcribing" {
    return this.state;
  }

  private setState(next: "idle" | "recording" | "transcribing") {
    this.state = next;
    this.callbacks.onStateChange?.(next);
  }

  private cleanupStream() {
    if (this.tickTimer !== undefined) {
      window.clearInterval(this.tickTimer);
      this.tickTimer = undefined;
    }
    if (this.audioCtx) {
      void this.audioCtx.close();
      this.audioCtx = null;
      this.analyser = null;
    }
    if (this.stream) {
      for (const track of this.stream.getTracks()) {
        track.stop();
      }
      this.stream = null;
    }
    this.recorder = null;
  }

  async start(maxSecs: number): Promise<boolean> {
    if (this.state !== "idle") return false;
    if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined") {
      this.callbacks.onError?.("E28:MIC_UNAVAILABLE");
      return false;
    }

    this.maxSecs = maxSecs;
    this.cancelled = false;
    this.chunks = [];

    try {
      this.stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      this.callbacks.onError?.("E28:MIC_PERMISSION_DENIED");
      return false;
    }

    try {
      this.audioCtx = new AudioContext();
      const source = this.audioCtx.createMediaStreamSource(this.stream);
      this.analyser = this.audioCtx.createAnalyser();
      this.analyser.fftSize = 256;
      source.connect(this.analyser);
    } catch {
      // 음량 시각화 실패 시에도 녹음은 계속 진행
    }

    const preferredMime = MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
      ? "audio/webm;codecs=opus"
      : MediaRecorder.isTypeSupported("audio/webm")
        ? "audio/webm"
        : "";

    const recorder = preferredMime
      ? new MediaRecorder(this.stream, { mimeType: preferredMime })
      : new MediaRecorder(this.stream);
    this.recorder = recorder;

    recorder.ondataavailable = (ev) => {
      if (ev.data && ev.data.size > 0) {
        this.chunks.push(ev.data);
      }
    };

    recorder.onstop = () => {
      const wasCancelled = this.cancelled;
      const elapsedSecs = Math.max(0, (Date.now() - this.startedAt) / 1000);
      const recordedChunks = [...this.chunks];
      const mime = recorder.mimeType || "audio/webm";
      this.cleanupStream();

      if (wasCancelled) {
        this.setState("idle");
        return;
      }

      if (elapsedSecs < 0.4 || recordedChunks.length === 0) {
        this.setState("idle");
        this.callbacks.onError?.("E28:STT_EMPTY");
        return;
      }

      void this.transcribeChunks(recordedChunks, mime, elapsedSecs);
    };

    this.startedAt = Date.now();
    this.setState("recording");
    recorder.start(250);

    const freqBuf = this.analyser ? new Uint8Array(this.analyser.frequencyBinCount) : null;
    this.tickTimer = window.setInterval(() => {
      const elapsed = Math.floor((Date.now() - this.startedAt) / 1000);
      let level = 0.15;
      if (this.analyser && freqBuf) {
        this.analyser.getByteFrequencyData(freqBuf);
        let sum = 0;
        for (let i = 0; i < freqBuf.length; i++) sum += freqBuf[i];
        level = Math.min(1, Math.max(0.08, sum / (freqBuf.length * 90)));
      }
      this.callbacks.onTick?.(elapsed, this.maxSecs, level);
      if (elapsed >= this.maxSecs) {
        this.stopAndTranscribe();
      }
    }, 150);

    return true;
  }

  stopAndTranscribe(): void {
    if (this.state !== "recording" || !this.recorder) return;
    this.cancelled = false;
    if (this.recorder.state !== "inactive") {
      this.recorder.stop();
    }
  }

  cancel(): void {
    if (this.state === "idle") return;
    this.cancelled = true;
    if (this.recorder && this.recorder.state !== "inactive") {
      this.recorder.stop();
    } else {
      this.cleanupStream();
      this.setState("idle");
    }
  }

  private async transcribeChunks(chunks: Blob[], mime: string, elapsedSecs: number): Promise<void> {
    this.setState("transcribing");
    try {
      const blob = new Blob(chunks, { type: mime });
      const encoded = await convertBlobToWavOrFallback(blob);
      if (encoded.byteLength > MAX_AUDIO_BYTES) {
        this.setState("idle");
        this.callbacks.onError?.("E28:AUDIO_TOO_LARGE");
        return;
      }
      const res = await transcribevoiceaudio({
        audioBase64: encoded.base64,
        mimeType: encoded.mimeType,
        durationSecs: elapsedSecs,
      });
      this.setState("idle");
      if (!res.text.trim()) {
        this.callbacks.onError?.("E28:STT_EMPTY");
        return;
      }
      this.callbacks.onComplete?.(res);
    } catch (err) {
      this.setState("idle");
      this.callbacks.onError?.(String(err));
    }
  }
}

// ---------- 100% 로컬 Windows WebView2 speechSynthesis TTS ----------

let activeUtterance: SpeechSynthesisUtterance | null = null;

/** 사용 가능한 로컬 OS TTS 음성 목록을 반환한다. */
export function listLocalTtsVoices(): SpeechSynthesisVoice[] {
  if (typeof window === "undefined" || !("speechSynthesis" in window)) return [];
  return window.speechSynthesis.getVoices();
}

/** 현재 재생 중인 로컬 TTS를 즉시 중단한다. */
export function stopLocalTts(): void {
  if (typeof window === "undefined" || !("speechSynthesis" in window)) return;
  activeUtterance = null;
  window.speechSynthesis.cancel();
}

/** 텍스트를 100% 로컬 speechSynthesis로 낭독한다. */
export function speakLocalTts(
  text: string,
  opts: {
    voiceName?: string;
    rate?: number;
    onEnd?: () => void;
    onError?: () => void;
  } = {},
): boolean {
  if (typeof window === "undefined" || !("speechSynthesis" in window)) return false;
  const trimmed = text.trim();
  if (!trimmed) return false;

  stopLocalTts();

  const utter = new SpeechSynthesisUtterance(trimmed);
  const clampedRate = Math.min(1.5, Math.max(0.7, opts.rate ?? 1.0));
  utter.rate = clampedRate;

  if (opts.voiceName) {
    const matched = window.speechSynthesis.getVoices().find((v) => v.name === opts.voiceName);
    if (matched) utter.voice = matched;
  }

  utter.onend = () => {
    if (activeUtterance === utter) {
      activeUtterance = null;
      opts.onEnd?.();
    }
  };
  utter.onerror = () => {
    if (activeUtterance === utter) {
      activeUtterance = null;
      opts.onError?.();
    }
  };

  activeUtterance = utter;
  window.speechSynthesis.speak(utter);
  return true;
}
