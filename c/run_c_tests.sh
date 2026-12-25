#!/bin/sh
# Build and run the C checked-buffer tests at several optimization levels,
# and once with AddressSanitizer and UndefinedBehaviorSanitizer.
# Place this file at c/run_c_tests.sh and run it from the repository root:
#   sh c/run_c_tests.sh
set -u
cd "$(dirname "$0")/.."
out="/tmp/mazie-c-tests"
mkdir -p "$out"
status=0
flags="-std=c11 -Wall -Wextra -Wconversion -pedantic"
for level in O0 O2 O3 Os; do
    echo "== C tests, -$level =="
    if cc $flags -"$level" -o "$out/test_$level" c/checked_buffer.c c/test_checked_buffer.c -lm; then
        "$out/test_$level" || status=1
    else
        echo "compile failed at -$level"
        status=1
    fi
done
echo "== C tests, -O1 with AddressSanitizer and UndefinedBehaviorSanitizer =="
if cc $flags -O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -o "$out/test_san" c/checked_buffer.c c/test_checked_buffer.c -lm; then
    "$out/test_san" || status=1
else
    echo "sanitizer compile failed"
    status=1
fi
exit $status
