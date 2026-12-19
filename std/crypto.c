// C side of the standard module `crypto` (std/crypto.fdg): SHA-256 and BLAKE2b, the two hashes that read large
// data. SHA-256 uses the SHA instructions of the processor when it has them (ARMv8 SHA2, x86 SHA-NI), with
// portable C otherwise; BLAKE2b is portable C (RFC 7693). Both give the same bytes as libsodium, which does
// everything else of the module; tests/data/crypto_test.fdg checks them against it and
// the published test vectors.
#include <stdint.h>
#include <string.h>
#if defined(__aarch64__) && defined(__linux__)
#include <sys/auxv.h>
#endif
#if (defined(__x86_64__) || defined(_M_X64)) && (defined(__GNUC__) || defined(__clang__))
#include <cpuid.h>
#include <immintrin.h>
#define CR_X86 1
#endif
#if defined(__aarch64__) && (defined(__ARM_FEATURE_SHA2) || defined(__ARM_FEATURE_CRYPTO) || defined(__linux__))
#include <arm_neon.h>
#define CR_ARM 1
#if defined(__ARM_FEATURE_SHA2) || defined(__ARM_FEATURE_CRYPTO)
#define CR_ARM_SHA
#elif defined(__clang__) && __clang_major__ < 16
// There <arm_neon.h> has the SHA intrinsics only when the whole file is compiled for them, so they are written out.
#define CR_ARM_SHA
#define CR_ARM_ASM 1
#else
#define CR_ARM_SHA __attribute__((target("+crypto")))
#endif
#ifdef CR_ARM_ASM
#define CR_SHA_OP(name, op, regs) \
	static inline uint32x4_t name(uint32x4_t a, uint32x4_t b, uint32x4_t c) { \
		__asm__(".arch_extension sha2\n\t" op " " regs : "+w"(a) : "w"(b), "w"(c)); \
		return a; \
	}
CR_SHA_OP(cr_sha_h, "sha256h", "%q0, %q1, %2.4s")
CR_SHA_OP(cr_sha_h2, "sha256h2", "%q0, %q1, %2.4s")
CR_SHA_OP(cr_sha_su1, "sha256su1", "%0.4s, %1.4s, %2.4s")
static inline uint32x4_t cr_sha_su0(uint32x4_t a, uint32x4_t b) {
	__asm__(".arch_extension sha2\n\tsha256su0 %0.4s, %1.4s" : "+w"(a) : "w"(b));
	return a;
}
#else
#define cr_sha_h vsha256hq_u32
#define cr_sha_h2 vsha256h2q_u32
#define cr_sha_su0 vsha256su0q_u32
#define cr_sha_su1 vsha256su1q_u32
#endif
#endif

// FLEDGE_NO_ASM=1 turns the instructions off (src/runtime.c, "simd")
#if defined(TN_SIMD_H)
#define cr_simd tn_simd
#else
int tn_simd_get(void);
#define cr_simd tn_simd_get
#endif

static const uint32_t cr_k256[64] = {
	0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
	0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
	0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
	0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
	0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
	0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
	0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
	0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2};

static uint32_t cr_be32(const uint8_t *p) { return (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[2] << 8 | p[3]; }
static uint32_t cr_ror32(uint32_t x, int n) { return x >> n | x << (32 - n); }

// n whole blocks of 64 bytes, portable
static void cr_sha256_c(uint32_t s[8], const uint8_t *p, size_t n) {
	for (; n; n--, p += 64) {
		uint32_t w[64], a = s[0], b = s[1], c = s[2], d = s[3], e = s[4], f = s[5], g = s[6], h = s[7];
		for (int i = 0; i < 16; i++) w[i] = cr_be32(p + 4 * i);
		for (int i = 16; i < 64; i++) {
			uint32_t s0 = cr_ror32(w[i - 15], 7) ^ cr_ror32(w[i - 15], 18) ^ (w[i - 15] >> 3);
			uint32_t s1 = cr_ror32(w[i - 2], 17) ^ cr_ror32(w[i - 2], 19) ^ (w[i - 2] >> 10);
			w[i] = w[i - 16] + s0 + w[i - 7] + s1;
		}
		for (int i = 0; i < 64; i++) {
			uint32_t t1 = h + (cr_ror32(e, 6) ^ cr_ror32(e, 11) ^ cr_ror32(e, 25)) + ((e & f) ^ (~e & g)) + cr_k256[i] + w[i];
			uint32_t t2 = (cr_ror32(a, 2) ^ cr_ror32(a, 13) ^ cr_ror32(a, 22)) + ((a & b) ^ (a & c) ^ (b & c));
			h = g, g = f, f = e, e = d + t1, d = c, c = b, b = a, a = t1 + t2;
		}
		s[0] += a, s[1] += b, s[2] += c, s[3] += d, s[4] += e, s[5] += f, s[6] += g, s[7] += h;
	}
}

#ifdef CR_ARM
CR_ARM_SHA static void cr_sha256_arm(uint32_t s[8], const uint8_t *p, size_t n) {
	uint32x4_t s0 = vld1q_u32(s), s1 = vld1q_u32(s + 4);
	for (; n; n--, p += 64) {
		uint32x4_t a = s0, b = s1, m[4];
		for (int i = 0; i < 4; i++) m[i] = vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(p + 16 * i)));
		for (int i = 0; i < 16; i++) {
			uint32x4_t t = vaddq_u32(m[i & 3], vld1q_u32(cr_k256 + 4 * i)), a0 = a;
			if (i < 12) m[i & 3] = cr_sha_su1(cr_sha_su0(m[i & 3], m[(i + 1) & 3]), m[(i + 2) & 3], m[(i + 3) & 3]);
			a = cr_sha_h(a, b, t);
			b = cr_sha_h2(b, a0, t);
		}
		s0 = vaddq_u32(s0, a), s1 = vaddq_u32(s1, b);
	}
	vst1q_u32(s, s0), vst1q_u32(s + 4, s1);
}
#endif

#ifdef CR_X86
__attribute__((target("sha,sse4.1,ssse3"))) static void cr_sha256_x86(uint32_t s[8], const uint8_t *p, size_t n) {
	const __m128i swap = _mm_set_epi64x(0x0c0d0e0f08090a0bULL, 0x0405060700010203ULL);
	__m128i t = _mm_shuffle_epi32(_mm_loadu_si128((const __m128i *)s), 0xB1);    // CDAB
	__m128i s1 = _mm_shuffle_epi32(_mm_loadu_si128((const __m128i *)(s + 4)), 0x1B); // EFGH
	__m128i s0 = _mm_alignr_epi8(t, s1, 8);                                          // ABEF
	s1 = _mm_blend_epi16(s1, t, 0xF0);                                               // CDGH
	for (; n; n--, p += 64) {
		__m128i a = s0, b = s1, m[4];
		for (int i = 0; i < 4; i++) m[i] = _mm_shuffle_epi8(_mm_loadu_si128((const __m128i *)(p + 16 * i)), swap);
		for (int i = 0; i < 16; i++) {
			__m128i k = _mm_add_epi32(m[i & 3], _mm_loadu_si128((const __m128i *)(cr_k256 + 4 * i)));
			b = _mm_sha256rnds2_epu32(b, a, k);
			a = _mm_sha256rnds2_epu32(a, b, _mm_shuffle_epi32(k, 0x0E));
			if (i < 12) {
				// the next words: m[i] for round group i+4 from m[i], m[i+1], m[i+2], m[i+3]
				__m128i x = _mm_sha256msg1_epu32(m[i & 3], m[(i + 1) & 3]);
				x = _mm_add_epi32(x, _mm_alignr_epi8(m[(i + 3) & 3], m[(i + 2) & 3], 4));
				m[i & 3] = _mm_sha256msg2_epu32(x, m[(i + 3) & 3]);
			}
		}
		s0 = _mm_add_epi32(s0, a), s1 = _mm_add_epi32(s1, b);
	}
	t = _mm_shuffle_epi32(s0, 0x1B);        // FEBA
	s1 = _mm_shuffle_epi32(s1, 0xB1);       // DCHG
	s0 = _mm_blend_epi16(t, s1, 0xF0);      // DCBA
	s1 = _mm_alignr_epi8(s1, t, 8);         // HGFE
	_mm_storeu_si128((__m128i *)s, s0);
	_mm_storeu_si128((__m128i *)(s + 4), s1);
}
#endif

int tn_once(int *state); // src/runtime.c
void tn_once_end(int *state, int ok);
// 0 portable, 1 ARM SHA2, 2 x86 SHA-NI; decided once
static int cr_sha_level(void) {
	static int once, level;
	if (!tn_once(&once)) return level;
	int l = 0;
#if defined(CR_ARM) && (defined(__ARM_FEATURE_SHA2) || defined(__ARM_FEATURE_CRYPTO))
	l = 1;
#elif defined(CR_ARM) && defined(__linux__)
	l = (getauxval(AT_HWCAP) & (1 << 6)) ? 1 : 0; // HWCAP_SHA2
#elif defined(CR_X86)
	unsigned a, b, c, d;
	if (__get_cpuid(1, &a, &b, &c, &d) && (c & (1u << 19)) && (c & (1u << 9)) && __get_cpuid_count(7, 0, &a, &b, &c, &d) && (b & (1u << 29))) l = 2;
#endif
	if (!cr_simd()) l = 0;
	level = l;
	tn_once_end(&once, 1);
	return l;
}

static void cr_sha256_blocks(uint32_t s[8], const uint8_t *p, size_t n) {
	switch (cr_sha_level()) {
#ifdef CR_ARM
	case 1: cr_sha256_arm(s, p, n); return;
#endif
#ifdef CR_X86
	case 2: cr_sha256_x86(s, p, n); return;
#endif
	default: cr_sha256_c(s, p, n);
	}
}

// SHA-256 of the n bytes at p into out (32 bytes)
void fdg_crypto_sha256(uint8_t *out, const uint8_t *p, int64_t n) {
	uint32_t s[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
	size_t whole = (size_t)n / 64;
	cr_sha256_blocks(s, p, whole);
	uint8_t last[128] = {0};
	size_t r = (size_t)n - whole * 64;
	memcpy(last, p + whole * 64, r);
	last[r] = 0x80;
	size_t blocks = r < 56 ? 1 : 2;
	uint64_t bits = (uint64_t)n * 8;
	for (int i = 0; i < 8; i++) last[blocks * 64 - 1 - i] = (uint8_t)(bits >> (8 * i));
	cr_sha256_blocks(s, last, blocks);
	for (int i = 0; i < 8; i++) out[4 * i] = (uint8_t)(s[i] >> 24), out[4 * i + 1] = (uint8_t)(s[i] >> 16), out[4 * i + 2] = (uint8_t)(s[i] >> 8), out[4 * i + 3] = (uint8_t)s[i];
}

// BLAKE2b (RFC 7693)

static const uint64_t cr_iv512[8] = {0x6a09e667f3bcc908ULL, 0xbb67ae8584caa73bULL, 0x3c6ef372fe94f82bULL, 0xa54ff53a5f1d36f1ULL,
	0x510e527fade682d1ULL, 0x9b05688c2b3e6c1fULL, 0x1f83d9abfb41bd6bULL, 0x5be0cd19137e2179ULL};

static uint64_t cr_le64(const uint8_t *p) {
	uint64_t x;
	memcpy(&x, p, 8);
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
	x = __builtin_bswap64(x);
#endif
	return x;
}

static inline uint64_t cr_ror64(uint64_t x, int n) { return x >> n | x << (64 - n); }

#define CR_G(a, b, c, d, x, y) \
	a = a + b + (x), d = cr_ror64(d ^ a, 32), c = c + d, b = cr_ror64(b ^ c, 24), \
	a = a + b + (y), d = cr_ror64(d ^ a, 16), c = c + d, b = cr_ror64(b ^ c, 63)
#define CR_ROUND(s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, s11, s12, s13, s14, s15) \
	CR_G(v0, v4, v8, v12, m[s0], m[s1]); CR_G(v1, v5, v9, v13, m[s2], m[s3]); \
	CR_G(v2, v6, v10, v14, m[s4], m[s5]); CR_G(v3, v7, v11, v15, m[s6], m[s7]); \
	CR_G(v0, v5, v10, v15, m[s8], m[s9]); CR_G(v1, v6, v11, v12, m[s10], m[s11]); \
	CR_G(v2, v7, v8, v13, m[s12], m[s13]); CR_G(v3, v4, v9, v14, m[s14], m[s15])

// one block of 128 bytes; t: bytes so far, including this block; last: whether it is the final block
static void cr_blake2b_block(uint64_t h[8], const uint8_t *p, uint64_t t, int last) {
	uint64_t m[16];
	for (int i = 0; i < 16; i++) m[i] = cr_le64(p + 8 * i);
	uint64_t v0 = h[0], v1 = h[1], v2 = h[2], v3 = h[3], v4 = h[4], v5 = h[5], v6 = h[6], v7 = h[7];
	uint64_t v8 = cr_iv512[0], v9 = cr_iv512[1], v10 = cr_iv512[2], v11 = cr_iv512[3];
	uint64_t v12 = cr_iv512[4] ^ t, v13 = cr_iv512[5], v14 = cr_iv512[6] ^ (last ? ~0ULL : 0), v15 = cr_iv512[7];
	CR_ROUND(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
	CR_ROUND(14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3);
	CR_ROUND(11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4);
	CR_ROUND(7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8);
	CR_ROUND(9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13);
	CR_ROUND(2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9);
	CR_ROUND(12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11);
	CR_ROUND(13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10);
	CR_ROUND(6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5);
	CR_ROUND(10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0);
	CR_ROUND(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
	CR_ROUND(14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3);
	h[0] ^= v0 ^ v8, h[1] ^= v1 ^ v9, h[2] ^= v2 ^ v10, h[3] ^= v3 ^ v11;
	h[4] ^= v4 ^ v12, h[5] ^= v5 ^ v13, h[6] ^= v6 ^ v14, h[7] ^= v7 ^ v15;
}

// BLAKE2b of the n bytes at p into out (outn bytes, 1 to 64), with a key of kn bytes (0 to 64)
int32_t fdg_crypto_blake2b(uint8_t *out, int64_t outn, const uint8_t *p, int64_t n, const uint8_t *key, int64_t kn) {
	if (outn < 1 || outn > 64 || kn < 0 || kn > 64 || n < 0) return -1;
	uint64_t h[8];
	memcpy(h, cr_iv512, sizeof h);
	h[0] ^= 0x01010000ULL ^ (uint64_t)kn << 8 ^ (uint64_t)outn;
	uint64_t t = 0;
	uint8_t b[128];
	if (kn > 0) {
		memset(b, 0, 128);
		memcpy(b, key, (size_t)kn);
		t = 128;
		cr_blake2b_block(h, b, t, n == 0);
	}
	// every block but the last full one goes straight from the data
	while (n > 128) {
		t += 128;
		cr_blake2b_block(h, p, t, 0);
		p += 128, n -= 128;
	}
	if (n > 0 || kn == 0) {
		memset(b, 0, 128);
		memcpy(b, p, (size_t)n);
		t += (uint64_t)n;
		cr_blake2b_block(h, b, t, 1);
	}
	for (int i = 0; i < outn; i++) out[i] = (uint8_t)(h[i / 8] >> (8 * (i % 8)));
	return 0;
}

// The place k bytes into a text or an array that stays alive during the call of libsodium that gets it, so that
// encrypt and decrypt read and write a box in one piece.
void *fdg_crypto_at(const char *s, int64_t n, int64_t k) {
	(void)n;
	return (void *)(s + k);
}
// encrypt and decrypt make their results in place: room for a text of n bytes, the place k bytes into it, and the
// finished text. The room begins with the first k bytes of b.
char *tn_module_room(int64_t n);
void tn_module_room_end(char *p, int64_t k);
void *fdg_crypto_room(int64_t n, const uint8_t *b, int64_t k) {
	char *p = tn_module_room(n);
	if (k > 0) memcpy(p, b, (size_t)k);
	return p;
}
void *fdg_crypto_in(char *p, int64_t k) { return p + k; }
const char *fdg_crypto_text(char *p, int64_t n) {
	tn_module_room_end(p, n);
	return p;
}
