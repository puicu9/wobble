//! 순수 Rust Ed25519(RFC 8032) 서명 검증기 · SHA-512(RFC 6234) · Base64url(RFC 4648 §5).
//! 외부 암호화 크레이트 의존 없이 오프라인 라이선스 토큰(`WOB1.`)의 서명을 검증한다.

/// RFC 4648 §5 URL-safe Base64 알파벳 (패딩 없음)
#[cfg(test)]
const B64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// 패딩 없는 URL-safe Base64 인코딩 (RFC 4648 §5)
#[cfg(test)]
pub fn base64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 4).div_ceil(3));
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64URL_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64URL_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64URL_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64URL_ALPHABET[(triple & 0x3f) as usize] as char);
        }
    }
    out
}

/// 패딩 없는 URL-safe Base64 디코딩 (RFC 4648 §5).
/// 패딩(`=`), 공백, 비정규 문자, 비정규 미사용 비트(non-canonical trailing bits)는 모두 거부한다.
pub fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    let rem = bytes.len() % 4;
    if rem == 1 {
        return None;
    }

    let decode_char = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    };

    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let full_chunks = bytes.len() / 4;
    for chunk in bytes[..full_chunks * 4].chunks_exact(4) {
        let v0 = decode_char(chunk[0])?;
        let v1 = decode_char(chunk[1])?;
        let v2 = decode_char(chunk[2])?;
        let v3 = decode_char(chunk[3])?;
        let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push((triple >> 16) as u8);
        out.push((triple >> 8) as u8);
        out.push(triple as u8);
    }

    let tail = &bytes[full_chunks * 4..];
    match tail.len() {
        0 => {}
        2 => {
            let v0 = decode_char(tail[0])?;
            let v1 = decode_char(tail[1])?;
            // 마지막 문자의 하위 4비트는 반드시 0이어야 정규 인코딩 (RFC 4648 §3.5)
            if (v1 & 0x0f) != 0 {
                return None;
            }
            let val = (v0 << 2) | (v1 >> 4);
            out.push(val as u8);
        }
        3 => {
            let v0 = decode_char(tail[0])?;
            let v1 = decode_char(tail[1])?;
            let v2 = decode_char(tail[2])?;
            // 마지막 문자의 하위 2비트는 반드시 0이어야 정규 인코딩 (RFC 4648 §3.5)
            if (v2 & 0x03) != 0 {
                return None;
            }
            let triple = (v0 << 10) | (v1 << 4) | (v2 >> 2);
            out.push((triple >> 8) as u8);
            out.push(triple as u8);
        }
        _ => return None,
    }

    Some(out)
}

/// SHA-512 초기 해시 값 (RFC 6234)
const SHA512_IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

/// SHA-512 라운드 상수 K[0..80] (RFC 6234)
const SHA512_K: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

/// SHA-512 해시 계산 (RFC 6234)
pub fn sha512(data: &[u8]) -> [u8; 64] {
    let mut state = SHA512_IV;
    let bit_len = (data.len() as u128) * 8;

    let mut padded = Vec::with_capacity((data.len() + 17).div_ceil(128) * 128);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 128 != 112 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            w[i] = u64::from_be_bytes(block[i * 8..(i + 1) * 8].try_into().unwrap());
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA512_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 64];
    for (i, word) in state.iter().enumerate() {
        out[i * 8..(i + 1) * 8].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// 소수체 GF(2^255 - 19) 원소 (2^51 기수 5-림 표현)
#[derive(Clone, Copy, Debug)]
struct Fe([u64; 5]);

const MASK51: u64 = (1u64 << 51) - 1;

impl Fe {
    const ZERO: Self = Self([0, 0, 0, 0, 0]);
    const ONE: Self = Self([1, 0, 0, 0, 0]);

    /// d = -121665 / 121666 mod p
    const D: Self = Self([
        0x34dca135978a3,
        0x1a8283b156ebd,
        0x5e7a26001c029,
        0x739c663a03cbb,
        0x52036cee2b6ff,
    ]);

    /// 2 * d mod p
    const D2: Self = Self([
        0x69b9426b2f159,
        0x35050762add7a,
        0x3cf44c0038052,
        0x6738cc7407977,
        0x2406d9dc56dff,
    ]);

    /// sqrt(-1) = 2^((p - 1) / 4) mod p
    const SQRT_M1: Self = Self([
        0x61b274a0ea0b0,
        0x0d5a5fc8f189d,
        0x7ef5e9cbd0c60,
        0x78595a6804c9e,
        0x2b8324804fc1d,
    ]);

    #[inline]
    fn reduce(mut self) -> Self {
        for _ in 0..2 {
            let c0 = self.0[0] >> 51;
            self.0[0] &= MASK51;
            self.0[1] += c0;
            let c1 = self.0[1] >> 51;
            self.0[1] &= MASK51;
            self.0[2] += c1;
            let c2 = self.0[2] >> 51;
            self.0[2] &= MASK51;
            self.0[3] += c2;
            let c3 = self.0[3] >> 51;
            self.0[3] &= MASK51;
            self.0[4] += c3;
            let c4 = self.0[4] >> 51;
            self.0[4] &= MASK51;
            self.0[0] += c4 * 19;
        }
        self
    }

    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self([
            self.0[0] + rhs.0[0],
            self.0[1] + rhs.0[1],
            self.0[2] + rhs.0[2],
            self.0[3] + rhs.0[3],
            self.0[4] + rhs.0[4],
        ])
        .reduce()
    }

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        let a = self.reduce();
        let b = rhs.reduce();
        // 각 림에 2*p를 더해 언더플로우를 방지한다. (2*p 림은 2^52 미만)
        const TWO_P0: u64 = 0xfffffffffffda;
        const TWO_PN: u64 = 0xffffffffffffe;
        Self([
            (a.0[0] + TWO_P0) - b.0[0],
            (a.0[1] + TWO_PN) - b.0[1],
            (a.0[2] + TWO_PN) - b.0[2],
            (a.0[3] + TWO_PN) - b.0[3],
            (a.0[4] + TWO_PN) - b.0[4],
        ])
        .reduce()
    }

    #[inline]
    fn neg(self) -> Self {
        Self::ZERO.sub(self)
    }

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        let a = self.reduce().0;
        let b = rhs.reduce().0;
        let b1_19 = (b[1] as u128) * 19;
        let b2_19 = (b[2] as u128) * 19;
        let b3_19 = (b[3] as u128) * 19;
        let b4_19 = (b[4] as u128) * 19;

        let t0 = (a[0] as u128) * (b[0] as u128)
            + (a[1] as u128) * b4_19
            + (a[2] as u128) * b3_19
            + (a[3] as u128) * b2_19
            + (a[4] as u128) * b1_19;
        let t1 = (a[0] as u128) * (b[1] as u128)
            + (a[1] as u128) * (b[0] as u128)
            + (a[2] as u128) * b4_19
            + (a[3] as u128) * b3_19
            + (a[4] as u128) * b2_19;
        let t2 = (a[0] as u128) * (b[2] as u128)
            + (a[1] as u128) * (b[1] as u128)
            + (a[2] as u128) * (b[0] as u128)
            + (a[3] as u128) * b4_19
            + (a[4] as u128) * b3_19;
        let t3 = (a[0] as u128) * (b[3] as u128)
            + (a[1] as u128) * (b[2] as u128)
            + (a[2] as u128) * (b[1] as u128)
            + (a[3] as u128) * (b[0] as u128)
            + (a[4] as u128) * b4_19;
        let t4 = (a[0] as u128) * (b[4] as u128)
            + (a[1] as u128) * (b[3] as u128)
            + (a[2] as u128) * (b[2] as u128)
            + (a[3] as u128) * (b[1] as u128)
            + (a[4] as u128) * (b[0] as u128);

        let mask = MASK51 as u128;
        let mut r0 = (t0 & mask) as u64;
        let t1 = t1 + (t0 >> 51);
        let r1 = (t1 & mask) as u64;
        let t2 = t2 + (t1 >> 51);
        let r2 = (t2 & mask) as u64;
        let t3 = t3 + (t2 >> 51);
        let r3 = (t3 & mask) as u64;
        let t4 = t4 + (t3 >> 51);
        let r4 = (t4 & mask) as u64;
        r0 += ((t4 >> 51) as u64) * 19;

        Self([r0, r1, r2, r3, r4]).reduce()
    }

    #[inline]
    fn sq(self) -> Self {
        self.mul(self)
    }

    /// 정규 리틀 엔디안 32바이트로 직렬화한다. (0 <= x < p)
    fn to_bytes(self) -> [u8; 32] {
        let mut h = self.reduce().0;
        let mut q = (h[0] + 19) >> 51;
        q = (h[1] + q) >> 51;
        q = (h[2] + q) >> 51;
        q = (h[3] + q) >> 51;
        q = (h[4] + q) >> 51;

        h[0] += 19 * q;
        let c0 = h[0] >> 51;
        h[0] &= MASK51;
        h[1] += c0;
        let c1 = h[1] >> 51;
        h[1] &= MASK51;
        h[2] += c1;
        let c2 = h[2] >> 51;
        h[2] &= MASK51;
        h[3] += c2;
        let c3 = h[3] >> 51;
        h[3] &= MASK51;
        h[4] += c3;
        h[4] &= MASK51;

        let mut out = [0u8; 32];
        // l0: bits 0..51
        out[0] = h[0] as u8;
        out[1] = (h[0] >> 8) as u8;
        out[2] = (h[0] >> 16) as u8;
        out[3] = (h[0] >> 24) as u8;
        out[4] = (h[0] >> 32) as u8;
        out[5] = (h[0] >> 40) as u8;
        out[6] = ((h[0] >> 48) | (h[1] << 3)) as u8;
        // l1: bits 51..102
        out[7] = (h[1] >> 5) as u8;
        out[8] = (h[1] >> 13) as u8;
        out[9] = (h[1] >> 21) as u8;
        out[10] = (h[1] >> 29) as u8;
        out[11] = (h[1] >> 37) as u8;
        out[12] = ((h[1] >> 45) | (h[2] << 6)) as u8;
        // l2: bits 102..153
        out[13] = (h[2] >> 2) as u8;
        out[14] = (h[2] >> 10) as u8;
        out[15] = (h[2] >> 18) as u8;
        out[16] = (h[2] >> 26) as u8;
        out[17] = (h[2] >> 34) as u8;
        out[18] = (h[2] >> 42) as u8;
        out[19] = ((h[2] >> 50) | (h[3] << 1)) as u8;
        // l3: bits 153..204
        out[20] = (h[3] >> 7) as u8;
        out[21] = (h[3] >> 15) as u8;
        out[22] = (h[3] >> 23) as u8;
        out[23] = (h[3] >> 31) as u8;
        out[24] = (h[3] >> 39) as u8;
        out[25] = ((h[3] >> 47) | (h[4] << 4)) as u8;
        // l4: bits 204..255
        out[26] = (h[4] >> 4) as u8;
        out[27] = (h[4] >> 12) as u8;
        out[28] = (h[4] >> 20) as u8;
        out[29] = (h[4] >> 28) as u8;
        out[30] = (h[4] >> 36) as u8;
        out[31] = (h[4] >> 44) as u8;
        out
    }

    /// 32바이트 점 인코딩에서 y 좌표를 복원한다. (y >= p인 비정규 인코딩 거부)
    fn from_point_y(b: &[u8; 32]) -> Option<Self> {
        let non_canonical =
            (b[31] & 0x7f) == 0x7f && b[1..31].iter().all(|&x| x == 0xff) && b[0] >= 0xed;
        if non_canonical {
            return None;
        }
        let l0 = u64::from_le_bytes(b[0..8].try_into().unwrap()) & MASK51;
        let l1 = (u64::from_le_bytes(b[6..14].try_into().unwrap()) >> 3) & MASK51;
        let l2 = (u64::from_le_bytes(b[12..20].try_into().unwrap()) >> 6) & MASK51;
        let l3 = (u64::from_le_bytes(b[19..27].try_into().unwrap()) >> 1) & MASK51;
        let l4 = (u64::from_le_bytes(b[24..32].try_into().unwrap()) >> 12) & MASK51;
        Some(Self([l0, l1, l2, l3, l4]))
    }

    fn eq_ct(self, rhs: Self) -> bool {
        self.to_bytes() == rhs.to_bytes()
    }

    fn is_zero(self) -> bool {
        self.to_bytes() == [0u8; 32]
    }

    /// z^(2^252 - 3) mod p 계산
    fn pow22523(self) -> Self {
        let mut t0 = self.sq();
        let mut t1 = t0.sq().sq();
        t1 = self.mul(t1);
        t0 = t0.mul(t1);
        t0 = t0.sq();
        t0 = t1.mul(t0);
        t1 = t0.sq();
        for _ in 1..5 {
            t1 = t1.sq();
        }
        t0 = t1.mul(t0);
        t1 = t0.sq();
        for _ in 1..10 {
            t1 = t1.sq();
        }
        t1 = t1.mul(t0);
        let mut t2 = t1.sq();
        for _ in 1..20 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t1 = t1.sq();
        for _ in 1..10 {
            t1 = t1.sq();
        }
        t0 = t1.mul(t0);
        t1 = t0.sq();
        for _ in 1..50 {
            t1 = t1.sq();
        }
        t1 = t1.mul(t0);
        t2 = t1.sq();
        for _ in 1..100 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t1 = t1.sq();
        for _ in 1..50 {
            t1 = t1.sq();
        }
        t0 = t1.mul(t0);
        t0 = t0.sq().sq();
        t0.mul(self)
    }

    /// 곱셈 역원 z^(p - 2) mod p (z != 0)
    #[cfg(test)]
    fn invert(self) -> Self {
        let z2 = self.sq();
        let z9 = z2.sq().sq().mul(self);
        let z11 = z9.mul(z2);
        let z2_5_0 = z11.sq().mul(z9);
        let mut t = z2_5_0;
        for _ in 0..5 {
            t = t.sq();
        }
        let z2_10_0 = t.mul(z2_5_0);
        t = z2_10_0;
        for _ in 0..10 {
            t = t.sq();
        }
        let z2_20_0 = t.mul(z2_10_0);
        t = z2_20_0;
        for _ in 0..20 {
            t = t.sq();
        }
        let z2_40_0 = t.mul(z2_20_0);
        t = z2_40_0;
        for _ in 0..10 {
            t = t.sq();
        }
        let z2_50_0 = t.mul(z2_10_0);
        t = z2_50_0;
        for _ in 0..50 {
            t = t.sq();
        }
        let z2_100_0 = t.mul(z2_50_0);
        t = z2_100_0;
        for _ in 0..100 {
            t = t.sq();
        }
        t = t.mul(z2_100_0);
        for _ in 0..50 {
            t = t.sq();
        }
        t = t.mul(z2_50_0);
        for _ in 0..5 {
            t = t.sq();
        }
        t.mul(z11)
    }
}

/// 확장 Twisted Edwards 좌표 (X, Y, Z, T): x = X/Z, y = Y/Z, x*y = T/Z
#[derive(Clone, Copy)]
struct ExtPoint {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl ExtPoint {
    const IDENTITY: Self = Self {
        x: Fe::ZERO,
        y: Fe::ONE,
        z: Fe::ONE,
        t: Fe::ZERO,
    };

    /// RFC 8032 §5.1 표준 기저점 B
    fn basepoint() -> Self {
        let bx = Fe([
            0x62d608f25d51a,
            0x412a4b4f6592a,
            0x75b7171a4b31d,
            0x1ff60527118fe,
            0x216936d3cd6e5,
        ]);
        let by = Fe([
            0x6666666666658,
            0x4cccccccccccc,
            0x1999999999999,
            0x3333333333333,
            0x6666666666666,
        ]);
        Self {
            x: bx,
            y: by,
            z: Fe::ONE,
            t: bx.mul(by),
        }
    }

    /// 32바이트 압축 점을 디코딩한다. (RFC 8032 §5.1.3)
    fn from_bytes(bytes: &[u8; 32]) -> Option<Self> {
        let y = Fe::from_point_y(bytes)?;
        let x_sign = bytes[31] >> 7;

        let y2 = y.sq();
        let u = y2.sub(Fe::ONE);
        let v = Fe::D.mul(y2).add(Fe::ONE);

        let v3 = v.sq().mul(v);
        let v7 = v3.sq().mul(v);
        let uv3 = u.mul(v3);
        let uv7 = u.mul(v7);

        let mut x = uv3.mul(uv7.pow22523());
        let vx2 = v.mul(x.sq());
        if !vx2.eq_ct(u) {
            if vx2.eq_ct(u.neg()) {
                x = x.mul(Fe::SQRT_M1);
            } else {
                return None;
            }
        }

        if x.is_zero() && x_sign == 1 {
            return None;
        }
        if (x.to_bytes()[0] & 1) != x_sign {
            x = x.neg();
        }

        Some(Self {
            x,
            y,
            z: Fe::ONE,
            t: x.mul(y),
        })
    }

    /// 점 덧셈 (a = -1 완전 덧셈 공식)
    fn add(self, rhs: Self) -> Self {
        let a = self.y.sub(self.x).mul(rhs.y.sub(rhs.x));
        let b = self.y.add(self.x).mul(rhs.y.add(rhs.x));
        let c = self.t.mul(Fe::D2).mul(rhs.t);
        let d = self.z.mul(rhs.z);
        let d = d.add(d);
        let e = b.sub(a);
        let f = d.sub(c);
        let g = d.add(c);
        let h = b.add(a);
        Self {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }

    /// 점 부호 반전 (-P = (-X, Y, Z, -T))
    #[allow(dead_code)]
    fn neg(self) -> Self {
        Self {
            x: self.x.neg(),
            y: self.y,
            z: self.z,
            t: self.t.neg(),
        }
    }

    /// 스칼라 곱 [s]P (256비트 리틀 엔디안 스칼라)
    fn scalar_mul(self, scalar: &[u8; 32]) -> Self {
        let mut acc = Self::IDENTITY;
        for byte in scalar.iter().rev() {
            for bit in (0..8).rev() {
                acc = acc.add(acc);
                if (byte >> bit) & 1 == 1 {
                    acc = acc.add(self);
                }
            }
        }
        acc
    }

    /// 두 점이 투영 공간에서 같은지 확인한다. (X1*Z2 == X2*Z1 && Y1*Z2 == Y2*Z1)
    fn eq_projective(self, rhs: Self) -> bool {
        self.x.mul(rhs.z).eq_ct(rhs.x.mul(self.z))
            && self.y.mul(rhs.z).eq_ct(rhs.y.mul(self.z))
    }

    #[cfg(test)]
    fn to_bytes(self) -> [u8; 32] {
        let z_inv = self.z.invert();
        let x = self.x.mul(z_inv);
        let y = self.y.mul(z_inv);
        let mut out = y.to_bytes();
        out[31] |= (x.to_bytes()[0] & 1) << 7;
        out
    }
}

/// 부분군 위수 l = 2^252 + 27742317777372353535851937790883648493 (리틀 엔디안)
const L_BYTES: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
];

/// 스칼라 S가 0 <= S < l 정규 범위인지 검사한다.
fn is_canonical_scalar(s: &[u8; 32]) -> bool {
    for i in (0..32).rev() {
        if s[i] < L_BYTES[i] {
            return true;
        }
        if s[i] > L_BYTES[i] {
            return false;
        }
    }
    false
}

/// 64바이트(512비트) 리틀 엔디안 정수를 위수 l로 나눈 나머지로 환원한다.
fn reduce_scalar_64(h: &[u8; 64]) -> [u8; 32] {
    let mut x = [0i64; 64];
    for (i, &b) in h.iter().enumerate() {
        x[i] = b as i64;
    }

    for i in (32..64).rev() {
        let mut carry = 0i64;
        for j in (i - 32)..(i - 12) {
            x[j] += carry - 16 * x[i] * (L_BYTES[j - (i - 32)] as i64);
            carry = (x[j] + 128) >> 8;
            x[j] -= carry * 256;
        }
        x[i - 12] += carry;
        x[i] = 0;
    }

    let mut carry = 0i64;
    for j in 0..32 {
        x[j] += carry - (x[31] >> 4) * (L_BYTES[j] as i64);
        carry = x[j] >> 8;
        x[j] &= 255;
    }
    for j in 0..32 {
        x[j] -= carry * (L_BYTES[j] as i64);
    }
    for j in 0..31 {
        x[j + 1] += x[j] >> 8;
        x[j] &= 255;
    }

    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = x[i] as u8;
    }
    // 1회 이상 l이 남았을 가능성에 대비해 정규화 보정
    while !is_canonical_scalar(&out) {
        let mut borrow = 0i16;
        for i in 0..32 {
            let diff = (out[i] as i16) - (L_BYTES[i] as i16) - borrow;
            if diff < 0 {
                out[i] = (diff + 256) as u8;
                borrow = 1;
            } else {
                out[i] = diff as u8;
                borrow = 0;
            }
        }
    }
    out
}

/// RFC 8032 Ed25519 서명 검증.
/// 공개키 `pk`(32바이트), 메시지 `msg`, 서명 `sig`(64바이트 = R || S)가 유효하면 `true`를 반환한다.
pub fn verify(pk: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    let Some(a_pt) = ExtPoint::from_bytes(pk) else {
        return false;
    };
    let r_bytes: [u8; 32] = sig[..32].try_into().unwrap();
    let s_bytes: [u8; 32] = sig[32..64].try_into().unwrap();

    if !is_canonical_scalar(&s_bytes) {
        return false;
    }
    let Some(r_pt) = ExtPoint::from_bytes(&r_bytes) else {
        return false;
    };

    // h = SHA-512(R || A || M) mod l
    let mut input = Vec::with_capacity(64 + msg.len());
    input.extend_from_slice(&r_bytes);
    input.extend_from_slice(pk);
    input.extend_from_slice(msg);
    let k = reduce_scalar_64(&sha512(&input));

    // [S]B == R + [k]A 검증 (토션 가단성도 차단하는 엄격 등식)
    let sb = ExtPoint::basepoint().scalar_mul(&s_bytes);
    let rhs = r_pt.add(a_pt.scalar_mul(&k));
    sb.eq_projective(rhs)
}

/// 테스트 전용: 32바이트 시드로 (공개키, 서명) 쌍을 생성한다. (RFC 8032 §5.1.6)
#[cfg(test)]
pub(crate) fn sign_for_test(seed: &[u8; 32], msg: &[u8]) -> ([u8; 32], [u8; 64]) {
    let h = sha512(seed);
    let mut a_scalar = [0u8; 32];
    a_scalar.copy_from_slice(&h[..32]);
    a_scalar[0] &= 248;
    a_scalar[31] &= 127;
    a_scalar[31] |= 64;

    let pk = ExtPoint::basepoint().scalar_mul(&a_scalar).to_bytes();

    // r = SHA-512(prefix || M) mod l
    let mut r_input = Vec::with_capacity(32 + msg.len());
    r_input.extend_from_slice(&h[32..64]);
    r_input.extend_from_slice(msg);
    let r_scalar = reduce_scalar_64(&sha512(&r_input));
    let r_bytes = ExtPoint::basepoint().scalar_mul(&r_scalar).to_bytes();

    // k = SHA-512(R || A || M) mod l
    let mut k_input = Vec::with_capacity(64 + msg.len());
    k_input.extend_from_slice(&r_bytes);
    k_input.extend_from_slice(&pk);
    k_input.extend_from_slice(msg);
    let k_scalar = reduce_scalar_64(&sha512(&k_input));

    // S = (r + k * a) mod l (64바이트 누적 후 환원)
    let mut prod = [0u128; 64];
    for i in 0..32 {
        for j in 0..32 {
            prod[i + j] += (k_scalar[i] as u128) * (a_scalar[j] as u128);
        }
    }
    for i in 0..32 {
        prod[i] += r_scalar[i] as u128;
    }
    let mut wide = [0u8; 64];
    let mut carry = 0u128;
    for i in 0..64 {
        let sum = prod[i] + carry;
        wide[i] = (sum & 0xff) as u8;
        carry = sum >> 8;
    }
    let s_bytes = reduce_scalar_64(&wide);

    let mut sig = [0u8; 64];
    sig[..32].copy_from_slice(&r_bytes);
    sig[32..64].copy_from_slice(&s_bytes);
    (pk, sig)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_decode(hex: &str) -> Vec<u8> {
        let bytes = hex.as_bytes();
        assert_eq!(bytes.len() % 2, 0);
        bytes
            .chunks_exact(2)
            .map(|c| {
                let hi = (c[0] as char).to_digit(16).unwrap() as u8;
                let lo = (c[1] as char).to_digit(16).unwrap() as u8;
                (hi << 4) | lo
            })
            .collect()
    }

    fn hex_encode(data: &[u8]) -> String {
        data.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha512_standard_vectors() {
        assert_eq!(
            hex_encode(&sha512(b"")),
            "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce\
             47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
        );
        assert_eq!(
            hex_encode(&sha512(b"abc")),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        assert_eq!(
            hex_encode(&sha512(
                b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmno\
                  ijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
            )),
            "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018\
             501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909"
        );
    }

    #[test]
    fn base64url_round_trip_and_strict_rejections() {
        for sample in [
            &b""[..],
            b"f",
            b"fo",
            b"foo",
            b"foob",
            b"fooba",
            b"foobar",
            b"\xfb\xff\xbf",
        ] {
            let encoded = base64url_encode(sample);
            assert!(!encoded.contains('='));
            assert!(!encoded.contains('+'));
            assert!(!encoded.contains('/'));
            assert_eq!(base64url_decode(&encoded).as_deref(), Some(sample));
        }

        // 패딩·표준 Base64 문자·공백·불가능 길이·비정규 미사용 비트 거부
        assert!(base64url_decode("Zg==").is_none());
        assert!(base64url_decode("Zm8=").is_none());
        assert!(base64url_decode("+/8").is_none());
        assert!(base64url_decode("Zm 9v").is_none());
        assert!(base64url_decode("A").is_none());
        // "f" (0x66) = 011001 100000 -> "Zg", 하위 4비트가 0이 아닌 "Zh" 거부
        assert_eq!(base64url_decode("Zg").as_deref(), Some(b"f".as_slice()));
        assert!(base64url_decode("Zh").is_none());
        // "fo" -> "Zm8", 하위 2비트가 0이 아닌 "Zm9" 거부
        assert_eq!(base64url_decode("Zm8").as_deref(), Some(b"fo".as_slice()));
        assert!(base64url_decode("Zm9").is_none());
    }

    #[test]
    fn rfc8032_section_7_1_vectors_and_tamper_rejection() {
        struct Vector {
            sk: &'static str,
            pk: &'static str,
            msg: &'static str,
            sig: &'static str,
        }
        let vectors = [
            // RFC 8032 Section 7.1 TEST 1
            Vector {
                sk: "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
                pk: "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
                msg: "",
                sig: "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
                      5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
            },
            // RFC 8032 Section 7.1 TEST 2
            Vector {
                sk: "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
                pk: "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
                msg: "72",
                sig: "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
                      085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
            },
            // RFC 8032 Section 7.1 TEST 3
            Vector {
                sk: "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
                pk: "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
                msg: "af82",
                sig: "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac\
                      18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
            },
        ];

        for v in vectors {
            let sk: [u8; 32] = hex_decode(v.sk).try_into().unwrap();
            let pk: [u8; 32] = hex_decode(v.pk).try_into().unwrap();
            let msg = hex_decode(v.msg);
            let sig: [u8; 64] = hex_decode(v.sig).try_into().unwrap();

            assert!(verify(&pk, &msg, &sig));

            // 테스트 서명 생성기도 RFC 8032 공식 벡터와 비트 단위 일치 확인
            let (gen_pk, gen_sig) = sign_for_test(&sk, &msg);
            assert_eq!(gen_pk, pk);
            assert_eq!(gen_sig, sig);

            // 서명 1비트 변조 시 거부 확인
            for bit_idx in [0usize, 17, 255, 256, 400, 511] {
                let mut bad_sig = sig;
                bad_sig[bit_idx / 8] ^= 1 << (bit_idx % 8);
                assert!(!verify(&pk, &msg, &bad_sig));
            }

            // 공개키 1비트 변조 시 거부 확인
            let mut bad_pk = pk;
            bad_pk[0] ^= 1;
            assert!(!verify(&bad_pk, &msg, &sig));

            // 메시지 1비트 변조 시 거부 확인
            let mut bad_msg = msg.clone();
            if bad_msg.is_empty() {
                bad_msg.push(0x00);
            } else {
                bad_msg[0] ^= 1;
            }
            assert!(!verify(&pk, &bad_msg, &sig));
        }
    }
}
