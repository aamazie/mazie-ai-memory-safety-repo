/* Defensive tests for the C checked-buffer helpers.
 * Place this file at c/test_checked_buffer.c
 *
 * Every test asserts that a bad length, index, range, or size is rejected
 * and that a rejected write leaves the buffer unchanged. Nothing here
 * reads or writes outside a buffer.
 *
 * Build and run, for example:
 *   cc -std=c11 -Wall -Wextra -O2 -o /tmp/test_checked_buffer c/checked_buffer.c c/test_checked_buffer.c -lm
 *   /tmp/test_checked_buffer
 */
#include "checked_buffer.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

static int passed = 0;
static int failed = 0;

static void check(const char *name, int condition) {
    if (condition) {
        passed++;
        printf("PASS | c | %s\n", name);
    } else {
        failed++;
        printf("FAIL | c | %s\n", name);
    }
}

static void expect_status(const char *name, mazie_status got, mazie_status want) {
    if (got != want) {
        printf("     got %s, expected %s\n", mazie_status_name(got), mazie_status_name(want));
    }
    check(name, got == want);
}

int main(void) {
    unsigned char buf[64];
    memset(buf, 0xAB, sizeof buf);
    size_t out = 12345;
    unsigned char byte = 0;

    /* Lengths from double. */
    expect_status("length 64.0 on 64 accepted", mazie_length_from_double(64.0, 64, &out), MAZIE_OK);
    check("length 64.0 converts to 64", out == 64);
    expect_status("length 0.0 accepted", mazie_length_from_double(0.0, 64, &out), MAZIE_OK);
    expect_status("length 65.0 on 64 rejected as outside", mazie_length_from_double(65.0, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("length 64.9 on 64 rejected before truncation", mazie_length_from_double(64.9, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("length -1.0 rejected as negative", mazie_length_from_double(-1.0, 64, &out), MAZIE_REJECT_NEGATIVE);
    expect_status("length -0.5 rejected as negative", mazie_length_from_double(-0.5, 64, &out), MAZIE_REJECT_NEGATIVE);
    expect_status("length NaN rejected as non-finite", mazie_length_from_double(NAN, 64, &out), MAZIE_REJECT_NON_FINITE);
    expect_status("length +inf rejected as non-finite", mazie_length_from_double(INFINITY, 64, &out), MAZIE_REJECT_NON_FINITE);
    expect_status("length -inf rejected as non-finite", mazie_length_from_double(-INFINITY, 64, &out), MAZIE_REJECT_NON_FINITE);
    expect_status("length 1e300 rejected as outside", mazie_length_from_double(1e300, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("length -0.0 treated as 0", mazie_length_from_double(-0.0, 64, &out), MAZIE_OK);
    check("length -0.0 converts to 0", out == 0);
    expect_status("length null output rejected", mazie_length_from_double(1.0, 64, NULL), MAZIE_REJECT_NULL);

    /* Indexes from double. */
    expect_status("index 63.0 on 64 accepted", mazie_index_from_double(63.0, 64, &out), MAZIE_OK);
    check("index 63.0 converts to 63", out == 63);
    expect_status("index 63.9 on 64 accepted, truncates to 63", mazie_index_from_double(63.9, 64, &out), MAZIE_OK);
    check("index 63.9 converts to 63", out == 63);
    expect_status("index 64.0 on 64 rejected as outside", mazie_index_from_double(64.0, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("index 0.0 on empty buffer rejected", mazie_index_from_double(0.0, 0, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("length 0.0 on empty buffer accepted", mazie_length_from_double(0.0, 0, &out), MAZIE_OK);
    expect_status("index -1.0 rejected as negative", mazie_index_from_double(-1.0, 64, &out), MAZIE_REJECT_NEGATIVE);
    expect_status("index NaN rejected as non-finite", mazie_index_from_double(NAN, 64, &out), MAZIE_REJECT_NON_FINITE);
    expect_status("index +inf rejected as non-finite", mazie_index_from_double(INFINITY, 64, &out), MAZIE_REJECT_NON_FINITE);

    /* Signed and unsigned integers. */
    expect_status("i64 index -1 rejected as negative", mazie_index_from_i64(-1, 64, &out), MAZIE_REJECT_NEGATIVE);
    expect_status("i64 index INT64_MIN rejected as negative", mazie_index_from_i64(INT64_MIN, 64, &out), MAZIE_REJECT_NEGATIVE);
    expect_status("i64 index 63 accepted", mazie_index_from_i64(63, 64, &out), MAZIE_OK);
    expect_status("i64 index 64 rejected as outside", mazie_index_from_i64(64, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("i64 index INT64_MAX rejected as outside", mazie_index_from_i64(INT64_MAX, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("u64 index 63 accepted", mazie_index_from_u64(63, 64, &out), MAZIE_OK);
    expect_status("u64 index 64 rejected as outside", mazie_index_from_u64(64, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("u64 index UINT64_MAX rejected as outside", mazie_index_from_u64(UINT64_MAX, 64, &out), MAZIE_REJECT_OUTSIDE);
    expect_status("u64 index 2^32 rejected as outside", mazie_index_from_u64((uint64_t)1 << 32, 64, &out), MAZIE_REJECT_OUTSIDE);

    /* Reads and writes. A rejected write must not change the buffer. */
    expect_status("read index 10 accepted", mazie_read_at(buf, 64, 10.0, &byte), MAZIE_OK);
    check("read index 10 returns stored byte", byte == 0xAB);
    expect_status("read index 64 rejected", mazie_read_at(buf, 64, 64.0, &byte), MAZIE_REJECT_OUTSIDE);
    expect_status("read index -1 rejected", mazie_read_at(buf, 64, -1.0, &byte), MAZIE_REJECT_NEGATIVE);
    expect_status("read index NaN rejected", mazie_read_at(buf, 64, NAN, &byte), MAZIE_REJECT_NON_FINITE);
    expect_status("read null buffer rejected", mazie_read_at(NULL, 64, 1.0, &byte), MAZIE_REJECT_NULL);

    expect_status("write index 63 accepted", mazie_write_at(buf, 64, 63.0, 0x11), MAZIE_OK);
    check("write index 63 stored", buf[63] == 0x11);
    expect_status("write index 64 rejected", mazie_write_at(buf, 64, 64.0, 0x22), MAZIE_REJECT_OUTSIDE);
    expect_status("write index 1e9 rejected", mazie_write_at(buf, 64, 1e9, 0x22), MAZIE_REJECT_OUTSIDE);
    expect_status("write index -3 rejected", mazie_write_at(buf, 64, -3.0, 0x22), MAZIE_REJECT_NEGATIVE);
    expect_status("write index +inf rejected", mazie_write_at(buf, 64, INFINITY, 0x22), MAZIE_REJECT_NON_FINITE);
    {
        int unchanged = 1;
        for (size_t i = 0; i < 63; i++) {
            if (buf[i] != 0xAB) unchanged = 0;
        }
        check("rejected writes left the rest of the buffer unchanged", unchanged && buf[63] == 0x11);
    }

    /* Size addition that would wrap. */
    expect_status("size add 1 + 2 accepted", mazie_checked_add_size(1, 2, &out), MAZIE_OK);
    check("size add 1 + 2 = 3", out == 3);
    expect_status("size add SIZE_MAX + 1 rejected as overflow", mazie_checked_add_size(SIZE_MAX, 1, &out), MAZIE_REJECT_OVERFLOW);
    expect_status("size add SIZE_MAX + SIZE_MAX rejected as overflow", mazie_checked_add_size(SIZE_MAX, SIZE_MAX, &out), MAZIE_REJECT_OVERFLOW);
    expect_status("size add SIZE_MAX + 0 accepted", mazie_checked_add_size(SIZE_MAX, 0, &out), MAZIE_OK);

    /* Ranges, the check used before pointer arithmetic. */
    expect_status("range 0..64 in 64 accepted", mazie_checked_range(64, 0, 64), MAZIE_OK);
    expect_status("range offset 64 count 0 accepted", mazie_checked_range(64, 64, 0), MAZIE_OK);
    expect_status("range offset 64 count 1 rejected", mazie_checked_range(64, 64, 1), MAZIE_REJECT_OUTSIDE);
    expect_status("range offset 65 rejected", mazie_checked_range(64, 65, 0), MAZIE_REJECT_OUTSIDE);
    expect_status("range 60 + 5 in 64 rejected", mazie_checked_range(64, 60, 5), MAZIE_REJECT_OUTSIDE);
    expect_status("range offset SIZE_MAX rejected", mazie_checked_range(64, SIZE_MAX, 1), MAZIE_REJECT_OUTSIDE);
    expect_status("range count SIZE_MAX rejected without wrapping", mazie_checked_range(64, 1, SIZE_MAX), MAZIE_REJECT_OUTSIDE);
    expect_status("range SIZE_MAX + SIZE_MAX rejected without wrapping", mazie_checked_range(64, SIZE_MAX, SIZE_MAX), MAZIE_REJECT_OUTSIDE);

    /* Copies. */
    {
        unsigned char src[8];
        unsigned char dst[8];
        for (size_t i = 0; i < 8; i++) { src[i] = (unsigned char)i; dst[i] = 0xFF; }
        expect_status("copy 4 bytes accepted", mazie_checked_copy(dst, 8, 2, src, 8, 0, 4), MAZIE_OK);
        check("copy 4 bytes copied", dst[2] == 0 && dst[5] == 3 && dst[1] == 0xFF && dst[6] == 0xFF);
        expect_status("copy past dst end rejected", mazie_checked_copy(dst, 8, 6, src, 8, 0, 4), MAZIE_REJECT_OUTSIDE);
        expect_status("copy past src end rejected", mazie_checked_copy(dst, 8, 0, src, 8, 6, 4), MAZIE_REJECT_OUTSIDE);
        expect_status("copy count SIZE_MAX rejected", mazie_checked_copy(dst, 8, 0, src, 8, 0, SIZE_MAX), MAZIE_REJECT_OUTSIDE);
        check("rejected copies left dst unchanged", dst[0] == 0xFF && dst[1] == 0xFF);
        expect_status("overlapping copy within one buffer accepted", mazie_checked_copy(src, 8, 2, src, 8, 0, 4), MAZIE_OK);
        check("overlapping copy used memmove semantics", src[2] == 0 && src[3] == 1 && src[4] == 2 && src[5] == 3);
        expect_status("zero-length copy accepted with null pointers", mazie_checked_copy(NULL, 0, 0, NULL, 0, 0, 0), MAZIE_OK);
    }

    /* Sweep: every integer index from -8 to 72, as double and as i64. */
    {
        int sweep_ok = 1;
        for (int n = -8; n <= 72; n++) {
            mazie_status d = mazie_index_from_double((double)n, 64, &out);
            mazie_status s = mazie_index_from_i64(n, 64, &out);
            int should_accept = n >= 0 && n < 64;
            int d_ok = should_accept ? d == MAZIE_OK : d != MAZIE_OK;
            int s_ok = should_accept ? s == MAZIE_OK : s != MAZIE_OK;
            if (!d_ok || !s_ok) sweep_ok = 0;
            printf("%s | c | sweep index %d on 64 | double=%s | i64=%s\n",
                   (d_ok && s_ok) ? "PASS" : "FAIL", n, mazie_status_name(d), mazie_status_name(s));
            if (d_ok && s_ok) passed++; else failed++;
        }
        check("index sweep agrees with bounds for every n from -8 to 72", sweep_ok);
    }

    printf("c_tests_passed=%d\nc_tests_failed=%d\n", passed, failed);
    return failed == 0 ? 0 : 1;
}
