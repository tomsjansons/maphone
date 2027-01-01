// SPDX-License-Identifier: GPL-3.0-only
/* Memory test: fills all memory a program can get, and reads it back.
 *
 * memtest [LEAVE_MB [ROUNDS]]    default: leave 48 MB for the system, one round
 *
 * One process per core, because a process can only have 1 GB. In each step all of them
 * write everything, then all read it back, each the part its neighbour wrote. So two
 * addresses that lead to the same memory show up too. Stops at 80 degrees.
 *
 * As root it also lists where in the phone's memory the pages were.
 */
#define _GNU_SOURCE
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CORES 4
#define MB (1024 * 1024u)
#define BLOCK (4 * MB)		/* shared memory comes in pieces of this size */
#define MAX_BLOCKS 512
#define HOT 80000
#define WORDS (BLOCK / 4)
#define TEMPERATURE "/sys/class/thermal/thermal_zone0/temp"

static struct shared {
	pthread_barrier_t barrier;
	unsigned errors, blocks;
	int stop;
	uint8_t seen[1 << 17];	/* one bit for each 4 KB of the 4 GB address range */
} *shared;

static const char *const names[] = {
	"zeros", "ones", "5555aaaa", "aaaa5555", "own address", "inverted address",
	"random", "one moving bit",
};
#define PATTERNS (sizeof(names) / sizeof(names[0]))

static uint32_t value(unsigned pattern, uint32_t n, uint32_t seed)
{
	switch (pattern) {
	case 0: return 0;
	case 1: return ~0u;
	case 2: return n & 1 ? 0x5555aaaa : 0xaaaa5555;
	case 3: return n & 1 ? 0xaaaa5555 : 0x5555aaaa;
	case 4: return n;
	case 5: return ~n;
	case 6: n = (n ^ seed) * 0x9e3779b1u; n ^= n >> 15; n *= 0x85ebca77u; return n ^ n >> 13;
	default: return 1u << (n + seed) % 32;
	}
}

static long number(const char *file)
{
	char text[32] = "";
	int f = open(file, O_RDONLY);

	if (f < 0 || read(f, text, sizeof(text) - 1) <= 0)
		text[0] = 0;
	if (f >= 0)
		close(f);
	return atol(text);
}

static double now(void)
{
	struct timespec t;

	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}

static void note_places(volatile uint32_t *block)
{
	static uint64_t entries[BLOCK / 4096];
	int f = open("/proc/self/pagemap", O_RDONLY);

	if (f < 0 || pread(f, entries, sizeof(entries), (uintptr_t)block / 4096 * 8ull) != sizeof(entries))
		memset(entries, 0, sizeof(entries));
	close(f);
	for (unsigned i = 0; i < BLOCK / 4096; i++) {
		uint32_t page = entries[i] & 0xfffff;

		if (entries[i] >> 63 && page)
			__atomic_fetch_or(&shared->seen[page / 8], 1 << page % 8, __ATOMIC_RELAXED);
	}
}

static uint32_t *map(int file, int access)
{
	uint32_t *block = mmap(NULL, BLOCK, access, MAP_SHARED | MAP_POPULATE, file, 0);

	if (block == MAP_FAILED) {
		perror("could not map the memory");
		_exit(1);
	}
	return block;
}

/* Each block is a file in memory. "files" are open in every process, so any can map it. */
static void work(int core, const int *files, unsigned rounds)
{
	static uint32_t *own[MAX_BLOCKS];
	unsigned count = 0, total = shared->blocks;
	cpu_set_t set;

	CPU_ZERO(&set);
	CPU_SET(core, &set);
	if (sched_setaffinity(0, sizeof(set), &set))
		perror("could not choose the core");
	for (unsigned b = core; b < total; b += CORES, count++) {
		own[count] = map(files[b], PROT_READ | PROT_WRITE);
		note_places(own[count]);
	}
	for (unsigned step = 0; step < rounds * PATTERNS; step++) {
		unsigned pattern = step % PATTERNS, seed = step * 0x01234567u;
		double start;

		pthread_barrier_wait(&shared->barrier);
		start = now();
		for (unsigned i = 0; i < count && !shared->stop; i++) {
			uint32_t base = (i * CORES + core) * WORDS;

			for (unsigned w = 0; w < WORDS; w++)
				own[i][w] = value(pattern, base + w, seed);
		}
		pthread_barrier_wait(&shared->barrier);
		for (unsigned i = 0; i < count && !shared->stop; i++) {
			unsigned next = i * CORES + (core + 1) % CORES;
			volatile uint32_t *other = map(files[next], PROT_READ);
			uint32_t base = next * WORDS;

			for (unsigned w = 0; w < WORDS; w++) {
				uint32_t got = other[w];
				uint32_t want = value(pattern, base + w, seed);

				if (got != want && __atomic_fetch_add(&shared->errors, 1, __ATOMIC_RELAXED) < 20)
					printf("ERROR core %d, offset %#x: wrote %08x, read %08x, then %08x\n",
					       core, (base + w) * 4, want, got, other[w]);
			}
			munmap((void *)other, BLOCK);
		}
		pthread_barrier_wait(&shared->barrier);
		if (!core) {
			printf("%-16s %5.1f s, %u errors, %ld degrees\n", names[pattern], now() - start,
			       shared->errors, number(TEMPERATURE) / 1000);
			fflush(stdout);
			if (shared->stop)
				printf("STOPPED, too hot\n");
		}
		pthread_barrier_wait(&shared->barrier);
		if (shared->stop)
			break;
	}
	fflush(stdout);
	_exit(0);
}

static long available_mb(void)
{
	char text[2048];
	int f = open("/proc/meminfo", O_RDONLY);
	long n = f < 0 ? 0 : read(f, text, sizeof(text) - 1);
	char *line;

	close(f);
	text[n > 0 ? n : 0] = 0;
	line = strstr(text, "MemAvailable:");
	return line ? atol(line + 13) / 1024 : 0;
}

int main(int argc, char **argv)
{
	long leave = argc > 1 ? atol(argv[1]) : 48, rounds = argc > 2 ? atol(argv[2]) : 1;
	long megabytes = available_mb() - leave;
	static int files[MAX_BLOCKS];
	pthread_barrierattr_t kind;
	int status, failed = 0, running = CORES;

	shared = mmap(NULL, sizeof(*shared), PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
	if (shared == MAP_FAILED || rounds < 1 || megabytes < 16) {
		fprintf(stderr, "usage: memtest [LEAVE_MB [ROUNDS]]\n");
		return 2;
	}
	shared->blocks = megabytes * MB / BLOCK / CORES * CORES;
	if (shared->blocks > MAX_BLOCKS)
		shared->blocks = MAX_BLOCKS;
	for (unsigned b = 0; b < shared->blocks; b++) {
		files[b] = memfd_create("memtest", 0);
		if (files[b] < 0 || ftruncate(files[b], BLOCK)) {
			perror("could not get memory");
			return 2;
		}
	}
	pthread_barrierattr_init(&kind);
	pthread_barrierattr_setpshared(&kind, PTHREAD_PROCESS_SHARED);
	pthread_barrier_init(&shared->barrier, &kind, CORES);
	printf("testing %u MB on %d cores\n", shared->blocks * (BLOCK / MB), CORES);
	fflush(stdout);
	for (int core = 0; core < CORES; core++) {
		if (!fork()) {
			prctl(PR_SET_PDEATHSIG, SIGKILL);
			work(core, files, rounds);
		}
	}
	while (running) {
		pid_t done = waitpid(-1, &status, WNOHANG);

		if (done > 0) {
			running--;
			if (!WIFEXITED(status) || WEXITSTATUS(status)) {
				failed = 1;
				printf("a test process died, status %#x\n", status);
				break;		/* the others wait for it, and end with us */
			}
			continue;
		}
		if (number(TEMPERATURE) >= HOT)
			shared->stop = 1;
		usleep(200000);
	}
	for (uint32_t page = 0, start = 0, in = 0; page <= 1 << 20; page++) {
		uint32_t is = page < 1 << 20 && shared->seen[page / 8] >> page % 8 & 1;

		if (is && !in)
			start = page;
		if (!is && in && page - start >= 256)
			printf("  used %08x-%08x\n", start << 12, (page << 12) - 1);
		in = is;
	}
	failed |= shared->errors || shared->stop;
	printf("%s: %u errors\n", failed ? "FAILED" : "OK", shared->errors);
	return failed;
}
