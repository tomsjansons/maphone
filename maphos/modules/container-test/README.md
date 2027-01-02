# container-test

Tests what the container promises, because the rest of maphOS builds on it. It has no code but tests.

**It handles:**
- Landlock works: a program takes away its own right to read a file. The sandbox will stand on that.
- Our programs aren't root and have no special rights.
- Of the repository, only `maphos/` and `build/maphos/` are visible. No home folder of the laptop, no `backup/`.
- The source in `maphos/` can only be read.
- A test program that ends with 255 doesn't stop the others, in `scripts/tests.sh`.
- There is no network, and no address of another machine in `/etc/hosts`.

**It does not handle** the sandbox itself, which comes with the permissions, or whether the kernel of a phone can do
the same.

The crate `landlock` (MIT or Apache-2.0) talks to the kernel, so that we need no unsafe code. Only the tests use it.
