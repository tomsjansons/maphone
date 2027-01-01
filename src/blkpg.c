/*
 * For scripts/test_storage_emulator.py: what root could try with partitions.
 *
 *   blkpg DISK add|del|resize NUMBER START LENGTH   in sectors
 *   blkpg DISK write NUMBER PAGE COUNT          4 KB pages, past the size the kernel knew at open
 */
#include <fcntl.h>
#include <linux/blkpg.h>
#include <linux/fs.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

int main(int argc, char **argv)
{
	struct blkpg_partition part = { 0 };
	struct blkpg_ioctl_arg arg = { .datalen = sizeof(part), .data = &part };
	int fd;

	if (argc != 6)
		return 2;
	if (!strcmp(argv[2], "write")) {
		char name[64];
		static char page[4096];
		long count = atol(argv[5]);

		snprintf(name, sizeof(name), "%sp%s", argv[1], argv[3]);
		fd = open(name, O_WRONLY);
		lseek(fd, atoll(argv[4]) * 4096, SEEK_SET);
		while (fd >= 0 && count--)
			if (write(fd, page, 4096) != 4096)
				break;
		if (fd < 0 || fsync(fd)) {
			perror(name);
			return 1;
		}
		return 0;
	}
	part.pno = atoi(argv[3]);
	part.start = atoll(argv[4]) * 512;
	part.length = atoll(argv[5]) * 512;
	arg.op = !strcmp(argv[2], "add") ? BLKPG_ADD_PARTITION :
		 !strcmp(argv[2], "del") ? BLKPG_DEL_PARTITION : BLKPG_RESIZE_PARTITION;
	fd = open(argv[1], O_RDONLY);
	if (fd < 0 || ioctl(fd, BLKPG, &arg)) {
		perror(argv[2]);
		return 1;
	}
	return 0;
}
