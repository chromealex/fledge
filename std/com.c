// C side of the standard module `com` (std/com.fdg): C memory for the bindings of `fledge bind`, and the
// IUnknown calls of COM objects. Portable: COM objects made by C or Fledge work on every system; Windows adds DLLs.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
// fdg: inline
#if defined(FDG_HOME)
#define FDG_SHARED
#elif defined(TN_UNIT)
#define FDG_SHARED extern
#else
#define FDG_SHARED static
#endif
#if defined(_WIN32) && !defined(_WIN64)
#define FDG_COM_CALL __stdcall
#else
#define FDG_COM_CALL
#endif

void fdg_com_put_i8(char *p, int64_t o, int32_t v) { int8_t x = (int8_t)v; memcpy(p + o, &x, 1); }
void fdg_com_put_u8(char *p, int64_t o, int32_t v) { uint8_t x = (uint8_t)v; memcpy(p + o, &x, 1); }
void fdg_com_put_i16(char *p, int64_t o, int32_t v) { int16_t x = (int16_t)v; memcpy(p + o, &x, 2); }
void fdg_com_put_u16(char *p, int64_t o, int32_t v) { uint16_t x = (uint16_t)v; memcpy(p + o, &x, 2); }
void fdg_com_put_i32(char *p, int64_t o, int32_t v) { memcpy(p + o, &v, 4); }
void fdg_com_put_u32(char *p, int64_t o, int64_t v) { uint32_t x = (uint32_t)v; memcpy(p + o, &x, 4); }
void fdg_com_put_i64(char *p, int64_t o, int64_t v) { memcpy(p + o, &v, 8); }
void fdg_com_put_u64(char *p, int64_t o, uint64_t v) { memcpy(p + o, &v, 8); }
void fdg_com_put_f32(char *p, int64_t o, float v) { memcpy(p + o, &v, 4); }
void fdg_com_put_f64(char *p, int64_t o, double v) { memcpy(p + o, &v, 8); }
void fdg_com_put_ptr(char *p, int64_t o, void *v) { memcpy(p + o, &v, sizeof v); }
int32_t fdg_com_get_i8(const char *p, int64_t o) { int8_t x; memcpy(&x, p + o, 1); return x; }
int32_t fdg_com_get_u8(const char *p, int64_t o) { uint8_t x; memcpy(&x, p + o, 1); return x; }
int32_t fdg_com_get_i16(const char *p, int64_t o) { int16_t x; memcpy(&x, p + o, 2); return x; }
int32_t fdg_com_get_u16(const char *p, int64_t o) { uint16_t x; memcpy(&x, p + o, 2); return x; }
int32_t fdg_com_get_i32(const char *p, int64_t o) { int32_t x; memcpy(&x, p + o, 4); return x; }
int64_t fdg_com_get_u32(const char *p, int64_t o) { uint32_t x; memcpy(&x, p + o, 4); return x; }
int64_t fdg_com_get_i64(const char *p, int64_t o) { int64_t x; memcpy(&x, p + o, 8); return x; }
uint64_t fdg_com_get_u64(const char *p, int64_t o) { uint64_t x; memcpy(&x, p + o, 8); return x; }
float fdg_com_get_f32(const char *p, int64_t o) { float x; memcpy(&x, p + o, 4); return x; }
double fdg_com_get_f64(const char *p, int64_t o) { double x; memcpy(&x, p + o, 8); return x; }
void *fdg_com_get_ptr(const char *p, int64_t o) { void *x; memcpy(&x, p + o, sizeof x); return x; }
void *fdg_com_offset(char *p, int64_t n) { return p + n; }
void *fdg_com_null(void) { return 0; }
_Bool fdg_com_is_null(const void *p) { return p == 0; }
void *fdg_com_alloc(int64_t n) { return calloc(n > 0 ? (size_t)n : 1, 1); }
void fdg_com_free(void *p) { free(p); }
void fdg_com_copy(void *to, const void *from, int64_t n) { if (n > 0) memcpy(to, from, (size_t)n); }

// Scratch memory for the arguments of one call: chunks that never move, taken back by mark and reset.
typedef struct { char *mem; size_t size, used; } fdg_com_chunk;
typedef struct { fdg_com_chunk c[48]; int cur; } fdg_com_arena;
FDG_SHARED _Thread_local fdg_com_arena fdg_com_scratch_;
int64_t fdg_com_mark(void) {
	fdg_com_arena *a = &fdg_com_scratch_;
	return ((int64_t)a->cur << 40) | (int64_t)a->c[a->cur].used;
}
void fdg_com_reset(int64_t m) {
	fdg_com_arena *a = &fdg_com_scratch_;
	a->cur = (int)(m >> 40);
	a->c[a->cur].used = (size_t)(m & ((1LL << 40) - 1));
}
void *fdg_com_scratch(int64_t n) {
	fdg_com_arena *a = &fdg_com_scratch_;
	size_t need = (size_t)(n > 0 ? n : 1);
	fdg_com_chunk *c = &a->c[a->cur];
	size_t at = (c->used + 15) & ~(size_t)15;
	if (!c->mem || at + need > c->size) {
		if (a->cur + 1 >= 48) {
			fprintf(stderr, "{\"ok\":false,\"error\":{\"code\":\"FDG1010\",\"message\":\"out of memory: com scratch\"}}\n");
			exit(101);
		}
		if (c->mem) a->cur++;
		c = &a->c[a->cur];
		if (c->mem && c->size < need) {
			free(c->mem);
			c->mem = 0;
		}
		if (!c->mem) {
			c->size = need > (1u << 20) ? need : (1u << 20);
			c->mem = malloc(c->size);
			if (!c->mem) {
				fprintf(stderr, "{\"ok\":false,\"error\":{\"code\":\"FDG1010\",\"message\":\"out of memory\"}}\n");
				exit(101);
			}
		}
		c->used = 0;
		at = 0;
	}
	c->used = at + need;
	memset(c->mem + at, 0, need);
	return c->mem + at;
}
// the text s (n bytes) with a zero byte, in scratch
void *fdg_com_cstr(const char *s, int64_t n) {
	char *p = fdg_com_scratch(n + 1);
	memcpy(p, s, (size_t)n);
	return p;
}
// UTF-8 to zero-terminated UTF-16; returns the number of UTF-16 units written (at most cap, without the zero)
static int64_t fdg_com_utf16(const unsigned char *s, int64_t n, uint16_t *w, int64_t cap) {
	int64_t k = 0;
	for (int64_t i = 0; i < n && k < cap;) {
		uint32_t c = s[i], len = 1;
		if (c >= 0xF0 && i + 3 < n) c = ((c & 7) << 18) | ((s[i + 1] & 63) << 12) | ((s[i + 2] & 63) << 6) | (s[i + 3] & 63), len = 4;
		else if (c >= 0xE0 && i + 2 < n) c = ((c & 15) << 12) | ((s[i + 1] & 63) << 6) | (s[i + 2] & 63), len = 3;
		else if (c >= 0xC0 && i + 1 < n) c = ((c & 31) << 6) | (s[i + 1] & 63), len = 2;
		i += len;
		if (c >= 0x10000) {
			if (k + 2 > cap) break;
			c -= 0x10000;
			w[k++] = (uint16_t)(0xD800 | (c >> 10));
			w[k++] = (uint16_t)(0xDC00 | (c & 0x3FF));
		} else {
			w[k++] = (uint16_t)c;
		}
	}
	return k;
}
void *fdg_com_wide(const char *s, int64_t n) {
	uint16_t *w = fdg_com_scratch((n + 1) * 2);
	fdg_com_utf16((const unsigned char *)s, n, w, n);
	return w;
}
// at most cap UTF-16 units of s at p, the rest zeros (fixed arrays such as WCHAR Description[128])
void fdg_com_put_text16(void *p, int64_t cap, const char *s, int64_t n) {
	uint16_t *w = p;
	memset(w, 0, (size_t)cap * 2);
	fdg_com_utf16((const unsigned char *)s, n, w, cap > 0 ? cap - 1 : 0);
}
// UTF-16 (at most cap units, or up to a zero) as UTF-8: the length; the bytes go to out when it is big enough
int64_t fdg_com_utf8(const uint16_t *w, int64_t cap, char *out, int64_t room) {
	int64_t k = 0;
	if (!w) return 0;
	for (int64_t i = 0; (cap < 0 || i < cap) && w[i]; i++) {
		uint32_t c = w[i];
		if (c >= 0xD800 && c < 0xDC00 && (cap < 0 || i + 1 < cap) && w[i + 1] >= 0xDC00 && w[i + 1] < 0xE000) c = 0x10000 + ((c - 0xD800) << 10) + (w[++i] - 0xDC00);
		unsigned char b[4];
		int m;
		if (c < 0x80) b[0] = (unsigned char)c, m = 1;
		else if (c < 0x800) b[0] = 0xC0 | (c >> 6), b[1] = 0x80 | (c & 63), m = 2;
		else if (c < 0x10000) b[0] = 0xE0 | (c >> 12), b[1] = 0x80 | ((c >> 6) & 63), b[2] = 0x80 | (c & 63), m = 3;
		else b[0] = 0xF0 | (c >> 18), b[1] = 0x80 | ((c >> 12) & 63), b[2] = 0x80 | ((c >> 6) & 63), b[3] = 0x80 | (c & 63), m = 4;
		for (int j = 0; j < m; j++, k++)
			if (k < room) out[k] = (char)b[j];
	}
	return k;
}
const char *fdg_com_text(const char *p) { return p ? p : ""; }

// References that the program holds: +1 for each object a binding gives it and each AddRef, -1 for each Release.
FDG_SHARED int64_t fdg_com_live_;
int64_t fdg_com_live(void) { return __atomic_load_n(&fdg_com_live_, __ATOMIC_SEQ_CST); }
void *fdg_com_adopt(void *p) {
	if (p) __atomic_add_fetch(&fdg_com_live_, 1, __ATOMIC_SEQ_CST);
	return p;
}
typedef struct { int32_t(FDG_COM_CALL *qi)(void *, const void *, void **); uint32_t(FDG_COM_CALL *add)(void *); uint32_t(FDG_COM_CALL *rel)(void *); } fdg_com_unknown;
int64_t fdg_com_add_ref(void *p) {
	if (!p) return 0;
	__atomic_add_fetch(&fdg_com_live_, 1, __ATOMIC_SEQ_CST);
	return (*(fdg_com_unknown **)p)->add(p);
}
int64_t fdg_com_release(void *p) {
	if (!p) return 0;
	__atomic_sub_fetch(&fdg_com_live_, 1, __ATOMIC_SEQ_CST);
	return (*(fdg_com_unknown **)p)->rel(p);
}
// QueryInterface with the iid as two halves: the HRESULT; the object (or null) goes to *out
int32_t fdg_com_query(void *p, uint64_t lo, uint64_t hi, void **out) {
	uint64_t iid[2] = {lo, hi};
	*out = 0;
	int32_t hr = (*(fdg_com_unknown **)p)->qi(p, iid, out);
	if (hr < 0) *out = 0;
	else fdg_com_adopt(*out);
	return hr;
}

// GUIDs: "6102dee4-af59-4b09-b999-b44d73f09b24", with or without braces, as the 16 bytes of the struct GUID
static int fdg_com_hex(int c) { return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1; }
static _Bool fdg_com_parse(const char *s, int64_t n, uint64_t *out) {
	uint8_t g[16];
	int64_t i = 0;
	if (n == 38 && s[0] == '{' && s[37] == '}') s++, n -= 2;
	if (n != 36) return 0;
	// Data1 (4 bytes), Data2, Data3 are little endian numbers; Data4 is 8 bytes as written
	static const int order[16] = {3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15};
	for (int k = 0; k < 16; k++) {
		if (i == 8 || i == 13 || i == 18 || i == 23) {
			if (s[i] != '-') return 0;
			i++;
		}
		int a = fdg_com_hex(s[i]), b = fdg_com_hex(s[i + 1]);
		if (a < 0 || b < 0) return 0;
		g[order[k]] = (uint8_t)(a * 16 + b);
		i += 2;
	}
	memcpy(out, g, 16);
	return 1;
}
// half 0 or 1 of the GUID in s; ok is 0 when s is no GUID
uint64_t fdg_com_guid_half(const char *s, int64_t n, int32_t half) {
	uint64_t v[2] = {0, 0};
	fdg_com_parse(s, n, v);
	return v[half & 1];
}
_Bool fdg_com_guid_ok(const char *s, int64_t n) {
	uint64_t v[2];
	return fdg_com_parse(s, n, v);
}
// the GUID as 36 characters at p, which has room for 37
void fdg_com_guid_text(uint64_t lo, uint64_t hi, char *out) {
	uint64_t v[2] = {lo, hi};
	uint8_t g[16];
	memcpy(g, v, 16);
	snprintf(out, 37, "%02x%02x%02x%02x-%02x%02x-%02x%02x-%02x%02x-%02x%02x%02x%02x%02x%02x", g[3], g[2], g[1], g[0], g[5], g[4], g[7], g[6], g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]);
}

// whether the DLL dll (loaded if it is not yet) has the function name; always false off Windows
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
_Bool fdg_com_has(const char *dll, const char *name) {
	HMODULE m = LoadLibraryA(dll);
	return m && GetProcAddress(m, name);
}
#else
_Bool fdg_com_has(const char *dll, const char *name) {
	(void)dll, (void)name;
	return 0;
}
#endif
