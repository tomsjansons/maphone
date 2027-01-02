/* Is a button pressed?
 *
 *   held CODE SECONDS
 *
 * Succeeds as soon as the button with this code (linux/input-event-codes.h) is down on any
 * input device, or was down already. Fails if that doesn't happen in time. */
#include <dirent.h>
#include <fcntl.h>
#include <linux/input.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

int main(int argc, char **argv)
{
	int files[32], count = 0;
	struct dirent *entry;
	DIR *dir = opendir("/dev/input");

	if (argc != 3) {
		fprintf(stderr, "usage: held CODE SECONDS\n");
		return 2;
	}
	unsigned code = atoi(argv[1]);
	int tries = atoi(argv[2]) * 20;

	while (dir && count < 32 && (entry = readdir(dir))) {
		if (strncmp(entry->d_name, "event", 5))
			continue;
		int file = openat(dirfd(dir), entry->d_name, O_RDONLY);
		if (file >= 0)
			files[count++] = file;
	}
	do {
		for (int i = 0; i < count; i++) {
			unsigned char down[KEY_MAX / 8 + 1] = { 0 };

			if (code <= KEY_MAX && ioctl(files[i], EVIOCGKEY(sizeof(down)), down) >= 0 &&
			    down[code / 8] >> code % 8 & 1)
				return 0;
		}
		poll(NULL, 0, 50);
	} while (tries-- > 0);
	return 1;
}
