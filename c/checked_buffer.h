/* Defensive bounds checks for C callers.
 *
 * Place these files at:
 *   c/checked_buffer.h
 *   c/checked_buffer.c
 *   c/test_checked_buffer.c
 *
 * C does not check array bounds. It also leaves some conversions
 * undefined: converting a double to an integer type when the truncated
 * value does not fit, which includes NaN, infinity, and negatives for
 * unsigned types, is undefined behavior. Signed integer overflow is
 * undefined behavior. Forming a pointer outside an object (more than one
 * past the end) is undefined behavior.
 *
 * These functions check first and convert or offset only after the check
 * passes. A rejected call does not read or write the buffer.
 *
 * They cover uses that go through them. They do not make other C code
 * safe, and they do not fix every memory-safety or data-corruption bug.
 */
#ifndef MAZIE_CHECKED_BUFFER_H
#define MAZIE_CHECKED_BUFFER_H

#include <stddef.h>
#include <stdint.h>

typedef enum {
    MAZIE_OK = 0,
    MAZIE_REJECT_NULL = 1,
    MAZIE_REJECT_NON_FINITE = 2,
    MAZIE_REJECT_NEGATIVE = 3,
    MAZIE_REJECT_OUTSIDE = 4,
    MAZIE_REJECT_OVERFLOW = 5,
    MAZIE_REJECT_NOT_INTEGER = 6
} mazie_status;

const char *mazie_status_name(mazie_status status);

/* Convert a double to a length. A length equal to buffer_len is allowed. */
mazie_status mazie_length_from_double(double value, size_t buffer_len, size_t *out);

/* Convert a double to an index. An index equal to buffer_len is rejected. */
mazie_status mazie_index_from_double(double value, size_t buffer_len, size_t *out);

/* Convert a signed 64-bit integer to an index. Negatives are rejected. */
mazie_status mazie_index_from_i64(int64_t value, size_t buffer_len, size_t *out);

/* Convert an unsigned 64-bit integer to an index. */
mazie_status mazie_index_from_u64(uint64_t value, size_t buffer_len, size_t *out);

/* Read or write one byte at an index given as a double. */
mazie_status mazie_read_at(const unsigned char *buf, size_t len, double index, unsigned char *out);
mazie_status mazie_write_at(unsigned char *buf, size_t len, double index, unsigned char value);

/* Add two sizes and reject overflow instead of wrapping. */
mazie_status mazie_checked_add_size(size_t a, size_t b, size_t *out);

/* Check that buf[offset .. offset + count] lies inside a buffer of len
 * bytes, without forming a pointer outside the buffer. offset == len is
 * allowed only when count == 0. */
mazie_status mazie_checked_range(size_t len, size_t offset, size_t count);

/* Copy count bytes from src + src_offset into dst + dst_offset, only if
 * both ranges are inside their buffers and the ranges do not overlap
 * when src and dst are the same buffer. */
mazie_status mazie_checked_copy(unsigned char *dst, size_t dst_len, size_t dst_offset,
                                const unsigned char *src, size_t src_len, size_t src_offset,
                                size_t count);

#endif
