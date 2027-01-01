/*
 * WIPES the partition userdata: fills it with a pattern, then reads all of it back.
 *
 *   fill write|check DEVICE SEED [FIRST_MB [COUNT_MB]]
 *
 * Every 8 bytes depend on their place and on SEED, so data that ended up elsewhere shows,
 * and data of an earlier run too. Past the page cache in both directions. Pauses above
 * 60 degrees, and stops below 3.7 V. Run "check" after "write" is done with everything,
 * and again after a restart. "check" only reads.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/fs.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <time.h>
#include <unistd.h>

enum { MB = 1 << 20, REPORT = 256 };
#define SIZE (24734720ull * 512)	/* of userdata, docs/device.md. Ends 0.5 MB into a MB */

static uint64_t pattern(uint64_t place, uint64_t seed)
{
	uint64_t x = place / 8 + seed * 0x9e3779b97f4a7c15ull;	/* splitmix64 */

	x = (x ^ x >> 30) * 0xbf58476d1ce4e5b9ull;
	x = (x ^ x >> 27) * 0x94d049bb133111ebull;
	return x ^ x >> 31;
}

static double now(void)
{
	struct timespec t;

	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}

static long number(const char *path)
{
	FILE *f = fopen(path, "r");
	long value = -1;

	if (f) {
		if (fscanf(f, "%ld", &value) != 1)
			value = -1;
		fclose(f);
	}
	return value;
}

/* Keeps the phone well. Returns the seconds it waited. */
static double rest(void)
{
	double start = now();
	long hot, volts = number("/sys/class/power_supply/battery/voltage_now");

	if (volts >= 0 && volts < 3700000) {
		printf("battery at %ld mV, stopping\n", volts / 1000);
		exit(3);
	}
	while ((hot = number("/sys/class/thermal/thermal_zone0/temp")) > 60000) {
		printf("%ld degrees, waiting\n", hot / 1000);
		fflush(stdout);
		sleep(20);
	}
	return now() - start;
}

/* The right partition: by its name, place and size in sysfs */
static bool is_userdata(int fd)
{
	char path[80], line[80];
	unsigned long long size = 0;
	struct stat st;
	bool named = false;
	FILE *f;

	if (fstat(fd, &st) || !S_ISBLK(st.st_mode) || ioctl(fd, BLKGETSIZE64, &size) || size != SIZE)
		return false;
	snprintf(path, sizeof(path), "/sys/dev/block/%u:%u/start", major(st.st_rdev), minor(st.st_rdev));
	if (number(path) != 5718016)
		return false;
	snprintf(path, sizeof(path), "/sys/dev/block/%u:%u/uevent", major(st.st_rdev), minor(st.st_rdev));
	f = fopen(path, "r");
	while (f && fgets(line, sizeof(line), f))
		named |= !strcmp(line, "PARTNAME=userdata\n");
	if (f)
		fclose(f);
	return named;
}

int main(int argc, char **argv)
{
	uint64_t *buf, seed, at, end, bad = 0, failed = 0;
	double start, part, slowest = 0;
	bool write;
	int fd;

	if (argc < 4 || argc > 6 || (strcmp(argv[1], "write") && strcmp(argv[1], "check"))) {
		fprintf(stderr, "usage: fill write|check DEVICE SEED [FIRST_MB [COUNT_MB]]   write WIPES userdata\n");
		return 2;
	}
	write = argv[1][0] == 'w';
	seed = strtoull(argv[3], NULL, 0);
	at = argc > 4 ? strtoull(argv[4], NULL, 0) * MB : 0;
	end = argc > 5 ? at + strtoull(argv[5], NULL, 0) * MB : SIZE;
	if (end > SIZE)
		end = SIZE;
	/* O_EXCL: not while it is mounted */
	fd = open(argv[2], (write ? O_RDWR | O_EXCL : O_RDONLY) | O_DIRECT);
	if (fd < 0) {
		perror(argv[2]);
		return 2;
	}
	if (!is_userdata(fd)) {
		fprintf(stderr, "%s is not userdata\n", argv[2]);
		return 2;
	}
	if (posix_memalign((void **)&buf, 4096, MB))
		return 2;

	start = part = now();
	for (uint64_t n = 1; at < end; n++) {
		size_t size = end - at < MB ? end - at : MB;
		double began = now();
		ssize_t done;

		if (write)
			for (size_t i = 0; i < size / 8; i++)
				buf[i] = pattern(at + i * 8, seed);
		done = write ? pwrite(fd, buf, size, at) : pread(fd, buf, size, at);
		if (done != (ssize_t)size) {
			failed++;
			printf("ERROR at sector %llu of userdata: %s\n", (unsigned long long)at / 512,
			       done < 0 ? strerror(errno) : "only a part");
		} else if (!write) {
			for (size_t i = 0; i < size / 8; i++) {
				if (buf[i] == pattern(at + i * 8, seed))
					continue;
				if (bad++ < 50)
					printf("WRONG at sector %llu of userdata, byte %u: %016llx, not %016llx\n",
					       (unsigned long long)(at + i * 8) / 512, (unsigned)(i * 8 % 512),
					       (unsigned long long)buf[i], (unsigned long long)pattern(at + i * 8, seed));
			}
		}
		if (now() - began > slowest)
			slowest = now() - began;
		if (failed > 20) {
			printf("too many errors, stopping\n");
			break;
		}
		at += size;
		if (n % REPORT == 0 || at == end) {
			double took = now() - part;

			printf("%5llu MB  %5.1f MB/s  slowest MB %4.0f ms  %ld degrees  %ld mV\n",
			       (unsigned long long)at / MB, ((n - 1) % REPORT + 1) / took, slowest * 1000,
			       number("/sys/class/thermal/thermal_zone0/temp") / 1000,
			       number("/sys/class/power_supply/battery/voltage_now") / 1000);
			fflush(stdout);
			slowest = 0;
			start += rest();
			part = now();
		}
	}
	if (write && fsync(fd)) {
		perror("fsync");
		failed++;
	}
	printf("%s: %s in %.0f s, %llu errors, %llu wrong\n", failed || bad ? "FAIL" : "OK", argv[1],
	       now() - start, (unsigned long long)failed, (unsigned long long)bad);
	return failed || bad;
}
