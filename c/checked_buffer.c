/* Place this file at c/checked_buffer.c */
#include "checked_buffer.h"

#include <math.h>
#include <string.h>

const char *mazie_status_name(mazie_status status) {
    switch (status) {
    case MAZIE_OK: return "ok";
    case MAZIE_REJECT_NULL: return "reject_null";
    case MAZIE_REJECT_NON_FINITE: return "reject_non_finite";
    case MAZIE_REJECT_NEGATIVE: return "reject_negative";
    case MAZIE_REJECT_OUTSIDE: return "reject_outside";
    case MAZIE_REJECT_OVERFLOW: return "reject_overflow";
    case MAZIE_REJECT_NOT_INTEGER: return "reject_not_integer";
    }
    return "unknown";
}

static mazie_status convert_double(double value, size_t buffer_len, int as_index, size_t *out) {
    if (out == NULL) {
        return MAZIE_REJECT_NULL;
    }
    if (!isfinite(value)) {
        return MAZIE_REJECT_NON_FINITE;
    }
    if (value < 0.0) {
        return MAZIE_REJECT_NEGATIVE;
    }
    /* buffer_len converted to double can round up for very large sizes.
     * Compare in double first, then confirm on the integer below. */
    double limit = (double)buffer_len;
    if (as_index ? (value >= limit) : (value > limit)) {
        return MAZIE_REJECT_OUTSIDE;
    }
    /* value is finite, >= 0, and <= buffer_len, so it fits in size_t
     * on any platform where size_t has at least 16 bits and buffer_len
     * is a real object size. The integer check below confirms it. */
    size_t converted = (size_t)value;
    int ok = as_index ? (converted < buffer_len) : (converted <= buffer_len);
    if (!ok) {
        return MAZIE_REJECT_OUTSIDE;
    }
    *out = converted;
    return MAZIE_OK;
}

mazie_status mazie_length_from_double(double value, size_t buffer_len, size_t *out) {
    return convert_double(value, buffer_len, 0, out);
}

mazie_status mazie_index_from_double(double value, size_t buffer_len, size_t *out) {
    return convert_double(value, buffer_len, 1, out);
}

mazie_status mazie_index_from_i64(int64_t value, size_t buffer_len, size_t *out) {
    if (out == NULL) {
        return MAZIE_REJECT_NULL;
    }
    if (value < 0) {
        return MAZIE_REJECT_NEGATIVE;
    }
    uint64_t wide = (uint64_t)value;
    if (wide >= (uint64_t)buffer_len) {
        return MAZIE_REJECT_OUTSIDE;
    }
    *out = (size_t)wide;
    return MAZIE_OK;
}

mazie_status mazie_index_from_u64(uint64_t value, size_t buffer_len, size_t *out) {
    if (out == NULL) {
        return MAZIE_REJECT_NULL;
    }
    if (value >= (uint64_t)buffer_len) {
        return MAZIE_REJECT_OUTSIDE;
    }
    *out = (size_t)value;
    return MAZIE_OK;
}

mazie_status mazie_read_at(const unsigned char *buf, size_t len, double index, unsigned char *out) {
    if (buf == NULL || out == NULL) {
        return MAZIE_REJECT_NULL;
    }
    size_t i = 0;
    mazie_status status = mazie_index_from_double(index, len, &i);
    if (status != MAZIE_OK) {
        return status;
    }
    *out = buf[i];
    return MAZIE_OK;
}

mazie_status mazie_write_at(unsigned char *buf, size_t len, double index, unsigned char value) {
    if (buf == NULL) {
        return MAZIE_REJECT_NULL;
    }
    size_t i = 0;
    mazie_status status = mazie_index_from_double(index, len, &i);
    if (status != MAZIE_OK) {
        return status;
    }
    buf[i] = value;
    return MAZIE_OK;
}

mazie_status mazie_checked_add_size(size_t a, size_t b, size_t *out) {
    if (out == NULL) {
        return MAZIE_REJECT_NULL;
    }
    if (a > SIZE_MAX - b) {
        return MAZIE_REJECT_OVERFLOW;
    }
    *out = a + b;
    return MAZIE_OK;
}

mazie_status mazie_checked_range(size_t len, size_t offset, size_t count) {
    if (offset > len) {
        return MAZIE_REJECT_OUTSIDE;
    }
    /* len - offset cannot underflow because offset <= len. */
    if (count > len - offset) {
        return MAZIE_REJECT_OUTSIDE;
    }
    return MAZIE_OK;
}

mazie_status mazie_checked_copy(unsigned char *dst, size_t dst_len, size_t dst_offset,
                                const unsigned char *src, size_t src_len, size_t src_offset,
                                size_t count) {
    if (count == 0) {
        return MAZIE_OK;
    }
    if (dst == NULL || src == NULL) {
        return MAZIE_REJECT_NULL;
    }
    mazie_status status = mazie_checked_range(dst_len, dst_offset, count);
    if (status != MAZIE_OK) {
        return status;
    }
    status = mazie_checked_range(src_len, src_offset, count);
    if (status != MAZIE_OK) {
        return status;
    }
    memmove(dst + dst_offset, src + src_offset, count);
    return MAZIE_OK;
}
