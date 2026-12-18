/**
 * 클라우드 전송 전 경량 시크릿 패턴 감지 및 마스킹 가드 (F39, V32, E24)
 */

const SECRET_PATTERNS: RegExp[] = [
  /sk-[A-Za-z0-9_-]{16,}/g,
  /AIza[0-9A-Za-z_-]{20,}/g,
  /ghp_[A-Za-z0-9]{20,}/g,
  /github_pat_[A-Za-z0-9_]{20,}/g,
  /AKIA[0-9A-Z]{16}/g,
  /Bearer\s+[A-Za-z0-9._-]{20,}/g,
  /-----BEGIN [A-Z ]*PRIVATE KEY-----/g,
];

export interface SecretScanResult {
  found: boolean;
  sample: string;
}

/**
 * 프로바이더가 외부 클라우드(원격 서버)인지 판별한다.
 * 로컬 Ollama 또는 localhost/127.0.0.1 OpenAI 호환 서버는 false를 반환해 차단하지 않는다.
 */
export function isremotecloudprovider(provider: string, baseUrl: string): boolean {
  if (provider === "ollama") return false;
  if (provider === "openai_compat") {
    try {
      const url = new URL(baseUrl.trim());
      const host = url.hostname.toLowerCase();
      if (host === "localhost" || host === "127.0.0.1" || host === "::1" || host === "[::1]") {
        return false;
      }
    } catch {
      // 잘못된 URL은 백엔드 E21 검증에서 처리
    }
  }
  return true;
}

/** 민감정보 토큰을 마스킹 표기용 축약 샘플(앞 4자 + ••••)로 변환한다. */
function formatsample(token: string): string {
  const trimmed = token.trim();
  if (trimmed.startsWith("-----BEGIN")) return "PRIVATE KEY";
  if (trimmed.length <= 6) return "••••";
  return `${trimmed.slice(0, 4)}••••`;
}

/** 입력 텍스트 목록에서 시크릿 패턴을 검사한다. */
export function scanforsecrets(texts: (string | null | undefined)[]): SecretScanResult {
  for (const raw of texts) {
    if (!raw) continue;
    for (const re of SECRET_PATTERNS) {
      re.lastIndex = 0;
      const match = re.exec(raw);
      if (match) {
        return { found: true, sample: formatsample(match[0]) };
      }
    }
  }
  return { found: false, sample: "" };
}

/** PEM 개인키 블록 전체(헤더~본문~END 또는 텍스트 끝) — 헤더만 치환하면 키 본문이 그대로 전송되므로 블록 단위로 마스킹 */
const PEM_PRIVATE_KEY_BLOCK =
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)/g;

/** 텍스트 내 감지된 시크릿 토큰을 [REDACTED_SECRET]로 치환한다. */
export function masksecrets(text: string): string {
  PEM_PRIVATE_KEY_BLOCK.lastIndex = 0;
  let out = text.replace(PEM_PRIVATE_KEY_BLOCK, "[REDACTED_SECRET]");
  for (const re of SECRET_PATTERNS) {
    re.lastIndex = 0;
    out = out.replace(re, "[REDACTED_SECRET]");
  }
  return out;
}
