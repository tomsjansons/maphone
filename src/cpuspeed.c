// SPDX-License-Identifier: GPL-3.0-only
/* How fast does each core really run? Needs nothing from the kernel's speed control.
 *
 * cpuspeed [CORE]        default: all of them, one after the other
 *
 * Times a row of additions that each need the result of the one before. A Cortex-A7 does
 * exactly one of those per clock cycle. The timer it is compared with runs at 13 MHz and
 * doesn't depend on the processor's clock. The best of several short runs counts, so
 * interruptions don't matter. Prints megahertz.
 */
#define _GNU_SOURCE
#include <sched.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#define STR_(x) #x
#define STR(x) STR_(x)
#define ROW 1000
#define ROUNDS 2000
#define RUNS 30

/* On its own, because the compiler can't place constants around so long a piece of code. */
__attribute__((noinline)) static void row(void)
{
	uint32_t x = 0, n = ROUNDS;

	/* The two instructions of the loop itself take one or two cycles: 0.2 % */
	__asm__ volatile("1:\n.rept " STR(ROW) "\nadd %0, %0, #1\n.endr\n"
			 "subs %1, %1, #1\nbne 1b\n"
			 : "+r"(x), "+r"(n) : : "cc");
}

static double measure(void)
{
	double best = 0;

	for (int run = 0; run < RUNS; run++) {
		struct timespec a, b;

		clock_gettime(CLOCK_MONOTONIC_RAW, &a);
		row();
		clock_gettime(CLOCK_MONOTONIC_RAW, &b);
		double us = (b.tv_sec - a.tv_sec) * 1e6 + (b.tv_nsec - a.tv_nsec) / 1e3;
		double mhz = (double)ROW * ROUNDS / us;

		if (mhz > best)
			best = mhz;
	}
	return best;
}

int main(int argc, char **argv)
{
	int first = argc > 1 ? atoi(argv[1]) : 0;
	int last = argc > 1 ? first : 3;

	for (int core = first; core <= last; core++) {
		cpu_set_t set;

		CPU_ZERO(&set);
		CPU_SET(core, &set);
		if (sched_setaffinity(0, sizeof(set), &set)) {
			perror("cpuspeed");
			return 1;
		}
		printf("core %d: %.1f MHz\n", core, measure());
	}
	return 0;
}
