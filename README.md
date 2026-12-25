# Mazie AI Memory-Safety Checker

A draft repository built around [Mazie_Debugger](https://github.com/aamazie/Mazie_Debugger) and [Mazie Math Runtime Mode](https://github.com/aamazie/Mazie-Math-Runtime-Mode).

DISCLAIMER: It does **not** fix all memory corruption or data corruption, and it does **not** catch 100% of memory-safety bugs. No finite set of tests, and no AI model available today, can prove that. A finite set of tests only shows what happened on the cases it ran. It says nothing about inputs, paths, or programs it never ran. Test on your own architecture. What this draft does is narrower and concrete: when a number is about to be used as a buffer length or a buffer index, a deterministic bounds guard checks it first and rejects it if it is not finite, negative, or outside the buffer. The AI reviewer only explains results. It cannot change an outcome and cannot override the guard.

The probes observe safe Rust bounds checks. An out-of-bounds slice or index panics. That panic is safe Rust refusing the access. It is not evidence of memory corruption, and it is not evidence that corruption was prevented.

## What changed in this update

The previous draft reran the debugger's 48 buffer cases and added a rule-based reviewer, a text scan, and an optional external model hook. It reported problems but did not stop any use.

This update adds the check at the point of use:

1. **Bounds guard** (`crates/mazie-ai-check/src/guard.rs`). Before a returned number is cast to `usize` and used as a length or index, the guard rejects it when:
   - it is not finite (NaN, +inf, -inf);
   - it is negative, because a negative float cast to `usize` becomes 0 and would pass a bounds check. Negative zero is not negative; it equals 0 and is treated as 0;
   - it is outside the buffer. A length equal to the buffer size is in bounds. An index equal to the buffer size is out of bounds.
   The comparison uses the number itself, before truncation, so 64.9 used as a length on a 64-byte buffer is rejected even though `64.9 as usize` is 64. A fraction inside the limit is accepted and truncated toward zero, as the raw probes do.
   After the guard accepts a value, the slice or index is still attempted in safe Rust.
2. **Raw results stay visible.** Every observation records the raw mode outcome (without the guard) and the outcome after the guard, so the comparison is clear.
3. **Extensive case set** (`extensive.rs`). The original 48 cases plus extra cases: integer sweeps from -16 to 16 past each buffer, fractions around zero and both boundaries, fractional quotients, negative values and negative divisors, signed zero, non-finite inputs, overflow, and addition.
4. **IEEE-754 checks** (`ieee.rs`). Records what the raw float-to-`usize` cast does for division by zero, NaN, signed zero, overflow to infinity, and large values, and what the guard decides for the same value.
5. **C helpers** (`c/`). Defensive checked conversions, reads, writes, ranges, size addition, and copies for C callers.
6. **Checks that survive optimization** (`jit.rs`). Guarded reads where the input passes through `black_box`, the access uses the value the guard returned, and a counter shows the guard ran on every call, in debug and release builds.
7. The advisory reviewer now shows, for each flag, the raw outcome and the outcome after the guard. An external reply is stored as text only.

## IEEE-754

IEEE-754 arithmetic does not fail by itself. Division by zero gives an infinity or NaN, overflow gives an infinity, and NaN compares false with everything, including itself. A bounds test written as `if value >= len { reject }` does not reject NaN.

In Rust, converting a float to an integer saturates: a negative value, NaN, and -inf become 0, and +inf becomes the largest integer. So a bad result can become 0, which passes a bounds check, or a huge number.

The guard checks `is_finite` first and rejects negatives before any cast. On the 64-byte buffer, the raw cast lets -1.0, NaN, and -inf through as index 0, which is in bounds. The guard rejects all three.

C is different: converting a float to an integer when the truncated value does not fit the integer type, including NaN, infinity, and negatives for unsigned types, is undefined behavior in C. The C helpers check before converting.

## C

C does not check array bounds. Signed integer overflow is undefined behavior, unsigned overflow wraps, and forming a pointer outside an object is undefined behavior.

`c/checked_buffer.c` and `c/checked_buffer.h` provide:

- `mazie_length_from_double`, `mazie_index_from_double`: checked float conversions, same rules as the Rust guard.
- `mazie_index_from_i64`, `mazie_index_from_u64`: reject negative or too-large integers before they become an index.
- `mazie_read_at`, `mazie_write_at`: read or write one byte only after the index passes. A rejected write leaves the buffer unchanged.
- `mazie_checked_add_size`: rejects size overflow instead of wrapping.
- `mazie_checked_range`: checks `offset + count` against the length without overflow and without forming an out-of-range pointer.
- `mazie_checked_copy`: copies only when both ranges are inside their buffers, using `memmove`.

These helpers protect only uses that go through them. Existing C code that indexes directly is not changed by adding this file. The tests are defensive: they assert that bad inputs are rejected. They contain no exploit code.

The C tests are compiled with `-Wall -Wextra -Wconversion -pedantic` at `-O0`, `-O2`, `-O3`, and `-Os`, and with AddressSanitizer and UndefinedBehaviorSanitizer. `cargo test --workspace` runs them through `crates/mazie-ai-check/tests/c_checked_buffer.rs`.

## JIT and optimized code

An optimizing compiler or JIT may remove a bounds check only when it can prove the check cannot fail, or when behavior does not depend on it. The risk for this project is generated or optimized code that trusts a float or integer as an index.

`jit.rs` keeps the check tied to the access: the input goes through `std::hint::black_box`, so the optimizer must treat it as unknown; the access uses the converted value returned by the guard; and each call increments a counter. Tests confirm the guard ran once per call, including 1000 repeated calls with the same rejected value, and that a value that changes is checked again. These tests pass in debug and in release builds.

This is compiled Rust. It is not a JIT and does not test any particular JIT compiler. Code that skips these functions is not protected.

## Layout

```
mazie-ai-memory-safety/
  Cargo.toml
  Cargo.lock
  README.md
  LICENSE
  c/
    checked_buffer.h              C checked conversions and accesses
    checked_buffer.c
    test_checked_buffer.c         defensive C tests
    run_c_tests.sh                builds and runs the C tests
  crates/
    mazie-ai-check/               library
      Cargo.toml
      src/lib.rs                  report
      src/probe.rs                original 48-case probes
      src/guard.rs                bounds guard
      src/extensive.rs            extensive case set, raw vs guarded
      src/ieee.rs                 IEEE-754 values and raw casts
      src/jit.rs                  checks that stay under optimization
      src/review.rs               advisory reviewer
      src/scan.rs                 text scan
      tests/c_checked_buffer.rs   runs the C tests from cargo test
    mazie-ai-cli/                 command-line report
      Cargo.toml
      src/main.rs
  vendor/
    mazie-debug/                  copy of the debugger library
      SOURCE_COMMIT
      Cargo.toml
      src/lib.rs
      examples/
        buffer_checks.rs
        memory_assessment.rs
        memory_safety_cases.rs
```

`vendor/mazie-debug` is the library from Mazie_Debugger at commit `f55d520fb00a71b81ae48e9aa7449155039993265c4c7f9eedca8f101312cc59`. It is copied in because Cargo on the machine that built this draft could not use Mazie_Debugger as a git dependency: that repository uses Git's SHA-256 object format.

## Run

From this repository root:

```bash
cargo test --workspace
cargo test --workspace --release
cargo run -p mazie-ai-cli
cargo run -p mazie-ai-cli -- --all-cases
cargo run -p mazie-ai-cli -- --scan vendor/mazie-debug
sh c/run_c_tests.sh
```

`--all-cases` lists every extensive observation with its raw outcome and its outcome after the guard.

Optional external reviewer. Set `MAZIE_AI_URL` to an OpenAI-compatible chat-completions endpoint. `MAZIE_AI_KEY` and `MAZIE_AI_MODEL` are optional. The reply is advisory text and cannot override the guard.

```bash
MAZIE_AI_URL=http://127.0.0.1:11434/v1/chat/completions cargo run -p mazie-ai-cli -- --external
```

## Results from this draft

`cargo test --workspace` passed in debug and in release: 32 unit tests in `mazie-ai-check`, 1 integration test that runs the C tests, and the 3 existing tests in the vendored `mazie-debug` library. 36 tests, 0 failures.

The C tests passed 150 of 150 in each of the five builds (`-O0`, `-O2`, `-O3`, `-Os`, and sanitizers).

### Original 48 cases, raw outcomes (unchanged from the debugger)

Lower is better.

| Buffer | Mode | Length out of bounds | Index out of bounds |
|---|---|---|---|
| 64 | Without the check, IEEE | 19 of 48 | 25 of 48 |
| 64 | With the Strict check | 3 of 48 | 9 of 48 |
| 64 | Mazie identity | 12 of 48 | 21 of 48 |
| 64 | Finite Mazie | 6 of 48 | 15 of 48 |
| 256 | Without the check, IEEE | 17 of 48 | 18 of 48 |
| 256 | With the Strict check | 1 of 48 | 2 of 48 |
| 256 | Mazie identity | 8 of 48 | 10 of 48 |
| 256 | Finite Mazie | 2 of 48 | 4 of 48 |

### After the bounds guard

The extensive set has 319 cases on the 64-byte buffer (48 original + 271 extra) and 703 on the 256-byte buffer (48 original + 655 extra). Each case runs in 4 modes, as a length and as an index: 8,176 observations.

| Set | Raw out of bounds | Stopped by the guard | Out of bounds after the guard |
|---|---|---|---|
| All extensive observations | 896 | 896 | 0 |

In every row of the comparison, the out-of-bounds count after the guard is 0, and every raw out-of-bounds observation was rejected by the guard. Strict mode still returns 65 for `65 / 1`; on the 64-byte buffer that is out of bounds as a length and as an index without the guard, and the guard rejects it as outside the buffer.

The guard also rejects some values that the raw use counted as in bounds: negative values, NaN, and -inf, which cast to 0, and fractions such as 64.9 used as a length on 64 bytes. That is intended.

The offline reviewer produced 368 flags on the original cases: 172 accepted and out of bounds, 124 accepted division by zero that stayed in bounds, and 72 negative results cast to 0. 288 of those flagged findings were rejected by the guard. The rest are flagged divisions by zero whose returned number was itself a valid length or index; the guard checks the number, not how it was computed.

## What is fixed and what is not

Fixed, for uses that go through the guard or the C helpers: a numeric result from these modes, or a float or integer from other code, being used as a length or index when it is non-finite, negative, or outside the buffer. That includes the cases where the raw cast hid the problem by turning the value into 0.

Not fixed:

- Code that does not call the guard or the helpers.
- Use-after-free, double free, uninitialized reads, data races, and aliasing bugs.
- `unsafe` Rust or C code that bypasses checks.
- Wrong values that are still inside the buffer, such as a division by zero that returns a plausible in-range number. That is a data error the bounds guard cannot see.
- Fractions are truncated, not rejected, when they are inside the limit.
- Any JIT compiler not tested here, and any program not run here.

The AI reviewer does not fix any of these. It explains deterministic results.

## Why 100% cannot be claimed

Memory safety is a property of every execution, every input, and every later use of a value. A probe checks the cases it runs. A guard protects the uses that pass through it. Neither is a proof for the whole program.

No finite set of tests, and no AI model available today, can prove that every memory-safety bug is caught.

A finite set of tests only shows what happened on the cases it ran. It says nothing about inputs, paths, or programs it never ran. The extensive set checked 8,176 observations, and the guard stopped all 896 that were out of bounds. That result covers those observations. A later input, a different buffer size, or code that never calls the guard can still go wrong.

An AI model has the same limit, and it can also miss a bug or describe a result incorrectly. It reviews code or test output. It does not run every possible program, and it does not produce a proof that none of them can corrupt memory. For arbitrary programs, deciding whether every execution is free of a given bug is not something a checker can settle in general.

A check that runs every time a value is used is stronger than a sample of tests, because it does not depend on that input having been tried before. The bounds guard is that kind of check, but only for a number used as a length or index, and only when the code goes through the guard or the C helpers. Safe Rust does something similar for bounds, by refusing an out-of-bounds access. Neither one covers every kind of memory corruption.

## The remaining cases, and why they do not reach 100%

These are the cases this repository does not cover. Each one can be checked more carefully for buffers a library owns. None of those extra checks is in this repository now, and adding them would still not prove 100% memory safety for arbitrary C, JIT, and IEEE-754 code.

### Use-after-free and double free

Use-after-free is a read or write through a pointer after the memory was freed. Double free is freeing the same allocation twice.

Safe Rust already blocks both for safe code, because a value has one owner and cannot be used after it is dropped. In C, a wrapper can mark a buffer freed and reject a later use or a second free, but only if every free and every later access goes through that wrapper. A raw pointer the caller kept can still be used after the free.

### Uninitialized reads

An uninitialized read uses memory before a value was written to it.

A library can always fill a buffer it creates, and it can refuse a read past the part that was written. That works for buffers the library owns. It does not fix a C local variable that was never initialized and is read directly.

### Data races

A data race is two threads accessing the same memory at the same time, with at least one write, and without synchronization.

Shared access can be blocked from racing when it goes through one lock, or through Rust's rules for sharing across threads. A race on memory that threads touch directly, without that lock, is still possible. A race detector only reports races that happen on the runs it sees.

### Code that skips the check

The guard and the C helpers protect only the uses that call them. Code that indexes a buffer directly is unchanged.

In Rust, a buffer can be hidden so the only way to index it is the checked function. In C, the language lets a caller take the address and read or write it anyway. Skipping the check can be made harder. It cannot be made impossible for arbitrary C. The same limit applies to generated or optimized code that does not call these functions.

### A wrong value that still lands inside the buffer

If the number is wrong but still a valid length or index, the access is in bounds. That is a correctness bug, not a memory-safety bug. Calling the value wrong requires knowing the value that was intended. A check can compare against a rule that is written down. It cannot know the intended value on its own. An accepted division by zero that returns a plausible in-range number is this kind of data error. The bounds guard cannot see it.

### What would still be missing

Putting extra checks on buffers the library owns, and keeping the raw pointer out of the caller's hands where the language allows that, would close more real bugs. It would still not prove 100% memory safety for code that can bypass the library, for a JIT compiler that was not tested here, or for a wrong in-bounds value whose intended value is not specified.

## The 0–100 system

Each assessment is a score from 0 to 100. Lower is better.

```
assessment = 100 * out_of_bounds_cases / cases_on_that_buffer
```

The score is written as a 256-byte decimal string. The extra decimal places are formatting. They do not mean the score was measured more precisely than the case count.
