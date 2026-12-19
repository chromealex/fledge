// The deflate compressor of the runtime library (std/lib/deflate.c), used by zip and image.
// Two ways to use it:
// - fdg_df_all and fdg_df_pack: bytes in, deflate blocks out; blocks end where the content changes.
// - fdg_df_scan, _cost and _block: the caller keeps the window, compares codings and decides where blocks end (PNG).
#ifndef FDG_DEFLATE_H
#define FDG_DEFLATE_H
#include <stddef.h>
#include <stdint.h>

// Output: bytes, and bits that do not fill a byte yet. Start with zeros. bad: memory ran out, all else is ignored.
typedef struct { uint8_t *p; size_t n, cap; uint64_t bits; int nb, bad; } fdg_df_buf;
void fdg_df_room(fdg_df_buf *o, size_t more);
void fdg_df_align(fdg_df_buf *o);  // zero bits up to a whole byte

// What a list of tokens holds. All fields may be added to join lists; the end of the block is not counted.
typedef struct { uint32_t lit[288], dist[32]; uint64_t extra; size_t tokens, symbols, bytes; } fdg_df_stats;
void fdg_df_add(fdg_df_stats *to, const fdg_df_stats *s);

typedef struct { uint8_t len[288], dlen[32]; uint16_t code[288], dcode[32]; int fixed; } fdg_df_codes;
// The best codes for these tokens; returns the exact size of the block in bits, with its header.
uint64_t fdg_df_cost(const fdg_df_stats *s, fdg_df_codes *c);
void fdg_df_block(fdg_df_buf *o, const uint32_t *tok, size_t tokens, const fdg_df_codes *c, int last);

// The matcher. size: about how many bytes will come (0: not known), so that small inputs get small tables.
typedef struct fdg_df fdg_df;
fdg_df *fdg_df_new(int level, size_t size);
void fdg_df_free(fdg_df *m);
void fdg_df_reset(fdg_df *m);  // forget the bytes before
// Tokens of d[0..n) into tok (room for n / 2 + 4), counts into *s (set, not added). The bytes before d that were
// scanned last must lie before it, the last 32 KB of them at most: positions are counted in the stream, so the
// caller may move its window between calls. Matches may reach up to d[end), end >= n. Stops at the first symbol
// after n bytes or after `symbols` symbols; returns the bytes done.
size_t fdg_df_scan(fdg_df *m, const uint8_t *d, size_t n, size_t end, size_t symbols, uint32_t *tok, fdg_df_stats *s);

void fdg_df_all(fdg_df_buf *o, const uint8_t *d, size_t n, int level);
// The same into new memory (free), with `head` bytes before and `tail` bytes after it left to the caller; *len: all
// of it. 0: no memory.
unsigned char *fdg_df_pack(const unsigned char *d, size_t n, int level, size_t head, size_t tail, size_t *len);
#endif
