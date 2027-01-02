/*
 * Linked into wpa_supplicant and wpa_cli by scripts/build_wpa.sh, so that they don't grow.
 *
 * The C library of Zig 0.17 keeps freed memory in one list per processor core, also for a program with a
 * single thread, and moves on to the next list when one is empty. What was freed before stays behind.
 * On the phone's four cores wpa_supplicant took 8 KB more with every scan, while it used the same 44 KB.
 *
 * The library counts the cores once, when it needs memory for the first time. Show it a single one then.
 * Should another version of it work differently, this does nothing.
 */
#define _GNU_SOURCE
#include <sched.h>
#include <stdlib.h>

__attribute__((constructor)) static void use_one_heap(void)
{
	cpu_set_t all, one;
	void *volatile first;

	if (sched_getaffinity(0, sizeof(all), &all))
		return;
	CPU_ZERO(&one);
	for (int i = 0; i < CPU_SETSIZE; i++) {
		if (CPU_ISSET(i, &all)) {
			CPU_SET(i, &one);
			break;
		}
	}
	if (sched_setaffinity(0, sizeof(one), &one))
		return;
	first = malloc(1);
	free(first);
	sched_setaffinity(0, sizeof(all), &all);
}
